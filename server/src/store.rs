use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tether_core::{ChannelId, Secret};

const MAX_CHANNELS: usize = 1000;

pub fn hash(secret: &Secret) -> Secret {
    Secret::from_bytes(Sha256::digest(secret.as_bytes()).into())
}

fn write_private(path: &Path, contents: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension("tmp");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&temporary)?;
    file.write_all(contents)?;
    file.sync_all()?;
    fs::rename(temporary, path)
}

fn invalid(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Details {
    pub label: String,
    pub added: u64,
    pub pending: bool,
}

pub struct Channels {
    path: PathBuf,
    token_hashes: Vec<(ChannelId, Secret)>,
    details_path: PathBuf,
    details: HashMap<ChannelId, Details>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

impl Channels {
    pub fn open(data_dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(data_dir)?;
        let path = data_dir.join("channels.json");
        let token_hashes = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(invalid)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error),
        };
        let details_path = data_dir.join("channel-details.json");
        let details = match fs::read(&details_path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(invalid)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => HashMap::new(),
            Err(error) => return Err(error),
        };
        Ok(Self {
            path,
            token_hashes,
            details_path,
            details,
        })
    }

    pub fn list(&self) -> impl Iterator<Item = (ChannelId, Details)> {
        self.token_hashes.iter().map(|(id, _)| {
            let details = self.details.get(id).cloned().unwrap_or_default();
            (*id, details)
        })
    }

    pub fn label(&mut self, channel: &ChannelId, label: &str) -> io::Result<bool> {
        if !self.contains(channel) {
            return Ok(false);
        }
        let mut next = self.details.clone();
        next.entry(*channel).or_default().label = label.to_owned();
        self.save_details(next)?;
        Ok(true)
    }

    pub fn holds(&self, channel: &ChannelId, token: &Secret) -> bool {
        let offered = hash(token);
        self.token_hashes
            .iter()
            .any(|(id, stored)| id == channel && *stored == offered)
    }

    pub fn contains(&self, channel: &ChannelId) -> bool {
        self.token_hashes.iter().any(|(id, _)| id == channel)
    }

    pub fn allows(&self, channel: &ChannelId, token: &Secret) -> bool {
        self.holds(channel, token) && !self.pending(channel)
    }

    pub fn pending(&self, channel: &ChannelId) -> bool {
        self.details
            .get(channel)
            .is_some_and(|details| details.pending)
    }

    pub fn add(&mut self, label: &str) -> io::Result<Option<(ChannelId, Secret)>> {
        if self.token_hashes.len() >= MAX_CHANNELS {
            return Ok(None);
        }
        let channel = ChannelId::generate().map_err(invalid)?;
        let token = Secret::generate().map_err(invalid)?;
        let mut details = self.details.clone();
        details.insert(
            channel,
            Details {
                label: label.to_owned(),
                added: now(),
                pending: true,
            },
        );
        self.save_details(details)?;
        let mut next = self.token_hashes.clone();
        next.push((channel, hash(&token)));
        self.save(next)?;
        Ok(Some((channel, token)))
    }

    pub fn claim(&mut self, channel: &ChannelId) -> io::Result<Secret> {
        let token = Secret::generate().map_err(invalid)?;
        let mut next = self.token_hashes.clone();
        for (id, stored) in &mut next {
            if id == channel {
                *stored = hash(&token);
            }
        }
        self.save(next)?;
        let mut details = self.details.clone();
        details.entry(*channel).or_default().pending = false;
        self.save_details(details)?;
        Ok(token)
    }

    pub fn revoke(&mut self, channel: &ChannelId) -> io::Result<()> {
        let mut next = self.token_hashes.clone();
        next.retain(|(id, _)| id != channel);
        self.save(next)?;
        let mut details = self.details.clone();
        if details.remove(channel).is_some()
            && let Err(error) = self.save_details(details)
        {
            tracing::warn!(%error, "could not forget the channel's name");
        }
        Ok(())
    }

    fn save_details(&mut self, next: HashMap<ChannelId, Details>) -> io::Result<()> {
        write_private(
            &self.details_path,
            &serde_json::to_vec(&next).map_err(invalid)?,
        )?;
        self.details = next;
        Ok(())
    }

    fn save(&mut self, next: Vec<(ChannelId, Secret)>) -> io::Result<()> {
        let as_list: &[(ChannelId, Secret)] = &next;
        write_private(&self.path, &serde_json::to_vec(as_list).map_err(invalid)?)?;
        self.token_hashes = next;
        Ok(())
    }
}
