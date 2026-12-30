use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    path::PathBuf,
    sync::Arc,
};

use crate::AppHandle;

pub struct Icon {
    pub png: Arc<[u8]>,
    pub file: Option<PathBuf>,
}

pub fn keep(app: &AppHandle, png: &[u8]) -> Icon {
    Icon {
        png: png.into(),
        file: write(app, png),
    }
}

fn write(app: &AppHandle, png: &[u8]) -> Option<PathBuf> {
    let folder = app.identity().folders.cache.join("icons");
    std::fs::create_dir_all(&folder).ok()?;
    let mut hasher = DefaultHasher::new();
    png.hash(&mut hasher);
    let file = folder.join(format!("{:016x}.png", hasher.finish()));
    std::fs::write(&file, png).ok()?;
    Some(file)
}
