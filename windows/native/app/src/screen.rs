use std::{
    cell::RefCell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use tether_core::{MAX_SHARED_TEXT, ScreenControl, ScreenKey, ScreenStatus};
use tether_native_engine::{
    self as engine, ScreenFrameEvent, SoundView,
    ui::{
        text,
        typing::Typing,
        video::VideoPicture,
        zoom::{self, Placement, Zoom},
    },
};
use windows_canvas::{AlphaMode, Bitmap, Canvas, ColorF, DrawContext, Invalidator, Rect};
use windows_reactor::*;

use crate::{
    desktop::{self, FullScreen},
    glyphs,
    parts::{self, Kind, Placed},
    theme::{CLEAR, hex},
    window::{Message, Section, Window},
};

const FULL_SCREEN: Color = hex(0x101010);
const BAR: f64 = 57.0;
const CONTROL_INTERVAL: Duration = Duration::from_millis(100);
const TYPING_INTERVAL: Duration = Duration::from_millis(70);

#[derive(Clone, Debug, PartialEq)]
pub enum Viewing {
    Toggle,
    Opened(u32),
    Failed(u32),
    Unplayable,
    Zoom(i32, Option<(f64, f64)>),
    Fit,
    Pan,
    Press(f64, f64),
    Move(f64, f64),
    Release(f64, f64),
    Cancel,
    Wheel(f64, f64, f64),
    Swipe,
    Send(ScreenControl),
    Character(u16),
    Key(ScreenKey),
    Paste,
    TypeNext,
    Focus(bool),
    FullScreen(bool),
    Pin,
    Mute,
}

struct Press {
    at: Instant,
    from: (f64, f64),
    last: (f64, f64),
    start: (f64, f64),
    local: bool,
}

struct Painted {
    picture: Arc<VideoPicture>,
    height: u32,
    bitmap: Bitmap,
}

#[derive(Default)]
struct Painter {
    invalidator: Invalidator,
    painted: RefCell<Option<Painted>>,
}

impl Painter {
    fn paint(
        &self,
        ctx: &DrawContext,
        picture: &Arc<VideoPicture>,
        zoom: Zoom,
        around: Color,
    ) -> windows_canvas::Result<()> {
        ctx.clear(ColorF::from_rgba8(around.r, around.g, around.b, around.a));
        let place = zoom.place(
            (ctx.width.into(), ctx.height.into()),
            (picture.width.into(), picture.height.into()),
        );
        let shown_height = place.height * f64::from(ctx.scale());
        let mut painted = self.painted.borrow_mut();
        let current = painted.as_ref().is_some_and(|painted| {
            !ctx.device_changed()
                && Arc::ptr_eq(&painted.picture, picture)
                && painted.height == picture.fitting_height(shown_height)
        });
        if !current {
            let pixels = picture.fitting(shown_height);
            *painted = Some(Painted {
                picture: picture.clone(),
                height: pixels.height,
                bitmap: ctx.create_bitmap_with_alpha(
                    &pixels.bgra,
                    pixels.width,
                    pixels.height,
                    AlphaMode::Ignore,
                )?,
            });
        }
        if let Some(painted) = painted.as_ref() {
            let (left, top) = (place.x as f32, place.y as f32);
            let (width, height) = (place.width as f32, place.height as f32);
            ctx.draw_bitmap(
                &painted.bitmap,
                &Rect::from_xywh(left, top, width, height),
                1.0,
            );
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Viewer {
    video: Option<Arc<VideoPicture>>,
    painter: Rc<Painter>,
    frame: Option<ScreenFrameEvent>,
    coming: Option<ScreenFrameEvent>,
    next: Option<ScreenFrameEvent>,
    zoom: Zoom,
    pan: bool,
    press: Option<Press>,
    turned: f64,
    anchor: (f64, f64),
    turning: Option<ComponentTimer>,
    sent: Option<Instant>,
    typing: Typing,
    typed: Option<ComponentTimer>,
    focused: bool,
    stage: ElementRef<Border>,
    pub full: Option<FullScreen>,
    pinned: bool,
}

fn typed_key(event: &KeyEventInfo) -> Option<Viewing> {
    let held = |modifier| event.modifiers.contains(modifier);
    if held(InputModifiers::ALT) || held(InputModifiers::WINDOWS) {
        return None;
    }
    let control = held(InputModifiers::CONTROL);
    Some(Viewing::Key(match event.key {
        VirtualKey::A if control => ScreenKey::SelectAll,
        VirtualKey::V if control => return Some(Viewing::Paste),
        VirtualKey::BACK => ScreenKey::Backspace,
        _ if control => return None,
        VirtualKey::TAB if held(InputModifiers::SHIFT) => return None,
        VirtualKey::TAB => ScreenKey::Tab,
        VirtualKey::ENTER => ScreenKey::Enter,
        VirtualKey::DELETE => ScreenKey::Delete,
        VirtualKey::LEFT => ScreenKey::Left,
        VirtualKey::RIGHT => ScreenKey::Right,
        VirtualKey::UP => ScreenKey::Up,
        VirtualKey::DOWN => ScreenKey::Down,
        VirtualKey::HOME => ScreenKey::Home,
        VirtualKey::END => ScreenKey::End,
        _ => return None,
    }))
}

impl Viewer {
    fn showing(&self) -> Option<(u32, u16, u16)> {
        let video = self.video.as_ref();
        let video = video.map(|picture| (picture.fps, picture.width, picture.height));
        let frame = self.frame.as_ref();
        video.or(frame.map(|frame| (frame.fps, frame.width, frame.height)))
    }

    fn stop_video(&mut self) {
        self.video = None;
        self.painter = Rc::default();
    }

    fn show_next(&mut self) {
        if self.coming.is_none() {
            self.coming = self.next.take();
        }
    }

    fn cancel(&mut self) {
        self.press = None;
        self.turned = 0.0;
        self.turning = None;
    }
}

impl Window {
    fn live(&self) -> bool {
        let screen = &self.state.screen;
        self.secured() && screen.allowed && screen.status == ScreenStatus::Live
    }

    fn picture(&self) -> Option<(f64, f64)> {
        let (_, width, height) = self.viewer.showing()?;
        Some((width.into(), height.into()))
    }

    pub fn watching(&self) -> bool {
        self.live() && self.section() == Section::Screen && self.viewer.showing().is_some()
    }

    fn controlling(&self) -> bool {
        self.watching() && self.state.screen.can_control && !self.viewer.pan
    }

    pub fn typing(&self) -> bool {
        self.controlling() && self.state.screen.can_type
    }

    pub fn stage_border(&self) -> ElementRef<Border> {
        self.viewer.stage.clone()
    }

    fn type_next(&mut self, context: &ComponentContext<Self>) {
        if self.viewer.typed.is_some() {
            return;
        }
        if let Some(typed) = self.viewer.typing.take() {
            let done = engine::screen_control(self.app(), typed);
            self.run(done);
            self.viewer.typed =
                Some(context.set_timeout(TYPING_INTERVAL, Message::Screen(Viewing::TypeNext)));
        }
    }

    fn type_with(&mut self, context: &ComponentContext<Self>, input: impl FnOnce(&mut Typing)) {
        if self.typing() {
            input(&mut self.viewer.typing);
            self.type_next(context);
        }
    }

    fn placed(&self) -> Placement {
        self.viewer
            .zoom
            .place(self.stage(BAR), self.picture().unwrap_or_default())
    }

    pub fn leave_screen(&mut self) {
        self.viewer.cancel();
        self.viewer.full = None;
        if std::mem::take(&mut self.viewer.pinned) {
            let done = desktop::pin(self.handle.get(), false);
            self.run(done);
        }
    }

    pub fn review_screen(&mut self) {
        if !self.live() {
            self.viewer.stop_video();
            self.viewer.frame = None;
            self.viewer.coming = None;
            self.viewer.next = None;
            self.viewer.zoom = Zoom::default();
            self.viewer.pan = false;
        }
        if !self.state.screen.can_control {
            self.viewer.pan = false;
        }
        if !self.typing() {
            self.viewer.typing.clear();
        }
        if !self.watching() {
            self.leave_screen();
        }
    }

    pub fn receive_frame(&mut self, frame: ScreenFrameEvent) {
        if self.live() {
            self.viewer.next = Some(frame);
            self.viewer.show_next();
        }
    }

    fn promote(&mut self, id: u32) {
        if self
            .viewer
            .coming
            .as_ref()
            .is_none_or(|frame| frame.frame_id != id)
        {
            return;
        }
        let before = self.picture();
        self.viewer.stop_video();
        self.viewer.frame = self.viewer.coming.take();
        self.settle(before);
        self.viewer.show_next();
    }

    pub fn receive_video(&mut self, picture: Arc<VideoPicture>) {
        if self.live() {
            let before = self.picture();
            self.viewer.frame = None;
            self.viewer.coming = None;
            self.viewer.next = None;
            self.viewer.video = Some(picture);
            self.settle(before);
        }
    }

    fn settle(&mut self, before: Option<(f64, f64)>) {
        let now = self.picture();
        if before != now {
            self.viewer.cancel();
            let turned = |size: Option<(f64, f64)>| size.map(|(width, height)| width > height);
            if turned(before) != turned(now) {
                self.viewer.zoom = Zoom::default();
                self.viewer.pan = false;
            }
        }
    }

    fn send_control(&mut self, control: ScreenControl) {
        let recent = self
            .viewer
            .sent
            .is_some_and(|sent| sent.elapsed() < CONTROL_INTERVAL);
        if self.controlling() && !recent {
            self.viewer.sent = Some(Instant::now());
            while let Some(typed) = self.viewer.typing.take() {
                let done = engine::screen_control(self.app(), typed);
                if !self.run(done) {
                    return;
                }
            }
            let done = engine::screen_control(self.app(), control);
            self.run(done);
        }
    }

    pub fn view_screen(&mut self, act: Viewing, context: &ComponentContext<Self>) {
        match act {
            Viewing::Toggle => {
                let running = matches!(
                    self.state.screen.status,
                    ScreenStatus::Live | ScreenStatus::WaitingApproval
                );
                let done = if running {
                    self.leave_screen();
                    engine::screen_stop(self.app())
                } else {
                    engine::screen_start(self.app())
                };
                self.run(done);
            }
            Viewing::Opened(id) => self.promote(id),
            Viewing::Failed(id) => {
                if self
                    .viewer
                    .coming
                    .as_ref()
                    .is_some_and(|frame| frame.frame_id == id)
                {
                    self.viewer.coming = None;
                    self.viewer.show_next();
                }
            }
            Viewing::Unplayable => engine::give_up_on_video(self.app()),
            Viewing::Zoom(step, anchor) => {
                if self.watching() {
                    let anchor = anchor.and_then(|(x, y)| self.placed().point(x, y));
                    self.viewer.cancel();
                    self.viewer.zoom.step(step, anchor);
                    self.viewer.pan &= self.viewer.zoom.zoomed();
                }
            }
            Viewing::Fit => {
                self.viewer.cancel();
                self.viewer.zoom = Zoom::default();
                self.viewer.pan = false;
            }
            Viewing::Pan => {
                self.viewer.cancel();
                self.viewer.pan = !self.viewer.pan && self.viewer.zoom.zoomed();
            }
            Viewing::Press(x, y) => {
                let local = !self.controlling();
                if self.watching()
                    && self.viewer.press.is_none()
                    && (!local || self.viewer.zoom.zoomed())
                    && let Some(start) = self.placed().point(x, y)
                {
                    self.viewer.press = Some(Press {
                        at: Instant::now(),
                        from: (x, y),
                        last: (x, y),
                        start,
                        local,
                    });
                }
            }
            Viewing::Move(x, y) => {
                let (stage, picture) = (self.stage(BAR), self.picture().unwrap_or_default());
                if let Some(press) = &mut self.viewer.press
                    && press.local
                {
                    let from = std::mem::replace(&mut press.last, (x, y));
                    self.viewer.zoom.pan(x - from.0, y - from.1, stage, picture);
                }
            }
            Viewing::Release(x, y) => {
                if let Some(press) = self.viewer.press.take()
                    && !press.local
                    && let Some(end) = self.placed().point(x, y)
                {
                    let moved = (x - press.from.0).hypot(y - press.from.1);
                    let held = press.at.elapsed().as_millis();
                    self.send_control(zoom::gesture(press.start, end, moved, held));
                }
            }
            Viewing::Cancel => self.viewer.cancel(),
            Viewing::Wheel(x, y, delta) => {
                let Some(anchor) = self.placed().point(x, y) else {
                    return;
                };
                if self.controlling() {
                    if self.viewer.turning.is_none() {
                        self.viewer.anchor = anchor;
                        self.viewer.turning = Some(
                            context.set_timeout(CONTROL_INTERVAL, Message::Screen(Viewing::Swipe)),
                        );
                    }
                    self.viewer.turned += delta;
                } else if self.viewer.zoom.zoomed() {
                    let picture = self.picture().unwrap_or_default();
                    self.viewer.zoom.pan(0.0, -delta, self.stage(BAR), picture);
                }
            }
            Viewing::Swipe => {
                self.viewer.turning = None;
                let turned = std::mem::take(&mut self.viewer.turned);
                if let Some(control) = zoom::wheel(self.viewer.anchor, turned) {
                    self.send_control(control);
                }
            }
            Viewing::Send(control) => {
                self.send_control(control);
                if self.typing() {
                    let _ = self.viewer.stage.request_focus();
                }
            }
            Viewing::Character(unit) => self.type_with(context, |typing| typing.unit(unit)),
            Viewing::Key(key) => self.type_with(context, |typing| typing.press(key)),
            Viewing::Paste => match engine::clipboard::paste() {
                Ok(text) if text.len() > MAX_SHARED_TEXT => {
                    self.run::<()>(Err(
                        "That is too long to paste. Shorten it and try again.".into()
                    ));
                }
                Ok(text) => self.type_with(context, |typing| typing.paste(&text)),
                Err(problem) => {
                    self.run::<()>(Err(problem));
                }
            },
            Viewing::TypeNext => {
                self.viewer.typed = None;
                self.type_next(context);
            }
            Viewing::Focus(focused) => self.viewer.focused = focused,
            Viewing::FullScreen(on) => {
                if !on {
                    self.viewer.full = None;
                } else if self.watching() && self.viewer.full.is_none() {
                    match FullScreen::enter(self.handle.get()) {
                        Ok(full) => self.viewer.full = Some(full),
                        Err(problem) => {
                            self.run::<()>(Err(problem));
                        }
                    }
                }
            }
            Viewing::Pin => {
                let pinned = !self.viewer.pinned;
                let done = desktop::pin(self.handle.get(), pinned);
                if self.run(done) {
                    self.viewer.pinned = pinned;
                }
            }
            Viewing::Mute => {
                let muted = self.state.screen.sound != SoundView::Muted;
                let done = engine::mute_sound(self.app(), muted);
                self.run(done);
            }
        }
    }

    fn video(&self, ctx: &ViewContext<Self>) -> Option<KeyedView> {
        let picture = self.viewer.video.clone()?;
        let painter = self.viewer.painter.clone();
        let zoom = self.viewer.zoom;
        let around = if self.viewer.full.is_some() {
            FULL_SCREEN
        } else {
            self.p.bg
        };
        let forward = ctx.forward();
        let canvas = Canvas::invalidated(&self.viewer.painter.invalidator, move |ctx| {
            painter.paint(ctx, &picture, zoom, around)
        })
        .on_error(move |_| forward.call(Message::Screen(Viewing::Unplayable)));
        Some(keyed(
            "video",
            Border::new()
                .automation_name("Phone screen")
                .is_hit_test_visible(false)
                .content(canvas),
        ))
    }

    fn frames(&self, ctx: &ViewContext<Self>, (width, height): (f64, f64)) -> View {
        let place = |frame: &ScreenFrameEvent| {
            self.viewer
                .zoom
                .place((width, height), (frame.width.into(), frame.height.into()))
        };
        let layers = [&self.viewer.frame, &self.viewer.coming]
            .into_iter()
            .flatten()
            .map(|frame| {
                let place = place(frame);
                let id = frame.frame_id;
                keyed(
                    id.to_string(),
                    Image::new()
                        .source_data(EncodedImage::new(frame.jpeg.clone()))
                        .stretch(Stretch::Fill)
                        .width(place.width)
                        .height(place.height)
                        .at(place.x, place.y)
                        .automation_name("Phone screen")
                        .is_hit_test_visible(false)
                        .on_image_opened(ctx.message(Message::Screen(Viewing::Opened(id))))
                        .on_image_failed(ctx.message(Message::Screen(Viewing::Failed(id)))),
                )
            })
            .chain(self.video(ctx))
            .collect::<Vec<_>>();
        let cursor = if self.controlling() {
            InputSystemCursorShape::Hand
        } else if self.viewer.zoom.zoomed() {
            InputSystemCursorShape::SizeAll
        } else {
            InputSystemCursorShape::Arrow
        };
        let forward = ctx.forward();
        let wheel = RoutedCallback::new(move |at: PointerEventInfo| {
            let delta = -f64::from(at.wheel_delta);
            let zooms = at.modifiers.contains(InputModifiers::CONTROL);
            forward.call(Message::Screen(if zooms {
                Viewing::Zoom(at.wheel_delta.signum(), Some((at.x, at.y)))
            } else {
                Viewing::Wheel(at.x, at.y, delta)
            }));
            true
        });
        let forward = ctx.forward();
        let pressed = self.viewer.press.is_some();
        let moved = RoutedCallback::new(move |at: PointerEventInfo| {
            if pressed {
                forward.call(Message::Screen(Viewing::Move(at.x, at.y)));
            }
            pressed
        });
        let forward = ctx.forward();
        let press = RoutedCallback::new(move |at: PointerEventInfo| {
            if at.is_left_button_pressed {
                forward.call(Message::Screen(Viewing::Press(at.x, at.y)));
            }
            false
        });
        let stage = Border::new()
            .element_ref(&self.viewer.stage)
            .width(width)
            .height(height)
            .is_tab_stop(self.typing())
            .focus_on_pointer_release(self.typing())
            .automation_name("Phone screen")
            .background(if self.viewer.full.is_some() {
                FULL_SCREEN
            } else {
                CLEAR
            })
            .capture_pointer_on_press(true)
            .pointer_cursor(cursor)
            .automation_id("screen-stage")
            .on_pointer_pressed(press)
            .on_pointer_moved(moved)
            .on_pointer_released(
                ctx.callback(|at: PointerEventInfo| Message::Screen(Viewing::Release(at.x, at.y))),
            )
            .on_pointer_canceled(ctx.message(Message::Screen(Viewing::Cancel)))
            .on_pointer_wheel_changed(wheel)
            .on_got_focus(ctx.callback(|_: FocusEventInfo| Message::Screen(Viewing::Focus(true))))
            .on_lost_focus(ctx.callback(|_: FocusEventInfo| Message::Screen(Viewing::Focus(false))))
            .content(
                Grid::new()
                    .width(width)
                    .height(height)
                    .keyed_children(layers),
            );
        if !self.typing() {
            return stage.into();
        }
        let forward = ctx.forward();
        let key = RoutedCallback::new(move |event: KeyEventInfo| {
            let act = typed_key(&event);
            let known = act.is_some();
            if let Some(act) = act {
                forward.call(Message::Screen(act));
            }
            known
        });
        let forward = ctx.forward();
        let character = RoutedCallback::new(move |event: CharacterEventInfo| {
            forward.call(Message::Screen(Viewing::Character(event.character)));
            true
        });
        stage
            .on_preview_key_down(key)
            .on_character_received(character)
            .into()
    }

    fn screen_bar(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let viewer = &self.viewer;
        let tell = |act| ctx.message(Message::Screen(act));
        let zoomed = viewer.zoom.zoomed();
        let control = self.controlling();
        let step = |glyph, name: &str, hint: &str, enabled, by| -> View {
            parts::icon_button(p, glyph, 34.0, name, enabled)
                .on_click(tell(Viewing::Zoom(by, None)))
                .tooltip(hint)
        };
        let zoom = parts::card(p).corner_radius(4.0).content(
            parts::across(0.0).children((
                step(glyphs::MINUS, "Zoom out", "Zoom out (Ctrl+−)", zoomed, -1),
                parts::bare_button(p, Kind::Bare, true)
                    .width(56.0)
                    .height(34.0)
                    .padding(0.0)
                    .automation_id("screen-fit")
                    .automation_name("Fit to window")
                    .on_click(tell(Viewing::Fit))
                    .content(parts::mono(format!("{}%", viewer.zoom.percent()), p.ink))
                    .tooltip("Fit to window (Ctrl+0)"),
                step(
                    glyphs::PLUS,
                    "Zoom in",
                    "Zoom in (Ctrl++)",
                    !viewer.zoom.at_closest(),
                    1,
                ),
            )),
        );
        let pan = parts::when(self.state.screen.can_control, || {
            let ink = if viewer.pan { p.act } else { p.soft };
            parts::bare_button(p, Kind::Bare, zoomed)
                .background(if viewer.pan { p.sel } else { CLEAR })
                .height(36.0)
                .padding(Thickness::xy(12.0, 0.0))
                .automation_id("screen-pan")
                .automation_name(if viewer.pan {
                    "Pan locally, on"
                } else {
                    "Pan locally, off"
                })
                .on_click(tell(Viewing::Pan))
                .content(parts::across(8.0).children((
                    parts::icon(glyphs::HAND, 16.0, ink),
                    parts::label("Pan", ink),
                )))
                .tooltip(if zoomed {
                    "Drag to move the view without swiping on the phone"
                } else {
                    "Zoom in to pan"
                })
        });
        let hint = if viewer.pan {
            "Drag to move the view. Turn off Pan to control your phone."
        } else if zoomed {
            "Drag to move the view."
        } else {
            "For control, enable Allow screen control and Accessibility on your phone."
        };
        let button = |name: &str, id: &str, control| -> View {
            parts::button(p, Kind::Quiet, name, true)
                .automation_id(id)
                .on_click(tell(Viewing::Send(control)))
                .into()
        };
        let right: View = if control {
            let (words, more) = if !self.state.screen.can_type {
                ("No typing", engine::CANNOT_TYPE)
            } else if viewer.focused {
                (
                    "Typing on",
                    "What you type goes to the text box you clicked on the phone",
                )
            } else {
                ("Click to type", "Click a text box on the phone, then type")
            };
            parts::across(8.0)
                .children((
                    parts::small(words, p.soft)
                        .vertical_alignment(VerticalAlignment::Center)
                        .automation_id("screen-typing")
                        .tooltip(more),
                    button("Back", "screen-back", ScreenControl::Back),
                    button("Home", "screen-home", ScreenControl::Home),
                    button("Recents", "screen-recents", ScreenControl::Recents),
                ))
                .into()
        } else {
            parts::small(hint, p.soft)
                .text_wrapping(TextWrapping::Wrap)
                .text_alignment(TextAlignment::Right)
                .into()
        };
        Border::new()
            .grid_row(2)
            .height(BAR)
            .border_brush(p.line)
            .border_thickness(Thickness::new(0.0, 1.0, 0.0, 0.0))
            .padding(Thickness::xy(self.side(), 0.0))
            .content(
                Grid::new()
                    .columns([GridLength::Auto, GridLength::STAR])
                    .column_spacing(16.0)
                    .children((
                        parts::across(8.0)
                            .vertical_alignment(VerticalAlignment::Center)
                            .children((zoom, pan)),
                        Border::new()
                            .grid_column(1)
                            .horizontal_alignment(HorizontalAlignment::Right)
                            .vertical_alignment(VerticalAlignment::Center)
                            .content(right),
                    )),
            )
            .into()
    }

    fn screen_header(&self, ctx: &ViewContext<Self>, ready: bool) -> View {
        let p = &self.p;
        let viewer = &self.viewer;
        let screen = &self.state.screen;
        let waiting = self.secured() && screen.status == ScreenStatus::WaitingApproval;
        let running = self.live() || waiting;
        let tell = |act| ctx.message(Message::Screen(act));
        let mode = ready.then(|| {
            let (glyph, name) = if self.controlling() {
                (glyphs::POINTER, "Control on")
            } else if viewer.pan {
                (glyphs::HAND, "Pan only")
            } else {
                (glyphs::EYE, "View only")
            };
            let (back, ink) = if self.controlling() {
                (p.blue, p.on_blue)
            } else {
                (p.sel, p.ink)
            };
            parts::middle(
                Border::new()
                    .background(back)
                    .corner_radius(4.0)
                    .padding(Thickness::xy(8.0, 4.0))
                    .automation_id("screen-mode")
                    .content(
                        parts::across(8.0)
                            .children((parts::icon(glyph, 14.0, ink), parts::small(name, ink))),
                    ),
            )
        });
        let meta = match (ready, viewer.showing()) {
            (true, Some((fps, width, height))) => {
                let rate = if fps > 0 {
                    format!("{fps} fps")
                } else {
                    "Live".into()
                };
                format!("{rate} · {width}×{height}")
            }
            _ if waiting => "Waiting for approval".into(),
            _ => String::new(),
        };
        let toggle = |glyph, name: &str, hint: &str, on: bool, act| -> View {
            parts::icon_button(p, glyph, 36.0, name, true)
                .background(if on { p.sel } else { CLEAR })
                .content(parts::icon(glyph, 17.0, if on { p.act } else { p.soft }))
                .on_click(tell(act))
                .tooltip(hint)
        };
        let (glyph, sound, hint) = match screen.sound {
            SoundView::On => (glyphs::VOLUME_UP, "Mute phone sound", "Mute on this PC"),
            SoundView::Muted => (
                glyphs::VOLUME_OFF,
                "Unmute phone sound",
                "Unmute on this PC",
            ),
            SoundView::Off | SoundView::Unavailable => (
                glyphs::VOLUME_OFF,
                "Phone sound is off",
                "Turn on Share phone sound on your phone",
            ),
        };
        let muted = screen.sound == SoundView::Muted;
        let full = viewer.full.is_some();
        self.header_with(
            None,
            glyphs::SCREEN,
            "Screen",
            mode,
            vec![
                parts::mono(meta, p.soft)
                    .vertical_alignment(VerticalAlignment::Center)
                    .automation_id("screen-meta")
                    .into(),
                parts::when(ready, || {
                    parts::across(4.0)
                        .children(parts::shown([
                            (screen.sound != SoundView::Unavailable)
                                .then(|| toggle(glyph, sound, hint, muted, Viewing::Mute)),
                            Some(toggle(
                                glyphs::TACK,
                                "Always on top",
                                "Always on top",
                                viewer.pinned,
                                Viewing::Pin,
                            )),
                            Some(if full {
                                toggle(
                                    glyphs::RESTORE,
                                    "Exit full screen",
                                    "Exit full screen (Esc)",
                                    true,
                                    Viewing::FullScreen(false),
                                )
                            } else {
                                toggle(
                                    glyphs::FULLSCREEN,
                                    "Full screen",
                                    "Full screen (F11)",
                                    false,
                                    Viewing::FullScreen(true),
                                )
                            }),
                        ]))
                        .into()
                }),
                StackPanel::new()
                    .keyed_children([keyed(
                        if running { "stop" } else { "start" },
                        parts::button(
                            p,
                            if running { Kind::Danger } else { Kind::Primary },
                            if running { "Stop" } else { "Start" },
                            running || (self.secured() && screen.available && screen.allowed),
                        )
                        .automation_id("screen-toggle")
                        .on_click(tell(Viewing::Toggle)),
                    )])
                    .into(),
            ],
        )
    }

    pub fn screen(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let ready = self.live() && self.viewer.showing().is_some();
        let size = self.stage(if ready { BAR } else { 0.0 });
        let (title, body) = text::screen(&self.state);
        let empty = parts::when(!ready, || {
            parts::card(p)
                .width(448.0)
                .padding(32.0)
                .horizontal_alignment(HorizontalAlignment::Center)
                .vertical_alignment(VerticalAlignment::Center)
                .content(
                    parts::down(8.0).children((
                        Border::new()
                            .width(48.0)
                            .height(48.0)
                            .corner_radius(8.0)
                            .background(p.sel)
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .content(parts::icon(glyphs::PHONE, 28.0, p.soft)),
                        parts::heading(title, p.ink)
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .automation_heading_level(AutomationHeadingLevel::Level2),
                        parts::text(body, p.soft)
                            .text_alignment(TextAlignment::Center)
                            .automation_live_setting(AutomationLiveSetting::Polite),
                    )),
                )
                .into()
        });
        Grid::new()
            .rows([GridLength::Auto, GridLength::STAR, GridLength::Auto])
            .children((
                self.screen_header(ctx, ready),
                Grid::new()
                    .grid_row(1)
                    .children((self.clip(self.frames(ctx, size)), empty)),
                parts::when(ready, || self.screen_bar(ctx)),
            ))
            .into()
    }
}
