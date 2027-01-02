use std::{sync::Arc, time::Duration};

use tether_native_engine::{self as engine, ui::text};
use windows_reactor::*;

use crate::{
    glyphs,
    parts::{self, Kind},
    theme::{Palette, WHITE, faint, hex},
    window::{Message, Window},
};

const COVER: f64 = 216.0;
const WIDTH: f64 = 640.0;
const HOLD: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, PartialEq)]
pub enum Playing {
    Open,
    Close,
    Opened,
    Point(bool),
    Move(f64),
    Jump,
    Tick,
}

#[derive(Default)]
pub struct Player {
    pub open: bool,
    pointed: bool,
    close: ElementRef<Button>,
    moved: Option<u64>,
    holding: Option<ComponentTimer>,
    ticking: Option<ComponentTimer>,
    opening: Option<ComponentTimer>,
}

impl Window {
    pub fn shows_player(&self) -> bool {
        self.player.open && self.playing().is_some() && self.state.timeline.is_some()
    }

    pub fn play(&mut self, act: Playing, context: &ComponentContext<Self>) {
        let later = |delay, act| Some(context.set_timeout(delay, Message::Player(act)));
        match act {
            Playing::Open => {
                self.player.open = true;
                self.player.pointed = false;
                self.pane_open_over = false;
                self.player.opening = later(Duration::from_millis(50), Playing::Opened);
            }
            Playing::Opened => {
                self.player.opening = None;
                let _ = self.player.close.request_focus();
            }
            Playing::Close => self.player.open = false,
            Playing::Point(pointed) => self.player.pointed = pointed,
            Playing::Move(seconds) => {
                self.player.moved = Some(seconds.max(0.0).round() as u64 * 1000);
                self.player.holding = later(HOLD, Playing::Jump);
            }
            Playing::Jump => {
                self.player.holding = None;
                if let Some(position) = self.player.moved.take() {
                    let done = engine::seek(self.app(), position);
                    self.run(done);
                }
            }
            Playing::Tick => {}
        }
        self.keep_time(context);
    }

    pub fn keep_time(&mut self, context: &ComponentContext<Self>) {
        if !self.shows_player() {
            self.player.open = false;
            self.player.moved = None;
            self.player.holding = None;
        }
        let timeline = self.state.timeline.as_ref();
        self.player.ticking = timeline
            .filter(|_| self.player.open)
            .and_then(|timeline| timeline.playhead?.next_second())
            .map(|wait| context.set_timeout(wait, Message::Player(Playing::Tick)));
    }

    pub fn art(&self, ctx: &ViewContext<Self>, picture: View) -> View {
        let p = &self.p;
        let picture = framed(p, picture, 40.0, 4.0);
        if self.state.timeline.is_none() {
            return picture.into();
        }
        let pointed = Border::new()
            .corner_radius(4.0)
            .background(faint(hex(0), 0x8c))
            .opacity(if self.player.pointed { 1.0 } else { 0.0 })
            .is_hit_test_visible(false)
            .content(parts::icon(glyphs::FULLSCREEN, 16.0, WHITE));
        let button = parts::plain_button(Kind::Subtle, true)
            .width(40.0)
            .height(40.0)
            .padding(0.0)
            .automation_name("Open player")
            .on_click(ctx.message(Message::Player(Playing::Open)))
            .content(picture)
            .tooltip("Show a bigger player");
        Border::new()
            .on_pointer_entered(ctx.callback(|_| Message::Player(Playing::Point(true))))
            .on_pointer_exited(ctx.callback(|_| Message::Player(Playing::Point(false))))
            .content(Grid::new().children((button, pointed)))
            .into()
    }

    pub fn big_player(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let close = parts::icon_button(glyphs::CLOSE, "Close player", true)
            .element_ref(&self.player.close)
            .on_click(ctx.message(Message::Player(Playing::Close)))
            .tooltip("Close");
        let (title, below) = self.about_track().unwrap_or_default();
        let words = parts::down(0.0)
            .margin(Thickness::new(0.0, 0.0, 32.0, 0.0))
            .children((
                parts::subtitle(&title, p.ink)
                    .max_lines(2)
                    .text_wrapping(TextWrapping::Wrap)
                    .text_trimming(TextTrimming::CharacterEllipsis),
                parts::text(&below, p.soft)
                    .max_lines(1)
                    .text_trimming(TextTrimming::CharacterEllipsis),
            ));
        let controls = parts::down(8.0)
            .grid_row(1)
            .vertical_alignment(VerticalAlignment::Bottom)
            .children(parts::shown([
                self.position(ctx),
                self.transport(ctx, Kind::Accent),
                self.volume(ctx),
            ]));
        let card = Border::new()
            .max_width(WIDTH)
            .margin(16.0)
            .padding(24.0)
            .vertical_alignment(VerticalAlignment::Center)
            .background(p.dialog)
            .border_brush(p.divider)
            .border_thickness(1.0)
            .corner_radius(8.0)
            .automation_name("Media player")
            .content(
                Grid::new().children((
                    Grid::new()
                        .columns([GridLength::Auto, GridLength::STAR])
                        .column_spacing(24.0)
                        .children((
                            framed(p, self.cover(), COVER, 8.0)
                                .vertical_alignment(VerticalAlignment::Top),
                            Grid::new()
                                .grid_column(1)
                                .min_height(COVER)
                                .rows([GridLength::Auto, GridLength::STAR])
                                .row_spacing(16.0)
                                .children((words, controls)),
                        )),
                    Border::new()
                        .margin(Thickness::new(0.0, -16.0, -16.0, 0.0))
                        .horizontal_alignment(HorizontalAlignment::Right)
                        .vertical_alignment(VerticalAlignment::Top)
                        .content(close),
                )),
            );
        Grid::new()
            .children((
                Border::new()
                    .background(faint(hex(0), if p.dark { 0x80 } else { 0x4d }))
                    .on_pointer_pressed(
                        ctx.callback(|_: PointerEventInfo| Message::Player(Playing::Close)),
                    ),
                card,
            ))
            .into()
    }

    fn cover(&self) -> View {
        let sharp = self.state.timeline.as_ref().and_then(|t| t.cover.clone());
        let small = || {
            let media = self.playing()?;
            text::artwork(media.artwork.as_deref()).map(Arc::from)
        };
        picture(&self.p, sharp.or_else(small), 64.0)
    }

    fn position(&self, ctx: &ViewContext<Self>) -> Option<View> {
        let p = &self.p;
        let now = self.state.timeline.as_ref()?.playhead?.now();
        let Some(end) = now.duration else {
            return now.live.then(|| {
                parts::caption("Live stream", p.soft)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .into()
            });
        };
        let shown = self.player.moved.unwrap_or(now.position).min(end);
        let (at, last) = ((shown / 1000) as f64, (end / 1000) as f64);
        let name = "Position in the track";
        let words = format!("{} of {}", text::playhead(shown), text::playhead(end));
        let bar: View = if now.can_seek {
            Slider::new()
                .maximum(last)
                .value(at)
                .automation_name(name)
                .automation_help_text(words)
                .on_value_changed(ctx.callback(|at| Message::Player(Playing::Move(at))))
                .into()
        } else {
            ProgressBar::new()
                .maximum(last)
                .value(at)
                .margin(Thickness::xy(0.0, 14.0))
                .automation_name(name)
                .automation_help_text(words)
                .into()
        };
        let times = Grid::new().children((
            parts::caption(text::playhead(shown), p.soft).automation_id("player-position"),
            parts::caption(text::playhead(end), p.soft)
                .horizontal_alignment(HorizontalAlignment::Right),
        ));
        Some(parts::down(0.0).children((bar, times)).into())
    }
}

pub fn picture(p: &Palette, data: Option<Arc<[u8]>>, symbol: f64) -> View {
    match data {
        Some(data) => Image::new()
            .source_data(EncodedImage::new(data))
            .stretch(Stretch::UniformToFill)
            .into(),
        None => parts::icon(glyphs::MUSIC, symbol, p.on_blue).into(),
    }
}

fn framed(p: &Palette, picture: View, side: f64, corner: f64) -> Border {
    Border::new()
        .width(side)
        .height(side)
        .corner_radius(corner)
        .background(p.blue)
        .content(picture)
}
