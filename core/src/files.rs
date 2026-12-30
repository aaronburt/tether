use sha2::{Digest, Sha256};

use crate::{Error, Message, MessageId};

pub const FILES: &str = "file-transfer";
pub const FILE_CHUNK: usize = 45 * 1024;
pub const FILE_WINDOW: u16 = 12;
pub const MAX_FILE_NAME: usize = 255;
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024 * 1024;
pub const MAX_FILE_CHUNKS: u32 = MAX_FILE_BYTES.div_ceil(FILE_CHUNK as u64) as u32;

pub fn file_name_fits(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= MAX_FILE_NAME
        && name != "."
        && name != ".."
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\'))
}

fn ending(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 && name.len() - dot <= 20 => &name[dot..],
        _ => "",
    }
}

fn cut(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

pub fn plain_file_name(name: &str) -> String {
    let kept: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' => '_',
            c => c,
        })
        .filter(|c| !c.is_control())
        .collect();
    let kept = kept.trim();
    let ending = ending(kept);
    let stem = &kept[..kept.len() - ending.len()];
    let name = format!("{}{ending}", cut(stem, MAX_FILE_NAME - ending.len()));
    if file_name_fits(&name) {
        name
    } else {
        "file".into()
    }
}

fn chunks(size: u64) -> u32 {
    size.div_ceil(FILE_CHUNK as u64) as u32
}

fn start_of(chunk: u32, size: u64) -> u64 {
    (u64::from(chunk) * FILE_CHUNK as u64).min(size)
}

fn hex(hash: Sha256) -> String {
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub offset: u64,
    pub length: u32,
}

struct Window {
    from: u32,
    end: u32,
}

pub struct Outgoing {
    file: MessageId,
    name: String,
    size: u64,
    hash: Sha256,
    hashed: u32,
    window: Option<Window>,
}

impl Outgoing {
    pub fn new(name: &str, size: u64) -> Result<Self, Error> {
        if size > MAX_FILE_BYTES {
            return Err(Error::TooLarge);
        }
        Ok(Self {
            file: MessageId::generate()?,
            name: plain_file_name(name),
            size,
            hash: Sha256::new(),
            hashed: 0,
            window: None,
        })
    }

    pub fn file(&self) -> &MessageId {
        &self.file
    }

    pub fn offer(&self) -> Result<Message, Error> {
        Message::file_offer(self.file.clone(), self.name.clone(), self.size)
    }

    pub fn interrupt(&mut self) {
        self.window = None;
    }

    pub fn asked(&mut self, from: u32, count: u16) -> Result<Span, Error> {
        let total = chunks(self.size);
        if from > total || from > self.hashed {
            return Err(Error::InvalidMessage);
        }
        let end = total.min(from.saturating_add(count.into()));
        self.window = Some(Window { from, end });
        let offset = start_of(from, self.size);
        Ok(Span {
            offset,
            length: (start_of(end, self.size) - offset) as u32,
        })
    }

    pub fn answer(&mut self, offset: u64, data: &[u8]) -> Result<Vec<Message>, Error> {
        let Some(window) = self
            .window
            .take_if(|window| start_of(window.from, self.size) == offset)
        else {
            return Ok(Vec::new());
        };
        if data.len() as u64 != start_of(window.end, self.size) - offset {
            return Err(Error::InvalidMessage);
        }
        let mut messages = Vec::new();
        for (chunk, part) in (window.from..window.end).zip(data.chunks(FILE_CHUNK)) {
            if chunk == self.hashed {
                self.hash.update(part);
                self.hashed += 1;
            }
            messages.push(Message::file_chunk(self.file.clone(), chunk, part)?);
        }
        if window.end == chunks(self.size) {
            messages.push(Message::file_digest(
                self.file.clone(),
                hex(self.hash.clone()),
            )?);
        }
        Ok(messages)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Received {
    More,
    WindowDone,
    AllChunks,
}

pub struct Incoming {
    file: MessageId,
    name: String,
    size: u64,
    hash: Sha256,
    next: u32,
    window_end: u32,
}

impl Incoming {
    pub fn new(file: MessageId, name: String, size: u64) -> Self {
        Self {
            file,
            name,
            size,
            hash: Sha256::new(),
            next: 0,
            window_end: 0,
        }
    }

    pub fn file(&self) -> &MessageId {
        &self.file
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn matches(&self, file: &MessageId, name: &str, size: u64) -> bool {
        self.file == *file && self.name == name && self.size == size
    }

    pub fn received(&self) -> u64 {
        start_of(self.next, self.size)
    }

    pub fn ask(&mut self) -> Result<Message, Error> {
        self.window_end = self.next.saturating_add(FILE_WINDOW.into());
        Message::file_get(self.file.clone(), self.next, FILE_WINDOW)
    }

    pub fn chunk(&mut self, chunk: u32, data: &[u8]) -> Result<Received, Error> {
        let expected = start_of(self.next.saturating_add(1), self.size) - self.received();
        if chunk != self.next
            || self.next >= self.window_end
            || expected == 0
            || data.len() as u64 != expected
        {
            return Err(Error::InvalidMessage);
        }
        self.hash.update(data);
        self.next += 1;
        Ok(if self.next == chunks(self.size) {
            Received::AllChunks
        } else if self.next == self.window_end {
            Received::WindowDone
        } else {
            Received::More
        })
    }

    pub fn is_whole(&self, sha256: &str) -> bool {
        self.next == chunks(self.size) && hex(self.hash.clone()) == sha256
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(length: usize) -> Vec<u8> {
        (0..length).map(|at| (at * 31 % 251) as u8).collect()
    }

    fn pair(size: usize) -> (Outgoing, Incoming) {
        let outgoing = Outgoing::new("a.bin", size as u64).unwrap();
        let incoming = Incoming::new(outgoing.file().clone(), "a.bin".into(), size as u64);
        (outgoing, incoming)
    }

    fn window(outgoing: &mut Outgoing, incoming: &mut Incoming, source: &[u8]) -> Vec<Message> {
        let Message::FileGet { from, count, .. } = incoming.ask().unwrap() else {
            panic!("expected a request");
        };
        let Span { offset, length } = outgoing.asked(from, count).unwrap();
        let at = offset as usize;
        outgoing
            .answer(offset, &source[at..at + length as usize])
            .unwrap()
    }

    fn take(incoming: &mut Incoming, message: &Message, target: &mut Vec<u8>) -> Option<bool> {
        match message {
            Message::FileChunk { chunk, data, .. } => {
                let data = Message::file_chunk_bytes(data).unwrap();
                incoming.chunk(*chunk, &data).unwrap();
                target.extend(data);
                None
            }
            Message::FileDigest { sha256, .. } => Some(incoming.is_whole(sha256)),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn files_of_every_awkward_size_arrive_whole() {
        for size in [
            0,
            1,
            FILE_CHUNK - 1,
            FILE_CHUNK,
            FILE_CHUNK + 1,
            FILE_CHUNK * usize::from(FILE_WINDOW),
            FILE_CHUNK * usize::from(FILE_WINDOW) * 2 + 7,
        ] {
            let source = bytes(size);
            let (mut outgoing, mut incoming) = pair(size);
            let mut target = Vec::new();
            let whole = (0..10).find_map(|_| {
                window(&mut outgoing, &mut incoming, &source)
                    .iter()
                    .find_map(|message| take(&mut incoming, message, &mut target))
            });
            assert_eq!(whole, Some(true), "{size}");
            assert_eq!(target, source);
            assert_eq!(incoming.received(), size as u64);
        }
    }

    #[test]
    fn a_transfer_carries_on_from_the_last_chunk_that_arrived() {
        let source = bytes(FILE_CHUNK * 20);
        let (mut outgoing, mut incoming) = pair(source.len());
        let mut target = Vec::new();
        for message in window(&mut outgoing, &mut incoming, &source).iter().take(5) {
            assert_eq!(take(&mut incoming, message, &mut target), None);
        }
        outgoing.interrupt();
        let again = window(&mut outgoing, &mut incoming, &source);
        assert!(matches!(again[0], Message::FileChunk { chunk: 5, .. }));
        let mut last = None;
        for message in &again {
            last = take(&mut incoming, message, &mut target);
        }
        assert_eq!(last, None);
        for message in window(&mut outgoing, &mut incoming, &source) {
            last = take(&mut incoming, &message, &mut target);
        }
        assert_eq!(last, Some(true));
        assert_eq!(target, source);
    }

    #[test]
    fn a_lost_digest_is_sent_again() {
        let source = bytes(10);
        let (mut outgoing, mut incoming) = pair(source.len());
        let mut target = Vec::new();
        let sent = window(&mut outgoing, &mut incoming, &source);
        assert_eq!(sent.len(), 2);
        take(&mut incoming, &sent[0], &mut target);
        let again = window(&mut outgoing, &mut incoming, &source);
        assert_eq!(again.len(), 1);
        assert_eq!(take(&mut incoming, &again[0], &mut target), Some(true));
    }

    #[test]
    fn a_file_that_changed_while_it_was_sent_is_noticed() {
        let mut source = bytes(FILE_CHUNK * 14);
        let (mut outgoing, mut incoming) = pair(source.len());
        window(&mut outgoing, &mut incoming, &source);
        source[3] ^= 1;
        let mut target = Vec::new();
        for message in window(&mut outgoing, &mut incoming, &source) {
            take(&mut incoming, &message, &mut target);
        }
        let end = window(&mut outgoing, &mut incoming, &source);
        let whole = end
            .iter()
            .find_map(|message| take(&mut incoming, message, &mut target));
        assert_eq!(whole, Some(false));
    }

    #[test]
    fn chunks_nobody_asked_for_are_refused() {
        let (_, mut incoming) = pair(FILE_CHUNK * 2 + 5);
        let full = bytes(FILE_CHUNK);
        assert!(incoming.chunk(0, &full).is_err());
        incoming.ask().unwrap();
        assert!(incoming.chunk(1, &full).is_err());
        assert!(incoming.chunk(0, &full[1..]).is_err());
        assert_eq!(incoming.chunk(0, &full), Ok(Received::More));
        assert!(incoming.chunk(0, &full).is_err());
        assert_eq!(incoming.chunk(1, &full), Ok(Received::More));
        assert!(incoming.chunk(2, &full).is_err());
        assert!(!incoming.is_whole(&hex(incoming.hash.clone())));
        assert_eq!(incoming.chunk(2, &full[..5]), Ok(Received::AllChunks));
        assert!(incoming.chunk(3, &full).is_err());
        assert!(incoming.is_whole(&hex(incoming.hash.clone())));
    }

    #[test]
    fn a_request_past_what_was_sent_or_a_short_read_ends_the_transfer() {
        let (mut outgoing, _) = pair(FILE_CHUNK * 3);
        assert!(outgoing.asked(1, 1).is_err());
        assert!(outgoing.asked(4, 1).is_err());
        let span = outgoing.asked(0, 2).unwrap();
        assert_eq!(span.length as usize, FILE_CHUNK * 2);
        assert_eq!(outgoing.answer(7, &[]), Ok(Vec::new()));
        assert!(outgoing.answer(0, &bytes(5)).is_err());
        assert!(Outgoing::new("big", MAX_FILE_BYTES + 1).is_err());
    }

    #[test]
    fn names_lose_what_could_leave_the_folder() {
        for (given, kept) in [
            ("report.pdf", "report.pdf"),
            ("../../etc/passwd", ".._.._etc_passwd"),
            ("..\\x.exe", ".._x.exe"),
            ("line\nbreak.txt", "linebreak.txt"),
            ("..", "file"),
            ("", "file"),
            ("  ", "file"),
        ] {
            assert_eq!(plain_file_name(given), kept);
        }
        let long = plain_file_name(&format!("{}.jpeg", "é".repeat(300)));
        assert!(long.len() <= MAX_FILE_NAME && long.ends_with("é.jpeg"));
        for bad in ["a/b", "a\\b", "..", ".", "", " ", "a\0"] {
            assert!(!file_name_fits(bad));
        }
    }
}
