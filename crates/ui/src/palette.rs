//! Colors, with fallbacks for terminals that cannot show truecolor.

use ratatui::style::Color;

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
}
