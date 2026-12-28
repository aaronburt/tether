use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    path::PathBuf,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use tauri::{AppHandle, Manager};

pub struct Icon {
    pub url: String,
    pub file: Option<PathBuf>,
}

pub fn keep(app: &AppHandle, png: &[u8]) -> Icon {
    Icon {
        url: format!("data:image/png;base64,{}", STANDARD.encode(png)),
        file: write(app, png),
    }
}

fn write(app: &AppHandle, png: &[u8]) -> Option<PathBuf> {
    let folder = app.path().app_cache_dir().ok()?.join("icons");
    std::fs::create_dir_all(&folder).ok()?;
    let mut hasher = DefaultHasher::new();
    png.hash(&mut hasher);
    let file = folder.join(format!("{:016x}.png", hasher.finish()));
    std::fs::write(&file, png).ok()?;
    Some(file)
}
