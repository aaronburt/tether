use windows_reactor::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color,
    pub card: Color,
    pub raised: Color,
    pub field: Color,
    pub hover: Color,
    pub sel: Color,
    pub line: Color,
    pub ink: Color,
    pub soft: Color,
    pub act: Color,
    pub on_act: Color,
    pub blue: Color,
    pub on_blue: Color,
    pub orange: Color,
    pub on_orange: Color,
    pub danger: Color,
    pub on_danger: Color,
    pub warning: Color,
    pub charging: Color,
}

pub const CLEAR: Color = Color::argb(0, 255, 255, 255);
pub const WHITE: Color = hex(0xffffff);
pub const SUCCESS: Color = hex(0x22c55e);
pub const WAITING: Color = hex(0xe8b93c);
pub const MARKER: Color = hex(0x005fb8);
pub const APART: Color = hex(0x8c9aa8);

pub const fn hex(value: u32) -> Color {
    Color::rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

pub const fn faint(color: Color, alpha: u8) -> Color {
    Color::argb(alpha, color.r, color.g, color.b)
}

pub const LIGHT: Palette = Palette {
    dark: false,
    bg: hex(0xf3f3f3),
    card: hex(0xffffff),
    raised: hex(0xffffff),
    field: hex(0xffffff),
    hover: hex(0xf6f6f6),
    sel: hex(0xeaeaea),
    line: hex(0xe5e5e5),
    ink: hex(0x1a1a1a),
    soft: hex(0x5d5d5d),
    act: hex(0x005fb8),
    on_act: hex(0xffffff),
    blue: hex(0xe8f1fa),
    on_blue: hex(0x004687),
    orange: hex(0xfce8dc),
    on_orange: hex(0x7a3400),
    danger: hex(0xfde7e9),
    on_danger: hex(0x93000a),
    warning: hex(0x8a5a00),
    charging: hex(0x15803d),
};

pub const DARK: Palette = Palette {
    dark: true,
    bg: hex(0x202020),
    card: hex(0x2b2b2b),
    raised: hex(0x323232),
    field: hex(0x272727),
    hover: hex(0x323232),
    sel: hex(0x383838),
    line: hex(0x353535),
    ink: hex(0xffffff),
    soft: hex(0xc5c5c5),
    act: hex(0x60cdff),
    on_act: hex(0x001b2e),
    blue: hex(0x263b57),
    on_blue: hex(0xb8d4f7),
    orange: hex(0x5c2a08),
    on_orange: hex(0xffe0d1),
    danger: hex(0x5a1d22),
    on_danger: hex(0xffdad6),
    warning: hex(0xf3d779),
    charging: hex(0x22c55e),
};
