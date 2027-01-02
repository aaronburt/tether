use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use tether_core::FileResult;
use tether_link::{FileCommand, FileUpdate};
use tokio::sync::mpsc;

const KEPT: usize = 50;
pub const MOST_WAITING: usize = 100;
const UNREACHABLE: &str = "Could not reach your phone. Try again.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatus {
    Waiting,
    Moving,
    Ended(FileResult),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileView {
    pub id: u64,
    pub incoming: bool,
    pub name: String,
    pub time: u64,
    pub done: u64,
    pub size: u64,
    pub status: FileStatus,
}

impl FileView {
    pub fn active(&self) -> bool {
        !matches!(self.status, FileStatus::Ended(_))
    }

    pub fn arrived(&self) -> bool {
        self.incoming && self.status == FileStatus::Ended(FileResult::Saved)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FilesView {
    pub available: bool,
    pub receive: bool,
    pub items: Vec<FileView>,
}

struct Transfer {
    view: FileView,
    received: Option<String>,
    path: Option<PathBuf>,
    held: Option<PathBuf>,
}

#[derive(Default)]
pub struct Files {
    pub commands: Option<mpsc::Sender<FileCommand>>,
    allowed: Option<bool>,
    transfers: VecDeque<Transfer>,
    last_id: u64,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

fn hand_over(commands: Option<&mpsc::Sender<FileCommand>>, token: u64, path: PathBuf) -> bool {
    commands.is_some_and(|commands| commands.try_send(FileCommand::Send { token, path }).is_ok())
}

impl Files {
    fn begin(&mut self, incoming: bool, name: String, size: u64) -> &mut Transfer {
        self.last_id += 1;
        self.transfers.push_front(Transfer {
            view: FileView {
                id: self.last_id,
                incoming,
                name,
                time: now(),
                done: 0,
                size,
                status: FileStatus::Waiting,
            },
            received: None,
            path: None,
            held: None,
        });
        let mut ended = 0;
        self.transfers.retain(|transfer| {
            ended += usize::from(!transfer.view.active());
            transfer.view.active() || ended <= KEPT
        });
        &mut self.transfers[0]
    }

    fn sending(&mut self, token: u64) -> Option<&mut Transfer> {
        self.transfers
            .iter_mut()
            .find(|transfer| !transfer.view.incoming && transfer.view.id == token)
    }

    fn receiving(&mut self, file: &str) -> Option<usize> {
        self.transfers
            .iter()
            .position(|transfer| transfer.received.as_deref() == Some(file))
    }

    pub fn apply(&mut self, update: FileUpdate) -> Option<String> {
        match update {
            FileUpdate::Allowed(allowed) => {
                self.allowed = Some(allowed);
                self.release(allowed);
            }
            FileUpdate::Sending { token, done, size } => {
                if let Some(transfer) = self.sending(token) {
                    transfer.view.done = done;
                    transfer.view.size = size;
                    transfer.view.status = FileStatus::Moving;
                }
            }
            FileUpdate::Sent { token, result } => {
                if let Some(transfer) = self.sending(token) {
                    transfer.view.status = FileStatus::Ended(result);
                }
            }
            FileUpdate::Receiving {
                file,
                name,
                done,
                size,
            } => {
                let index = self.receiving(&file).unwrap_or_else(|| {
                    self.begin(true, name, size).received = Some(file);
                    0
                });
                let view = &mut self.transfers[index].view;
                view.done = done;
                view.status = FileStatus::Moving;
            }
            FileUpdate::Received { file, result } => {
                let index = self.receiving(&file)?;
                let transfer = &mut self.transfers[index];
                match result {
                    Ok(path) => {
                        if let Some(name) = path.file_name() {
                            transfer.view.name = name.to_string_lossy().into_owned();
                        }
                        transfer.view.done = transfer.view.size;
                        transfer.view.status = FileStatus::Ended(FileResult::Saved);
                        transfer.path = Some(path);
                        return Some(transfer.view.name.clone());
                    }
                    Err(result) => transfer.view.status = FileStatus::Ended(result),
                }
            }
        }
        None
    }

    pub fn send(&mut self, paths: Vec<PathBuf>) -> Result<(), String> {
        match self.allowed {
            None => Err("Connect your phone to send files to it.".into()),
            Some(false) => Err("Turn on Receive files on your phone.".into()),
            Some(true) => self.queue(paths),
        }
    }

    pub fn send_when_ready(&mut self, paths: Vec<PathBuf>) -> Result<(), String> {
        match self.allowed {
            None => self.queue(paths),
            Some(_) => self.send(paths),
        }
    }

    fn release(&mut self, allowed: bool) {
        for transfer in self.transfers.iter_mut().rev() {
            let Some(path) = transfer.held.take() else {
                continue;
            };
            let token = transfer.view.id;
            if !allowed {
                transfer.view.status = FileStatus::Ended(FileResult::Off);
            } else if !hand_over(self.commands.as_ref(), token, path) {
                transfer.view.status = FileStatus::Ended(FileResult::Failed);
            }
        }
    }

    fn queue(&mut self, paths: Vec<PathBuf>) -> Result<(), String> {
        let commands = self.commands.clone().ok_or(UNREACHABLE)?;
        let ready = self.allowed.is_some();
        let waiting = self
            .transfers
            .iter()
            .filter(|transfer| !transfer.view.incoming && transfer.view.active())
            .count();
        if waiting + paths.len() > MOST_WAITING {
            return Err(format!("Send at most {MOST_WAITING} files at once."));
        }
        let mut problem = None;
        for path in paths {
            let Some(name) = path.file_name().filter(|_| path.is_absolute()) else {
                problem = Some("Save that to a folder first, then send it from there.");
                continue;
            };
            if path.is_dir() {
                problem = Some("Folders can't be sent. Put the files in a zip file first.");
                continue;
            }
            let transfer = self.begin(false, name.to_string_lossy().into_owned(), 0);
            if !ready {
                transfer.held = Some(path);
            } else if !hand_over(Some(&commands), transfer.view.id, path) {
                transfer.view.status = FileStatus::Ended(FileResult::Failed);
                problem = Some(UNREACHABLE);
            }
        }
        problem.map_or(Ok(()), |problem| Err(problem.into()))
    }

    pub fn cancel(&mut self, id: u64) -> Result<(), String> {
        let Some(transfer) = self
            .transfers
            .iter_mut()
            .find(|transfer| transfer.view.id == id && transfer.view.active())
        else {
            return Ok(());
        };
        if transfer.held.take().is_some() {
            transfer.view.status = FileStatus::Ended(FileResult::Cancelled);
            return Ok(());
        }
        let command = match &transfer.received {
            Some(file) => FileCommand::CancelReceiving(file.clone()),
            None => FileCommand::CancelSending(id),
        };
        self.commands
            .as_ref()
            .and_then(|commands| commands.try_send(command).ok())
            .ok_or_else(|| "Could not cancel that. Try again.".into())
    }

    pub fn path(&self, id: u64) -> Option<&Path> {
        self.transfers
            .iter()
            .find(|transfer| transfer.view.id == id)?
            .path
            .as_deref()
    }

    pub fn disconnected(&mut self) {
        self.allowed = None;
    }

    pub fn view(&self, privacy: bool) -> FilesView {
        FilesView {
            available: self.allowed.is_some(),
            receive: self.allowed == Some(true),
            items: self
                .transfers
                .iter()
                .map(|transfer| {
                    let mut view = transfer.view.clone();
                    if privacy {
                        view.name = "File name hidden".into();
                    }
                    view
                })
                .collect(),
        }
    }
}

#[cfg(windows)]
pub fn reveal(path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map(drop)
        .map_err(|error| format!("Could not open the folder: {error}"))
}

#[cfg(not(windows))]
pub fn reveal(path: &Path) -> Result<(), String> {
    let folder = path.parent().unwrap_or(path);
    open::that_detached(folder).map_err(|error| format!("Could not open the folder: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "0123456789abcdef0123456789abcdef";

    fn connected(room: usize) -> (Files, mpsc::Receiver<FileCommand>) {
        let (commands, sent) = mpsc::channel(room);
        let mut files = Files {
            commands: Some(commands),
            ..Files::default()
        };
        files.apply(FileUpdate::Allowed(true));
        (files, sent)
    }

    fn here(name: &str) -> PathBuf {
        std::env::temp_dir().join(name)
    }

    fn receiving(file: &str, done: u64) -> FileUpdate {
        FileUpdate::Receiving {
            file: file.into(),
            name: "film.mkv".into(),
            done,
            size: 10,
        }
    }

    #[test]
    fn sending_needs_a_phone_that_receives_files() {
        let mut files = Files::default();
        assert!(files.send(vec![here("a.txt")]).is_err());
        let (mut files, mut sent) = connected(4);
        files.apply(FileUpdate::Allowed(false));
        assert!(files.send(vec![here("a.txt")]).is_err());
        assert!(files.view(false).available && !files.view(false).receive);
        files.apply(FileUpdate::Allowed(true));
        files.disconnected();
        assert!(files.send(vec![here("a.txt")]).is_err());
        assert!(files.view(false).items.is_empty());
        assert!(sent.try_recv().is_err());
    }

    #[test]
    fn folders_and_things_without_a_path_are_explained_and_the_rest_is_sent() {
        let (mut files, mut sent) = connected(4);
        let problem = files.send(vec![
            std::env::temp_dir(),
            PathBuf::new(),
            PathBuf::from("beside.txt"),
            here("a.txt"),
        ]);
        assert!(problem.is_err());
        let items = files.view(false).items;
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "a.txt");
        assert_eq!(
            sent.try_recv(),
            Ok(FileCommand::Send {
                token: items[0].id,
                path: here("a.txt")
            })
        );
        assert!(sent.try_recv().is_err());
    }

    #[test]
    fn files_sent_before_the_phone_is_there_wait_and_then_go_in_order() {
        let (commands, mut sent) = mpsc::channel(4);
        let mut files = Files {
            commands: Some(commands),
            ..Files::default()
        };
        files
            .send_when_ready(vec![here("a.txt"), here("b.txt"), here("c.txt")])
            .unwrap();
        let waiting = files.view(false).items;
        assert!(
            waiting
                .iter()
                .all(|item| item.status == FileStatus::Waiting)
        );
        assert!(sent.try_recv().is_err());
        files.cancel(waiting[1].id).unwrap();
        files.disconnected();
        files.apply(FileUpdate::Allowed(true));
        files.apply(FileUpdate::Allowed(true));
        for name in ["a.txt", "c.txt"] {
            assert!(
                matches!(sent.try_recv(), Ok(FileCommand::Send { path, .. }) if path == here(name))
            );
        }
        assert!(sent.try_recv().is_err());
        assert_eq!(
            files.view(false).items[1].status,
            FileStatus::Ended(FileResult::Cancelled)
        );
        files.send_when_ready(vec![here("d.txt")]).unwrap();
        assert!(sent.try_recv().is_ok());
    }

    #[test]
    fn files_that_waited_end_when_the_phone_does_not_receive_any() {
        let (commands, mut sent) = mpsc::channel(4);
        let mut files = Files {
            commands: Some(commands),
            ..Files::default()
        };
        files.send_when_ready(vec![here("a.txt")]).unwrap();
        files.apply(FileUpdate::Allowed(false));
        assert_eq!(
            files.view(false).items[0].status,
            FileStatus::Ended(FileResult::Off)
        );
        files.apply(FileUpdate::Allowed(true));
        assert!(sent.try_recv().is_err());
        files.apply(FileUpdate::Allowed(false));
        assert!(files.send_when_ready(vec![here("b.txt")]).is_err());
        assert_eq!(files.view(false).items.len(), 1);
    }

    #[test]
    fn files_that_wait_count_towards_the_most_at_once() {
        let (commands, _sent) = mpsc::channel(4);
        let mut files = Files {
            commands: Some(commands),
            ..Files::default()
        };
        files
            .send_when_ready(vec![here("a.txt"); MOST_WAITING])
            .unwrap();
        assert!(files.send_when_ready(vec![here("b.txt")]).is_err());
        assert_eq!(files.view(false).items.len(), MOST_WAITING);
    }

    #[test]
    fn a_sent_file_moves_until_the_phone_has_it() {
        let (mut files, _sent) = connected(4);
        files.send(vec![here("a.txt")]).unwrap();
        let id = files.view(false).items[0].id;
        assert_eq!(files.view(false).items[0].status, FileStatus::Waiting);
        files.apply(FileUpdate::Sending {
            token: id,
            done: 3,
            size: 9,
        });
        files.disconnected();
        let item = files.view(false).items[0].clone();
        assert_eq!(
            (item.status, item.done, item.size),
            (FileStatus::Moving, 3, 9)
        );
        files.apply(FileUpdate::Sent {
            token: id,
            result: FileResult::NoSpace,
        });
        assert_eq!(
            files.view(false).items[0].status,
            FileStatus::Ended(FileResult::NoSpace)
        );
        assert_eq!(files.path(id), None);
    }

    #[test]
    fn a_received_file_is_announced_once_with_the_name_it_was_saved_under() {
        let (mut files, _sent) = connected(4);
        assert_eq!(files.apply(receiving(FILE, 0)), None);
        assert_eq!(files.apply(receiving(FILE, 5)), None);
        assert_eq!(files.view(false).items.len(), 1);
        let saved = here("film (2).mkv");
        let done = FileUpdate::Received {
            file: FILE.into(),
            result: Ok(saved.clone()),
        };
        assert_eq!(files.apply(done).as_deref(), Some("film (2).mkv"));
        let item = files.view(false).items[0].clone();
        assert!(item.arrived() && !item.active());
        assert_eq!(item.done, item.size);
        assert_eq!(files.path(item.id), Some(saved.as_path()));
        assert_eq!(files.view(true).items[0].name, "File name hidden");
    }

    #[test]
    fn cancelling_reaches_the_right_transfer_and_ended_ones_stay_ended() {
        let (mut files, mut sent) = connected(4);
        files.apply(receiving(FILE, 1));
        files.send(vec![here("a.txt")]).unwrap();
        let _ = sent.try_recv();
        let items = files.view(false).items;
        files.cancel(items[0].id).unwrap();
        files.cancel(items[1].id).unwrap();
        assert_eq!(sent.try_recv(), Ok(FileCommand::CancelSending(items[0].id)));
        assert_eq!(
            sent.try_recv(),
            Ok(FileCommand::CancelReceiving(FILE.into()))
        );
        files.apply(FileUpdate::Received {
            file: FILE.into(),
            result: Err(FileResult::Cancelled),
        });
        files.cancel(items[1].id).unwrap();
        assert!(sent.try_recv().is_err());
    }

    #[test]
    fn the_list_is_bounded_but_never_drops_a_file_on_its_way() {
        let (mut files, _sent) = connected(MOST_WAITING);
        files.send(vec![here("first.txt")]).unwrap();
        let first = files.view(false).items[0].id;
        for number in 0..KEPT + 5 {
            let file = format!("{number:032x}");
            files.apply(receiving(&file, 0));
            files.apply(FileUpdate::Received {
                file,
                result: Err(FileResult::Failed),
            });
        }
        let items = files.view(false).items;
        assert!(items.len() <= KEPT + 2);
        assert!(items.iter().any(|item| item.id == first));
        assert!(files.send(vec![here("a.txt"); MOST_WAITING]).is_err());
    }
}
