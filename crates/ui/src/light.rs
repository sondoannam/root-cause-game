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
/// How much of the layer's light color shows behind floor 0 or 1, 2 and 3
/// steps from the player, out of [`FULL`]. Rings, not a smooth fade, so a
/// step over SSH resends only the cells that change ring.
const GLOW: [u32; 5] = [36, 36, 26, 16, 8];
/// The same round a light source on the map, like the stairs.
const BEACON: [u32; 3] = [40, 26, 12];

/// The light over one frame of the map.
#[derive(Debug)]
pub struct Light {
    mode: ColorMode,
    player: Pos,
    radius: i32,
    ambient: [i32; 3],
    fires: Vec<Pos>,
    /// The player's light behind the floor, if it glows.
    glow: Option<[i32; 3]>,
    /// Light sources in sight and their colors.
    beacons: Vec<(Pos, [i32; 3])>,
    /// Stairs in sight, which become beacons when the light glows.
    stairs: Vec<Pos>,
}

impl Light {
    /// The light of `game` as it is now, for drawing in `mode`.
    pub fn of(game: &Game, mode: ColorMode) -> Self {
        let fields = game.fields();
        let visible = game.visible();
        let map = game.map();
        let mut fires = Vec::new();
        if mode != ColorMode::Ansi16 && !fields.is_calm() {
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
        // Stairs can only be in sight within the sight radius.
        let radius = FOV_RADIUS + bonus;
        let me = game.player_pos();
        let mut stairs = Vec::new();
        if mode != ColorMode::Ansi16 {
            for y in me.y - radius..=me.y + radius {
                for x in me.x - radius..=me.x + radius {
                    let p = Pos::new(x, y);
                    if map.contains(p)
                        && map.tile(p) == root_cause_core::Tile::StairsDown
                        && visible.is_visible(p)
                    {
                        stairs.push(p);
                    }
                }
            }
        }
        Self {
            mode,
            player: me,
            radius,
            ambient: ambient(game.depth()),
            fires,
            glow: None,
            beacons: Vec::new(),
            stairs,
        }
    }

    /// The same light, glowing behind the floor: the player's light in
    /// `light`, and the stairs in sight in `stairs`.
    #[must_use]
    pub fn with_glow(mut self, light: [u8; 3], stairs: Color) -> Self {
        self.glow = Some(light.map(i32::from));
        if let Some(rgb) = to_rgb(stairs) {
            let rgb = rgb.map(i32::from);
            self.beacons = self.stairs.iter().map(|p| (*p, rgb)).collect();
        }
        self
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

    /// The background of a floor in sight on `at`: the glow of fire, of
    /// the player's light and of light sources, whichever is strongest in
    /// each channel; none where nothing shines.
    pub fn floor(&self, at: Pos) -> Option<Color> {
        if !self.is_on() {
            return None;
        }
        let glow = self.glow_at(at);
        // Light adds to the dark behind it; it never darkens it.
        let base = crate::style::BACKGROUND.map(i32::from);
        (glow != [0; 3]).then(|| self.color([0, 1, 2].map(|i| base[i] + glow[i])))
    }

    /// The glow on `at` by itself, out of 255 a channel: fire, the player's
    /// light and light sources, the strongest in each channel.
    pub(crate) fn glow_at(&self, at: Pos) -> [i32; 3] {
        let scaled = |c: [i32; 3], t: u32| c.map(|v| v * i32::try_from(t).unwrap_or(0) / 256);
        let ring = |table: &[u32], d: i32| {
            usize::try_from(d)
                .ok()
                .and_then(|d| table.get(d))
                .copied()
                .unwrap_or(0)
        };
        let mut glow = scaled(FIRE_FLOOR, self.warmth(at));
        let mut add = |c: [i32; 3]| {
            for i in 0..3 {
                glow[i] = glow[i].max(c[i]);
            }
        };
        if let Some(light) = self.glow {
            add(scaled(light, ring(&GLOW, round_distance(self.player, at))));
            for (p, color) in &self.beacons {
                add(scaled(*color, ring(&BEACON, round_distance(*p, at))));
            }
        }
        glow
    }

    /// How brightly `at` is lit, from 0 to 1: the player's light in its
    /// rings, or a fire nearby if that is warmer.
    #[allow(clippy::cast_precision_loss)]
    pub(crate) fn brightness(&self, at: Pos) -> f32 {
        self.level(at).max(self.warmth(at)) as f32 / FULL as f32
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

/// Steps from `a` to `b`, counting a diagonal as one and a half, so a glow
/// is round rather than square.
fn round_distance(a: Pos, b: Pos) -> i32 {
    let (dx, dy) = ((a.x - b.x).abs(), (a.y - b.y).abs());
    dx.max(dy) + dx.min(dy) / 2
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
            glow: None,
            beacons: Vec::new(),
            stairs: Vec::new(),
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
            glow: None,
            beacons: Vec::new(),
            stairs: Vec::new(),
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
            glow: Some([255, 255, 255]),
            beacons: vec![(Pos::new(2, 0), [0, 255, 0])],
            stairs: Vec::new(),
        };
        for c in [Color::DarkGray, Color::Rgb(9, 9, 9), Color::Indexed(100)] {
            assert_eq!(light.shade(c, Pos::new(5, 0)), c);
        }
        assert_eq!(light.floor(Pos::new(1, 0)), None);
    }

    fn glowing(player: Pos, beacons: Vec<(Pos, [i32; 3])>) -> Light {
        Light {
            mode: ColorMode::TrueColor,
            player,
            radius: 10,
            ambient: [0; 3],
            fires: Vec::new(),
            glow: Some([255, 200, 100]),
            beacons,
            stairs: Vec::new(),
        }
    }

    fn red(c: Option<Color>) -> u8 {
        match c {
            Some(Color::Rgb(r, _, _)) => r,
            None => 0,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_players_glow_falls_off_in_rings() {
        let light = glowing(Pos::new(0, 0), Vec::new());
        let at = |x| red(light.floor(Pos::new(x, 0)));
        assert_eq!(at(0), at(1), "the player's own ring");
        assert!(at(1) > at(2) && at(2) > at(3) && at(3) > at(4), "fading");
        assert!(at(4) > 0);
        assert_eq!(at(5), 0, "past the glow");
        // Round, not square: the corner of a ring is a ring further out.
        assert_eq!(red(light.floor(Pos::new(1, 1))), at(1));
        assert_eq!(red(light.floor(Pos::new(2, 2))), at(3));
    }

    #[test]
    fn light_sources_glow_round_themselves() {
        let light = glowing(Pos::new(0, 0), vec![(Pos::new(20, 0), [0, 200, 120])]);
        let green = |x| match light.floor(Pos::new(x, 0)) {
            Some(Color::Rgb(_, g, _)) => g,
            None => 0,
            other => panic!("{other:?}"),
        };
        assert!(green(20) > green(21) && green(21) > green(22) && green(22) > 0);
        assert_eq!(green(10), 0, "between the two lights, dark");
    }

    #[test]
    fn plain_light_never_glows_behind_floors() {
        let light = Light {
            glow: None,
            ..glowing(Pos::new(0, 0), vec![(Pos::new(1, 0), [0, 200, 0])])
        };
        assert_eq!(light.floor(Pos::new(1, 0)), None);
    }

    #[test]
    fn a_bug_stands_out_on_the_brightest_glow() {
        use crate::palette::Palette;
        use crate::style::{contrast, layer_style, luminance};
        use root_cause_core::Layer;
        let p = Palette::new(ColorMode::TrueColor);
        let rgb = |c: Color| to_rgb(c).unwrap();
        let stairs = rgb(p.stairs).map(i32::from);
        for layer in Layer::ALL {
            let light = layer_style(layer).light.map(i32::from);
            // The strongest glow any floor can get, channel by channel.
            let brightest: [u8; 3] = [0, 1, 2].map(|i| {
                let v = (light[i] * i32::try_from(GLOW[0]).unwrap() / 256)
                    .max(stairs[i] * i32::try_from(BEACON[0]).unwrap() / 256)
                    .max(FIRE_FLOOR[i] * i32::try_from(WARMTH[0]).unwrap() / 256);
                u8::try_from(v + i32::from(crate::style::BACKGROUND[i])).unwrap()
            });
            for (who, c) in [
                ("bug", p.bug),
                ("player", p.player),
                ("item", p.item),
                ("danger", p.danger),
            ] {
                let fg = rgb(c);
                assert!(
                    luminance(fg) > luminance(brightest),
                    "{}: {who}",
                    layer.name()
                );
                assert!(contrast(fg, brightest) >= 3.0, "{}: {who}", layer.name());
            }
        }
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
