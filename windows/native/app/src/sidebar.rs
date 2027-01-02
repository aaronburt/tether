use std::sync::Arc;

use tether_core::{MediaAction, MediaState, PhoneNetwork, PhoneStatus, PowerState};
use tether_native_engine::{LOUDEST, SoundView, ui::text};
use windows_reactor::*;

use crate::{
    glyphs,
    parts::{self, Kind},
    screen::Viewing,
    theme::{self, CLEAR, WHITE, hex},
    window::{Message, Section, Window, summary},
};

fn luminance(color: u32) -> f64 {
    let part = |shift: u32| {
        let part = f64::from((color >> shift) & 0xff) / 255.0;
        if part <= 0.04045 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
}

pub const PANE: f64 = 280.0;
pub const COMPACT: f64 = 48.0;

impl Window {
    pub fn sidebar_width(&self) -> f64 {
        if self.pane_inline() { PANE } else { COMPACT }
    }

    pub fn sidebar(&self, ctx: &ViewContext<Self>) -> View {
        if self.pane_over() {
            return Border::new().width(COMPACT).into();
        }
        self.pane(ctx, self.pane_inline())
    }

    pub fn sidebar_over(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        Grid::new()
            .children((
                Border::new()
                    .background(CLEAR)
                    .on_pointer_pressed(ctx.callback(|_: PointerEventInfo| Message::ToggleSidebar)),
                parts::flyout(p)
                    .corner_radius(CornerRadius::new(0.0, 8.0, 8.0, 0.0))
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .content(self.pane(ctx, true)),
            ))
            .into()
    }

    fn pane(&self, ctx: &ViewContext<Self>, open: bool) -> View {
        Grid::new()
            .width(if open { PANE } else { COMPACT })
            .rows([GridLength::Auto, GridLength::STAR, GridLength::Auto])
            .automation_name("Sections")
            .children((
                self.phone(ctx, open),
                ScrollViewer::new()
                    .grid_row(1)
                    .content(self.places(ctx, open)),
                StackPanel::new().grid_row(2).children((
                    self.player(ctx, open),
                    parts::divider(&self.p).margin(Thickness::new(0.0, 0.0, 0.0, 2.0)),
                    self.privacy(ctx, open),
                    self.place(
                        ctx,
                        Section::Settings,
                        (glyphs::GEAR, "Settings"),
                        None,
                        "nav-settings",
                        open,
                    ),
                    Border::new().height(4.0),
                )),
            ))
            .into()
    }

    fn avatar(&self) -> View {
        let p = &self.p;
        let state = &self.state;
        let colors = &state.colors;
        let middle = colors.get(colors.len() / 2).copied();
        let ink = match middle.map(luminance) {
            None => p.on_act,
            Some(light) if light > 0.18 => hex(0x17212b),
            Some(_) => WHITE,
        };
        let dot = match state.link {
            "secured" => p.success,
            "waiting" | "connecting" => theme::WAITING,
            _ => theme::APART,
        };
        let face = Border::new()
            .width(40.0)
            .height(40.0)
            .corner_radius(20.0)
            .content(parts::icon(glyphs::PHONE, 20.0, ink));
        Grid::new()
            .width(40.0)
            .height(40.0)
            .children((
                match middle {
                    Some(color) => face.background(hex(color)),
                    None => face.background(ThemeBrush::Accent),
                },
                Border::new()
                    .width(14.0)
                    .height(14.0)
                    .corner_radius(7.0)
                    .background(dot)
                    .border_brush(p.bg)
                    .border_thickness(2.0)
                    .horizontal_alignment(HorizontalAlignment::Right)
                    .vertical_alignment(VerticalAlignment::Bottom),
            ))
            .into()
    }

    fn phone(&self, ctx: &ViewContext<Self>, open: bool) -> View {
        let p = &self.p;
        let state = &self.state;
        let phone = state.phone_status.as_ref().filter(|_| self.secured());
        let mut words = Vec::new();
        if open {
            let name = phone.map_or_else(|| text::status(state.link), |phone| phone.name.as_str());
            let detail = if self.secured() {
                text::status(state.link).into()
            } else {
                text::detail(state)
            };
            words.extend([
                keyed(
                    "name",
                    parts::strong(name, p.ink)
                        .automation_id("phone")
                        .automation_live_setting(AutomationLiveSetting::Polite),
                ),
                keyed(
                    "detail",
                    parts::caption(detail, p.soft)
                        .text_wrapping(TextWrapping::Wrap)
                        .max_lines(2)
                        .text_trimming(TextTrimming::CharacterEllipsis),
                ),
            ]);
            if let Some(phone) = phone {
                words.push(keyed("readings", self.readings(phone)));
            }
        }
        let content = Grid::new()
            .columns([GridLength::Auto, GridLength::STAR])
            .column_spacing(12.0)
            .margin(if open {
                Thickness::xy(8.0, 8.0)
            } else {
                Thickness::xy(0.0, 4.0)
            })
            .is_hit_test_visible(false)
            .children((
                self.avatar(),
                StackPanel::new()
                    .grid_column(1)
                    .vertical_alignment(VerticalAlignment::Center)
                    .keyed_children(words),
            ));
        Grid::new()
            .margin(Thickness::new(4.0, 4.0, 4.0, 8.0))
            .children((
                parts::plain_button(Kind::Subtle, true)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .vertical_alignment(VerticalAlignment::Stretch)
                    .automation_id("avatar")
                    .automation_name("Open settings")
                    .automation_help_text(summary(state))
                    .on_click(ctx.message(Message::ToggleSettings))
                    .tooltip(summary(state)),
                content,
            ))
            .into()
    }

    fn readings(&self, phone: &PhoneStatus) -> View {
        let p = &self.p;
        let low = phone.battery.is_some_and(|level| level <= 20);
        let charging = matches!(phone.power, PowerState::Charging | PowerState::Full);
        let ink = match (charging, low) {
            (true, _) => p.success,
            (_, true) => p.warning,
            _ => p.soft,
        };
        let level = phone
            .battery
            .map_or_else(|| "—".into(), |level| format!("{level}%"));
        let glyph = match phone.network {
            PhoneNetwork::Wifi => glyphs::WIFI,
            PhoneNetwork::Mobile => glyphs::MOBILE,
            _ => glyphs::NETWORK,
        };
        parts::across(4.0)
            .margin(Thickness::new(0.0, 4.0, 0.0, 0.0))
            .children((
                self.cell(ink, f64::from(phone.battery.unwrap_or(0))),
                parts::caption(level, if low { p.warning } else { p.soft })
                    .automation_id("battery"),
                parts::caption(
                    match phone.power {
                        PowerState::OnBattery | PowerState::Unknown => String::new(),
                        power => text::power(power).to_lowercase(),
                    },
                    p.soft,
                ),
                Border::new().width(4.0),
                parts::icon(glyph, 12.0, p.soft),
                parts::caption(text::network(phone.network), p.soft),
            ))
            .into()
    }

    fn cell(&self, ink: Color, share: f64) -> View {
        Grid::new()
            .width(21.0)
            .height(14.0)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                Border::new()
                    .width(18.0)
                    .height(11.0)
                    .corner_radius(2.5)
                    .border_brush(ink)
                    .border_thickness(1.4)
                    .horizontal_alignment(HorizontalAlignment::Left),
                Rectangle::new()
                    .width(13.0 * share / 100.0)
                    .height(6.0)
                    .fill(ink)
                    .margin(Thickness::new(2.5, 0.0, 0.0, 0.0))
                    .horizontal_alignment(HorizontalAlignment::Left),
                Rectangle::new()
                    .width(1.5)
                    .height(4.0)
                    .fill(ink)
                    .horizontal_alignment(HorizontalAlignment::Right),
            ))
            .into()
    }

    fn places(&self, ctx: &ViewContext<Self>, open: bool) -> View {
        let pairing = self.state.qr.is_some();
        let badges = self.badges;
        let live = self.state.screen.status == tether_core::ScreenStatus::Live;
        let count = |count: usize| (count > 0).then(|| count.to_string());
        let home = if pairing {
            (glyphs::PHONE, "Pair your phone")
        } else {
            (glyphs::BELL, "Notifications")
        };
        let mut places = vec![(Section::Home, home, count(badges.unread), "nav-home")];
        if !pairing {
            places.extend([
                (
                    Section::Calls,
                    (glyphs::CALL, "Calls"),
                    count(badges.missed),
                    "nav-calls",
                ),
                (Section::Find, (glyphs::PIN, "Find phone"), None, "nav-find"),
                (
                    Section::Screen,
                    (glyphs::SCREEN, "Screen"),
                    live.then(|| "Live".into()),
                    "nav-screen",
                ),
                (
                    Section::Shared,
                    (glyphs::SHARE, "Links, text and files"),
                    count(badges.shared),
                    "nav-shared",
                ),
                (
                    Section::Photos,
                    (glyphs::PHOTOS, "Photos"),
                    None,
                    "nav-photos",
                ),
            ]);
        }
        StackPanel::new()
            .keyed_children(places.into_iter().map(|(section, look, badge, id)| {
                keyed(id, self.place(ctx, section, look, badge, id, open))
            }))
            .into()
    }

    fn place(
        &self,
        ctx: &ViewContext<Self>,
        section: Section,
        (glyph, name): (&str, &str),
        badge: Option<String>,
        id: &str,
        open: bool,
    ) -> View {
        let current = self.section() == section;
        let end = badge.map_or_else(parts::nothing, |badge| {
            if open {
                self.badge(&badge).into()
            } else {
                if badge.parse::<usize>().is_ok() {
                    self.badge(&badge)
                } else {
                    Border::new()
                        .width(8.0)
                        .height(8.0)
                        .corner_radius(4.0)
                        .background(ThemeBrush::Accent)
                }
                .horizontal_alignment(HorizontalAlignment::Right)
                .vertical_alignment(VerticalAlignment::Top)
                .margin(2.0)
                .into()
            }
        });
        let button = self
            .sidebar_row(
                name,
                parts::icon(glyph, 16.0, self.p.ink),
                end,
                (current, current),
                open,
            )
            .automation_id(id)
            .automation_name(name)
            .on_click(ctx.message(Message::Go(section)));
        if open {
            button.into()
        } else {
            button.tooltip(name)
        }
    }

    fn privacy(&self, ctx: &ViewContext<Self>, open: bool) -> View {
        let on = self.private();
        let (name, hint) = if on {
            (
                "Privacy mode is on",
                "Show message previews, caller details and media",
            )
        } else {
            (
                "Privacy mode",
                "Hide message previews, caller details and media",
            )
        };
        let icon = if on {
            parts::icon(glyphs::PRIVACY, 16.0, ThemeBrush::Accent)
        } else {
            parts::icon(glyphs::PRIVACY, 16.0, self.p.ink)
        };
        let end = parts::when(on && open, || parts::caption("On", self.p.ink).into());
        self.sidebar_row("Privacy mode", icon, end, (false, on), open)
            .automation_id("privacy")
            .automation_name(name)
            .on_click(ctx.message(Message::TogglePrivacy))
            .tooltip(if open {
                hint.to_owned()
            } else {
                format!("{name}. {hint}")
            })
    }

    fn sidebar_row(
        &self,
        name: &str,
        icon: FontIcon,
        end: View,
        (current, filled): (bool, bool),
        open: bool,
    ) -> Button {
        let p = &self.p;
        let bar = Rectangle::new()
            .width(3.0)
            .height(16.0)
            .radius_x(1.5)
            .radius_y(1.5)
            .fill(ThemeBrush::Accent)
            .opacity(if current { 1.0 } else { 0.0 })
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Center)
            .is_hit_test_visible(false);
        let content: View = if open {
            Grid::new()
                .columns([
                    GridLength::Pixel(40.0),
                    GridLength::STAR,
                    GridLength::Auto,
                    GridLength::Pixel(12.0),
                ])
                .children((
                    bar,
                    icon,
                    parts::line(name, p.ink)
                        .grid_column(1)
                        .margin(Thickness::new(4.0, 0.0, 8.0, 0.0))
                        .vertical_alignment(VerticalAlignment::Center),
                    Border::new()
                        .grid_column(2)
                        .vertical_alignment(VerticalAlignment::Center)
                        .content(end),
                ))
                .into()
        } else {
            Grid::new().children((bar, icon, end)).into()
        };
        parts::plain_button(Kind::Subtle, true)
            .background(if filled { p.sel } else { CLEAR })
            .height(36.0)
            .margin(Thickness::xy(4.0, 2.0))
            .padding(0.0)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .horizontal_content_alignment(HorizontalAlignment::Stretch)
            .vertical_content_alignment(VerticalAlignment::Stretch)
            .content(content)
    }

    fn badge(&self, value: &str) -> Border {
        Border::new()
            .min_width(16.0)
            .height(16.0)
            .corner_radius(8.0)
            .background(ThemeBrush::Accent)
            .padding(Thickness::xy(4.0, 0.0))
            .content(
                parts::caption(value, self.p.on_act)
                    .font_size(11.0)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center),
            )
    }

    fn player(&self, ctx: &ViewContext<Self>, open: bool) -> View {
        if !open {
            return parts::down(0.0)
                .children((self.mute(ctx, false), self.play_alone(ctx)))
                .into();
        }
        let rows = parts::shown([self.track(), self.transport(ctx), self.volume(ctx)]);
        if rows.is_empty() {
            return parts::nothing();
        }
        parts::card(&self.p)
            .corner_radius(8.0)
            .margin(Thickness::new(8.0, 4.0, 8.0, 8.0))
            .padding(12.0)
            .automation_name("Phone media")
            .content(parts::down(8.0).children(rows))
            .into()
    }

    fn playing(&self) -> Option<&MediaState> {
        self.state
            .media
            .as_ref()
            .filter(|_| self.state.paired && self.secured())
    }

    fn mute(&self, ctx: &ViewContext<Self>, open: bool) -> View {
        let screen = &self.state.screen;
        if !screen.sound_here {
            return parts::nothing();
        }
        let (glyph, name, tip) = if screen.sound == SoundView::Muted {
            (
                glyphs::VOLUME_OFF,
                "Unmute phone sound",
                "Phone sound is muted",
            )
        } else {
            (
                glyphs::VOLUME_UP,
                "Mute phone sound",
                "Phone sound plays here",
            )
        };
        let mute = parts::icon_button(glyph, name, true)
            .on_click(ctx.message(Message::Screen(Viewing::Mute)));
        if open {
            return mute.tooltip("Only on this PC");
        }
        mute.width(40.0)
            .height(36.0)
            .margin(Thickness::xy(4.0, 2.0))
            .tooltip(tip)
    }

    fn control(
        &self,
        ctx: &ViewContext<Self>,
        media: &MediaState,
        (action, glyph, name): (MediaAction, &str, &str),
    ) -> Button {
        parts::icon_button(glyph, name, media.actions.contains(&action))
            .on_click(ctx.message(Message::Media(action)))
    }

    fn play_alone(&self, ctx: &ViewContext<Self>) -> View {
        let Some(media) = self.playing() else {
            return parts::nothing();
        };
        let (_, _, name) = play_or_pause(media);
        self.control(ctx, media, play_or_pause(media))
            .width(40.0)
            .height(36.0)
            .margin(Thickness::xy(4.0, 2.0))
            .tooltip(format!("{name} {}", title(media)))
    }

    fn track(&self) -> Option<View> {
        let p = &self.p;
        let media = self.playing()?;
        let title = title(media);
        let app = if media.title.is_empty() {
            ""
        } else {
            &media.app
        };
        let below = [media.artist.as_str(), app]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let cover: View = match text::artwork(media.artwork.as_deref()) {
            Some(png) => Image::new()
                .source_data(EncodedImage::new(Arc::<[u8]>::from(png)))
                .stretch(Stretch::UniformToFill)
                .into(),
            None => parts::icon(glyphs::MUSIC, 16.0, p.on_blue).into(),
        };
        let about = Grid::new()
            .columns([GridLength::Auto, GridLength::STAR])
            .column_spacing(12.0)
            .children((
                Border::new()
                    .width(40.0)
                    .height(40.0)
                    .corner_radius(4.0)
                    .background(p.blue)
                    .content(cover),
                parts::down(0.0)
                    .grid_column(1)
                    .vertical_alignment(VerticalAlignment::Center)
                    .children((
                        parts::strong(title, p.ink),
                        parts::caption(&below, p.soft)
                            .text_trimming(TextTrimming::CharacterEllipsis),
                    )),
            ))
            .tooltip(format!("{title} · {below}"));
        Some(about)
    }

    fn transport(&self, ctx: &ViewContext<Self>) -> Option<View> {
        let media = self.playing()?;
        let (action, glyph, name) = play_or_pause(media);
        let play = parts::plain_button(Kind::Standard, media.actions.contains(&action))
            .width(48.0)
            .height(32.0)
            .padding(0.0)
            .automation_name(name)
            .on_click(ctx.message(Message::Media(action)))
            .content(parts::glyph(glyph, 16.0))
            .tooltip(name);
        let button = |action, glyph, name: &str| {
            self.control(ctx, media, (action, glyph, name))
                .tooltip(name)
        };
        let steps_only = self.state.volume.is_none()
            && !self.state.screen.sound_here
            && media.actions.contains(&MediaAction::VolumeUp);
        let step = |action, glyph, name| steps_only.then(|| button(action, glyph, name));
        let row = parts::across(16.0)
            .horizontal_alignment(HorizontalAlignment::Center)
            .children(parts::shown([
                step(MediaAction::VolumeDown, glyphs::VOLUME_DOWN, "Volume down"),
                Some(button(
                    MediaAction::Previous,
                    glyphs::PREVIOUS,
                    "Previous track",
                )),
                Some(play),
                Some(button(MediaAction::Next, glyphs::SKIP, "Next track")),
                step(MediaAction::VolumeUp, glyphs::VOLUME_UP, "Volume up"),
            ]));
        Some(row.into())
    }

    pub fn volume(&self, ctx: &ViewContext<Self>) -> Option<View> {
        let p = &self.p;
        let screen = &self.state.screen;
        if screen.sound_here {
            let muted = screen.sound == SoundView::Muted;
            let caption = if muted {
                "Phone sound is muted"
            } else {
                "Phone sound plays here"
            };
            let slider = Slider::new()
                .maximum(f64::from(LOUDEST))
                .value(f64::from(screen.sound_volume))
                .opacity(if muted { 0.5 } else { 1.0 })
                .automation_name("Volume on this PC")
                .on_value_changed(ctx.callback(Message::SoundVolume));
            let row = parts::down(0.0).children((
                parts::caption(caption, p.soft),
                beside(self.mute(ctx, true), slider),
            ));
            return Some(row.into());
        }
        let volume = self.state.volume.filter(|_| self.playing().is_some())?;
        let symbol = Border::new().width(32.0).height(32.0).content(parts::icon(
            glyphs::VOLUME_UP,
            16.0,
            p.soft,
        ));
        let slider = Slider::new()
            .maximum(f64::from(volume.max))
            .value(f64::from(volume.level))
            .automation_name("Phone volume")
            .on_value_changed(ctx.callback(Message::PhoneVolume));
        Some(beside(symbol.into(), slider))
    }
}

fn beside(symbol: View, slider: Slider) -> View {
    Grid::new()
        .columns([GridLength::Auto, GridLength::STAR])
        .column_spacing(8.0)
        .children((
            Border::new().content(symbol),
            slider
                .grid_column(1)
                .vertical_alignment(VerticalAlignment::Center),
        ))
        .into()
}

fn title(media: &MediaState) -> &str {
    if media.title.is_empty() {
        &media.app
    } else {
        &media.title
    }
}

fn play_or_pause(media: &MediaState) -> (MediaAction, &'static str, &'static str) {
    if media.playing {
        (MediaAction::Pause, glyphs::PAUSE, "Pause")
    } else {
        (MediaAction::Play, glyphs::PLAY, "Play")
    }
}
