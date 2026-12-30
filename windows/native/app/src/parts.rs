use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

use tether_native_engine::ui::inbox::{initial, tint};
use windows_reactor::*;

use crate::theme::{CLEAR, Palette};

const REGULAR: &str = "ms-appx:///fonts/TetherText.ttf#Tether Text";
const MEDIUM: &str = "ms-appx:///fonts/TetherFirm.ttf#Tether Firm";
const STRONG: &str = "ms-appx:///fonts/TetherStrong.ttf#Tether Strong";
const MONO: &str = "ms-appx:///fonts/TetherMono.ttf#Tether Mono";
const ICONS: &str = "ms-appx:///fonts/TetherIcons.ttf#Tether Icons";

fn written(family: &str, value: impl AsRef<str>, size: f64, line: f64, color: Color) -> TextBlock {
    TextBlock::new()
        .text(value)
        .font_family(family)
        .font_size(size)
        .line_height(line)
        .foreground(color)
}

pub fn text(value: impl AsRef<str>, color: Color) -> TextBlock {
    written(REGULAR, value, 14.0, 20.0, color).text_wrapping(TextWrapping::Wrap)
}

pub fn note(value: impl AsRef<str>, color: Color) -> TextBlock {
    written(REGULAR, value, 13.0, 18.0, color).text_wrapping(TextWrapping::Wrap)
}

pub fn small(value: impl AsRef<str>, color: Color) -> TextBlock {
    written(MEDIUM, value, 12.0, 16.0, color)
}

pub fn strong(value: impl AsRef<str>, color: Color) -> TextBlock {
    written(STRONG, value, 14.0, 20.0, color).text_trimming(TextTrimming::CharacterEllipsis)
}

pub fn label(value: impl AsRef<str>, color: Color) -> TextBlock {
    written(STRONG, value, 13.0, 18.0, color).text_trimming(TextTrimming::CharacterEllipsis)
}

pub fn title(value: impl AsRef<str>, color: Color) -> TextBlock {
    written(STRONG, value, 20.0, 28.0, color)
}

pub fn heading(value: impl AsRef<str>, color: Color) -> TextBlock {
    written(STRONG, value, 16.0, 24.0, color)
}

pub fn mono(value: impl AsRef<str>, color: Color) -> TextBlock {
    written(MONO, value, 12.0, 16.0, color)
}

pub fn icon(glyph: &str, size: f64, color: Color) -> TextBlock {
    written(ICONS, glyph, size, size, color)
        .width(size)
        .height(size)
        .vertical_alignment(VerticalAlignment::Center)
        .horizontal_alignment(HorizontalAlignment::Center)
        .is_hit_test_visible(false)
}

pub fn across(spacing: f64) -> StackPanel {
    StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(spacing)
}

pub fn down(spacing: f64) -> StackPanel {
    StackPanel::new().spacing(spacing)
}

pub fn middle<T: Into<View>>(content: T) -> View {
    Border::new()
        .vertical_alignment(VerticalAlignment::Center)
        .content(content)
        .into()
}

pub fn nothing() -> View {
    Border::new().width(0.0).height(0.0).into()
}

pub fn when(shown: bool, view: impl FnOnce() -> View) -> View {
    if shown { view() } else { nothing() }
}

pub fn shown<const N: usize>(views: [Option<View>; N]) -> Vec<View> {
    views.into_iter().flatten().collect()
}

pub fn card(p: &Palette) -> Border {
    Border::new()
        .background(p.card)
        .border_brush(p.line)
        .border_thickness(1.0)
        .corner_radius(8.0)
}

pub fn pill(value: impl AsRef<str>, back: Color, ink: Color) -> Border {
    Border::new()
        .background(back)
        .corner_radius(4.0)
        .padding(Thickness::xy(8.0, 1.0))
        .content(small(value, ink))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Quiet,
    Danger,
    Bare,
}

fn dressed(p: &Palette, kind: Kind) -> (Color, Color, Color, Color) {
    match kind {
        Kind::Primary => (p.act, faint_over(p.act, p.bg), p.act, p.on_act),
        Kind::Quiet => (p.raised, p.sel, p.line, p.ink),
        Kind::Danger => (
            p.danger,
            faint_over(p.danger, p.on_danger),
            p.line,
            p.on_danger,
        ),
        Kind::Bare => (CLEAR, p.sel, CLEAR, p.soft),
    }
}

fn faint_over(top: Color, under: Color) -> Color {
    let mix = |a: u8, b: u8| ((u16::from(a) * 9 + u16::from(b)) / 10) as u8;
    Color::rgb(
        mix(top.r, under.r),
        mix(top.g, under.g),
        mix(top.b, under.b),
    )
}

pub fn ink(p: &Palette, kind: Kind) -> Color {
    dressed(p, kind).3
}

pub fn bare_button(p: &Palette, kind: Kind, enabled: bool) -> Button {
    let (back, over, edge, _) = dressed(p, kind);
    let mut looks = ResourceOverrides::new()
        .set("ControlCornerRadius", CornerRadius::uniform(4.0))
        .set(
            "ButtonBorderThemeThickness",
            Thickness::uniform(if kind == Kind::Quiet { 1.0 } else { 0.0 }),
        )
        .set("ButtonBackgroundPointerOver", over)
        .set("ButtonBackgroundPressed", over)
        .set("ButtonBackgroundDisabled", back);
    for state in ["", "PointerOver", "Pressed", "Disabled"] {
        looks = looks.set(format!("ButtonBorderBrush{state}"), edge);
    }
    Button::new()
        .background(back)
        .resource_overrides(looks)
        .is_enabled(enabled)
        .opacity(if enabled { 1.0 } else { 0.5 })
        .vertical_alignment(VerticalAlignment::Center)
}

pub fn button(p: &Palette, kind: Kind, caption: &str, enabled: bool) -> Button {
    bare_button(p, kind, enabled)
        .height(36.0)
        .padding(Thickness::xy(16.0, 0.0))
        .content(label(caption, ink(p, kind)))
}

pub fn icon_button(p: &Palette, glyph: &str, size: f64, name: &str, enabled: bool) -> Button {
    bare_button(p, Kind::Bare, enabled)
        .width(size)
        .height(size)
        .padding(0.0)
        .automation_name(name)
        .content(icon(glyph, (size / 2.0).max(16.0), p.soft))
}

pub fn round(size: f64, back: Color, content: impl Into<View>) -> Border {
    Border::new()
        .width(size)
        .height(size)
        .corner_radius(size / 2.0)
        .background(back)
        .content(content)
}

pub fn logo(p: &Palette, app: &str, png: Option<&Arc<[u8]>>, size: f64) -> View {
    if let Some(png) = png {
        return Image::new()
            .source_data(EncodedImage::new(png.clone()))
            .stretch(Stretch::Uniform)
            .width(size)
            .height(size)
            .vertical_alignment(VerticalAlignment::Top)
            .into();
    }
    let (back, ink) = match tint(app) {
        0 | 3 => (p.blue, p.on_blue),
        1 | 4 => (p.orange, p.on_orange),
        _ => (p.sel, p.ink),
    };
    round(
        size,
        back,
        strong(initial(app), ink)
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center),
    )
    .vertical_alignment(VerticalAlignment::Top)
    .into()
}

pub fn centred(p: &Palette, heading_text: &str, body: &str, more: View) -> View {
    down(8.0)
        .max_width(448.0)
        .margin(16.0)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .children((
            heading(heading_text, p.ink)
                .horizontal_alignment(HorizontalAlignment::Center)
                .automation_heading_level(AutomationHeadingLevel::Level2),
            text(body, p.soft)
                .text_alignment(TextAlignment::Center)
                .horizontal_alignment(HorizontalAlignment::Center),
            more,
        ))
        .into()
}

pub trait Placed {
    fn at(self, x: f64, y: f64) -> Self;
}

macro_rules! placed {
    ($($part:ty),*) => {$(
        impl Placed for $part {
            fn at(self, x: f64, y: f64) -> Self {
                self.horizontal_alignment(HorizontalAlignment::Left)
                    .vertical_alignment(VerticalAlignment::Top)
                    .margin(Thickness::new(x, y, 0.0, 0.0))
            }
        }
    )*};
}

placed!(Image, Ellipse);

pub fn revision<T: Hash>(keys: impl Iterator<Item = T>) -> u64 {
    let mut hasher = DefaultHasher::new();
    keys.for_each(|key| key.hash(&mut hasher));
    hasher.finish()
}
