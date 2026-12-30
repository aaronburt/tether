use std::io::Cursor;

use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

pub fn icon(color: [u8; 3]) -> Vec<u8> {
    let picture = RgbaImage::from_fn(96, 96, |x, y| {
        let (dx, dy) = (x as f32 - 47.5, y as f32 - 47.5);
        let distance = (dx * dx + dy * dy).sqrt();
        let [r, g, b] = color;
        match distance {
            d if d > 47.5 => Rgba([0, 0, 0, 0]),
            d if d < 20.0 => Rgba([255, 255, 255, 255]),
            _ => Rgba([r, g, b, 255]),
        }
    });
    encode(|out| picture.write_to(out, ImageFormat::Png))
}

pub fn scene(width: u32, height: u32, hue: u8) -> Vec<u8> {
    let picture = RgbImage::from_fn(width, height, |x, y| {
        let across = (x * 255 / width) as u8;
        let down = (y * 255 / height) as u8;
        let ridge = height * 3 / 5 + (x * 7 / 5 % (height / 6).max(1));
        if y > ridge {
            Rgb([hue / 3, 60 + across / 5, 50 + hue / 5])
        } else {
            Rgb([hue, 120 + down / 3, 220 - across / 4])
        }
    });
    encode(|out| picture.write_to(out, ImageFormat::Jpeg))
}

fn encode(write: impl FnOnce(&mut Cursor<Vec<u8>>) -> image::ImageResult<()>) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    write(&mut out).expect("the picture could not be made");
    out.into_inner()
}
