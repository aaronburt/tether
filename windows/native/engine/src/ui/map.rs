use std::f64::consts::PI;

use crate::FixView;

pub const TILE: f64 = 256.0;
const CLOSEST: u32 = 19;
const WIDEST: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Tile {
    pub zoom: u32,
    pub column: i64,
    pub row: i64,
}

impl Tile {
    pub fn address(self) -> String {
        let count = 1i64 << self.zoom;
        format!(
            "https://tile.openstreetmap.org/{}/{}/{}.png",
            self.zoom,
            self.column.rem_euclid(count),
            self.row
        )
    }

    pub fn name(self) -> String {
        let count = 1i64 << self.zoom;
        format!(
            "{}-{}-{}.png",
            self.zoom,
            self.column.rem_euclid(count),
            self.row
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub tile: Tile,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marker {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Map {
    fix: Option<FixView>,
    zoom: u32,
    center: (f64, f64),
}

fn project(latitude: f64, longitude: f64, zoom: u32) -> (f64, f64) {
    let size = TILE * f64::from(1u32 << zoom);
    let radians = latitude.clamp(-85.0, 85.0).to_radians();
    (
        (longitude + 180.0) / 360.0 * size,
        (1.0 - radians.tan().asinh() / PI) / 2.0 * size,
    )
}

impl Map {
    pub fn show(&mut self, fix: Option<FixView>) {
        if self.zoom == 0 {
            self.zoom = 16;
        }
        if self.fix != fix {
            self.fix = fix;
            self.recenter();
        }
    }

    pub fn recenter(&mut self) {
        if let Some(fix) = self.fix {
            self.center = project(fix.latitude, fix.longitude, self.zoom);
        }
    }

    pub fn drag(&mut self, x: f64, y: f64) {
        self.center.0 -= x;
        self.center.1 -= y;
    }

    pub fn zoom_by(&mut self, step: i32) {
        let next = self.zoom.saturating_add_signed(step).clamp(WIDEST, CLOSEST);
        let scale = 2f64.powi(next as i32 - self.zoom as i32);
        self.center = (self.center.0 * scale, self.center.1 * scale);
        self.zoom = next;
    }

    pub fn tiles(&self, width: f64, height: f64) -> Vec<Placed> {
        if self.fix.is_none() || width <= 0.0 || height <= 0.0 {
            return Vec::new();
        }
        let (left, top) = (self.center.0 - width / 2.0, self.center.1 - height / 2.0);
        let span = |start: f64, length: f64| {
            (start / TILE).floor() as i64..=((start + length) / TILE).floor() as i64
        };
        span(top, height)
            .filter(|row| (0..1i64 << self.zoom).contains(row))
            .flat_map(|row| {
                span(left, width).map(move |column| Placed {
                    tile: Tile {
                        zoom: self.zoom,
                        column,
                        row,
                    },
                    x: (column as f64 * TILE - left).round(),
                    y: (row as f64 * TILE - top).round(),
                })
            })
            .collect()
    }

    pub fn marker(&self, width: f64, height: f64) -> Option<Marker> {
        let fix = self.fix?;
        let (x, y) = project(fix.latitude, fix.longitude, self.zoom);
        let metres_per_pixel =
            156_543.034 * fix.latitude.to_radians().cos() / f64::from(1u32 << self.zoom);
        Some(Marker {
            x: x - self.center.0 + width / 2.0,
            y: y - self.center.1 + height / 2.0,
            radius: (f64::from(fix.accuracy) / metres_per_pixel).min(4000.0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown() -> Map {
        let mut map = Map::default();
        map.show(Some(FixView {
            latitude: 51.5,
            longitude: -0.1,
            accuracy: 20,
            time: 1,
        }));
        map
    }

    #[test]
    fn the_phone_sits_in_the_middle_until_the_map_is_dragged() {
        let mut map = shown();
        let marker = map.marker(800.0, 600.0).unwrap();
        assert_eq!((marker.x, marker.y), (400.0, 300.0));
        assert!((10.0..20.0).contains(&marker.radius));
        map.drag(30.0, -10.0);
        let marker = map.marker(800.0, 600.0).unwrap();
        assert!((marker.x - 430.0).abs() < 1e-6 && (marker.y - 290.0).abs() < 1e-6);
        map.recenter();
        assert_eq!(map.marker(800.0, 600.0).unwrap().x, 400.0);
    }

    #[test]
    fn tiles_cover_the_view_without_leaving_the_world() {
        let mut map = shown();
        let tiles = map.tiles(800.0, 600.0);
        assert!(tiles.iter().any(|tile| tile.x <= 0.0 && tile.y <= 0.0));
        assert!(
            tiles
                .iter()
                .any(|tile| tile.x + TILE >= 800.0 && tile.y + TILE >= 600.0)
        );
        map.zoom_by(-30);
        for placed in map.tiles(3000.0, 3000.0) {
            assert!((0..4).contains(&placed.tile.row));
            let address = placed.tile.address();
            let column: i64 = address.split('/').nth(4).unwrap().parse().unwrap();
            assert!((0..4).contains(&column));
        }
        map.zoom_by(40);
        assert!(
            map.tiles(10.0, 10.0)
                .iter()
                .all(|tile| tile.tile.zoom == 19)
        );
        map.show(None);
        assert!(map.tiles(800.0, 600.0).is_empty());
    }
}
