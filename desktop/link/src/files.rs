use std::{
    collections::VecDeque,
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use tether_core::{
    FILE_WINDOW, FileResult, Incoming, MAX_FILE_NAME, Message, MessageId, Outgoing, Received, Span,
};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
    sync::mpsc,
    task::spawn_blocking,
    time::Instant,
};

use crate::LinkError;

pub const FILE_PACE: Duration = Duration::from_millis(200);
pub const FILE_PACE_WHILE_WATCHING: Duration = Duration::from_secs(1);
pub const FILE_PATIENCE: Duration = Duration::from_secs(30);
const REMEMBERED: usize = 64;
const PART_START: &str = ".tether-";
const PART_END: &str = ".part";

#[derive(Debug)]
pub struct FileAccess {
    pub folder: PathBuf,
    pub commands: mpsc::Receiver<FileCommand>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileCommand {
    Send { token: u64, path: PathBuf },
    CancelSending(u64),
    CancelReceiving(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileUpdate {
    Allowed(bool),
    Sending {
        token: u64,
        done: u64,
        size: u64,
    },
    Sent {
        token: u64,
        result: FileResult,
    },
    Receiving {
        file: String,
        name: String,
        done: u64,
        size: u64,
    },
    Received {
        file: String,
        result: Result<PathBuf, FileResult>,
    },
}

#[derive(Default)]
pub struct Turn {
    pub messages: Vec<Message>,
    pub updates: Vec<FileUpdate>,
}

struct Sending {
    token: u64,
    source: File,
    size: u64,
    outgoing: Outgoing,
    due: Option<(Span, Instant)>,
    next_window: Instant,
    heard: Instant,
}

struct Receiving {
    incoming: Incoming,
    part: PathBuf,
    target: File,
    asked: Instant,
    ask_at: Option<Instant>,
    heard: Instant,
}

pub struct Files {
    folder: PathBuf,
    waiting: VecDeque<(u64, PathBuf)>,
    sending: Option<Sending>,
    receiving: Option<Receiving>,
    ended: VecDeque<(MessageId, FileResult)>,
    connected: bool,
}

fn problem(error: &io::Error) -> FileResult {
    match error.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => FileResult::NoSpace,
        _ => FileResult::Failed,
    }
}

fn is_part(name: &str) -> bool {
    name.strip_prefix(PART_START)
        .and_then(|name| name.strip_suffix(PART_END))
        .is_some_and(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn clear_parts(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name().to_str().is_some_and(is_part) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn is_reserved(stem: &str) -> bool {
    let stem = stem.trim_end().to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|port| {
        stem.strip_prefix(port).is_some_and(|number| {
            let mut digits = number.chars();
            matches!(digits.next(), Some('0'..='9' | '¹' | '²' | '³')) && digits.next().is_none()
        })
    })
}

fn is_reordering(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub fn safe_file_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| !is_reordering(*c))
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let name = name.trim().trim_end_matches(['.', ' ']);
    if name.is_empty() {
        return "file".into();
    }
    if is_reserved(name.split('.').next().unwrap_or_default()) {
        return format!("_{name}");
    }
    name.into()
}

fn numbered(name: &str, number: u32) -> String {
    let (stem, ending) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    let suffix = if number == 1 {
        String::new()
    } else {
        format!(" ({number})")
    };
    let mut end = stem
        .len()
        .min((MAX_FILE_NAME - 10).saturating_sub(ending.len()));
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{suffix}{ending}", &stem[..end])
}

#[cfg(windows)]
fn mark_as_received(path: &Path) {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    let _ = std::fs::write(stream, "[ZoneTransfer]\r\nZoneId=3\r\n");
}

#[cfg(not(windows))]
fn mark_as_received(_: &Path) {}

fn publish(part: &Path, folder: &Path, name: &str) -> io::Result<PathBuf> {
    let name = safe_file_name(name);
    for number in 1..1000 {
        let path = folder.join(numbered(&name, number));
        match std::fs::File::create_new(&path) {
            Ok(_) => {
                if let Err(error) = std::fs::rename(part, &path) {
                    let _ = std::fs::remove_file(&path);
                    return Err(error);
                }
                mark_as_received(&path);
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    spawn_blocking(work)
        .await
        .unwrap_or_else(|_| Err(io::Error::other("the file could not be reached")))
}

async fn open_source(path: &Path) -> io::Result<(File, u64)> {
    let source = File::open(path).await?;
    let details = source.metadata().await?;
    if !details.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok((source, details.len()))
}

async fn read_span(source: &mut File, span: Span) -> io::Result<Vec<u8>> {
    source.seek(io::SeekFrom::Start(span.offset)).await?;
    let mut data = vec![0; span.length as usize];
    source.read_exact(&mut data).await?;
    Ok(data)
}

async fn create_part(path: &Path, size: u64) -> io::Result<File> {
    let part = File::create(path).await?;
    part.set_len(size).await?;
    Ok(part)
}

impl Files {
    pub fn new(folder: PathBuf) -> Self {
        clear_parts(&folder);
        Self {
            folder,
            waiting: VecDeque::new(),
            sending: None,
            receiving: None,
            ended: VecDeque::new(),
            connected: false,
        }
    }

    pub fn disconnected(&mut self) {
        self.connected = false;
        if let Some(sending) = &mut self.sending {
            sending.outgoing.interrupt();
            sending.due = None;
        }
        if let Some(receiving) = &mut self.receiving {
            receiving.ask_at = None;
        }
    }

    pub async fn connected(&mut self, now: Instant) -> Result<Turn, LinkError> {
        self.connected = true;
        let mut turn = Turn::default();
        if let Some(receiving) = &mut self.receiving {
            receiving.heard = now;
        }
        if let Some(sending) = &mut self.sending {
            sending.heard = now;
            turn.messages.push(sending.outgoing.offer()?);
        } else {
            self.send_next(&mut turn, now).await?;
        }
        Ok(turn)
    }

    pub fn deadline(&self) -> Option<Instant> {
        if !self.connected {
            return None;
        }
        let sending = self.sending.as_ref().map(|sending| {
            sending
                .due
                .map_or(sending.heard + FILE_PATIENCE, |(_, due)| due)
        });
        let receiving = self
            .receiving
            .as_ref()
            .map(|receiving| receiving.ask_at.unwrap_or(receiving.heard + FILE_PATIENCE));
        sending.into_iter().chain(receiving).min()
    }

    pub async fn expire(&mut self, now: Instant) -> Result<Turn, LinkError> {
        let mut turn = Turn::default();
        if let Some(sending) = &mut self.sending {
            if let Some((span, _)) = sending.due.take_if(|(_, due)| *due <= now) {
                sending.heard = now;
                let messages = match read_span(&mut sending.source, span).await {
                    Ok(data) => sending.outgoing.answer(span.offset, &data).ok(),
                    Err(_) => None,
                };
                match messages {
                    Some(messages) => turn.messages.extend(messages),
                    None => self.end_sending(&mut turn, FileResult::Failed, now).await?,
                }
            } else if sending.due.is_none() && sending.heard + FILE_PATIENCE <= now {
                self.end_sending(&mut turn, FileResult::Failed, now).await?;
            }
        }
        if let Some(receiving) = &mut self.receiving {
            if receiving.ask_at.take_if(|at| *at <= now).is_some() {
                receiving.asked = now;
                receiving.heard = now;
                turn.messages.push(receiving.incoming.ask()?);
            } else if receiving.ask_at.is_none() && receiving.heard + FILE_PATIENCE <= now {
                self.drop_receiving(&mut turn, FileResult::Failed, true)
                    .await?;
            }
        }
        Ok(turn)
    }

    pub async fn command(&mut self, command: FileCommand, now: Instant) -> Result<Turn, LinkError> {
        let mut turn = Turn::default();
        match command {
            FileCommand::Send { token, path } => {
                self.waiting.push_back((token, path));
                if self.sending.is_none() {
                    self.send_next(&mut turn, now).await?;
                }
            }
            FileCommand::CancelSending(token) => {
                let queued = self.waiting.len();
                self.waiting.retain(|(waiting, _)| *waiting != token);
                if self.waiting.len() < queued {
                    turn.updates.push(FileUpdate::Sent {
                        token,
                        result: FileResult::Cancelled,
                    });
                } else if self.sending.as_ref().is_some_and(|s| s.token == token) {
                    self.end_sending(&mut turn, FileResult::Cancelled, now)
                        .await?;
                }
            }
            FileCommand::CancelReceiving(file) => {
                if self.holds(&file) {
                    self.drop_receiving(&mut turn, FileResult::Cancelled, true)
                        .await?;
                }
            }
        }
        Ok(turn)
    }

    pub fn refuse(command: &FileCommand) -> Option<FileUpdate> {
        match command {
            FileCommand::Send { token, .. } => Some(FileUpdate::Sent {
                token: *token,
                result: FileResult::Failed,
            }),
            _ => None,
        }
    }

    async fn send_next(&mut self, turn: &mut Turn, now: Instant) -> Result<(), LinkError> {
        while let Some((token, path)) = self.waiting.pop_front() {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let opened = open_source(&path).await.ok().and_then(|(source, size)| {
                let outgoing = Outgoing::new(&name, size).ok()?;
                Some((source, size, outgoing))
            });
            let Some((source, size, outgoing)) = opened else {
                turn.updates.push(FileUpdate::Sent {
                    token,
                    result: FileResult::Failed,
                });
                continue;
            };
            turn.messages.push(outgoing.offer()?);
            turn.updates.push(FileUpdate::Sending {
                token,
                done: 0,
                size,
            });
            self.sending = Some(Sending {
                token,
                source,
                size,
                outgoing,
                due: None,
                next_window: now,
                heard: now,
            });
            return Ok(());
        }
        Ok(())
    }

    async fn end_sending(
        &mut self,
        turn: &mut Turn,
        result: FileResult,
        now: Instant,
    ) -> Result<(), LinkError> {
        if let Some(sending) = self.sending.take() {
            turn.messages
                .push(Message::file_end(sending.outgoing.file().clone(), result)?);
            turn.updates.push(FileUpdate::Sent {
                token: sending.token,
                result,
            });
        }
        self.send_next(turn, now).await
    }

    fn holds(&self, file: &str) -> bool {
        self.receiving
            .as_ref()
            .is_some_and(|receiving| receiving.incoming.file().as_str() == file)
    }

    fn remember(&mut self, file: MessageId, result: FileResult) {
        self.ended.push_back((file, result));
        if self.ended.len() > REMEMBERED {
            self.ended.pop_front();
        }
    }

    async fn drop_receiving(
        &mut self,
        turn: &mut Turn,
        result: FileResult,
        tell: bool,
    ) -> Result<(), LinkError> {
        let Some(receiving) = self.receiving.take() else {
            return Ok(());
        };
        drop(receiving.target.into_std().await);
        let _ = tokio::fs::remove_file(&receiving.part).await;
        let file = receiving.incoming.file().clone();
        self.remember(file.clone(), result);
        turn.updates.push(FileUpdate::Received {
            file: file.as_str().to_owned(),
            result: Err(result),
        });
        if tell {
            turn.messages.push(Message::file_end(file, result)?);
        }
        Ok(())
    }

    pub async fn receive(
        &mut self,
        message: Message,
        pace: Duration,
        now: Instant,
    ) -> Result<Turn, LinkError> {
        let mut turn = Turn::default();
        match message {
            Message::FileState { receive, .. } => {
                turn.updates.push(FileUpdate::Allowed(receive));
            }
            Message::FileOffer {
                file, name, size, ..
            } => self.offered(&mut turn, file, name, size, now).await?,
            Message::FileGet {
                file, from, count, ..
            } => self.asked(&mut turn, file, from, count, pace, now).await?,
            Message::FileChunk {
                file, chunk, data, ..
            } => {
                if self.holds(file.as_str()) {
                    let data = Message::file_chunk_bytes(&data).ok_or(LinkError::Protocol)?;
                    self.chunk(&mut turn, chunk, &data, pace, now).await?;
                }
            }
            Message::FileDigest { file, sha256, .. } => {
                if self.holds(file.as_str()) {
                    self.finish(&mut turn, &sha256).await?;
                }
            }
            Message::FileEnd { file, result, .. } => {
                if let Some(sending) = self.sending.take_if(|s| *s.outgoing.file() == file) {
                    turn.updates.push(FileUpdate::Sent {
                        token: sending.token,
                        result,
                    });
                    self.send_next(&mut turn, now).await?;
                } else if self.holds(file.as_str()) {
                    let result = match result {
                        FileResult::Saved => FileResult::Failed,
                        other => other,
                    };
                    self.drop_receiving(&mut turn, result, false).await?;
                }
            }
            _ => {}
        }
        Ok(turn)
    }

    async fn offered(
        &mut self,
        turn: &mut Turn,
        file: MessageId,
        name: String,
        size: u64,
        now: Instant,
    ) -> Result<(), LinkError> {
        if let Some((_, result)) = self.ended.iter().find(|(ended, _)| *ended == file) {
            turn.messages.push(Message::file_end(file, *result)?);
            return Ok(());
        }
        if let Some(receiving) = self
            .receiving
            .as_mut()
            .filter(|receiving| receiving.incoming.matches(&file, &name, size))
        {
            receiving.heard = now;
            receiving.asked = now;
            receiving.ask_at = None;
            turn.messages.push(receiving.incoming.ask()?);
            return Ok(());
        }
        self.drop_receiving(turn, FileResult::Failed, false).await?;
        let id = file.as_str().to_owned();
        turn.updates.push(FileUpdate::Receiving {
            file: id.clone(),
            name: name.clone(),
            done: 0,
            size,
        });
        let part = self.folder.join(format!("{PART_START}{id}{PART_END}"));
        match create_part(&part, size).await {
            Ok(target) => {
                let mut incoming = Incoming::new(file, name, size);
                turn.messages.push(incoming.ask()?);
                self.receiving = Some(Receiving {
                    incoming,
                    part,
                    target,
                    asked: now,
                    ask_at: None,
                    heard: now,
                });
            }
            Err(error) => {
                let _ = tokio::fs::remove_file(&part).await;
                let result = problem(&error);
                self.remember(file.clone(), result);
                turn.messages.push(Message::file_end(file, result)?);
                turn.updates.push(FileUpdate::Received {
                    file: id,
                    result: Err(result),
                });
            }
        }
        Ok(())
    }

    async fn asked(
        &mut self,
        turn: &mut Turn,
        file: MessageId,
        from: u32,
        count: u16,
        pace: Duration,
        now: Instant,
    ) -> Result<(), LinkError> {
        let Some(sending) = self
            .sending
            .as_mut()
            .filter(|sending| *sending.outgoing.file() == file)
        else {
            turn.messages
                .push(Message::file_end(file, FileResult::Cancelled)?);
            return Ok(());
        };
        sending.heard = now;
        let Ok(span) = sending.outgoing.asked(from, count) else {
            return self.end_sending(turn, FileResult::Failed, now).await;
        };
        let due = sending.next_window.max(now);
        sending.due = Some((span, due));
        sending.next_window = due + pace * u32::from(count) / u32::from(FILE_WINDOW);
        turn.updates.push(FileUpdate::Sending {
            token: sending.token,
            done: span.offset,
            size: sending.size,
        });
        Ok(())
    }

    async fn chunk(
        &mut self,
        turn: &mut Turn,
        chunk: u32,
        data: &[u8],
        pace: Duration,
        now: Instant,
    ) -> Result<(), LinkError> {
        let Some(receiving) = &mut self.receiving else {
            return Ok(());
        };
        receiving.heard = now;
        let Ok(got) = receiving.incoming.chunk(chunk, data) else {
            return self.drop_receiving(turn, FileResult::Failed, true).await;
        };
        if let Err(error) = receiving.target.write_all(data).await {
            return self.drop_receiving(turn, problem(&error), true).await;
        }
        if got == Received::WindowDone {
            receiving.ask_at = Some((receiving.asked + pace).max(now));
        }
        if got != Received::More {
            turn.updates.push(FileUpdate::Receiving {
                file: receiving.incoming.file().as_str().to_owned(),
                name: receiving.incoming.name().to_owned(),
                done: receiving.incoming.received(),
                size: receiving.incoming.size(),
            });
        }
        Ok(())
    }

    async fn finish(&mut self, turn: &mut Turn, sha256: &str) -> Result<(), LinkError> {
        let Some(receiving) = &mut self.receiving else {
            return Ok(());
        };
        if !receiving.incoming.is_whole(sha256) {
            return self.drop_receiving(turn, FileResult::Failed, true).await;
        }
        if let Err(error) = receiving.target.sync_all().await {
            return self.drop_receiving(turn, problem(&error), true).await;
        }
        let Some(receiving) = self.receiving.take() else {
            return Ok(());
        };
        drop(receiving.target.into_std().await);
        let part = receiving.part.clone();
        let folder = self.folder.clone();
        let name = receiving.incoming.name().to_owned();
        let saved = blocking(move || publish(&part, &folder, &name)).await;
        let file = receiving.incoming.file().clone();
        let result = match &saved {
            Ok(_) => FileResult::Saved,
            Err(error) => {
                let _ = tokio::fs::remove_file(&receiving.part).await;
                problem(error)
            }
        };
        self.remember(file.clone(), result);
        turn.updates.push(FileUpdate::Received {
            file: file.as_str().to_owned(),
            result: saved.map_err(|_| result),
        });
        turn.messages.push(Message::file_end(file, result)?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_safe_on_windows() {
        for (given, kept) in [
            ("holiday photo.jpg", "holiday photo.jpg"),
            ("a:b.txt", "a_b.txt"),
            ("report.txt:Zone.Identifier", "report.txt_Zone.Identifier"),
            ("what?*.txt", "what__.txt"),
            ("trailing. . ", "trailing"),
            ("nul.txt", "_nul.txt"),
            ("COM1", "_COM1"),
            ("com10.txt", "com10.txt"),
            ("..\\up", ".._up"),
            ("...", "file"),
        ] {
            assert_eq!(safe_file_name(given), kept);
        }
        assert_eq!(safe_file_name("gnp.\u{202e}exe"), "gnp.exe");
        assert_eq!(numbered("a.tar.gz", 2), "a.tar (2).gz");
        assert_eq!(numbered(".profile", 2), ".profile (2)");
        assert!(numbered(&format!("{}.txt", "é".repeat(125)), 999).len() <= MAX_FILE_NAME);
    }

    #[test]
    fn only_tethers_own_leftovers_are_cleared() {
        let folder = std::env::temp_dir().join(format!("tether-parts-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let ours = folder.join(format!(".tether-{}.part", "0a".repeat(16)));
        let kept = [
            folder.join("movie.part"),
            folder.join(".tether-notes.part"),
            folder.join("a.txt"),
        ];
        for path in kept.iter().chain([&ours]) {
            std::fs::write(path, b"x").unwrap();
        }
        Files::new(folder.clone());
        assert!(!ours.exists());
        assert!(kept.iter().all(|path| path.exists()));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_saved_file_never_replaces_another() {
        let folder = std::env::temp_dir().join(format!("tether-saved-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for (number, name) in ["a.txt", "a (2).txt"].into_iter().enumerate() {
            let part = folder.join("part");
            std::fs::write(&part, [number as u8]).unwrap();
            let saved = publish(&part, &folder, "a.txt").unwrap();
            assert_eq!(saved, folder.join(name));
            assert_eq!(std::fs::read(saved).unwrap(), [number as u8]);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
