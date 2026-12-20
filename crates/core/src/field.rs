//! The environment: production fire, memory fog and data flood.
//!
//! Each is a per-tile integer field in a flat array, updated once per turn
//! by cellular rules that read only the previous state, in row order, with
//! draws from the environment stream (decision 0004). The rules:
//!
//! - **Fire** burns for 5 to 8 turns. Each turn a burning cell may set
//!   neighbouring legacy floor alight, and it leaves a little smoke (fog 1).
//!   Whatever stands in a fire at the end of a turn takes 3 damage.
//! - **Flood** spreads from deep water to shallower floor around it, then
//!   drains. Crossing it costs double energy, and it puts fire out.
//! - **Fog** drifts to thinner neighbours and fades. Density 2 or more
//!   blocks sight.

use crate::geom::{Dir, Pos};
use crate::map::{Map, Tile};
use crate::rng::GameRng;

/// Damage fire does each turn to whatever stands in it.
pub const FIRE_DAMAGE: i32 = 3;
/// Fewest turns a cell burns.
pub const FIRE_MIN_TURNS: u8 = 5;
/// Most turns a cell burns.
pub const FIRE_MAX_TURNS: u8 = 8;
/// Chance, out of 2, that fire spreads to a neighbouring legacy floor cell.
const FIRE_SPREAD_CHANCE: u32 = 1;

/// Densest fog.
pub const FOG_MAX: u8 = 4;
/// Fog this dense or denser blocks sight.
pub const FOG_BLOCKS_SIGHT: u8 = 2;
/// Chance, out of 3, that a foggy cell thins by one each turn.
const FOG_FADE_CHANCE: u32 = 1;

/// How long freshly spilled data stays.
pub const FLOOD_TURNS: u8 = 10;
/// Water at least this deep spreads to its neighbours.
const FLOOD_SPREADS_AT: u8 = 5;
/// How much shallower water gets with each cell it spreads.
const FLOOD_FALLOFF: u8 = 2;

/// The environment fields of one depth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fields {
    width: i32,
    height: i32,
    /// Turns left to burn.
    fire: Vec<u8>,
    /// Density.
    fog: Vec<u8>,
    /// Turns left before it drains.
    flood: Vec<u8>,
}

impl Fields {
    /// Calm fields for a `width` by `height` map.
    pub fn new(width: i32, height: i32) -> Self {
        let n = usize::try_from(width.max(0) * height.max(0)).unwrap_or(0);
        Self {
            width,
            height,
            fire: vec![0; n],
            fog: vec![0; n],
            flood: vec![0; n],
        }
    }

    fn index(&self, p: Pos) -> Option<usize> {
        (p.x >= 0 && p.y >= 0 && p.x < self.width && p.y < self.height)
            .then(|| usize::try_from(p.y * self.width + p.x).ok())
            .flatten()
    }

    fn pos(&self, i: usize) -> Pos {
        let i = i32::try_from(i).unwrap_or(0);
        Pos::new(i % self.width, i / self.width)
    }

    fn get(cells: &[u8], i: Option<usize>) -> u8 {
        i.map_or(0, |i| cells[i])
    }

    /// Turns `p` has left to burn (0 when it isn't burning).
    pub fn fire(&self, p: Pos) -> u8 {
        Self::get(&self.fire, self.index(p))
    }

    /// Fog density at `p`.
    pub fn fog(&self, p: Pos) -> u8 {
        Self::get(&self.fog, self.index(p))
    }

    /// Turns `p` stays flooded (0 when it's dry).
    pub fn flood(&self, p: Pos) -> u8 {
        Self::get(&self.flood, self.index(p))
    }

    /// Whether `p` is on fire.
    pub fn is_burning(&self, p: Pos) -> bool {
        self.fire(p) > 0
    }

    /// Whether `p` is under water.
    pub fn is_flooded(&self, p: Pos) -> bool {
        self.flood(p) > 0
    }

    /// Whether fog at `p` is thick enough to hide what's behind it.
    pub fn blocks_sight(&self, p: Pos) -> bool {
        self.fog(p) >= FOG_BLOCKS_SIGHT
    }

    /// Cells whose fog blocks sight, row by row.
    pub fn foggy(&self) -> impl Iterator<Item = Pos> + '_ {
        self.fog
            .iter()
            .enumerate()
            .filter(|(_, d)| **d >= FOG_BLOCKS_SIGHT)
            .map(|(i, _)| self.pos(i))
    }

    /// Whether nothing is burning, foggy or flooded.
    pub fn is_calm(&self) -> bool {
        self.fire
            .iter()
            .chain(&self.fog)
            .chain(&self.flood)
            .all(|&v| v == 0)
    }

    /// Sets `p` alight for `turns`, unless it's flooded. Returns whether it
    /// caught.
    pub fn ignite(&mut self, p: Pos, turns: u8) -> bool {
        let Some(i) = self.index(p) else { return false };
        if self.flood[i] > 0 {
            return false;
        }
        self.fire[i] = self.fire[i].max(turns);
        true
    }

    /// Puts out any fire at `p`.
    pub fn put_out(&mut self, p: Pos) {
        if let Some(i) = self.index(p) {
            self.fire[i] = 0;
        }
    }

    /// Thickens fog at `p` to at least `density`.
    pub fn add_fog(&mut self, p: Pos, density: u8) {
        if let Some(i) = self.index(p) {
            self.fog[i] = self.fog[i].max(density.min(FOG_MAX));
        }
    }

    /// Floods `p` for at least `turns`, putting out any fire there.
    pub fn add_flood(&mut self, p: Pos, turns: u8) {
        if let Some(i) = self.index(p) {
            self.flood[i] = self.flood[i].max(turns);
            self.fire[i] = 0;
        }
    }

    /// One turn of the cellular rules.
    pub fn tick(&mut self, map: &Map, rng: &mut GameRng) {
        if self.is_calm() {
            return;
        }
        let n = self.fire.len();
        let mut fire = self.fire.clone();
        let mut fog = self.fog.clone();
        // Water drains by one everywhere; spreading below can raise it.
        let mut flood: Vec<u8> = self.flood.iter().map(|d| d.saturating_sub(1)).collect();
        for i in 0..n {
            let p = self.pos(i);
            let neighbours = Dir::ORTHOGONAL.map(|d| p.step(d));

            // Flood: spreads from deep water, then drains by one.
            let depth = self.flood[i];
            if depth >= FLOOD_SPREADS_AT {
                for q in neighbours {
                    if let Some(j) = self.index(q)
                        && map.tile(q).is_walkable()
                    {
                        flood[j] = flood[j].max(depth - FLOOD_FALLOFF);
                    }
                }
            }

            // Fire: burns down, spreads to legacy floor, leaves smoke.
            let burn = self.fire[i];
            if burn > 0 {
                fire[i] = fire[i].min(burn - 1);
                fog[i] = fog[i].max(1);
                for q in neighbours {
                    let Some(j) = self.index(q) else { continue };
                    if map.tile(q) == Tile::Legacy
                        && self.fire[j] == 0
                        && self.flood[j] == 0
                        && rng.chance(FIRE_SPREAD_CHANCE, 2)
                    {
                        let turns = rng
                            .range_inclusive(i32::from(FIRE_MIN_TURNS), i32::from(FIRE_MAX_TURNS));
                        fire[j] = fire[j].max(u8::try_from(turns).unwrap_or(FIRE_MIN_TURNS));
                    }
                }
            }

            // Fog: drifts one unit to a thinner open neighbour, then may fade.
            let density = self.fog[i];
            if density >= 2 {
                let open: Vec<usize> = neighbours
                    .iter()
                    .filter(|q| map.tile(**q).is_walkable())
                    .filter_map(|q| self.index(*q))
                    .filter(|&j| self.fog[j] < density)
                    .collect();
                if let Ok(len) = u32::try_from(open.len())
                    && len > 0
                {
                    let j = open[rng.below(len) as usize];
                    fog[i] -= 1;
                    fog[j] = (fog[j] + 1).min(FOG_MAX);
                }
            }
            if density > 0 && rng.chance(FOG_FADE_CHANCE, 3) {
                fog[i] = fog[i].saturating_sub(1);
            }
        }
        // Water puts fire out.
        for i in 0..n {
            if flood[i] > 0 {
                fire[i] = 0;
            }
        }
        self.fire = fire;
        self.fog = fog;
        self.flood = flood;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Stream;

    fn rng() -> GameRng {
        GameRng::new(1, Stream::Environment)
    }

    const ROOM: &str = "\
#########
#.......#
#.......#
#.......#
#########
";

    const LEGACY: &str = "\
#########
#:::::::#
#########
";

    fn map(text: &str) -> Map {
        let floor = if text.contains('.') { '.' } else { ':' };
        let with_player = text.replacen(floor, "@", 1);
        Map::parse(&with_player).unwrap().0
    }

    fn fields(map: &Map) -> Fields {
        Fields::new(map.width(), map.height())
    }

    #[test]
    fn fire_burns_out_and_never_spreads_on_plain_floor() {
        let map = map(ROOM);
        let mut f = fields(&map);
        f.ignite(Pos::new(4, 2), 5);
        let mut r = rng();
        for turn in 1..=5 {
            f.tick(&map, &mut r);
            let burning = (1..8).filter(|&x| f.is_burning(Pos::new(x, 2))).count();
            assert_eq!(burning, usize::from(turn < 5), "turn {turn}");
            assert!(!f.is_burning(Pos::new(4, 1)));
        }
    }

    #[test]
    fn fire_spreads_along_legacy_floor() {
        let map = map(LEGACY);
        let mut f = fields(&map);
        f.ignite(Pos::new(1, 1), FIRE_MAX_TURNS);
        let mut r = rng();
        let mut reached = 1;
        for _ in 0..30 {
            f.tick(&map, &mut r);
            for x in 1..8 {
                if f.is_burning(Pos::new(x, 1)) {
                    reached = reached.max(x);
                }
            }
        }
        assert_eq!(reached, 7, "fire should cross the strip of legacy floor");
    }

    #[test]
    fn fire_leaves_smoke() {
        let map = map(ROOM);
        let mut f = fields(&map);
        f.ignite(Pos::new(4, 2), 5);
        f.tick(&map, &mut rng());
        assert!(f.fog(Pos::new(4, 2)) >= 1);
    }

    #[test]
    fn flood_spreads_then_drains_and_never_enters_walls() {
        let map = map(ROOM);
        let mut f = fields(&map);
        f.add_flood(Pos::new(4, 2), FLOOD_TURNS);
        let mut r = rng();
        f.tick(&map, &mut r);
        assert!(f.is_flooded(Pos::new(5, 2)));
        assert!(f.is_flooded(Pos::new(4, 1)));
        assert!(!f.is_flooded(Pos::new(4, 0)), "walls stay dry");
        for _ in 0..FLOOD_TURNS {
            f.tick(&map, &mut r);
        }
        assert!((0..9).all(|x| (0..5).all(|y| !f.is_flooded(Pos::new(x, y)))));
    }

    #[test]
    fn flood_puts_out_fire_and_stops_it_catching() {
        let map = map(LEGACY);
        let mut f = fields(&map);
        f.ignite(Pos::new(3, 1), 6);
        f.add_flood(Pos::new(3, 1), 3);
        assert!(!f.is_burning(Pos::new(3, 1)));
        assert!(!f.ignite(Pos::new(3, 1), 6), "wet floor doesn't catch");
        // Fire next to water doesn't jump onto it.
        f.ignite(Pos::new(2, 1), 8);
        let mut r = rng();
        f.tick(&map, &mut r);
        assert!(!f.is_burning(Pos::new(3, 1)));
    }

    #[test]
    fn spreading_water_reaches_a_fire_and_puts_it_out() {
        let map = map(ROOM);
        let mut f = fields(&map);
        f.ignite(Pos::new(5, 2), 8);
        f.add_flood(Pos::new(3, 2), FLOOD_TURNS);
        let mut r = rng();
        f.tick(&map, &mut r);
        f.tick(&map, &mut r);
        assert!(!f.is_burning(Pos::new(5, 2)));
    }

    #[test]
    fn thick_fog_blocks_sight_drifts_and_fades() {
        let map = map(ROOM);
        let mut f = fields(&map);
        f.add_fog(Pos::new(4, 2), FOG_MAX);
        assert!(f.blocks_sight(Pos::new(4, 2)));
        assert!(!f.blocks_sight(Pos::new(5, 2)));
        let mut r = rng();
        f.tick(&map, &mut r);
        let around: u8 = Dir::ORTHOGONAL
            .iter()
            .map(|d| f.fog(Pos::new(4, 2).step(*d)))
            .sum();
        assert_eq!(around, 1, "one unit drifted to a neighbour");
        for _ in 0..60 {
            f.tick(&map, &mut r);
        }
        assert!(f.is_calm(), "fog fades away");
    }

    #[test]
    fn same_seed_same_weather() {
        let map = map(LEGACY);
        let run = || {
            let mut f = fields(&map);
            f.ignite(Pos::new(1, 1), 8);
            f.add_fog(Pos::new(5, 1), 4);
            let mut r = rng();
            for _ in 0..6 {
                f.tick(&map, &mut r);
            }
            f
        };
        assert_eq!(run(), run());
    }

    /// Fire racing along legacy floor, a flood coming to meet it, and a fog
    /// bank drifting in between, a few turns apart (feature p2-environment).
    #[test]
    fn fire_flood_and_fog_together() {
        let map = map("\
##############
#.::::::::::.#
#.::::::::::.#
#............#
##############
");
        let mut f = fields(&map);
        f.ignite(Pos::new(2, 1), FIRE_MAX_TURNS);
        f.add_flood(Pos::new(12, 2), FLOOD_TURNS);
        f.add_fog(Pos::new(7, 3), FOG_MAX);
        f.add_fog(Pos::new(6, 3), FOG_MAX);
        let mut r = rng();
        let mut out = String::new();
        for turn in 0..=8 {
            if turn % 2 == 0 {
                out.push_str(&format!("turn {turn}\n"));
                for y in 0..map.height() {
                    for x in 0..map.width() {
                        let p = Pos::new(x, y);
                        out.push(if f.is_burning(p) {
                            '^'
                        } else if f.is_flooded(p) {
                            '~'
                        } else if f.blocks_sight(p) {
                            '%'
                        } else {
                            match map.tile(p) {
                                Tile::Wall => '#',
                                Tile::Legacy => ':',
                                _ => '.',
                            }
                        });
                    }
                    out.push('\n');
                }
            }
            f.tick(&map, &mut r);
        }
        insta::assert_snapshot!(out);
    }
}
