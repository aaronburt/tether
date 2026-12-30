use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};

use rustls::crypto::CryptoProvider;
use tokio::runtime::Runtime;
pub use tokio::task::JoinHandle;

use crate::{Player, Release, ReplyEvent, ScreenFrameEvent, Shared};

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    State,
    RelayLatency(u64),
    ReplyResult(ReplyEvent),
    ScreenFrame(ScreenFrameEvent),
    Photos,
    Tray,
    Show,
    Quit,
}

#[derive(Debug, Clone)]
pub struct Folders {
    pub config: PathBuf,
    pub cache: PathBuf,
    pub downloads: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    Beside,
    Replacing,
}

impl Edition {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "beside" => Some(Self::Beside),
            "replacing" => Some(Self::Replacing),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Identity {
    pub edition: Edition,
    pub name: String,
    pub id: String,
    pub entry: String,
    pub installer: &'static str,
    pub folders: Folders,
}

impl Identity {
    pub fn new(edition: Edition, profile: Option<&str>) -> Result<Self, String> {
        let suffix = match profile {
            None => String::new(),
            Some(profile)
                if !profile.is_empty()
                    && profile.len() <= 32
                    && profile.bytes().all(|byte| byte.is_ascii_alphanumeric()) =>
            {
                format!(".{profile}")
            }
            Some(_) => return Err("A profile name can only hold letters and digits.".into()),
        };
        let (entry, id, installer) = match edition {
            Edition::Beside => ("Tether Native", "dev.tether.native", "tether-native-"),
            Edition::Replacing => ("Tether", "dev.tether.desktop", "Tether_"),
        };
        let id = format!("{id}{suffix}");
        let folder = |base: Option<PathBuf>| {
            base.map(|base| base.join(&id))
                .ok_or("Could not find your user folders.")
        };
        Ok(Self {
            edition,
            name: format!("Tether{}", suffix.replace('.', " ")),
            entry: format!("{entry}{suffix}"),
            installer,
            folders: Folders {
                config: folder(dirs::config_dir())?,
                cache: folder(dirs::cache_dir())?,
                downloads: dirs::download_dir(),
            },
            id,
        })
    }
}

struct Host {
    shared: Shared,
    identity: Identity,
    release: Release,
    player: Option<Player>,
    events: Box<dyn Fn(Event) + Send + Sync>,
}

#[derive(Clone)]
pub struct AppHandle(Arc<Host>);

impl AppHandle {
    pub(crate) fn new(
        identity: Identity,
        release: Release,
        player: Option<Player>,
        events: impl Fn(Event) + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(Host {
            shared: Shared::default(),
            identity,
            release,
            player,
            events: Box::new(events),
        }))
    }

    pub(crate) fn state(&self) -> &Shared {
        &self.0.shared
    }

    pub fn identity(&self) -> &Identity {
        &self.0.identity
    }

    pub fn release(&self) -> &Release {
        &self.0.release
    }

    pub(crate) fn player(&self) -> Option<Player> {
        self.0.player
    }

    pub(crate) fn emit(&self, event: Event) {
        (self.0.events)(event);
    }
}

#[expect(deprecated)]
pub fn encryption_library() -> Arc<CryptoProvider> {
    CryptoProvider::get_default().cloned().unwrap_or_else(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
        CryptoProvider::get_default()
            .expect("no encryption library")
            .clone()
    })
}

pub fn runtime() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        encryption_library();
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("background threads could not start")
    })
}

pub fn spawn<T: Send + 'static>(work: impl Future<Output = T> + Send + 'static) -> JoinHandle<T> {
    runtime().spawn(work)
}

pub async fn settled<T: Send + 'static>(
    work: impl Future<Output = Result<T, String>> + Send + 'static,
) -> Result<T, String> {
    spawn(work)
        .await
        .unwrap_or_else(|_| Err("Tether stopped unexpectedly while doing this. Try again.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_encryption_library_serves_every_secure_address() {
        let library = encryption_library();
        assert!(Arc::ptr_eq(&library, &encryption_library()));
        assert!(CryptoProvider::get_default().is_some());
    }

    #[test]
    fn work_that_stops_unexpectedly_still_gives_a_reason() {
        let stopped = runtime().block_on(settled::<()>(async { panic!("a problem") }));
        assert!(stopped.is_err_and(|reason| !reason.is_empty()));
        assert_eq!(runtime().block_on(settled(async { Ok(()) })), Ok(()));
    }

    #[test]
    fn the_app_beside_the_current_one_shares_nothing_with_it_or_between_profiles() {
        let plain = Identity::new(Edition::Beside, None).unwrap();
        let stage = Identity::new(Edition::Beside, Some("stage")).unwrap();
        for (identity, other) in [(&plain, &stage), (&stage, &plain)] {
            assert_ne!(identity.entry, "Tether");
            assert_ne!(identity.id, "dev.tether.desktop");
            assert_ne!(identity.entry, other.entry);
            assert_ne!(identity.id, other.id);
            assert!(identity.folders.config.ends_with(&identity.id));
            assert!(identity.folders.cache.ends_with(&identity.id));
        }
        assert_eq!(plain.name, "Tether");
        for bad in ["", "..", "a/b", "a\\b", "a b"] {
            assert!(Identity::new(Edition::Beside, Some(bad)).is_err());
        }
    }

    #[test]
    fn an_update_from_tether_native_finds_what_it_saved() {
        let plain = Identity::new(Edition::Beside, None).unwrap();
        assert_eq!(plain.entry, "Tether Native");
        assert_eq!(plain.id, "dev.tether.native");
        assert_eq!(plain.installer, "tether-native-");
    }

    #[test]
    fn the_app_that_replaces_the_current_one_finds_what_it_saved() {
        let plain = Identity::new(Edition::Replacing, None).unwrap();
        assert_eq!(plain.name, "Tether");
        assert_eq!(plain.entry, "Tether");
        assert_eq!(plain.id, "dev.tether.desktop");
        assert!(plain.folders.config.ends_with("dev.tether.desktop"));
        let stage = Identity::new(Edition::Replacing, Some("stage")).unwrap();
        assert_ne!(stage.entry, plain.entry);
        assert_ne!(stage.id, plain.id);
    }
}
