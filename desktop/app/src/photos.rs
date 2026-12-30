use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use tether_core::Photo;
use tether_link::{PhotoCommand, PhotoUpdate};
use tokio::sync::mpsc;

#[derive(Clone, Serialize)]
pub struct PhotoView {
    id: String,
    time: i64,
    thumbnail: String,
}

#[derive(Clone, Serialize)]
pub struct OpenView {
    id: String,
    received: u16,
    total: u16,
    ready: bool,
    failed: bool,
}

#[derive(Clone, Serialize)]
pub struct PhotoStatus {
    connected: bool,
    available: bool,
    stale: bool,
    loading: bool,
    failed: bool,
    revision: u32,
    open: Option<OpenView>,
}

struct Open {
    id: u64,
    received: u16,
    total: u16,
    failed: bool,
    bytes: Option<Vec<u8>>,
}

#[derive(Default)]
pub struct Library {
    commands: Option<mpsc::Sender<PhotoCommand>>,
    available: bool,
    stale: bool,
    loading: bool,
    failed: bool,
    revision: u32,
    items: Vec<Photo>,
    open: Option<Open>,
}

fn kind_of(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(b"\xff\xd8") {
        Some(("jpg", "image/jpeg"))
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("png", "image/png"))
    } else if bytes.starts_with(b"GIF8") {
        Some(("gif", "image/gif"))
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(("webp", "image/webp"))
    } else {
        None
    }
}

fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", STANDARD.encode(bytes))
}

pub fn save_into(folder: &Path, stem: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let (extension, _) = kind_of(bytes).ok_or("That file is not a picture Tether can save.")?;
    for attempt in 1..1000 {
        let name = if attempt == 1 {
            format!("{stem}.{extension}")
        } else {
            format!("{stem} ({attempt}).{extension}")
        };
        let path = folder.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                return match file.write_all(bytes) {
                    Ok(()) => Ok(path),
                    Err(error) => {
                        let _ = std::fs::remove_file(&path);
                        Err(format!("Could not save the photo: {error}"))
                    }
                };
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("Could not save the photo: {error}")),
        }
    }
    Err("Could not find a free file name in Downloads.".into())
}

impl Library {
    pub fn connected(&mut self, commands: mpsc::Sender<PhotoCommand>) {
        self.commands = Some(commands);
    }

    pub fn disconnected(&mut self) {
        *self = Self {
            revision: self.revision.wrapping_add(1),
            ..Self::default()
        };
    }

    pub fn apply(&mut self, update: PhotoUpdate) {
        match update {
            PhotoUpdate::Available(available) => {
                self.available = available;
                self.stale = available;
                if !available {
                    self.loading = false;
                    self.failed = false;
                    self.items.clear();
                    self.open = None;
                    self.revision = self.revision.wrapping_add(1);
                }
            }
            PhotoUpdate::List(list) => {
                self.loading = false;
                self.failed = list.is_none();
                if let Some(list) = list {
                    self.items = list;
                    self.revision = self.revision.wrapping_add(1);
                }
            }
            PhotoUpdate::Progress {
                photo,
                received,
                total,
            } => {
                if let Some(open) = self.open.as_mut().filter(|open| open.id == photo) {
                    open.received = received;
                    open.total = total;
                }
            }
            PhotoUpdate::Data { photo, bytes } => {
                if let Some(open) = self.open.as_mut().filter(|open| open.id == photo) {
                    open.failed = kind_of(&bytes).is_none();
                    open.bytes = (!open.failed).then_some(bytes);
                }
            }
            PhotoUpdate::Failed { photo } => {
                if let Some(open) = self.open.as_mut().filter(|open| open.id == photo) {
                    open.failed = true;
                }
            }
        }
    }

    fn send(&self, command: PhotoCommand) -> Result<(), String> {
        self.commands
            .as_ref()
            .ok_or("Connect your phone to see its photos.")?
            .try_send(command)
            .map_err(|_| "Could not reach your phone. Try again.".to_string())
    }

    pub fn refresh(&mut self) -> Result<(), String> {
        if !self.available {
            return Ok(());
        }
        self.send(PhotoCommand::List)?;
        self.stale = false;
        self.loading = true;
        self.failed = false;
        Ok(())
    }

    pub fn open(&mut self, id: u64) -> Result<(), String> {
        if let Some(open) = &self.open
            && open.id == id
            && !open.failed
        {
            return Ok(());
        }
        if !self.items.iter().any(|photo| photo.id == id) {
            return Err("That photo is no longer in the list.".into());
        }
        self.send(PhotoCommand::Fetch(id))?;
        self.open = Some(Open {
            id,
            received: 0,
            total: 0,
            failed: false,
            bytes: None,
        });
        Ok(())
    }

    pub fn close(&mut self) {
        if self.open.take().is_some() {
            let _ = self.send(PhotoCommand::Cancel);
        }
    }

    fn loaded(&self, id: u64) -> Result<&[u8], String> {
        self.open
            .as_ref()
            .filter(|open| open.id == id)
            .and_then(|open| open.bytes.as_deref())
            .ok_or_else(|| "The full photo hasn't arrived yet.".to_string())
    }

    pub fn picture(&self, id: u64) -> Result<String, String> {
        let bytes = self.loaded(id)?;
        let (_, mime) = kind_of(bytes).ok_or("That file is not a picture.")?;
        Ok(data_url(mime, bytes))
    }

    pub fn save(&self, id: u64, folder: &Path) -> Result<String, String> {
        let path = save_into(folder, &format!("tether-photo-{id}"), self.loaded(id)?)?;
        Ok(path.display().to_string())
    }

    pub fn list(&self) -> Vec<PhotoView> {
        self.items
            .iter()
            .map(|photo| PhotoView {
                id: photo.id.to_string(),
                time: photo.time,
                thumbnail: data_url("image/jpeg", &photo.thumbnail),
            })
            .collect()
    }

    pub fn status(&self) -> PhotoStatus {
        PhotoStatus {
            connected: self.commands.is_some(),
            available: self.available,
            stale: self.stale,
            loading: self.loading,
            failed: self.failed,
            revision: self.revision,
            open: self.open.as_ref().map(|open| OpenView {
                id: open.id.to_string(),
                received: open.received,
                total: open.total,
                ready: open.bytes.is_some(),
                failed: open.failed,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_names_the_file_by_its_contents_and_never_overwrites() {
        let folder = std::env::temp_dir().join(format!("tether-photos-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let jpeg = b"\xff\xd8 picture";
        let first = save_into(&folder, "tether-photo-1", jpeg).unwrap();
        let second = save_into(&folder, "tether-photo-1", jpeg).unwrap();
        assert_eq!(first.file_name().unwrap(), "tether-photo-1.jpg");
        assert_eq!(second.file_name().unwrap(), "tether-photo-1 (2).jpg");
        assert!(save_into(&folder, "tether-photo-2", b"MZ program").is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
