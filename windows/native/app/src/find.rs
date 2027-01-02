use std::{collections::HashMap, sync::Arc};

use tether_native_engine::{
    self as engine, tiles,
    ui::{
        clock,
        map::{Map, TILE, Tile},
        text,
    },
};
use windows_reactor::*;

use crate::{
    glyphs,
    parts::{self, Kind, Placed},
    theme::{MARKER, WHITE, faint},
    window::{Message, Window},
};

const PANEL: f64 = 280.0;
const INSET: f64 = 12.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Finding {
    Ring,
    Locate,
    Center,
    Zoom(i32),
    Grab(f64, f64),
    Drag(f64, f64),
    Drop,
    Tile(Tile, bool, Result<Arc<[u8]>, String>),
}

enum Square {
    Loading,
    Ready(EncodedImage),
    Failed,
}

#[derive(Default)]
pub struct Finder {
    map: Map,
    held: Option<(f64, f64)>,
    dark: bool,
    squares: HashMap<Tile, Square>,
}

impl Window {
    pub fn find(&mut self, act: Finding, context: &ComponentContext<Self>) {
        match act {
            Finding::Ring => {
                let done = engine::ring_phone(self.app(), !self.state.find.ringing);
                self.run(done);
            }
            Finding::Locate => {
                let done = engine::locate_phone(self.app());
                self.run(done);
            }
            Finding::Center => self.finder.map.recenter(),
            Finding::Zoom(step) => self.finder.map.zoom_by(step),
            Finding::Grab(x, y) => self.finder.held = Some((x, y)),
            Finding::Drag(x, y) => {
                if let Some(from) = self.finder.held.replace((x, y)) {
                    self.finder.map.drag(x - from.0, y - from.1);
                } else {
                    self.finder.held = None;
                }
            }
            Finding::Drop => self.finder.held = None,
            Finding::Tile(tile, dark, result) => {
                if dark == self.finder.dark
                    && let Some(square) = self.finder.squares.get_mut(&tile)
                {
                    *square =
                        result.map_or(Square::Failed, |png| Square::Ready(EncodedImage::new(png)));
                }
                return;
            }
        }
        self.lay_tiles(context);
    }

    pub fn lay_tiles(&mut self, context: &ComponentContext<Self>) {
        let (width, height) = self.stage(0.0);
        let dark = self.p.dark;
        let app = self.app();
        let finder = &mut self.finder;
        finder.map.show(self.state.find.fix);
        if finder.dark != dark {
            finder.dark = dark;
            finder.squares.clear();
        }
        let wanted: Vec<Tile> = finder
            .map
            .tiles(width, height)
            .iter()
            .map(|placed| placed.tile)
            .collect();
        finder.squares.retain(|tile, _| wanted.contains(tile));
        for tile in wanted {
            if finder.squares.contains_key(&tile) {
                continue;
            }
            finder.squares.insert(tile, Square::Loading);
            let done = context.completion();
            tiles::tile(app.clone(), tile, dark, move |result| {
                let _ = done.complete(Message::Find(Finding::Tile(tile, dark, result)));
            });
        }
    }

    fn map(&self, ctx: &ViewContext<Self>, (width, height): (f64, f64)) -> View {
        let p = &self.p;
        let mut layers: Vec<KeyedView> = self
            .finder
            .map
            .tiles(width, height)
            .into_iter()
            .filter_map(|placed| {
                let Some(Square::Ready(picture)) = self.finder.squares.get(&placed.tile) else {
                    return None;
                };
                Some(keyed(
                    placed.tile.name() + &placed.tile.column.to_string(),
                    Image::new()
                        .source_data(picture.clone())
                        .stretch(Stretch::Fill)
                        .width(TILE)
                        .height(TILE)
                        .is_hit_test_visible(false)
                        .at(placed.x, placed.y),
                ))
            })
            .collect();
        if let Some(marker) = self.finder.map.marker(width, height) {
            let circle = |radius: f64| {
                Ellipse::new()
                    .width(radius * 2.0)
                    .height(radius * 2.0)
                    .is_hit_test_visible(false)
                    .at(marker.x - radius, marker.y - radius)
            };
            layers.push(keyed(
                "accuracy",
                circle(marker.radius)
                    .fill(faint(p.act, 41))
                    .stroke(faint(p.act, 115))
                    .stroke_thickness(1.5),
            ));
            layers.push(keyed(
                "marker",
                circle(12.0)
                    .fill(MARKER)
                    .stroke(WHITE)
                    .stroke_thickness(5.0),
            ));
        }
        Border::new()
            .width(width)
            .height(height)
            .background(p.bg)
            .capture_pointer_on_press(true)
            .automation_id("map")
            .automation_name("Map showing where the phone is")
            .on_pointer_pressed(ctx.callback(|at: PointerEventInfo| {
                Message::Find(Finding::Grab(at.window_x, at.window_y))
            }))
            .on_pointer_moved({
                let forward = ctx.forward();
                let held = self.finder.held.is_some();
                RoutedCallback::new(move |at: PointerEventInfo| {
                    if held {
                        forward.call(Message::Find(Finding::Drag(at.window_x, at.window_y)));
                    }
                    held
                })
            })
            .on_pointer_released(ctx.callback(|_: PointerEventInfo| Message::Find(Finding::Drop)))
            .on_pointer_capture_lost(ctx.message(Message::Find(Finding::Drop)))
            .on_pointer_wheel_changed({
                let forward = ctx.forward();
                RoutedCallback::new(move |at: PointerEventInfo| {
                    forward.call(Message::Find(Finding::Zoom(at.wheel_delta.signum())));
                    true
                })
            })
            .content(
                Grid::new()
                    .width(width)
                    .height(height)
                    .keyed_children(layers),
            )
            .into()
    }

    fn finder_panel(&self) -> View {
        let p = &self.p;
        let find = &self.state.find;
        let linked = self.secured();
        let (title, body) = text::find(find, linked, clock::now());
        let note = if find.ringing {
            ""
        } else {
            text::ring(find, linked)
        };
        parts::flyout(p)
            .max_width(PANEL)
            .margin(INSET)
            .padding(Thickness::xy(16.0, 12.0))
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Bottom)
            .content(
                parts::down(0.0).children(parts::shown([
                    Some(parts::strong(title, p.ink).into()),
                    Some(
                        parts::caption(body, p.soft)
                            .text_wrapping(TextWrapping::Wrap)
                            .automation_id("find-text")
                            .automation_live_setting(AutomationLiveSetting::Polite)
                            .into(),
                    ),
                    (!note.is_empty()).then(|| {
                        parts::caption(note, p.soft)
                            .text_wrapping(TextWrapping::Wrap)
                            .margin(Thickness::new(0.0, 4.0, 0.0, 0.0))
                            .into()
                    }),
                ])),
            )
            .into()
    }

    pub fn finding(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let find = &self.state.find;
        let linked = self.secured();
        let known = find.fix.is_some();
        let size = self.stage(0.0);
        let tool = |glyph, name: &str, id: &str, act| -> View {
            parts::icon_button(glyph, name, true)
                .automation_id(id)
                .on_click(ctx.message(Message::Find(act)))
                .tooltip(name)
        };
        let tools = parts::when(known, || {
            parts::flyout(p)
                .margin(INSET)
                .padding(2.0)
                .horizontal_alignment(HorizontalAlignment::Right)
                .vertical_alignment(VerticalAlignment::Top)
                .content(parts::down(0.0).children((
                    tool(glyphs::ADD, "Zoom in", "zoom-in", Finding::Zoom(1)),
                    tool(glyphs::MINUS, "Zoom out", "zoom-out", Finding::Zoom(-1)),
                    tool(
                        glyphs::LOCATION,
                        "Centre to device",
                        "center",
                        Finding::Center,
                    ),
                )))
                .into()
        });
        let credit = parts::when(known, || {
            Border::new()
                .background(p.flyout)
                .corner_radius(CornerRadius::new(4.0, 0.0, 8.0, 0.0))
                .padding(Thickness::xy(8.0, 2.0))
                .horizontal_alignment(HorizontalAlignment::Right)
                .vertical_alignment(VerticalAlignment::Bottom)
                .content(parts::caption(
                    "© OpenStreetMap contributors (openstreetmap.org/copyright)",
                    p.soft,
                ))
                .into()
        });
        let map = Grid::new().children((
            self.clip(self.map(ctx, size)),
            self.finder_panel(),
            tools,
            credit,
        ));
        let action = |kind, name: &str, id: &str, enabled, act| -> View {
            parts::button(kind, name, enabled)
                .automation_id(id)
                .on_click(ctx.message(Message::Find(act)))
                .into()
        };
        let header = self.header(
            "Find phone",
            vec![
                action(
                    Kind::Standard,
                    if find.locating {
                        "Locating"
                    } else {
                        "Update location"
                    },
                    "locate",
                    linked && find.can_locate && !find.locating,
                    Finding::Locate,
                ),
                action(
                    Kind::Accent,
                    if find.ringing {
                        "Stop ringing"
                    } else {
                        "Ring phone"
                    },
                    "ring",
                    linked && (find.can_ring || find.ringing),
                    Finding::Ring,
                ),
            ],
        );
        self.sheet(header, parts::nothing(), self.frame().content(map).into())
    }
}
