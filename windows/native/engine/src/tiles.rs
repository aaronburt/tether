use std::{
    fs, io,
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime},
};

use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use tokio::sync::Semaphore;
use ureq::tls::{RootCerts, TlsConfig};

use crate::{AppHandle, host::runtime, ui::map::Tile};

const KEEP: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const LARGEST: u64 = 512 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);
const KEPT_TILES: usize = 1500;
const AGENT: &str = concat!("TetherNative/", env!("CARGO_PKG_VERSION"));

static DOWNLOADS: Semaphore = Semaphore::const_new(2);

fn dimmed(rgb: [u8; 3]) -> [u8; 3] {
    let [r, g, b] = rgb.map(|part| 1.0 - f32::from(part) / 255.0);
    let turned = [
        -0.574 * r + 1.43 * g + 0.144 * b,
        0.426 * r + 0.43 * g + 0.144 * b,
        0.426 * r + 1.43 * g - 0.856 * b,
    ];
    let [r, g, b] =
        turned.map(|part| ((part.clamp(0.0, 1.0) * 0.9 - 0.5) * 0.85 + 0.5).clamp(0.0, 1.0));
    let grey = 0.213 * r + 0.715 * g + 0.072 * b;
    [r, g, b].map(|part| ((grey + (part - grey) * 0.7).clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn darken(png: &[u8]) -> Result<Vec<u8>, String> {
    let mut picture = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|error| error.to_string())?
        .into_rgb8();
    for pixel in picture.pixels_mut() {
        pixel.0 = dimmed(pixel.0);
    }
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(
            &picture,
            picture.width(),
            picture.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|error| error.to_string())?;
    Ok(out)
}

fn folder(app: &AppHandle) -> PathBuf {
    app.identity().folders.cache.join("tiles")
}

fn fresh(path: &PathBuf) -> bool {
    fs::metadata(path)
        .and_then(|data| data.modified())
        .is_ok_and(|time| {
            SystemTime::now()
                .duration_since(time)
                .is_ok_and(|age| age < KEEP)
        })
}

fn download(tile: Tile) -> Result<Vec<u8>, String> {
    let mut answer = ureq::get(tile.address())
        .config()
        .timeout_global(Some(TIMEOUT))
        .user_agent(AGENT)
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .call()
        .map_err(|error| error.to_string())?;
    answer
        .body_mut()
        .with_config()
        .limit(LARGEST)
        .read_to_vec()
        .map_err(|error| error.to_string())
}

fn load(app: &AppHandle, tile: Tile, dark: bool) -> Result<Arc<[u8]>, String> {
    let folder = folder(app);
    let path = folder.join(tile.name());
    let png = match fs::read(&path) {
        Ok(png) if fresh(&path) => png,
        kept => match download(tile) {
            Ok(png) => {
                let _: io::Result<()> =
                    fs::create_dir_all(&folder).and_then(|()| fs::write(&path, &png));
                png
            }
            Err(problem) => kept.map_err(|_| problem)?,
        },
    };
    Ok(if dark { darken(&png)? } else { png }.into())
}

pub fn tile(
    app: AppHandle,
    tile: Tile,
    dark: bool,
    done: impl FnOnce(Result<Arc<[u8]>, String>) + Send + 'static,
) {
    runtime().spawn(async move {
        let Ok(_permit) = DOWNLOADS.acquire().await else {
            return;
        };
        let work = tokio::task::spawn_blocking(move || load(&app, tile, dark));
        done(work.await.unwrap_or_else(|error| Err(error.to_string())));
    });
}

pub fn tidy(app: &AppHandle) {
    let Ok(entries) = fs::read_dir(folder(app)) else {
        return;
    };
    let mut kept: Vec<_> = entries
        .flatten()
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    kept.sort_unstable_by(|a, b| b.cmp(a));
    for (_, path) in kept.into_iter().skip(KEPT_TILES) {
        let _ = fs::remove_file(path);
    }
}

pub fn forget(app: &AppHandle) {
    let _ = fs::remove_dir_all(folder(app));
}

#[cfg(test)]
mod tests {
    use image::{ImageFormat, Rgb, RgbImage};

    use super::*;

    #[test]
    fn dark_tiles_turn_light_ground_dark_and_keep_the_hue() {
        let ground = dimmed([242, 239, 233]);
        assert!(ground.iter().all(|part| *part < 60), "{ground:?}");
        let label = dimmed([20, 20, 20]);
        assert!(label.iter().all(|part| *part > 180), "{label:?}");
        let [r, _, b] = dimmed([170, 211, 223]);
        assert!(b > r);
    }

    #[test]
    fn a_darkened_tile_is_still_a_tile_of_the_same_size() {
        let mut png = Vec::new();
        RgbImage::from_pixel(8, 4, Rgb([250, 250, 250]))
            .write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        let dark = image::load_from_memory(&darken(&png).unwrap()).unwrap();
        assert_eq!((dark.width(), dark.height()), (8, 4));
        assert!(darken(b"not a picture").is_err());
    }
}
