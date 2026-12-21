//! Colored light: how bright and how warm each tile in sight is drawn.
//!
//! Light changes colors only, never what is visible: the field of view
//! decides that in the core. The player's own light fades with distance,
//! fire glows orange around it, and each depth has its own faint tint.
//! It works in RGB, so it lights truecolor and the 256-color palette (as
//! the nearest xterm color) and leaves 16-color terminals as they were.

use ratatui::style::Color;
use root_cause_core::fov::FOV_RADIUS;
use root_cause_core::items::LOG_SIGHT_BONUS;
use root_cause_core::{Game, Pos};

use crate::palette::ColorMode;

/// Full brightness, the scale of every light level here.
const FULL: u32 = 256;
/// How dim the edge of sight gets, out of [`FULL`].
const EDGE: u32 = 150;
/// How many rings of brightness the player's light has.
const BANDS: u32 = 4;
/// Firelight.
const FIRE_GLOW: [i32; 3] = [255, 150, 70];
/// How warm a tile is at 0, 1, 2 and 3 steps from a flame, out of [`FULL`].
const WARMTH: [u32; 4] = [210, 150, 90, 40];
/// Behind a tile lit by fire, at full warmth.
const FIRE_FLOOR: [i32; 3] = [70, 26, 8];

/// The light over one frame of the map.
#[derive(Debug)]
pub struct Light {
    mode: ColorMode,
    player: Pos,
    radius: i32,
    ambient: [i32; 3],
    fires: Vec<Pos>,
}

impl Light {
    /// The light of `game` as it is now, for drawing in `mode`.
    pub fn of(game: &Game, mode: ColorMode) -> Self {
        let fields = game.fields();
        let visible = game.visible();
        let mut fires = Vec::new();
        if mode != ColorMode::Ansi16 && !fields.is_calm() {
            let map = game.map();
            for y in 0..map.height() {
                for x in 0..map.width() {
                    let p = Pos::new(x, y);
                    if fields.is_burning(p) && visible.is_visible(p) {
                        fires.push(p);
                    }
                }
            }
        }
        let bonus = if game.log_turns() > 0 {
            LOG_SIGHT_BONUS
        } else {
            0
        };
        Self {
            mode,
            player: game.player_pos(),
            radius: FOV_RADIUS + bonus,
            ambient: ambient(game.depth()),
            fires,
        }
    }

    /// The same light, with the depth's tint or without it.
    #[must_use]
    pub fn with_ambient(mut self, on: bool) -> Self {
        if !on {
            self.ambient = [0; 3];
        }
        self
    }

    /// Whether this light changes anything.
    pub fn is_on(&self) -> bool {
        self.mode != ColorMode::Ansi16
    }

    /// How warm `at` is from the nearest flame, out of 256.
    fn warmth(&self, at: Pos) -> u32 {
        self.fires
            .iter()
            .map(|f| f.chebyshev(at))
            .min()
            .and_then(|d| usize::try_from(d).ok())
            .and_then(|d| WARMTH.get(d))
            .copied()
            .unwrap_or(0)
    }

    /// How bright the player's light is on `at`, out of 256. It falls in
    /// [`BANDS`] rings, not smoothly: a step then recolors only the tiles
    /// that cross a ring, which keeps a move over SSH small.
    fn level(&self, at: Pos) -> u32 {
        let d = u32::try_from(self.player.chebyshev(at).saturating_sub(1)).unwrap_or(0);
        let r = u32::try_from(self.radius.max(1)).unwrap_or(1);
        let band = d.min(r) * BANDS / (r + 1);
        FULL - (FULL - EDGE) * band / (BANDS - 1)
    }

    /// `base`, the color of a tile in sight on `at`, under this light.
    pub fn shade(&self, base: Color, at: Pos) -> Color {
        if !self.is_on() {
            return base;
        }
        let Some(rgb) = to_rgb(base) else {
            return base;
        };
        let warm = self.warmth(at);
        let level = self.level(at).max(warm);
        let mut c = [0; 3];
        for i in 0..3 {
            let lit = i32::from(rgb[i]) + self.ambient[i];
            let warmed = blend(lit, FIRE_GLOW[i], warm * 3 / 4);
            c[i] = warmed * i32::try_from(level).unwrap_or(256) / 256;
        }
        self.color(c)
    }

    /// The background of a tile in sight on `at`: a glow near fire, else
    /// none.
    pub fn floor(&self, at: Pos) -> Option<Color> {
        if !self.is_on() {
            return None;
        }
        let warm = self.warmth(at);
        (warm > 0).then(|| {
            let w = i32::try_from(warm).unwrap_or(0);
            self.color(FIRE_FLOOR.map(|v| v * w / 256))
        })
    }

    fn color(&self, c: [i32; 3]) -> Color {
        let [r, g, b] = c.map(|v| u8::try_from(v.clamp(0, 255)).unwrap_or(255));
        match self.mode {
            ColorMode::TrueColor => Color::Rgb(r, g, b),
            ColorMode::Ansi256 | ColorMode::Ansi16 => Color::Indexed(nearest_256(r, g, b)),
        }
    }
}

/// Each layer's faint tint, added to every lit color: the Frontend neutral,
/// then cold, mossy, teal, violet, amber, rust, and red at the bottom.
const fn ambient(depth: u32) -> [i32; 3] {
    match depth {
        0 | 1 => [0, 0, 0],
        2 => [-8, 0, 12],
        3 => [-6, 10, -4],
        4 => [-10, 8, 8],
        5 => [8, -6, 14],
        6 => [12, 6, -10],
        7 => [10, -2, -12],
        _ => [16, -6, -8],
    }
}

/// `from` moved towards `to` by `t` out of 256.
fn blend(from: i32, to: i32, t: u32) -> i32 {
    from + (to - from) * i32::try_from(t.min(FULL)).unwrap_or(256) / 256
}

/// The six levels of the xterm color cube.
const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];

/// The RGB of a color, where it has one: truecolor, or the xterm 256 palette
/// past its first sixteen (whose look each terminal chooses).
pub fn to_rgb(color: Color) -> Option<[u8; 3]> {
    match color {
        Color::Rgb(r, g, b) => Some([r, g, b]),
        Color::Indexed(i @ 16..=231) => {
            let i = i - 16;
            Some([
                CUBE[usize::from(i / 36)],
                CUBE[usize::from(i / 6 % 6)],
                CUBE[usize::from(i % 6)],
            ])
        }
        Color::Indexed(i @ 232..=255) => {
            let v = 8 + 10 * (i - 232);
            Some([v, v, v])
        }
        _ => None,
    }
}

/// The xterm 256 color nearest `r, g, b`: the best of the color cube and
/// the gray ramp.
pub fn nearest_256(r: u8, g: u8, b: u8) -> u8 {
    let level = |v: u8| -> u8 {
        let mut best = 0;
        for (i, c) in CUBE.iter().enumerate() {
            if c.abs_diff(v) < CUBE[best].abs_diff(v) {
                best = i;
            }
        }
        u8::try_from(best).unwrap_or(0)
    };
    let (ri, gi, bi) = (level(r), level(g), level(b));
    let cube = 16 + 36 * ri + 6 * gi + bi;
    let avg = u8::try_from((u16::from(r) + u16::from(g) + u16::from(b)) / 3).unwrap_or(0);
    let gray = 232 + (avg.saturating_sub(3) / 10).min(23);
    let dist = |i: u8| {
        let [cr, cg, cb] = to_rgb(Color::Indexed(i)).unwrap_or([0; 3]);
        let d = |a: u8, b: u8| u32::from(a.abs_diff(b)).pow(2);
        d(cr, r) + d(cg, g) + d(cb, b)
    };
    if dist(gray) < dist(cube) { gray } else { cube }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_256_palette_round_trips() {
        for i in 16..=255 {
            let [r, g, b] = to_rgb(Color::Indexed(i)).unwrap();
            let back = nearest_256(r, g, b);
            assert_eq!(to_rgb(Color::Indexed(back)), Some([r, g, b]), "{i}");
        }
        assert_eq!(to_rgb(Color::Red), None);
        assert_eq!(to_rgb(Color::Indexed(3)), None);
    }

    #[test]
    fn light_fades_with_distance_and_never_goes_dark() {
        let light = Light {
            mode: ColorMode::TrueColor,
            player: Pos::new(0, 0),
            radius: 10,
            ambient: [0; 3],
            fires: Vec::new(),
        };
        let mut last = FULL + 1;
        for d in 0..=12 {
            let level = light.level(Pos::new(d, 0));
            assert!(level <= last && level >= EDGE, "{d}: {level}");
            last = level;
        }
        assert_eq!(light.level(Pos::new(1, 1)), FULL, "next to the player");
    }

    #[test]
    fn fire_warms_what_is_near_it() {
        let light = Light {
            mode: ColorMode::TrueColor,
            player: Pos::new(0, 0),
            radius: 10,
            ambient: [0; 3],
            fires: vec![Pos::new(8, 0)],
        };
        let gray = Color::Rgb(100, 100, 100);
        let warm = |x| match light.shade(gray, Pos::new(x, 0)) {
            Color::Rgb(r, _, b) => i32::from(r) - i32::from(b),
            other => panic!("{other:?}"),
        };
        assert!(warm(8) > warm(6) && warm(6) > warm(4), "warmer nearer");
        assert_eq!(warm(2), 0, "out of the fire's reach");
        assert!(light.floor(Pos::new(7, 0)).is_some());
        assert!(light.floor(Pos::new(2, 0)).is_none());
    }

    #[test]
    fn sixteen_colors_are_left_alone() {
        let light = Light {
            mode: ColorMode::Ansi16,
            player: Pos::new(0, 0),
            radius: 10,
            ambient: [20, 0, 0],
            fires: vec![Pos::new(1, 0)],
        };
        for c in [Color::DarkGray, Color::Rgb(9, 9, 9), Color::Indexed(100)] {
            assert_eq!(light.shade(c, Pos::new(5, 0)), c);
        }
        assert_eq!(light.floor(Pos::new(1, 0)), None);
    }

    #[test]
    fn every_layer_has_its_own_tint() {
        let tints: Vec<_> = (1..=8).map(ambient).collect();
        for (i, a) in tints.iter().enumerate() {
            for b in &tints[i + 1..] {
                assert_ne!(a, b);
            }
            assert!(a.iter().all(|v| v.abs() <= 16), "faint");
        }
    }
}
