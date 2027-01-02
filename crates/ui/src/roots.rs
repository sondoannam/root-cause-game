//! The Root Cause's floor (feature `p8-boss`): roots grow from it along the
//! floor a little each turn, a heartbeat lights them every few seconds, and
//! once its symptoms are fixed they dry to grey.
//!
//! Roots are drawn only: they never change what is walkable. Where they run
//! depends on the run's seed and the Root Cause's tile, how far on the turns
//! spent on the depth, so every surface draws the same roots.

use root_cause_core::{Dir, Map, Pos};

use crate::floors::mix;
use crate::pixels::{Canvas, Rgb};

/// How many roots the Root Cause puts out.
pub const ROOTS: u64 = 7;
/// The most tiles one root runs.
pub const ROOT_TILES: usize = 22;
/// Pixels a root grows a turn, close up (four to a tile).
pub const GROWTH: u32 = 3;
/// Pixels each root has before the first turn.
const START: u32 = 6;
/// Milliseconds between heartbeats locally, and over SSH.
pub const BEAT_MS: u64 = 2_400;
/// Over SSH (decision 0008).
pub const SSH_BEAT_MS: u64 = 3_000;
/// How long a beat's light takes to run out along a root, in milliseconds.
const BEAT_RUN_MS: f32 = 700.0;

/// A living root's violet.
pub const ROOT: Rgb = Rgb::new(0.42, 0.16, 0.5);
/// A beat's light.
pub const BEAT: Rgb = Rgb::new(0.95, 0.45, 1.0);
/// A dried root's grey.
pub const DRY: Rgb = Rgb::new(0.32, 0.3, 0.28);

/// The tiles each root runs over from the Root Cause at `from`, in order,
/// on floor only: a walk that leans one way, chosen by `seed` and the
/// root's number.
pub fn paths(map: &Map, from: Pos, seed: u64) -> Vec<Vec<Pos>> {
    (0..ROOTS)
        .map(|k| {
            let salt = mix(seed ^ 0xB0A7 ^ (k << 8));
            // Each root leans toward its own direction, the eight spread out.
            let lean = Dir::ALL[usize::try_from((salt % 8 + k) % 8).unwrap_or(0)];
            let mut path = Vec::new();
            let mut at = from;
            for step in 0..ROOT_TILES {
                let r = mix(salt ^ step as u64);
                // Mostly the lean, sometimes a turn either side.
                let turn = match r % 6 {
                    0 => 1,
                    1 => 7,
                    _ => 0,
                };
                let i = Dir::ALL.iter().position(|d| *d == lean).unwrap_or(0);
                let tries = [turn, (turn + 1) % 8, (turn + 7) % 8, 2, 6];
                let next = tries.iter().find_map(|t| {
                    let d = Dir::ALL[(i + t) % 8];
                    let p = at.step(d);
                    (map.contains(p)
                        && map.tile(p).is_walkable()
                        && !path.contains(&p)
                        && p != from)
                        .then_some(p)
                });
                let Some(p) = next else { break };
                path.push(p);
                at = p;
            }
            path
        })
        .collect()
}

/// How many pixels each root has after `turns` on the depth.
pub fn grown(turns: u32) -> u32 {
    START + turns.saturating_mul(GROWTH)
}

/// How a root looks now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sap {
    /// Alive: `Some(ms)` since the last beat started, lighting it; `None`
    /// between beats or when nothing moves.
    Alive(Option<u64>),
    /// The symptoms are fixed: grey, no beat.
    Dry,
    /// Over SSH a beat lights every root at once for a moment, in one step
    /// on and one off, instead of running along them frame by frame.
    Flash,
}

/// How long an SSH beat's flash lasts, in milliseconds.
pub const FLASH_MS: u64 = 300;

/// Where in its cycle a heartbeat is at `ms` on the effect clock, every
/// `every` ms: the time since the last one began.
pub const fn beat_at(ms: u64, every: u64) -> u64 {
    ms % every
}

/// How bright a beat is `since` ms after it began, at `d` pixels along a
/// root: two thumps that run out from the Root Cause and fade.
#[allow(clippy::cast_precision_loss)]
pub fn light(since: u64, d: f32, reach: f32) -> f32 {
    let arrive = d / reach.max(1.0) * BEAT_RUN_MS;
    let t = since as f32 - arrive;
    let thump = |t: f32| {
        if (0.0..180.0).contains(&t) {
            1.0 - t / 180.0
        } else {
            0.0
        }
    };
    (thump(t) + 0.6 * thump(t - 260.0)).min(1.0)
}

/// Draws the roots `paths` on the canvas: each tile's pixel origin is
/// `tile(pos)` (None off the board), `n` pixels a side, and a pixel is drawn
/// only where `lit(x, y)` (a floor tile in sight); each root shows its
/// first `grown` pixels, in the color `sap` gives it.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::too_many_arguments
)]
pub fn paint(
    canvas: &mut Canvas,
    paths: &[Vec<Pos>],
    from: Pos,
    tile: impl Fn(Pos) -> Option<(usize, usize)>,
    lit: impl Fn(usize, usize) -> bool,
    n: usize,
    grown: u32,
    sap: Sap,
    seed: u64,
) {
    let reach = (ROOT_TILES * n) as f32;
    for (k, path) in paths.iter().enumerate() {
        let mut left = grown;
        let mut d = 0.0_f32;
        let mut prev = from;
        for (step, &at) in path.iter().enumerate() {
            // The root's line from the middle of one tile to the next, a
            // pixel off to one side by turns, so it wavers.
            let wobble = (mix(seed ^ ((k as u64) << 16) ^ step as u64) % 3) as isize - 1;
            let (dx, dy) = (at.x - prev.x, at.y - prev.y);
            for i in 0..n {
                if left == 0 {
                    break;
                }
                let f = i as f32 / n as f32;
                // From the previous tile's middle toward this one's.
                let pos = if f < 0.5 { prev } else { at };
                let Some((x0, y0)) = tile(pos) else {
                    left -= 1;
                    d += 1.0;
                    continue;
                };
                let frac = if f < 0.5 { f } else { f - 1.0 };
                let cx = x0 as f32 + n as f32 / 2.0 + dx as f32 * frac * n as f32;
                let cy = y0 as f32 + n as f32 / 2.0 + dy as f32 * frac * n as f32;
                // Off the line a pixel, across the way it runs.
                let (ox, oy) = if dx == 0 { (wobble, 0) } else { (0, wobble) };
                let (x, y) = (cx as isize + ox, cy as isize + oy);
                if x >= 0 && y >= 0 && lit(x as usize, y as usize) {
                    let (x, y) = (x as usize, y as usize);
                    let old = canvas.get(x, y);
                    let color = match sap {
                        Sap::Dry => old.mix(DRY, 0.8),
                        Sap::Flash => old.mix(ROOT.mix(BEAT, 0.7), 0.85),
                        Sap::Alive(beat) => {
                            let lit = beat.map_or(0.0, |since| light(since, d, reach));
                            old.mix(ROOT.mix(BEAT, lit), 0.85)
                        }
                    };
                    canvas.set(x, y, color);
                }
                left -= 1;
                d += 1.0;
            }
            if left == 0 {
                break;
            }
            prev = at;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: &str = "\
####################
#..................#
#..................#
#.........#........#
#........@.........#
#..................#
#..................#
####################";

    fn room() -> (Map, Pos) {
        Map::parse(ROOM).unwrap()
    }

    #[test]
    fn roots_run_on_floor_only_and_change_nothing() {
        let (map, from) = room();
        let before = map.clone();
        let paths = paths(&map, from, 9);
        assert_eq!(paths.len() as u64, ROOTS);
        for path in &paths {
            assert!(!path.is_empty());
            for p in path {
                assert!(map.tile(*p).is_walkable(), "{p:?} is floor");
            }
            // Each step is one tile on from the last.
            for w in path.windows(2) {
                assert_eq!(w[0].chebyshev(w[1]), 1);
            }
        }
        assert_eq!(map, before, "drawn only");
    }

    #[test]
    fn the_same_seed_grows_the_same_roots() {
        let (map, from) = room();
        assert_eq!(paths(&map, from, 9), paths(&map, from, 9));
        assert_ne!(paths(&map, from, 9), paths(&map, from, 10));
        assert!(grown(5) > grown(4), "longer each turn");
    }

    #[test]
    fn roots_draw_only_where_the_pixel_is_lit() {
        let (map, from) = room();
        let paths = paths(&map, from, 9);
        let tile = |p: Pos| Some((p.x as usize * 4, p.y as usize * 4));
        let mut c = Canvas::new(80, 32);
        // Only the left half of the room is in sight.
        paint(
            &mut c,
            &paths,
            from,
            tile,
            |x, _| x < 36,
            4,
            grown(8),
            Sap::Alive(None),
            9,
        );
        for y in 0..32 {
            for x in 36..80 {
                assert_eq!(c.get(x, y), Rgb::BLACK, "({x}, {y}) is out of sight");
            }
        }
    }

    #[test]
    fn a_beat_runs_out_along_the_root_and_fades() {
        assert!(light(50, 0.0, 80.0) > 0.5, "lit at the root's base first");
        assert_eq!(light(50, 60.0, 80.0), 0.0, "not yet out there");
        assert!(light(600, 60.0, 80.0) > 0.0, "then further out");
        assert_eq!(light(2_000, 0.0, 80.0), 0.0, "then dark until the next");
        assert_eq!(beat_at(BEAT_MS + 10, BEAT_MS), 10);
    }

    #[test]
    fn dry_roots_are_grey_and_living_ones_violet() {
        let (map, from) = room();
        let paths = paths(&map, from, 9);
        let tile = |p: Pos| Some((p.x as usize * 4, p.y as usize * 4));
        let draw = |sap| {
            let mut c = Canvas::new(80, 32);
            paint(&mut c, &paths, from, tile, |_, _| true, 4, grown(8), sap, 9);
            c
        };
        let (alive, dry, lit) = (
            draw(Sap::Alive(None)),
            draw(Sap::Dry),
            draw(Sap::Alive(Some(60))),
        );
        let drawn = |c: &Canvas| {
            (0..32)
                .flat_map(|y| (0..80).map(move |x| (x, y)))
                .filter(|&(x, y)| c.get(x, y) != Rgb::BLACK)
                .collect::<Vec<_>>()
        };
        let pixels = drawn(&alive);
        assert!(pixels.len() > 20, "roots drawn: {}", pixels.len());
        assert_eq!(pixels, drawn(&dry), "the same roots, dried");
        let (x, y) = pixels[0];
        assert!(alive.get(x, y).b > alive.get(x, y).g, "violet");
        let grey = dry.get(x, y);
        assert!((grey.r - grey.b).abs() < 0.1, "grey");
        let brighter = pixels
            .iter()
            .any(|&(x, y)| lit.get(x, y).r > alive.get(x, y).r + 0.1);
        assert!(brighter, "a beat lights them");
    }
}
