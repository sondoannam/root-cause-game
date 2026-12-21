//! Colors, with fallbacks for terminals that cannot show truecolor.

use ratatui::style::Color;

use crate::light::nearest_256;
use crate::options::Scheme;

/// How many colors the output can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ColorMode {
    /// 24-bit RGB.
    #[default]
    TrueColor,
    /// The xterm 256-color palette.
    Ansi256,
    /// The 16 basic ANSI colors.
    Ansi16,
}

impl ColorMode {
    /// A best guess from the `COLORTERM` and `TERM` values a terminal
    /// advertises. Front ends read the environment; this only interprets it.
    pub fn detect(colorterm: Option<&str>, term: Option<&str>) -> Self {
        let colorterm = colorterm.unwrap_or_default().to_ascii_lowercase();
        if colorterm.contains("truecolor") || colorterm.contains("24bit") {
            return ColorMode::TrueColor;
        }
        if term.unwrap_or_default().contains("256color") {
            return ColorMode::Ansi256;
        }
        ColorMode::Ansi16
    }
}

/// The colors the game uses, resolved for one [`ColorMode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// The colors this palette was resolved for.
    pub mode: ColorMode,
    /// Whether each layer draws in its own style (`crate::style`): the
    /// standard colors with more than 16 of them, unless the player chose
    /// the plain look.
    pub crafted: bool,
    /// The player glyph.
    pub player: Color,
    /// Walls.
    pub wall: Color,
    /// Floor dots.
    pub floor: Color,
    /// The way down.
    pub stairs: Color,
    /// Anything remembered but not in sight now.
    pub memory: Color,
    /// Status line text.
    pub status: Color,
    /// Hints and less important text.
    pub dim: Color,
    /// Bugs.
    pub bug: Color,
    /// Damage to the player and low health.
    pub danger: Color,
    /// Items on the floor and in menus.
    pub item: Color,
    /// Legacy floor, which burns.
    pub legacy: Color,
    /// Flames.
    pub fire: Color,
    /// Behind flames.
    pub ember: Color,
    /// Flood ripples.
    pub flood: Color,
    /// Behind a flood.
    pub water: Color,
    /// Thick fog.
    pub fog: Color,
    /// Behind the map for a moment when the player is hurt; `None` where a
    /// full tint would not read, and the map's edges pulse instead.
    pub hurt_tint: Option<Color>,
}

impl Palette {
    /// The palette for `mode`.
    pub const fn new(mode: ColorMode) -> Self {
        match mode {
            ColorMode::TrueColor => Self {
                mode,
                crafted: true,
                player: Color::Rgb(255, 214, 102),
                wall: Color::Rgb(118, 132, 150),
                floor: Color::Rgb(58, 66, 78),
                stairs: Color::Rgb(120, 220, 160),
                memory: Color::Rgb(44, 50, 60),
                status: Color::Rgb(210, 220, 230),
                dim: Color::Rgb(120, 130, 140),
                bug: Color::Rgb(235, 110, 200),
                danger: Color::Rgb(255, 95, 95),
                item: Color::Rgb(110, 190, 255),
                legacy: Color::Rgb(128, 104, 64),
                fire: Color::Rgb(255, 176, 64),
                ember: Color::Rgb(96, 28, 16),
                flood: Color::Rgb(130, 180, 255),
                water: Color::Rgb(18, 40, 84),
                fog: Color::Rgb(150, 160, 172),
                hurt_tint: Some(Color::Rgb(72, 14, 18)),
            },
            ColorMode::Ansi256 => Self {
                mode,
                crafted: true,
                player: Color::Indexed(221),
                wall: Color::Indexed(103),
                floor: Color::Indexed(238),
                stairs: Color::Indexed(115),
                memory: Color::Indexed(236),
                status: Color::Indexed(253),
                dim: Color::Indexed(244),
                bug: Color::Indexed(206),
                danger: Color::Indexed(203),
                item: Color::Indexed(75),
                legacy: Color::Indexed(94),
                fire: Color::Indexed(214),
                ember: Color::Indexed(52),
                flood: Color::Indexed(111),
                water: Color::Indexed(17),
                fog: Color::Indexed(250),
                hurt_tint: Some(Color::Indexed(52)),
            },
            ColorMode::Ansi16 => Self {
                mode,
                crafted: false,
                player: Color::LightYellow,
                wall: Color::Gray,
                floor: Color::DarkGray,
                stairs: Color::LightGreen,
                memory: Color::DarkGray,
                status: Color::White,
                dim: Color::DarkGray,
                bug: Color::LightMagenta,
                danger: Color::LightRed,
                item: Color::LightCyan,
                legacy: Color::Yellow,
                fire: Color::LightYellow,
                ember: Color::Red,
                flood: Color::LightBlue,
                water: Color::Blue,
                fog: Color::Gray,
                hurt_tint: None,
            },
        }
    }
}

impl Palette {
    /// The palette for `mode` in color scheme `scheme`. The standard scheme
    /// is [`Palette::new`]; the others are drawn in RGB, then the nearest
    /// xterm color in 256 colors, and chosen by hand from the sixteen.
    pub fn scheme(mode: ColorMode, scheme: Scheme) -> Self {
        let (rgb, basic) = match scheme {
            Scheme::Standard => return Self::new(mode),
            Scheme::Deuteranopia => (DEUTERANOPIA, DEUTERANOPIA_16),
            Scheme::HighContrast => (HIGH_CONTRAST, HIGH_CONTRAST_16),
        };
        let pick = |i: usize| match mode {
            ColorMode::TrueColor => {
                let [r, g, b] = rgb[i];
                Color::Rgb(r, g, b)
            }
            ColorMode::Ansi256 => {
                let [r, g, b] = rgb[i];
                Color::Indexed(nearest_256(r, g, b))
            }
            ColorMode::Ansi16 => basic[i],
        };
        Self {
            mode,
            // The accessible schemes keep their own colors on every layer.
            crafted: false,
            player: pick(0),
            wall: pick(1),
            floor: pick(2),
            stairs: pick(3),
            memory: pick(4),
            status: pick(5),
            dim: pick(6),
            bug: pick(7),
            danger: pick(8),
            item: pick(9),
            legacy: pick(10),
            fire: pick(11),
            ember: pick(12),
            flood: pick(13),
            water: pick(14),
            fog: pick(15),
            hurt_tint: (mode != ColorMode::Ansi16).then(|| pick(16)),
        }
    }
}

/// Okabe and Ito's colors, which stay apart without telling red from green:
/// danger is orange, bugs reddish purple, the stairs sky blue, items yellow.
/// Order: player, wall, floor, stairs, memory, status, dim, bug, danger,
/// item, legacy, fire, ember, flood, water, fog, hurt tint.
const DEUTERANOPIA: [[u8; 3]; 17] = [
    [255, 255, 255],
    [140, 145, 160],
    [66, 70, 82],
    [86, 180, 233],
    [46, 48, 56],
    [225, 228, 232],
    [130, 134, 142],
    [204, 121, 167],
    [230, 159, 0],
    [240, 228, 66],
    [140, 112, 60],
    [213, 94, 0],
    [70, 30, 0],
    [0, 114, 178],
    [8, 28, 60],
    [170, 172, 180],
    [72, 46, 0],
];

/// The same roles from the sixteen basic colors.
const DEUTERANOPIA_16: [Color; 16] = [
    Color::White,
    Color::Gray,
    Color::DarkGray,
    Color::LightBlue,
    Color::DarkGray,
    Color::White,
    Color::DarkGray,
    Color::LightMagenta,
    Color::Yellow,
    Color::LightYellow,
    Color::Gray,
    Color::LightRed,
    Color::Red,
    Color::Blue,
    Color::Black,
    Color::Gray,
];

/// Bright, far-apart colors: white walls, light floor, pure hues.
const HIGH_CONTRAST: [[u8; 3]; 17] = [
    [255, 255, 0],
    [255, 255, 255],
    [150, 150, 150],
    [0, 255, 0],
    [90, 90, 90],
    [255, 255, 255],
    [200, 200, 200],
    [255, 0, 255],
    [255, 40, 40],
    [0, 255, 255],
    [210, 160, 60],
    [255, 160, 0],
    [90, 20, 0],
    [80, 160, 255],
    [0, 0, 90],
    [230, 230, 230],
    [90, 0, 0],
];

/// The same roles from the sixteen basic colors.
const HIGH_CONTRAST_16: [Color; 16] = [
    Color::LightYellow,
    Color::White,
    Color::Gray,
    Color::LightGreen,
    Color::DarkGray,
    Color::White,
    Color::Gray,
    Color::LightMagenta,
    Color::LightRed,
    Color::LightCyan,
    Color::Yellow,
    Color::LightYellow,
    Color::Red,
    Color::LightBlue,
    Color::Blue,
    Color::White,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_prefers_colorterm_then_term() {
        assert_eq!(
            ColorMode::detect(Some("truecolor"), None),
            ColorMode::TrueColor
        );
        assert_eq!(
            ColorMode::detect(Some("24bit"), Some("xterm")),
            ColorMode::TrueColor
        );
        assert_eq!(
            ColorMode::detect(None, Some("xterm-256color")),
            ColorMode::Ansi256
        );
        assert_eq!(ColorMode::detect(None, Some("xterm")), ColorMode::Ansi16);
        assert_eq!(ColorMode::detect(None, None), ColorMode::Ansi16);
    }

    #[test]
    fn ansi16_uses_only_basic_colors() {
        let p = Palette::new(ColorMode::Ansi16);
        for c in [
            p.player, p.wall, p.floor, p.stairs, p.memory, p.status, p.dim, p.bug, p.danger,
            p.item, p.legacy, p.fire, p.ember, p.flood, p.water, p.fog,
        ] {
            assert!(!matches!(c, Color::Rgb(..) | Color::Indexed(_)), "{c:?}");
        }
    }

    #[test]
    fn every_scheme_keeps_its_roles_apart() {
        for scheme in [Scheme::Standard, Scheme::Deuteranopia, Scheme::HighContrast] {
            for mode in [ColorMode::TrueColor, ColorMode::Ansi256, ColorMode::Ansi16] {
                let p = Palette::scheme(mode, scheme);
                assert_eq!(p.mode, mode);
                // What must never be confused: you, bugs, danger, items, the
                // stairs and the floor.
                let roles = [p.player, p.bug, p.danger, p.item, p.stairs, p.floor];
                for (i, a) in roles.iter().enumerate() {
                    for b in &roles[i + 1..] {
                        assert_ne!(a, b, "{scheme:?} {mode:?}");
                    }
                }
                if mode == ColorMode::Ansi16 {
                    assert!(p.hurt_tint.is_none());
                    for c in [p.player, p.wall, p.floor, p.danger, p.item, p.water] {
                        assert!(!matches!(c, Color::Rgb(..) | Color::Indexed(_)));
                    }
                }
            }
        }
        assert_eq!(
            Palette::scheme(ColorMode::Ansi256, Scheme::Standard),
            Palette::new(ColorMode::Ansi256)
        );
    }

    #[test]
    fn the_deuteranopia_scheme_has_no_red_green_pairs() {
        // Danger, bugs, items and the stairs differ in blue or in lightness,
        // not only in how red or green they are.
        let p = Palette::scheme(ColorMode::TrueColor, Scheme::Deuteranopia);
        let rgb = |c: Color| match c {
            Color::Rgb(r, g, b) => (i32::from(r), i32::from(g), i32::from(b)),
            _ => unreachable!(),
        };
        let roles = [p.danger, p.bug, p.item, p.stairs, p.player];
        for (i, a) in roles.iter().enumerate() {
            for b in &roles[i + 1..] {
                let ((r1, g1, b1), (r2, g2, b2)) = (rgb(*a), rgb(*b));
                let light = (r1 + g1 + b1 - r2 - g2 - b2).abs();
                assert!((b1 - b2).abs() > 40 || light > 60, "{a:?} vs {b:?}");
            }
        }
    }
}
