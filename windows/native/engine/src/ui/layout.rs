use std::{fs, path::Path};

use serde::{Deserialize, Serialize};

const FILE: &str = "layout.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub group: bool,
    pub compact: bool,
    pub collapsed: bool,
    #[serde(rename = "window")]
    pub bounds: Option<Bounds>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            group: true,
            compact: false,
            collapsed: false,
            bounds: None,
        }
    }
}

impl Layout {
    pub fn load(folder: &Path) -> Self {
        let mut layout: Self = fs::read(folder.join(FILE))
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        layout.bounds = layout.bounds.filter(|bounds| {
            bounds.width > 0
                && bounds.height > 0
                && bounds.x.checked_add(bounds.width).is_some()
                && bounds.y.checked_add(bounds.height).is_some()
        });
        layout
    }

    pub fn save(&self, folder: &Path) {
        if fs::create_dir_all(folder).is_ok()
            && let Ok(text) = serde_json::to_vec(self)
        {
            let _ = fs::write(folder.join(FILE), text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_survive_a_restart_and_nonsense_is_ignored() {
        let folder = std::env::temp_dir().join(format!("tether-layout-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        assert_eq!(Layout::load(&folder), Layout::default());
        let layout = Layout {
            group: false,
            compact: true,
            collapsed: true,
            bounds: Some(Bounds {
                x: -20,
                y: 5,
                width: 900,
                height: 600,
                maximized: true,
            }),
        };
        layout.save(&folder);
        assert_eq!(Layout::load(&folder), layout);
        fs::write(
            folder.join(FILE),
            r#"{"window":{"x":2147483647,"y":0,"width":9,"height":9,"maximized":false}}"#,
        )
        .unwrap();
        assert_eq!(Layout::load(&folder), Layout::default());
        fs::write(
            folder.join(FILE),
            r#"{"compact":true,"bounds":{"x":0,"y":0,"width":960,"height":611,"maximized":false}}"#,
        )
        .unwrap();
        let before_the_wider_window = Layout::load(&folder);
        assert!(before_the_wider_window.compact && before_the_wider_window.bounds.is_none());
        fs::write(folder.join(FILE), "{").unwrap();
        assert_eq!(Layout::load(&folder), Layout::default());
        let _ = fs::remove_dir_all(&folder);
    }
}
