use tether_core::ScreenControl;

const LEVELS: [f64; 7] = [1.0, 1.25, 1.5, 2.0, 2.5, 3.0, 4.0];
const TAP_SLOP: f64 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zoom {
    level: usize,
    center: (f64, f64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            level: 0,
            center: (0.5, 0.5),
        }
    }
}

impl Zoom {
    pub fn zoomed(&self) -> bool {
        self.level > 0
    }

    pub fn at_closest(&self) -> bool {
        self.level == LEVELS.len() - 1
    }

    pub fn percent(&self) -> u32 {
        (LEVELS[self.level] * 100.0).round() as u32
    }

    pub fn step(&mut self, step: i32, anchor: Option<(f64, f64)>) {
        let Some(next) = self
            .level
            .checked_add_signed(step as isize)
            .filter(|next| *next < LEVELS.len())
        else {
            return;
        };
        if let Some(anchor) = anchor {
            let ratio = LEVELS[self.level] / LEVELS[next];
            self.center.0 = anchor.0 + (self.center.0 - anchor.0) * ratio;
            self.center.1 = anchor.1 + (self.center.1 - anchor.1) * ratio;
        }
        self.level = next;
        if next == 0 {
            *self = Self::default();
        }
    }

    pub fn pan(&mut self, x: f64, y: f64, stage: (f64, f64), image: (f64, f64)) {
        let place = self.place(stage, image);
        if place.width > 0.0 && place.height > 0.0 {
            self.center.0 -= x / place.width;
            self.center.1 -= y / place.height;
            self.clamp(stage, (place.width, place.height));
        }
    }

    fn clamp(&mut self, stage: (f64, f64), scaled: (f64, f64)) {
        let inset = |stage: f64, scaled: f64| (stage / (2.0 * scaled)).min(0.5);
        let (x, y) = (inset(stage.0, scaled.0), inset(stage.1, scaled.1));
        self.center.0 = self.center.0.clamp(x, 1.0 - x);
        self.center.1 = self.center.1.clamp(y, 1.0 - y);
    }

    pub fn place(&self, stage: (f64, f64), image: (f64, f64)) -> Placement {
        if stage.0 <= 0.0 || stage.1 <= 0.0 || image.0 <= 0.0 || image.1 <= 0.0 {
            return Placement {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            };
        }
        let scale = (stage.0 / image.0).min(stage.1 / image.1) * LEVELS[self.level];
        let (width, height) = (image.0 * scale, image.1 * scale);
        let mut fitted = *self;
        fitted.clamp(stage, (width, height));
        Placement {
            x: stage.0 / 2.0 - fitted.center.0 * width,
            y: stage.1 / 2.0 - fitted.center.1 * height,
            width,
            height,
        }
    }
}

impl Placement {
    pub fn point(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let point = ((x - self.x) / self.width, (y - self.y) / self.height);
        let inside = |part: f64| (0.0..=1.0).contains(&part);
        (inside(point.0) && inside(point.1)).then_some(point)
    }
}

pub fn gesture(
    start: (f64, f64),
    end: (f64, f64),
    moved: f64,
    milliseconds: u128,
) -> ScreenControl {
    if moved < TAP_SLOP {
        ScreenControl::Tap {
            x: start.0,
            y: start.1,
        }
    } else {
        ScreenControl::Swipe {
            x1: start.0,
            y1: start.1,
            x2: end.0,
            y2: end.1,
            duration_ms: milliseconds.clamp(1, 2000) as u32,
        }
    }
}

pub fn wheel(anchor: (f64, f64), delta: f64) -> Option<ScreenControl> {
    if delta.abs() < 1.0 {
        return None;
    }
    let distance = (delta.abs() / 900.0).clamp(0.08, 0.35);
    let offset = -delta.signum() * distance / 2.0;
    Some(ScreenControl::Swipe {
        x1: anchor.0,
        y1: (anchor.1 - offset).clamp(0.0, 1.0),
        x2: anchor.0,
        y2: (anchor.1 + offset).clamp(0.0, 1.0),
        duration_ms: 140,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAGE: (f64, f64) = (800.0, 600.0);
    const PHONE: (f64, f64) = (300.0, 600.0);

    #[test]
    fn the_phone_fits_centred_and_points_map_back_to_it() {
        let place = Zoom::default().place(STAGE, PHONE);
        assert_eq!(
            (place.x, place.y, place.width, place.height),
            (250.0, 0.0, 300.0, 600.0)
        );
        assert_eq!(place.point(400.0, 300.0), Some((0.5, 0.5)));
        assert_eq!(place.point(10.0, 300.0), None);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer_and_stays_inside_the_picture() {
        let mut zoom = Zoom::default();
        for _ in 0..3 {
            zoom.step(1, Some((0.5, 0.25)));
        }
        assert_eq!(zoom.percent(), 200);
        let place = zoom.place(STAGE, PHONE);
        assert!((place.y + 0.25 * place.height - 150.0).abs() < 1.0);
        zoom.pan(0.0, 10_000.0, STAGE, PHONE);
        assert_eq!(zoom.place(STAGE, PHONE).y, 0.0);
        for _ in 0..9 {
            zoom.step(1, None);
        }
        assert!(zoom.at_closest());
        zoom.step(-6, None);
        assert_eq!(zoom, Zoom::default());
    }

    #[test]
    fn gestures_are_always_valid_controls() {
        let tap = gesture((0.1, 0.2), (0.1, 0.2), 2.0, 30);
        assert!(matches!(tap, ScreenControl::Tap { .. }) && tap.is_valid());
        let swipe = gesture((0.1, 0.2), (0.9, 0.9), 200.0, 90_000);
        assert!(matches!(
            swipe,
            ScreenControl::Swipe {
                duration_ms: 2000,
                ..
            }
        ));
        assert!(swipe.is_valid());
        assert!(wheel((0.5, 0.02), 120.0).unwrap().is_valid());
        assert!(wheel((0.5, 0.98), -4000.0).unwrap().is_valid());
        assert!(wheel((0.5, 0.5), 0.0).is_none());
    }
}
