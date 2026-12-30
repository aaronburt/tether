use serde::{Deserialize, Serialize};

pub const PHOTOS: &str = "photos";
pub const MAX_PHOTOS: usize = 48;
pub const MAX_THUMBNAIL: usize = 32 * 1024;
pub const MAX_PHOTO_BYTES: usize = 30 * 1024 * 1024;
pub const PHOTO_CHUNK: usize = 45 * 1024;
pub const PHOTO_WINDOW: u16 = 8;
pub const MAX_PHOTO_CHUNKS: u16 = MAX_PHOTO_BYTES.div_ceil(PHOTO_CHUNK) as u16;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct Photo {
    pub id: u64,
    pub time: i64,
    pub thumbnail: Vec<u8>,
}
