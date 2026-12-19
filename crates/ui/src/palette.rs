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
}

impl Palette {
    /// The palette for `mode`.
    pub const fn new(mode: ColorMode) -> Self {
        match mode {
            ColorMode::TrueColor => Self {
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
            },
            ColorMode::Ansi256 => Self {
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
            },
            ColorMode::Ansi16 => Self {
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
            p.player, p.wall, p.floor, p.stairs, p.memory, p.status, p.dim, p.bug, p.danger, p.item,
        ] {
            assert!(!matches!(c, Color::Rgb(..) | Color::Indexed(_)), "{c:?}");
        }
    }
}
