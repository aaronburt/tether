use std::sync::Arc;

const SHIFT: i32 = 13;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Matrix {
    Bt601,
    Bt709,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    Limited,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub stride: usize,
    pub rows: usize,
    pub matrix: Matrix,
    pub range: Range,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoPicture {
    pub width: u16,
    pub height: u16,
    pub fps: u32,
    layout: Layout,
    data: Arc<[u8]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

struct Weights {
    dark: i32,
    light: i32,
    red: i32,
    green: (i32, i32),
    blue: i32,
}

impl Weights {
    fn new(matrix: Matrix, range: Range) -> Self {
        let (red, blue) = match matrix {
            Matrix::Bt601 => (0.299, 0.114),
            Matrix::Bt709 => (0.2126, 0.0722),
        };
        let green = 1.0 - red - blue;
        let (dark, light, color) = match range {
            Range::Limited => (16, 255.0 / 219.0, 255.0 / 224.0),
            Range::Full => (0, 1.0, 1.0),
        };
        let fixed = |weight: f64| (weight * f64::from(1 << SHIFT)).round() as i32;
        let (from_red, from_blue) = (2.0 * (1.0 - red) * color, 2.0 * (1.0 - blue) * color);
        Self {
            dark,
            light: fixed(light),
            red: fixed(from_red),
            green: (
                fixed(from_blue * blue / green),
                fixed(from_red * red / green),
            ),
            blue: fixed(from_blue),
        }
    }

    fn tint(&self, color: [u8; 2]) -> [i32; 3] {
        let (blue, red) = (i32::from(color[0]) - 128, i32::from(color[1]) - 128);
        let half = 1 << (SHIFT - 1);
        [
            self.blue * blue + half,
            half - self.green.0 * blue - self.green.1 * red,
            self.red * red + half,
        ]
    }

    fn paint(&self, pixel: &mut [u8; 4], light: i32, tint: &[i32; 3]) {
        let light = (light - self.dark) * self.light;
        for (out, tint) in pixel.iter_mut().zip(tint) {
            *out = ((light + tint) >> SHIFT).clamp(0, 255) as u8;
        }
        pixel[3] = 255;
    }
}

impl VideoPicture {
    pub fn new(
        (width, height): (u16, u16),
        fps: u32,
        layout: Layout,
        data: Arc<[u8]>,
    ) -> Option<Self> {
        let (columns, lines) = (usize::from(width), usize::from(height));
        let whole = columns >= 2
            && lines >= 2
            && layout.stride >= columns.next_multiple_of(2)
            && layout.rows >= lines
            && data.len() >= layout.stride * layout.rows + layout.stride * lines.div_ceil(2);
        whole.then_some(Self {
            width,
            height,
            fps,
            layout,
            data,
        })
    }

    fn lights(&self, line: usize) -> &[u8] {
        let start = line * self.layout.stride;
        &self.data[start..start + usize::from(self.width)]
    }

    fn colors(&self, line: usize) -> &[[u8; 2]] {
        let start = (self.layout.rows + line / 2) * self.layout.stride;
        let end = start + usize::from(self.width).next_multiple_of(2);
        self.data[start..end].as_chunks().0
    }

    pub fn whole(&self) -> Pixels {
        let weights = Weights::new(self.layout.matrix, self.layout.range);
        let (width, height) = (usize::from(self.width), usize::from(self.height));
        let mut bgra = vec![0; width * height * 4];
        for (line, out) in bgra.chunks_exact_mut(width * 4).enumerate() {
            let pairs = self.lights(line).chunks(2).zip(self.colors(line));
            for (out, (lights, color)) in out.chunks_mut(8).zip(pairs) {
                let tint = weights.tint(*color);
                for (pixel, light) in out.as_chunks_mut::<4>().0.iter_mut().zip(lights) {
                    weights.paint(pixel, i32::from(*light), &tint);
                }
            }
        }
        Pixels {
            width: width as u32,
            height: height as u32,
            bgra,
        }
    }

    pub fn halved(&self) -> Pixels {
        let weights = Weights::new(self.layout.matrix, self.layout.range);
        let (width, height) = (usize::from(self.width) / 2, usize::from(self.height) / 2);
        let mut bgra = vec![0; width * height * 4];
        for (line, out) in bgra.chunks_exact_mut(width * 4).enumerate() {
            let upper = self.lights(2 * line).as_chunks::<2>().0;
            let lower = self.lights(2 * line + 1).as_chunks::<2>().0;
            let blocks = upper.iter().zip(lower).zip(self.colors(2 * line));
            for (pixel, ((upper, lower), color)) in
                out.as_chunks_mut::<4>().0.iter_mut().zip(blocks)
            {
                let sum: i32 = upper.iter().chain(lower).map(|part| i32::from(*part)).sum();
                weights.paint(pixel, (sum + 2) / 4, &weights.tint(*color));
            }
        }
        Pixels {
            width: width as u32,
            height: height as u32,
            bgra,
        }
    }

    pub fn fitting_height(&self, shown_height: f64) -> u32 {
        if shown_height * 2.0 <= f64::from(self.height) {
            u32::from(self.height) / 2
        } else {
            self.height.into()
        }
    }

    pub fn fitting(&self, shown_height: f64) -> Pixels {
        if self.fitting_height(shown_height) < self.height.into() {
            self.halved()
        } else {
            self.whole()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITED: Layout = Layout {
        stride: 8,
        rows: 4,
        matrix: Matrix::Bt709,
        range: Range::Limited,
    };

    fn flat(light: u8, color: [u8; 2], layout: Layout) -> VideoPicture {
        let mut data = vec![light; layout.stride * layout.rows];
        data.extend(color.repeat(layout.stride * layout.rows / 4));
        VideoPicture::new((6, 4), 30, layout, data.into()).unwrap()
    }

    fn near(pixels: &Pixels, wanted: [u8; 3]) {
        for pixel in pixels.bgra.chunks(4) {
            assert_eq!(pixel[3], 255);
            for (got, wanted) in pixel.iter().zip(wanted) {
                assert!(got.abs_diff(wanted) <= 2, "{pixel:?} is not {wanted:?}");
            }
        }
    }

    #[test]
    fn known_colors_come_out_right_at_both_sizes() {
        let full = |matrix| Layout {
            matrix,
            range: Range::Full,
            ..LIMITED
        };
        let old = Layout {
            matrix: Matrix::Bt601,
            ..LIMITED
        };
        for (light, color, layout, bgr) in [
            (16, [128, 128], LIMITED, [0, 0, 0]),
            (235, [128, 128], LIMITED, [255, 255, 255]),
            (63, [102, 240], LIMITED, [0, 0, 255]),
            (173, [42, 26], LIMITED, [0, 255, 0]),
            (32, [240, 118], LIMITED, [255, 0, 0]),
            (81, [90, 240], old, [0, 0, 255]),
            (145, [54, 34], old, [0, 255, 0]),
            (41, [240, 110], old, [255, 0, 0]),
            (255, [128, 128], full(Matrix::Bt709), [255, 255, 255]),
            (76, [85, 255], full(Matrix::Bt601), [0, 0, 255]),
        ] {
            let picture = flat(light, color, layout);
            near(&picture.whole(), bgr);
            near(&picture.halved(), bgr);
        }
    }

    #[test]
    fn padding_around_the_picture_is_left_out() {
        let layout = Layout {
            stride: 8,
            rows: 6,
            ..LIMITED
        };
        let mut data = vec![16; 8 * 9];
        for (at, byte) in data.iter_mut().enumerate() {
            let (column, line) = (at % 8, at / 8);
            let shown = line < 4 || (6..8).contains(&line);
            *byte = match (shown && column < 6, line < 6) {
                (true, true) => 235,
                (_, false) if shown && column < 6 => 128,
                _ => 0,
            };
        }
        let picture = VideoPicture::new((6, 4), 30, layout, data.into()).unwrap();
        let whole = picture.whole();
        assert_eq!((whole.width, whole.height), (6, 4));
        assert_eq!(whole.bgra.len(), 6 * 4 * 4);
        near(&whole, [255, 255, 255]);
        let halved = picture.halved();
        assert_eq!((halved.width, halved.height), (3, 2));
        assert_eq!(halved.bgra.len(), 3 * 2 * 4);
        near(&halved, [255, 255, 255]);
    }

    #[test]
    fn a_small_view_gets_the_smaller_picture() {
        let picture = flat(16, [128, 128], LIMITED);
        assert_eq!(picture.fitting(2.0).height, 2);
        assert_eq!(picture.fitting(2.1).height, 4);
        assert_eq!(picture.fitting(9.0).height, 4);
    }

    #[test]
    fn an_odd_size_keeps_its_last_column_and_line() {
        let data: Arc<[u8]> = [vec![235; 32], vec![128; 16]].concat().into();
        let picture = VideoPicture::new((5, 3), 30, LIMITED, data).unwrap();
        near(&picture.whole(), [255, 255, 255]);
        near(&picture.halved(), [255, 255, 255]);
    }

    #[test]
    fn a_picture_with_missing_bytes_is_refused() {
        let build = |size, layout, length| {
            VideoPicture::new(size, 30, layout, vec![0; length].into()).is_some()
        };
        assert!(build((6, 4), LIMITED, 48));
        assert!(!build((6, 4), LIMITED, 47));
        assert!(!build((10, 4), LIMITED, 480));
        assert!(!build((6, 6), LIMITED, 480));
        assert!(!build((0, 4), LIMITED, 480));
        assert!(!build((6, 0), LIMITED, 480));
    }
}
