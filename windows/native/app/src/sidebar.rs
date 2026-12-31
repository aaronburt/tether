use std::sync::Arc;

use tether_core::{MediaAction, PhoneNetwork, PowerState};
use tether_native_engine::ui::text;
use windows_reactor::*;

use crate::{
    glyphs,
    parts::{self, Kind},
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

impl Window {
    pub fn sidebar_width(&self) -> f64 {
        match (self.session.layout.borrow().collapsed, self.narrow()) {
            (true, _) => 61.0,
            (_, true) => 216.0,
            _ => 256.0,
        }
    }

    pub fn sidebar(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let collapsed = self.session.layout.borrow().collapsed;
        let gap = match (collapsed, self.short()) {
            (_, true) => 8.0,
            (true, _) => 12.0,
            _ => 16.0,
        };
        let width = self.sidebar_width();
        let edge = if collapsed { 8.0 } else { 16.0 };
        let (top, bottom) = if self.short() {
            (12.0, 8.0)
        } else {
            (16.0, 16.0)
        };
        Border::new()
            .width(width)
            .background(p.bg)
            .border_brush(p.line)
            .border_thickness(Thickness::new(0.0, 0.0, 1.0, 0.0))
            .padding(Thickness::new(edge, top, edge, bottom))
            .automation_name("Sections")
            .content(
                Grid::new()
                    .rows([GridLength::Auto, GridLength::STAR, GridLength::Auto])
                    .row_spacing(gap)
                    .children((
                        self.phone(ctx, collapsed, gap),
                        ScrollViewer::new()
                            .grid_row(1)
                            .content(self.places(ctx, collapsed)),
                        parts::down(gap - 4.0)
                            .grid_row(2)
                            .children((self.media(ctx, collapsed), self.tools(ctx, collapsed))),
                    )),
            )
            .into()
    }

    fn avatar(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let state = &self.state;
        let colors = &state.colors;
        let middle = colors.get(colors.len() / 2).copied();
        let back = middle.map_or(p.act, hex);
        let ink = match middle.map(luminance) {
            None => p.on_act,
            Some(light) if light > 0.18 => hex(0x17212b),
            Some(_) => WHITE,
        };
        let dot = match state.link {
            "secured" => theme::SUCCESS,
            "waiting" | "connecting" => theme::WAITING,
            _ => theme::APART,
        };
        let current = self.section() == Section::Settings;
        let looks = ["", "PointerOver", "Pressed"].into_iter().fold(
            ResourceOverrides::new()
                .set("ControlCornerRadius", CornerRadius::uniform(20.0))
                .set("ButtonBorderThemeThickness", Thickness::uniform(0.0)),
            |looks, state| {
                looks
                    .set(format!("ButtonBackground{state}"), back)
                    .set(format!("ButtonBorderBrush{state}"), CLEAR)
            },
        );
        Grid::new()
            .width(44.0)
            .height(44.0)
            .margin(Thickness::uniform(-2.0))
            .children((
                Ellipse::new()
                    .stroke(if current { p.act } else { CLEAR })
                    .stroke_thickness(2.0),
                Button::new()
                    .width(if current { 36.0 } else { 40.0 })
                    .height(if current { 36.0 } else { 40.0 })
                    .padding(0.0)
                    .background(back)
                    .resource_overrides(looks)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center)
                    .automation_name("Settings")
                    .automation_id("avatar")
                    .automation_help_text(summary(state))
                    .on_click(ctx.message(Message::ToggleSettings))
                    .content(parts::icon(glyphs::PHONE, 18.0, ink))
                    .tooltip(summary(state)),
                Border::new()
                    .width(12.0)
                    .height(12.0)
                    .corner_radius(6.0)
                    .background(dot)
                    .border_brush(p.bg)
                    .border_thickness(2.0)
                    .is_hit_test_visible(false)
                    .horizontal_alignment(HorizontalAlignment::Right)
                    .vertical_alignment(VerticalAlignment::Bottom),
            ))
            .into()
    }

    fn phone(&self, ctx: &ViewContext<Self>, collapsed: bool, gap: f64) -> View {
        let p = &self.p;
        let state = &self.state;
        let phone = state.phone_status.as_ref().filter(|_| self.secured());
        let battery = phone.map(|phone| {
            let low = phone.battery.is_some_and(|level| level <= 20);
            let charging = matches!(phone.power, PowerState::Charging | PowerState::Full);
            let ink = match (charging, low) {
                (true, _) => p.charging,
                (_, true) => p.warning,
                _ => p.soft,
            };
            let level = phone
                .battery
                .map_or_else(|| "—".into(), |level| format!("{level}%"));
            (ink, level, low, f64::from(phone.battery.unwrap_or(0)))
        });
        let mut rows = Vec::new();
        if collapsed {
            rows.push(keyed(
                "avatar",
                Border::new()
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .content(self.avatar(ctx)),
            ));
            if let Some((_, level, low, _)) = &battery {
                rows.push(keyed(
                    "level",
                    parts::mono(level, if *low { p.warning } else { p.ink })
                        .horizontal_alignment(HorizontalAlignment::Center),
                ));
            }
        } else {
            let name = phone.map_or_else(|| text::status(state.link), |phone| phone.name.as_str());
            let detail = if phone.is_some() {
                "Connected · Encrypted".into()
            } else {
                text::detail(state)
            };
            rows.push(keyed(
                "phone",
                Grid::new()
                    .columns([GridLength::Auto, GridLength::STAR])
                    .column_spacing(gap.min(12.0))
                    .children((
                        self.avatar(ctx),
                        parts::down(0.0)
                            .grid_column(1)
                            .vertical_alignment(VerticalAlignment::Center)
                            .children((
                                parts::strong(name, p.ink)
                                    .automation_id("phone")
                                    .automation_live_setting(AutomationLiveSetting::Polite),
                                parts::small(detail, p.soft)
                                    .text_wrapping(TextWrapping::Wrap)
                                    .text_trimming(TextTrimming::CharacterEllipsis),
                            )),
                    )),
            ));
            if let Some((phone, (ink, level, low, share))) = phone.zip(battery) {
                let glyph = match phone.network {
                    PhoneNetwork::Wifi => glyphs::WIFI,
                    PhoneNetwork::Mobile => glyphs::MOBILE,
                    _ => glyphs::NETWORK,
                };
                rows.push(keyed(
                    "readings",
                    Border::new()
                        .background(p.card)
                        .border_brush(p.line)
                        .border_thickness(1.0)
                        .corner_radius(4.0)
                        .padding(Thickness::xy(8.0, 4.0))
                        .content(
                            Grid::new()
                                .columns([GridLength::Auto, GridLength::STAR])
                                .column_spacing(8.0)
                                .children((
                                    parts::across(4.0).children((
                                        self.cell(ink, share),
                                        parts::mono(level, if low { p.warning } else { p.ink })
                                            .automation_id("battery"),
                                        parts::small(text::power(phone.power), p.soft),
                                    )),
                                    parts::across(4.0)
                                        .grid_column(1)
                                        .horizontal_alignment(HorizontalAlignment::Right)
                                        .children((
                                            parts::icon(glyph, 15.0, p.soft),
                                            parts::small(text::network(phone.network), p.soft),
                                        )),
                                )),
                        ),
                ));
            }
        }
        Border::new()
            .border_brush(p.line)
            .border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0))
            .padding(Thickness::new(0.0, 0.0, 0.0, gap))
            .content(
                StackPanel::new()
                    .spacing(if collapsed { 4.0 } else { gap.min(12.0) })
                    .keyed_children(rows),
            )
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

    fn places(&self, ctx: &ViewContext<Self>, collapsed: bool) -> View {
        let pairing = self.state.qr.is_some();
        let badges = self.badges;
        let live = self.state.screen.status == tether_core::ScreenStatus::Live;
        let count = |count: usize| (count > 0).then(|| count.to_string());
        let home = if pairing {
            (glyphs::PHONE, glyphs::PHONE_FILL, "Pair your phone")
        } else {
            (glyphs::BELL, glyphs::BELL_FILL, "Notifications")
        };
        let mut places = vec![(Section::Home, home, count(badges.unread), "nav-home")];
        if !pairing {
            places.extend([
                (
                    Section::Calls,
                    (glyphs::CALL, glyphs::CALL_FILL, "Calls"),
                    count(badges.missed),
                    "nav-calls",
                ),
                (
                    Section::Find,
                    (glyphs::PIN, glyphs::PIN_FILL, "Find phone"),
                    None,
                    "nav-find",
                ),
                (
                    Section::Screen,
                    (glyphs::SCREEN, glyphs::SCREEN_FILL, "Screen"),
                    live.then(|| "Live".into()),
                    "nav-screen",
                ),
                (
                    Section::Shared,
                    (glyphs::SHARE, glyphs::SHARE_FILL, "Links, text and files"),
                    count(badges.shared),
                    "nav-shared",
                ),
                (
                    Section::Photos,
                    (glyphs::PHOTOS, glyphs::PHOTOS_FILL, "Photos"),
                    None,
                    "nav-photos",
                ),
            ]);
        }
        StackPanel::new()
            .spacing(if self.short() { 2.0 } else { 4.0 })
            .keyed_children(places.into_iter().map(|(section, look, badge, id)| {
                keyed(id, self.place(ctx, section, look, badge, id, collapsed))
            }))
            .into()
    }

    fn place(
        &self,
        ctx: &ViewContext<Self>,
        section: Section,
        (outline, filled, name): (&str, &str, &str),
        badge: Option<String>,
        id: &str,
        collapsed: bool,
    ) -> View {
        let p = &self.p;
        let current = self.section() == section;
        let glyph = if current {
            parts::icon(filled, 20.0, p.act)
        } else {
            parts::icon(outline, 20.0, p.soft)
        };
        let bar = Rectangle::new()
            .width(4.0)
            .height(16.0)
            .radius_x(2.0)
            .radius_y(2.0)
            .fill(if current { p.act } else { CLEAR })
            .horizontal_alignment(HorizontalAlignment::Left)
            .is_hit_test_visible(false);
        let content: View = if collapsed {
            Grid::new()
                .children((
                    bar,
                    glyph,
                    badge.as_ref().map_or_else(parts::nothing, |badge| {
                        self.badge(badge, 10.0)
                            .horizontal_alignment(HorizontalAlignment::Right)
                            .vertical_alignment(VerticalAlignment::Top)
                            .into()
                    }),
                ))
                .into()
        } else {
            Grid::new()
                .columns([
                    GridLength::Pixel(12.0),
                    GridLength::Auto,
                    GridLength::STAR,
                    GridLength::Auto,
                    GridLength::Pixel(12.0),
                ])
                .children((
                    bar,
                    glyph.grid_column(1),
                    parts::label(name, if current { p.ink } else { p.soft })
                        .grid_column(2)
                        .margin(Thickness::xy(12.0, 0.0))
                        .vertical_alignment(VerticalAlignment::Center),
                    badge.as_ref().map_or_else(parts::nothing, |badge| {
                        self.badge(badge, 12.0)
                            .grid_column(3)
                            .vertical_alignment(VerticalAlignment::Center)
                            .into()
                    }),
                ))
                .into()
        };
        let height = if self.short() { 32.0 } else { 36.0 };
        let button = parts::bare_button(p, Kind::Bare, true)
            .background(if current { p.sel } else { CLEAR })
            .height(height)
            .padding(0.0)
            .horizontal_content_alignment(HorizontalAlignment::Stretch)
            .vertical_content_alignment(VerticalAlignment::Stretch)
            .automation_id(id)
            .automation_name(name)
            .on_click(ctx.message(Message::Go(section)))
            .content(content);
        if collapsed {
            button.width(40.0).tooltip(name)
        } else {
            button
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .into()
        }
    }

    fn badge(&self, value: &str, size: f64) -> Border {
        let p = &self.p;
        Border::new()
            .min_width(size + 8.0)
            .corner_radius(size / 2.0 + 4.0)
            .background(p.act)
            .padding(Thickness::xy(size / 2.0, (size - 10.0) / 2.0 + 1.0))
            .content(
                parts::small(value, p.on_act)
                    .font_size(size)
                    .horizontal_alignment(HorizontalAlignment::Center),
            )
    }

    fn media(&self, ctx: &ViewContext<Self>, collapsed: bool) -> View {
        let p = &self.p;
        let Some(media) = self
            .state
            .media
            .as_ref()
            .filter(|_| self.state.paired && self.secured())
        else {
            return parts::nothing();
        };
        let title = if media.title.is_empty() {
            &media.app
        } else {
            &media.title
        };
        let below = [
            media.artist.as_str(),
            if media.title.is_empty() {
                ""
            } else {
                &media.app
            },
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        let control = |action, glyph, name: &str| -> View {
            parts::icon_button(p, glyph, 32.0, name, media.actions.contains(&action))
                .on_click(ctx.message(Message::Media(action)))
                .content(parts::icon(glyph, 18.0, p.soft))
                .tooltip(name)
        };
        let (action, glyph, name) = if media.playing {
            (MediaAction::Pause, glyphs::PAUSE, "Pause")
        } else {
            (MediaAction::Play, glyphs::PLAY, "Play")
        };
        let size = if self.short() { 32.0 } else { 36.0 };
        let play = parts::bare_button(p, Kind::Primary, media.actions.contains(&action))
            .resource_overrides(
                ResourceOverrides::new()
                    .set("ControlCornerRadius", CornerRadius::uniform(size / 2.0))
                    .set("ButtonBorderThemeThickness", Thickness::uniform(0.0))
                    .set("ButtonBackgroundPointerOver", p.act)
                    .set("ButtonBackgroundPressed", p.act)
                    .set("ButtonBackgroundDisabled", p.act),
            )
            .width(size)
            .height(size)
            .padding(0.0)
            .horizontal_alignment(HorizontalAlignment::Center)
            .automation_name(name)
            .on_click(ctx.message(Message::Media(action)))
            .content(parts::icon(glyph, 18.0, p.on_act))
            .tooltip(name);
        if collapsed {
            return play;
        }
        let (cover_size, title_line, below_line) = if self.short() {
            (32.0, 16.0, 16.0)
        } else {
            (40.0, 20.0, 18.0)
        };
        let cover: View = match text::artwork(media.artwork.as_deref()) {
            Some(png) => Image::new()
                .source_data(EncodedImage::new(Arc::<[u8]>::from(png)))
                .stretch(Stretch::UniformToFill)
                .into(),
            None => parts::icon(glyphs::MUSIC, 20.0, p.on_blue).into(),
        };
        parts::card(p)
            .padding(if self.short() { 8.0 } else { 12.0 })
            .automation_name("Phone media")
            .content(
                parts::down(if self.short() { 4.0 } else { 12.0 }).children((
                    Grid::new()
                        .columns([GridLength::Auto, GridLength::STAR])
                        .column_spacing(12.0)
                        .children((
                            Border::new()
                                .width(cover_size)
                                .height(cover_size)
                                .corner_radius(4.0)
                                .background(p.blue)
                                .content(cover),
                            parts::down(0.0)
                                .grid_column(1)
                                .vertical_alignment(VerticalAlignment::Center)
                                .children((
                                    parts::strong(title, p.ink).line_height(title_line),
                                    parts::note(&below, p.soft)
                                        .line_height(below_line)
                                        .text_wrapping(TextWrapping::NoWrap)
                                        .text_trimming(TextTrimming::CharacterEllipsis),
                                )),
                        ))
                        .tooltip(format!("{title} · {below}")),
                    Grid::new()
                        .columns(std::array::from_fn::<_, 9, _>(|column| {
                            if column % 2 == 0 {
                                GridLength::Auto
                            } else {
                                GridLength::STAR
                            }
                        }))
                        .children((
                            control(MediaAction::VolumeDown, glyphs::VOLUME, "Volume down"),
                            Border::new().grid_column(2).content(control(
                                MediaAction::Previous,
                                glyphs::PREVIOUS,
                                "Previous track",
                            )),
                            Border::new().grid_column(4).content(play),
                            Border::new().grid_column(6).content(control(
                                MediaAction::Next,
                                glyphs::SKIP,
                                "Next track",
                            )),
                            Border::new().grid_column(8).content(control(
                                MediaAction::VolumeUp,
                                glyphs::VOLUME_UP,
                                "Volume up",
                            )),
                        )),
                )),
            )
            .into()
    }

    fn tools(&self, ctx: &ViewContext<Self>, collapsed: bool) -> View {
        let p = &self.p;
        let private = self.private();
        let settings = self.section() == Section::Settings;
        let tool = |glyph, on: bool, name: &str, id: &str, message| -> View {
            parts::icon_button(p, glyph, 36.0, name, true)
                .height(if !self.short() {
                    36.0
                } else if collapsed {
                    30.0
                } else {
                    32.0
                })
                .background(if on { p.sel } else { CLEAR })
                .horizontal_alignment(HorizontalAlignment::Center)
                .automation_id(id)
                .on_click(ctx.message(message))
                .content(parts::icon(glyph, 18.0, if on { p.act } else { p.soft }))
                .tooltip(name)
        };
        let buttons = [
            tool(
                glyphs::PRIVACY,
                private,
                if private {
                    "Privacy mode is on. Show message previews, caller details and media"
                } else {
                    "Privacy mode. Hide message previews, caller details and media"
                },
                "privacy",
                Message::TogglePrivacy,
            ),
            tool(
                glyphs::GEAR,
                settings,
                "Settings",
                "nav-settings",
                Message::Go(Section::Settings),
            ),
            tool(
                glyphs::SIDEBAR,
                false,
                if collapsed {
                    "Expand sidebar"
                } else {
                    "Collapse sidebar"
                },
                "collapse",
                Message::ToggleSidebar,
            ),
        ];
        let content: View = if collapsed {
            StackPanel::new().children(buttons).into()
        } else {
            let [privacy, gear, sidebar] = buttons;
            Grid::new()
                .children((
                    Border::new()
                        .horizontal_alignment(HorizontalAlignment::Left)
                        .content(privacy),
                    gear,
                    Border::new()
                        .horizontal_alignment(HorizontalAlignment::Right)
                        .content(sidebar),
                ))
                .into()
        };
        Border::new()
            .border_brush(p.line)
            .border_thickness(Thickness::new(0.0, 1.0, 0.0, 0.0))
            .padding(Thickness::new(
                0.0,
                if self.short() { 4.0 } else { 8.0 },
                0.0,
                0.0,
            ))
            .content(content)
            .into()
    }
}
