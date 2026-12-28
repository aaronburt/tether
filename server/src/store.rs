use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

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

pub fn load_or_create_relay_key(data_dir: &Path) -> io::Result<Secret> {
    fs::create_dir_all(data_dir)?;
    let path = data_dir.join("relay-key.json");
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(invalid),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let key = Secret::generate().map_err(invalid)?;
            write_private(&path, &serde_json::to_vec(&key).map_err(invalid)?)?;
            Ok(key)
        }
        Err(error) => Err(error),
    }
}

pub struct Channels {
    path: PathBuf,
    token_hashes: Vec<(ChannelId, Secret)>,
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
        Ok(Self { path, token_hashes })
    }

    pub fn allows(&self, channel: &ChannelId, token: &Secret) -> bool {
        let offered = hash(token);
        self.token_hashes
            .iter()
            .any(|(id, stored)| id == channel && *stored == offered)
    }

    pub fn register(&mut self) -> io::Result<Option<(ChannelId, Secret)>> {
        if self.token_hashes.len() >= MAX_CHANNELS {
            return Ok(None);
        }
        let channel = ChannelId::generate().map_err(invalid)?;
        let token = Secret::generate().map_err(invalid)?;
        let mut next = self.token_hashes.clone();
        next.push((channel, hash(&token)));
        self.save(next)?;
        Ok(Some((channel, token)))
    }

    pub fn revoke(&mut self, channel: &ChannelId) -> io::Result<()> {
        let mut next = self.token_hashes.clone();
        next.retain(|(id, _)| id != channel);
        self.save(next)
    }

    fn save(&mut self, next: Vec<(ChannelId, Secret)>) -> io::Result<()> {
        let as_list: &[(ChannelId, Secret)] = &next;
        write_private(&self.path, &serde_json::to_vec(as_list).map_err(invalid)?)?;
        self.token_hashes = next;
        Ok(())
    }
}
