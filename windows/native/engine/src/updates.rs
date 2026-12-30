use std::{fs, path::PathBuf, process::Command, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;
use ureq::tls::{RootCerts, TlsConfig};

use crate::{
    AppHandle, Event,
    host::{runtime, spawn},
    publish, toast,
};

const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const ANSWER: Duration = Duration::from_secs(30);
const DOWNLOAD: Duration = Duration::from_secs(15 * 60);
const LARGEST_FEED: u64 = 64 * 1024;
const LARGEST_INSTALLER: u64 = 200 * 1024 * 1024;
const PLATFORM: &str = "windows-x86_64-nsis";

#[derive(Debug, Clone, Copy, Default)]
pub struct Release {
    pub version: &'static str,
    pub key: &'static str,
    pub feed: &'static str,
}

impl Release {
    pub fn updates(&self) -> bool {
        !self.key.is_empty() && !self.feed.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Version(u32, u32, u32);

impl Version {
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|part| part.parse().ok());
        let version = Self(
            parts.next()??,
            parts.next()??,
            parts.next().unwrap_or(Some(0))?,
        );
        parts.next().is_none().then_some(version)
    }

    fn short(self) -> String {
        format!("{}.{}", self.0, self.1)
    }
}

#[derive(Deserialize)]
struct Feed {
    version: String,
    platforms: std::collections::HashMap<String, Package>,
}

#[derive(Debug, Clone, Deserialize)]
struct Package {
    url: String,
    signature: String,
}

#[derive(Debug, Clone)]
struct Offer {
    version: Version,
    package: Package,
}

fn offer(feed: &[u8], installed: &str) -> Result<Option<Offer>, String> {
    let mut feed: Feed =
        serde_json::from_slice(feed).map_err(|_| "the list of releases could not be read")?;
    let version =
        Version::parse(&feed.version).ok_or("the newest release has no usable version")?;
    let installed = Version::parse(installed).ok_or("this build has no version")?;
    if version <= installed {
        return Ok(None);
    }
    let package = feed
        .platforms
        .remove(PLATFORM)
        .ok_or("the newest release has no installer for this PC")?;
    Ok(Some(Offer { version, package }))
}

fn decoded(text: &str) -> Option<String> {
    String::from_utf8(STANDARD.decode(text.trim()).ok()?).ok()
}

fn verify(installer: &[u8], offer: &Offer, key: &str, name: &str) -> Result<(), String> {
    let key = decoded(key)
        .and_then(|key| PublicKey::decode(&key).ok())
        .ok_or("this build has no usable update key")?;
    let signature = decoded(&offer.package.signature)
        .and_then(|signature| Signature::decode(&signature).ok())
        .ok_or("its signature could not be read")?;
    key.verify(installer, &signature, false)
        .map_err(|_| "its signature does not match")?;
    let signed = |name: &str| {
        signature
            .trusted_comment()
            .split('\t')
            .find_map(|field| field.strip_prefix(name))
    };
    if signed("version:").and_then(Version::parse) != Some(offer.version) {
        return Err("it was signed as another version".into());
    }
    if !signed("file:").is_some_and(|file| file.starts_with(name)) {
        return Err("it was signed as another app".into());
    }
    Ok(())
}

fn fetch(address: &str, limit: u64, timeout: Duration) -> Result<Vec<u8>, String> {
    ureq::get(address)
        .config()
        .timeout_global(Some(timeout))
        .user_agent("TetherNative")
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .call()
        .and_then(|mut answer| answer.body_mut().with_config().limit(limit).read_to_vec())
        .map_err(|error| error.to_string())
}

async fn find(app: &AppHandle) -> Result<Option<Offer>, String> {
    let release = *app.release();
    let feed = runtime()
        .spawn_blocking(move || fetch(release.feed, LARGEST_FEED, ANSWER))
        .await
        .map_err(|error| error.to_string())??;
    offer(&feed, release.version)
}

fn remember(app: &AppHandle, version: Option<String>) -> bool {
    let changed = {
        let mut inner = app.state().0.lock().expect("state lock");
        let changed = inner.update != version;
        inner.update = version;
        changed
    };
    if changed {
        publish(app);
    }
    changed
}

pub(crate) fn watch(app: &AppHandle) {
    if !app.release().updates() {
        return;
    }
    let app = app.clone();
    spawn(async move {
        loop {
            if let Ok(Some(offer)) = find(&app).await {
                let version = offer.version.short();
                if remember(&app, Some(version.clone())) {
                    let title = format!("{} {version} is available", app.identity().name);
                    toast::show(&app, &title, "Open it to install the update.", None, None);
                }
            }
            tokio::time::sleep(EVERY).await;
        }
    });
}

pub async fn check_for_updates(app: AppHandle) -> Result<Option<String>, String> {
    if !app.release().updates() {
        return Err("Update checks are not enabled in this build".into());
    }
    let offer = find(&app)
        .await
        .map_err(|problem| format!("Could not check for updates: {problem}"))?;
    let version = offer.map(|offer| offer.version.short());
    remember(&app, version.clone());
    Ok(version)
}

fn store(app: &AppHandle, offer: &Offer, installer: &[u8]) -> Result<PathBuf, String> {
    let folder = app.identity().folders.cache.join("update");
    let _ = fs::remove_dir_all(&folder);
    let path = folder.join(format!(
        "{}{}-setup.exe",
        app.identity().installer,
        offer.version.short()
    ));
    fs::create_dir_all(&folder)
        .and_then(|()| fs::write(&path, installer))
        .map_err(|error| error.to_string())?;
    Ok(path)
}

async fn install(app: &AppHandle) -> Result<(), String> {
    let offer = find(app)
        .await?
        .ok_or("there is no newer version to install")?;
    let (app, key) = (app.clone(), app.release().key);
    runtime()
        .spawn_blocking(move || {
            let installer = fetch(&offer.package.url, LARGEST_INSTALLER, DOWNLOAD)?;
            verify(&installer, &offer, key, app.identity().installer)?;
            let path = store(&app, &offer, &installer)?;
            Command::new(path)
                .args(["/P", "/R", "/UPDATE"])
                .current_dir(std::env::temp_dir())
                .spawn()
                .map_err(|error| error.to_string())?;
            app.emit(Event::Quit);
            Ok(())
        })
        .await
        .map_err(|error| error.to_string())?
}

pub async fn install_update(app: AppHandle) -> Result<(), String> {
    install(&app)
        .await
        .map_err(|problem| format!("The update was not installed: {problem}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDMzRkM4QkY4OTRGMENBQUEKUldTcXl2Q1UrSXY4TTFRTm1salFIN1RBRnZmZnpLM25ZQ0RVWGtqMWxzMlRrWUNkY3I2WTliR2sK";
    const SIGNED: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTcXl2Q1UrSXY4TXloWGpSNjYxRnNraFZZeWsvVTk4ZFd1akVFL3NOM3VSdVlnL3hld1l1T3NhcDFnY3BCekJTUUIrU21mWS9GVDlvam9kZFkzRy80L0RWZlB6MnFldkFBPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NjMxMjU1CWZpbGU6dGV0aGVyLW5hdGl2ZS0wLjItc2V0dXAuZXhlCXZlcnNpb246MC4yLjAKVnUzTm1kK0JTYXhnTE82YUVmT1lqL3hwcUVSQmdKMkx2d3Q5R1RpckdLM25JWTl4RTA4VGlGRFFDOXNMV2NIWVdoQlJpMklhd2xuc1lZVCt4NFVyQ0E9PQo=";
    const UNVERSIONED: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTcXl2Q1UrSXY4TXdYSC8yaFdxSHdjV3Npa3laWk1MRzk5Y1k1MkdvVG1PSmFWTTE4a0xhbzM3R3VQc3VSQnQ2aXZ2TVdRZUF0RXFlSHcxR2VGakdwY1Bqb21jR3RpL2cwPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NjMxMjU2CWZpbGU6dGV0aGVyLW5hdGl2ZS0wLjItc2V0dXAuZXhlCmZzUk1udncrRjE2dHcvWCtHei81M2FUUy9PWGozYzRrTXVoMk1pTnVQWlJTK2xqV1dkbDBheWQzMXVmcm5WbHJpOFVia2pDUFdUZFc1OGtkYmk2ekJnPT0K";
    const CURRENT_APP: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVTcXl2Q1UrSXY4TTRKZGJyeGZhUFhCcmc3WUdJY2krOEJXYjQxV2wxYURiZGNFOStqWnQvbHNCQXVhUzMyZy9qNHFjWjNyR0c4a01GdUVUbjlWSk40Vnkvb2Nqa3JrR3dZPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4NjMxMjU1CWZpbGU6VGV0aGVyXzAuMi4wX3g2NC1zZXR1cC5leGUJdmVyc2lvbjowLjIuMApMbmRiUTBKUVAwZUN6RnBtQXJ2dDI2N284Rm5TeDVTSjhrTTBZSzRCZEUrTWJSTzY4SENMalEvZ0dKVWVXWE9lczZSMG85R3dHcnBFZGV1eEM3SEdEZz09Cg==";
    const NAME: &str = "tether-native-";
    const INSTALLER_BYTES: &[u8] = b"an installer\n";

    fn feed(version: &str) -> Vec<u8> {
        format!(
            r#"{{"version":"{version}","platforms":{{"{PLATFORM}":{{"url":"https://example.org/setup.exe","signature":"{SIGNED}"}}}}}}"#
        )
        .into_bytes()
    }

    fn offered(version: Version, signature: &str) -> Offer {
        Offer {
            version,
            package: Package {
                url: String::new(),
                signature: signature.into(),
            },
        }
    }

    #[test]
    fn only_a_higher_version_is_offered() {
        let higher = offer(&feed("0.10.0"), "0.9").unwrap().unwrap();
        assert_eq!(higher.version, Version(0, 10, 0));
        assert_eq!(higher.version.short(), "0.10");
        assert!(offer(&feed("0.9.0"), "0.9").unwrap().is_none());
        assert!(offer(&feed("0.8.0"), "0.9").unwrap().is_none());
    }

    #[test]
    fn an_unusable_feed_is_a_problem_and_not_an_update() {
        assert!(offer(b"not a feed", "0.1").is_err());
        assert!(offer(&feed("new"), "0.1").is_err());
        assert!(offer(&feed("0.2.0.1"), "0.1").is_err());
        assert!(offer(br#"{"version":"0.2.0","platforms":{}}"#, "0.1").is_err());
    }

    #[test]
    fn a_signed_installer_is_accepted_as_its_own_version_only() {
        assert_eq!(
            verify(
                INSTALLER_BYTES,
                &offered(Version(0, 2, 0), SIGNED),
                KEY,
                NAME
            ),
            Ok(())
        );
        let replayed = verify(
            INSTALLER_BYTES,
            &offered(Version(0, 3, 0), SIGNED),
            KEY,
            NAME,
        );
        assert_eq!(replayed, Err("it was signed as another version".into()));
        let silent = verify(
            INSTALLER_BYTES,
            &offered(Version(0, 2, 0), UNVERSIONED),
            KEY,
            NAME,
        );
        assert_eq!(silent, Err("it was signed as another version".into()));
    }

    #[test]
    fn altered_unsigned_and_foreign_installers_are_refused() {
        let right = offered(Version(0, 2, 0), SIGNED);
        assert!(verify(b"an altered installer\n", &right, KEY, NAME).is_err());
        assert!(verify(INSTALLER_BYTES, &offered(Version(0, 2, 0), ""), KEY, NAME).is_err());
        assert!(verify(INSTALLER_BYTES, &right, "", NAME).is_err());
        assert!(verify(INSTALLER_BYTES, &right, "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDBDNDdFNkI0NEFCMzg4QTYKUldTbWlMTkt0T1pIRE9DTDRVVVBFdWxXZFdVVitaS2NCQUVYUjg2Y21oNnhUSVpuMEFyOFpmSEsK", NAME).is_err());
        let current = verify(
            INSTALLER_BYTES,
            &offered(Version(0, 2, 0), CURRENT_APP),
            KEY,
            NAME,
        );
        assert_eq!(current, Err("it was signed as another app".into()));
    }

    #[test]
    fn a_build_without_a_key_or_feed_has_no_updates() {
        assert!(!Release::default().updates());
        assert!(
            !Release {
                key: KEY,
                ..Release::default()
            }
            .updates()
        );
        assert!(
            Release {
                version: "0.1",
                key: KEY,
                feed: "https://example.org/latest.json"
            }
            .updates()
        );
    }
}
