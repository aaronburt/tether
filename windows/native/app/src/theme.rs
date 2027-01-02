use windows_reactor::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color,
    pub layer: Color,
    pub card: Color,
    pub card_low: Color,
    pub flyout: Color,
    pub dialog: Color,
    pub sel: Color,
    pub stroke: Color,
    pub divider: Color,
    pub ink: Color,
    pub soft: Color,
    pub act: Color,
    pub on_act: Color,
    pub blue: Color,
    pub on_blue: Color,
    pub orange: Color,
    pub on_orange: Color,
    pub notice: Color,
    pub danger: Color,
    pub on_danger: Color,
    pub warning: Color,
    pub success: Color,
}

pub const CLEAR: Color = Color::argb(0, 255, 255, 255);
pub const WHITE: Color = hex(0xffffff);
pub const WAITING: Color = hex(0xe8b93c);
pub const MARKER: Color = hex(0x005fb8);
pub const APART: Color = hex(0x8c9aa8);

pub const fn hex(value: u32) -> Color {
    Color::rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

pub const fn faint(color: Color, alpha: u8) -> Color {
    Color::argb(alpha, color.r, color.g, color.b)
}

const fn black(alpha: u8) -> Color {
    Color::argb(alpha, 0, 0, 0)
}

const fn white(alpha: u8) -> Color {
    Color::argb(alpha, 255, 255, 255)
}

pub const LIGHT: Palette = Palette {
    dark: false,
    bg: hex(0xf3f3f3),
    layer: white(0x80),
    card: white(0xb3),
    card_low: faint(hex(0xf6f6f6), 0x80),
    flyout: hex(0xf9f9f9),
    dialog: hex(0xffffff),
    sel: black(0x09),
    stroke: black(0x0f),
    divider: black(0x0f),
    ink: black(0xe4),
    soft: black(0x9e),
    act: hex(0x005fb8),
    on_act: hex(0xffffff),
    blue: hex(0xe8f1fa),
    on_blue: hex(0x004687),
    orange: hex(0xfce8dc),
    on_orange: hex(0x7a3400),
    notice: hex(0xf7f7f7),
    danger: hex(0xfde7e9),
    on_danger: hex(0xc42b1c),
    warning: hex(0x9d5d00),
    success: hex(0x0f7b0f),
};

pub const DARK: Palette = Palette {
    dark: true,
    bg: hex(0x202020),
    layer: faint(hex(0x3a3a3a), 0x4c),
    card: white(0x0d),
    card_low: white(0x08),
    flyout: hex(0x2c2c2c),
    dialog: hex(0x2b2b2b),
    sel: white(0x0f),
    stroke: black(0x19),
    divider: white(0x15),
    ink: hex(0xffffff),
    soft: white(0xc5),
    act: hex(0x60cdff),
    on_act: hex(0x000000),
    blue: hex(0x263b57),
    on_blue: hex(0xb8d4f7),
    orange: hex(0x5c2a08),
    on_orange: hex(0xffe0d1),
    notice: hex(0x2e2e2e),
    danger: hex(0x442726),
    on_danger: hex(0xff99a4),
    warning: hex(0xfce100),
    success: hex(0x6ccb5f),
};
