use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tether_core::Notification;

use crate::alerts::AlertSettings;

const FILE: &str = "preferences.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppRule {
    Mute,
    Hide,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub muted: bool,
    pub privacy: bool,
    pub alerts: AlertSettings,
    pub apps: BTreeMap<String, AppRule>,
}

impl Preferences {
    pub fn visible(&self, app: &str) -> bool {
        self.apps.get(app) != Some(&AppRule::Hide)
    }

    pub fn pop_up(&self, app: &str) -> bool {
        !self.muted && !self.apps.contains_key(app)
    }

    pub fn preview(&self, item: &Notification) -> Notification {
        if self.privacy {
            Notification {
                title: String::new(),
                text: "Content hidden".into(),
                app: item.app.clone(),
                key: item.key.clone(),
                time: item.time,
            }
        } else {
            item.clone()
        }
    }
}

fn path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|dir| dir.join(FILE))
        .map_err(|error| format!("Could not find the settings folder: {error}"))
}

fn load_from(path: &Path) -> Preferences {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_to(path: &Path, preferences: &Preferences) -> Result<(), String> {
    let parent = path.parent().ok_or("Could not find the settings folder.")?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create the settings folder: {error}"))?;
    let body = serde_json::to_vec(preferences)
        .map_err(|error| format!("Could not save settings: {error}"))?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, body).map_err(|error| format!("Could not save settings: {error}"))?;
    fs::rename(&temp, path).map_err(|error| {
        let _ = fs::remove_file(&temp);
        format!("Could not save settings: {error}")
    })
}

pub fn load(app: &AppHandle) -> Preferences {
    path(app).map(|path| load_from(&path)).unwrap_or_default()
}

pub fn save(app: &AppHandle, preferences: &Preferences) -> Result<(), String> {
    let path = path(app)?;
    save_to(&path, preferences)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("tether-preferences-{name}-{}", std::process::id()))
    }

    #[test]
    fn missing_file_defaults_to_unmuted() {
        let dir = test_dir("missing");
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(load_from(&dir.join(FILE)), Preferences::default());
    }

    #[test]
    fn corrupt_file_defaults_to_unmuted() {
        let dir = test_dir("corrupt");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(FILE);
        fs::write(&file, "{not valid json").unwrap();
        assert_eq!(load_from(&file), Preferences::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_object_defaults_to_unmuted() {
        let dir = test_dir("empty");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(FILE);
        fs::write(&file, "{}").unwrap();
        assert_eq!(load_from(&file), Preferences::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn app_rules_survive_global_mute_changes_and_upgrade() {
        let mut settings: Preferences = serde_json::from_str(r#"{"muted":true}"#).unwrap();
        assert!(!settings.pop_up("Chat"));
        settings.apps.insert("Chat".into(), AppRule::Mute);
        settings.apps.insert("Games".into(), AppRule::Hide);
        settings.muted = false;
        let restored: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert!(restored.visible("Chat"));
        assert!(!restored.pop_up("Chat"));
        assert!(!restored.visible("Games"));
        assert!(!restored.pop_up("Games"));
        assert!(restored.pop_up("Calendar"));
    }

    #[test]
    fn upgrades_preserve_existing_choices_and_privacy_redacts_without_losing_dismissal_keys() {
        let mut settings: Preferences = serde_json::from_str(r#"{"muted":true}"#).unwrap();
        assert!(!settings.privacy);
        assert_eq!(settings.alerts, AlertSettings::default());
        settings.privacy = true;
        settings.alerts.low = true;
        settings.alerts.disconnect_minutes = 5;
        let restored: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert_eq!(settings, restored);
        let original = Notification {
            key: "key".into(),
            time: 42,
            app: "Mail".into(),
            title: "Name".into(),
            text: "Message".into(),
        };
        let hidden = restored.preview(&original);
        assert!(hidden.title.is_empty());
        assert_eq!(hidden.text, "Content hidden");
        assert_eq!(hidden.key, original.key);
        assert_eq!(hidden.time, original.time);
        settings.privacy = false;
        assert_eq!(settings.preview(&original), original);
    }

    #[test]
    fn saves_and_overwrites_muted_state() {
        let dir = test_dir("roundtrip");
        let _ = fs::remove_dir_all(&dir);
        let file = dir.join(FILE);
        save_to(
            &file,
            &Preferences {
                muted: true,
                ..Preferences::default()
            },
        )
        .unwrap();
        assert_eq!(
            load_from(&file),
            Preferences {
                muted: true,
                ..Preferences::default()
            }
        );
        save_to(&file, &Preferences::default()).unwrap();
        assert_eq!(load_from(&file), Preferences::default());
        let _ = fs::remove_dir_all(&dir);
    }
}
