//! The look of each layer of the call stack: its line style for walls, its
//! colors and the faint "code dust" on its floors. `docs/product/visual-style.md`
//! is the written version; this is the one the game reads.
//!
//! Colors here are RGB. They resolve to truecolor, to the nearest xterm color
//! in 256 colors, and in 16 colors to the palette's own color, so a 16-color
//! terminal keeps the plain look.

use ratatui::style::Color;
use root_cause_core::Layer;

use crate::light::nearest_256;
use crate::palette::{ColorMode, Palette};

/// The dark terminal background these colors are made for. Light behind a
/// floor is added to it, never drawn darker than it.
pub const BACKGROUND: [u8; 3] = [20, 22, 26];

/// How a layer's walls are drawn once they are joined into lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineStyle {
    /// `╭─╮`: the Frontend, friendly and rounded.
    Round,
    /// `┌─┐`: plain thin lines.
    Thin,
    /// `╔═╗`: double lines, for the gateways and tables.
    Double,
    /// `┏━┓`: heavy lines, for the machinery.
    Heavy,
    /// Heavy lines with gaps, for code that is falling apart.
    Broken,
}

/// One layer's look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerStyle {
    /// How its walls are drawn.
    pub lines: LineStyle,
    /// Its walls, at full light.
    pub wall: [u8; 3],
    /// Its floor texture, at full light.
    pub floor: [u8; 3],
    /// The color of the player's light on it.
    pub light: [u8; 3],
    /// A few glyphs scattered faintly on its floors, from its kind of code.
    pub dust: &'static str,
}

/// A line about `layer`, for the card that names it on arrival.
pub const fn tagline(layer: Layer) -> &'static str {
    match layer {
        Layer::Frontend => "where the user sees it break",
        Layer::ApiGateway => "every request passes through here",
        Layer::Services => "a hundred small things that call each other",
        Layer::MessageQueue => "messages nobody has read yet",
        Layer::Database => "it remembers everything, even the mistakes",
        Layer::Kernel => "privileged ground: it hurts to stand here",
        Layer::Legacy => "nobody alive knows how this works",
        Layer::RootCause => "it was here all along",
    }
}

/// The look of `layer`.
pub const fn layer_style(layer: Layer) -> LayerStyle {
    match layer {
        Layer::Frontend => LayerStyle {
            lines: LineStyle::Round,
            wall: [80, 150, 172],
            floor: [64, 82, 98],
            light: [255, 214, 150],
            dust: "{};<",
        },
        Layer::ApiGateway => LayerStyle {
            lines: LineStyle::Double,
            wall: [180, 134, 70],
            floor: [90, 80, 64],
            light: [255, 220, 160],
            dust: "\"'`;",
        },
        Layer::Services => LayerStyle {
            lines: LineStyle::Thin,
            wall: [84, 158, 110],
            floor: [62, 90, 74],
            light: [220, 255, 210],
            dust: ")]}<",
        },
        Layer::MessageQueue => LayerStyle {
            lines: LineStyle::Heavy,
            wall: [140, 130, 230],
            floor: [70, 68, 106],
            light: [200, 200, 255],
            dust: "¦'`",
        },
        Layer::Database => LayerStyle {
            lines: LineStyle::Double,
            wall: [168, 142, 70],
            floor: [92, 84, 58],
            light: [255, 236, 180],
            dust: "_';¦",
        },
        Layer::Kernel => LayerStyle {
            lines: LineStyle::Heavy,
            wall: [214, 96, 96],
            floor: [96, 58, 58],
            light: [255, 190, 160],
            dust: "_¬'",
        },
        Layer::Legacy => LayerStyle {
            lines: LineStyle::Broken,
            wall: [170, 136, 94],
            floor: [92, 76, 56],
            light: [255, 200, 140],
            dust: ";'\"`",
        },
        Layer::RootCause => LayerStyle {
            lines: LineStyle::Heavy,
            wall: [200, 100, 214],
            floor: [86, 58, 96],
            light: [255, 150, 230],
            dust: "¿¡",
        },
    }
}

/// `rgb` in `mode`; `fallback` where the terminal shows only 16 colors.
pub fn resolve(rgb: [u8; 3], mode: ColorMode, fallback: Color) -> Color {
    let [r, g, b] = rgb;
    match mode {
        ColorMode::TrueColor => Color::Rgb(r, g, b),
        ColorMode::Ansi256 => Color::Indexed(nearest_256(r, g, b)),
        ColorMode::Ansi16 => fallback,
    }
}

impl LayerStyle {
    /// Its walls and floors out of sight: the wall color, cooled and
    /// darkened, so remembered places keep their layer but read as past.
    pub fn memory_color(&self, palette: &Palette) -> Color {
        const COLD: [u8; 3] = [52, 62, 84];
        let mix = |w: u8, c: u8| {
            let v = (u16::from(w) * 3 + u16::from(c) * 7) * 8 / 100;
            u8::try_from(v).unwrap_or(u8::MAX)
        };
        let rgb = [0, 1, 2].map(|i| mix(self.wall[i], COLD[i]));
        resolve(rgb, palette.mode, palette.memory)
    }

    /// Its wall color under `palette`: the layer's own where the palette is
    /// crafted, the palette's otherwise.
    pub fn wall_color(&self, palette: &Palette) -> Color {
        if palette.crafted {
            resolve(self.wall, palette.mode, palette.wall)
        } else {
            palette.wall
        }
    }

    /// Its floor color under `palette`, as [`Self::wall_color`].
    pub fn floor_color(&self, palette: &Palette) -> Color {
        if palette.crafted {
            resolve(self.floor, palette.mode, palette.floor)
        } else {
            palette.floor
        }
    }
}

/// Relative luminance of an sRGB color, as WCAG defines it.
pub fn luminance(rgb: [u8; 3]) -> f64 {
    let channel = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(rgb[0]) + 0.7152 * channel(rgb[1]) + 0.0722 * channel(rgb[2])
}

/// WCAG contrast ratio between two colors, 1 to 21.
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::light::to_rgb;

    fn bug() -> [u8; 3] {
        to_rgb(Palette::new(ColorMode::TrueColor).bug).expect("an RGB bug color")
    }

    /// Feature p45-style: every layer has a complete style that keeps the
    /// readability rules in `docs/product/visual-style.md`.
    #[test]
    fn every_layer_has_a_readable_style() {
        for layer in Layer::ALL {
            let s = layer_style(layer);
            let name = layer.name();
            assert!(!s.dust.is_empty(), "{name}: no dust");
            assert!(
                s.dust
                    .chars()
                    .all(|c| c.is_ascii_graphic() || "¦¬¿¡".contains(c)),
                "{name}: dust is plain one-cell glyphs"
            );
            // Walls read against the dark, floors a step below them.
            assert!(contrast(s.wall, BACKGROUND) >= 3.0, "{name}: wall too dim");
            assert!(
                luminance(s.floor) < luminance(s.wall),
                "{name}: floor brighter than wall"
            );
            assert!(
                contrast(s.floor, BACKGROUND) >= 1.5,
                "{name}: floor invisible"
            );
            // Bugs outshine the walls round them and stand out on the floor.
            assert!(
                luminance(s.wall) <= luminance(bug()),
                "{name}: wall brighter than a bug"
            );
            assert!(contrast(bug(), s.floor) >= 2.5, "{name}: bug lost on floor");
        }
    }

    /// Feature p45-style: the colors each layer resolves to, in every color
    /// mode. 16 colors keep the palette's own wall and floor.
    #[test]
    fn layer_colors_in_every_mode() {
        let mut out = String::new();
        for mode in [ColorMode::TrueColor, ColorMode::Ansi256, ColorMode::Ansi16] {
            let p = Palette::new(mode);
            out.push_str(&format!("{mode:?} (crafted: {})\n", p.crafted));
            for layer in Layer::ALL {
                let s = layer_style(layer);
                out.push_str(&format!(
                    "  {:<13} {:?} wall {:?} floor {:?} dust {}\n",
                    layer.name(),
                    s.lines,
                    s.wall_color(&p),
                    s.floor_color(&p),
                    s.dust
                ));
            }
        }
        insta::assert_snapshot!(out);
        let p = Palette::new(ColorMode::Ansi16);
        for layer in Layer::ALL {
            assert_eq!(layer_style(layer).wall_color(&p), p.wall);
        }
    }
}
