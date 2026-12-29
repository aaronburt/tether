use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const FILE: &str = "preferences.json";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub muted: bool,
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

pub fn save(app: &AppHandle, preferences: Preferences) -> Result<(), String> {
    let path = path(app)?;
    save_to(&path, &preferences)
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
        assert_eq!(load_from(&dir.join(FILE)), Preferences { muted: false });
    }

    #[test]
    fn corrupt_file_defaults_to_unmuted() {
        let dir = test_dir("corrupt");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(FILE);
        fs::write(&file, "{not valid json").unwrap();
        assert_eq!(load_from(&file), Preferences { muted: false });
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_object_defaults_to_unmuted() {
        let dir = test_dir("empty");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(FILE);
        fs::write(&file, "{}").unwrap();
        assert_eq!(load_from(&file), Preferences { muted: false });
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_and_overwrites_muted_state() {
        let dir = test_dir("roundtrip");
        let _ = fs::remove_dir_all(&dir);
        let file = dir.join(FILE);
        save_to(&file, &Preferences { muted: true }).unwrap();
        assert_eq!(load_from(&file), Preferences { muted: true });
        save_to(&file, &Preferences { muted: false }).unwrap();
        assert_eq!(load_from(&file), Preferences { muted: false });
        let _ = fs::remove_dir_all(&dir);
    }
}
