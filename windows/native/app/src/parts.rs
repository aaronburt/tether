use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

use tether_native_engine::ui::inbox::{initial, tint};
use windows_reactor::*;

use crate::theme::Palette;

fn written(value: impl AsRef<str>, size: f64, line: f64, color: impl Into<Brush>) -> TextBlock {
    TextBlock::new()
        .text(value)
        .font_size(size)
        .line_height(line)
        .foreground(color)
}

pub fn text(value: impl AsRef<str>, color: Color) -> TextBlock {
    written(value, 14.0, 20.0, color).text_wrapping(TextWrapping::Wrap)
}

pub fn line(value: impl AsRef<str>, color: Color) -> TextBlock {
    written(value, 14.0, 20.0, color).text_trimming(TextTrimming::CharacterEllipsis)
}

pub fn caption(value: impl AsRef<str>, color: impl Into<Brush>) -> TextBlock {
    written(value, 12.0, 16.0, color)
}

pub fn strong(value: impl AsRef<str>, color: Color) -> TextBlock {
    line(value, color).font_weight(FontWeight::SEMI_BOLD)
}

pub fn subtitle(value: impl AsRef<str>, color: Color) -> TextBlock {
    written(value, 20.0, 28.0, color).font_weight(FontWeight::SEMI_BOLD)
}

pub fn title(value: impl AsRef<str>, color: Color) -> TextBlock {
    written(value, 28.0, 36.0, color)
        .font_weight(FontWeight::SEMI_BOLD)
        .text_trimming(TextTrimming::CharacterEllipsis)
}

pub fn section(value: impl AsRef<str>, p: &Palette) -> TextBlock {
    strong(value, p.ink).automation_heading_level(AutomationHeadingLevel::Level2)
}

pub fn glyph(glyph: &str, size: f64) -> FontIcon {
    FontIcon::new()
        .glyph(glyph)
        .font_size(size)
        .vertical_alignment(VerticalAlignment::Center)
        .horizontal_alignment(HorizontalAlignment::Center)
        .is_hit_test_visible(false)
}

pub fn icon(name: &str, size: f64, color: impl Into<Brush>) -> FontIcon {
    glyph(name, size).foreground(color)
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
        .border_brush(p.stroke)
        .border_thickness(1.0)
        .corner_radius(4.0)
}

pub fn flyout(p: &Palette) -> Border {
    Border::new()
        .background(p.flyout)
        .border_brush(p.divider)
        .border_thickness(1.0)
        .corner_radius(8.0)
}

pub fn divider(p: &Palette) -> Border {
    Border::new().height(1.0).background(p.divider)
}

pub fn upright(p: &Palette) -> Border {
    Border::new()
        .width(1.0)
        .height(20.0)
        .margin(Thickness::xy(4.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .background(p.divider)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Accent,
    Standard,
    Subtle,
}

pub fn plain_button(kind: Kind, enabled: bool) -> Button {
    Button::new()
        .style(match kind {
            Kind::Accent => ButtonStyle::Accent,
            Kind::Standard => ButtonStyle::Default,
            Kind::Subtle => ButtonStyle::Subtle,
        })
        .is_enabled(enabled)
        .vertical_alignment(VerticalAlignment::Center)
}

pub fn button(kind: Kind, caption: &str, enabled: bool) -> Button {
    plain_button(kind, enabled)
        .height(32.0)
        .padding(Thickness::xy(12.0, 0.0))
        .content(caption)
}

pub fn labelled_button(kind: Kind, name: &str, caption: &str, enabled: bool) -> Button {
    plain_button(kind, enabled)
        .height(32.0)
        .padding(Thickness::xy(12.0, 0.0))
        .automation_name(caption)
        .content(across(8.0).children((glyph(name, 16.0), words(caption))))
}

pub fn words(value: &str) -> TextBlock {
    TextBlock::new()
        .text(value)
        .vertical_alignment(VerticalAlignment::Center)
}

pub fn icon_button(name: &str, caption: &str, enabled: bool) -> Button {
    plain_button(Kind::Subtle, enabled)
        .width(32.0)
        .height(32.0)
        .padding(0.0)
        .automation_name(caption)
        .content(glyph(name, 16.0))
}

pub fn info_bar(
    p: &Palette,
    back: Color,
    (name, ink): (&str, Brush),
    words: impl Into<View>,
    actions: Vec<View>,
) -> View {
    Border::new()
        .min_height(48.0)
        .background(back)
        .border_brush(p.stroke)
        .border_thickness(1.0)
        .corner_radius(4.0)
        .padding(Thickness::new(16.0, 7.0, 8.0, 7.0))
        .content(
            Grid::new()
                .columns([GridLength::Auto, GridLength::STAR, GridLength::Auto])
                .column_spacing(12.0)
                .children((
                    icon(name, 16.0, ink),
                    Border::new()
                        .grid_column(1)
                        .vertical_alignment(VerticalAlignment::Center)
                        .content(words),
                    across(8.0)
                        .grid_column(2)
                        .vertical_alignment(VerticalAlignment::Center)
                        .children(actions),
                )),
        )
        .into()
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
            .font_size((size * 0.6).min(14.0))
            .line_height((size * 0.8).min(20.0))
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center),
    )
    .vertical_alignment(VerticalAlignment::Top)
    .into()
}

pub fn centred(p: &Palette, heading_text: &str, body: &str, more: View) -> View {
    down(4.0)
        .max_width(360.0)
        .margin(16.0)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .children((
            subtitle(heading_text, p.ink)
                .text_wrapping(TextWrapping::Wrap)
                .text_alignment(TextAlignment::Center)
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
