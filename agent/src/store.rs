use std::{
    collections::VecDeque,
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tether_link::Pairing;

const REMEMBERED_CALLS: usize = 500;
const DEFAULT_LOCATION_MINUTES: u32 = 15;

fn default_location_minutes() -> u32 {
    DEFAULT_LOCATION_MINUTES
}

#[derive(Serialize, Deserialize)]
pub struct Saved {
    pub pairing: Pairing,
    since: u64,
    calls: VecDeque<String>,
    #[serde(default)]
    pub auto_location: bool,
    #[serde(default = "default_location_minutes")]
    pub location_minutes: u32,
}

impl Saved {
    pub fn new(pairing: Pairing, since: u64) -> Self {
        Self {
            pairing,
            since,
            calls: VecDeque::new(),
            auto_location: false,
            location_minutes: DEFAULT_LOCATION_MINUTES,
        }
    }

    pub fn is_new_call(&mut self, key: &str, time: u64) -> bool {
        if time < self.since || self.calls.iter().any(|seen| seen == key) {
            return false;
        }
        self.calls.push_back(key.to_owned());
        if self.calls.len() > REMEMBERED_CALLS {
            self.calls.pop_front();
        }
        true
    }
}

pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(directory: &Path) -> io::Result<Self> {
        fs::create_dir_all(directory)?;
        Ok(Self {
            path: directory.join("agent.json"),
        })
    }

    pub fn load(&self) -> io::Result<Option<Saved>> {
        match fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "agent.json is damaged")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn save(&self, saved: &Saved) -> io::Result<()> {
        let partial = self.path.with_extension("partial");
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&partial)?;
        file.write_all(&serde_json::to_vec(saved)?)?;
        file.sync_all()?;
        fs::rename(partial, &self.path)
    }

    pub fn forget(&self) -> io::Result<()> {
        match fs::remove_file(&self.path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}
