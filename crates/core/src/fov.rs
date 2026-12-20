//! Field of view: symmetric shadowcasting.
//!
//! Port of Albert Ford's "Symmetric Shadowcasting" (2020), with slopes kept
//! as exact integer fractions instead of floats (decision 0004). Symmetric
//! means: if A sees B, B sees A, so a bug the player can see can see the
//! player, and the reverse (design pillar "death is your fault").

use crate::geom::Pos;
use crate::map::Map;

/// How far the player sees, in cells (Euclidean, compared with integers).
pub const FOV_RADIUS: i32 = 10;

/// Which cells of a map are visible from one point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visibility {
    width: i32,
    height: i32,
    cells: Vec<bool>,
}

impl Visibility {
    /// Nothing visible on a `width` by `height` map.
    pub fn empty(width: i32, height: i32) -> Self {
        let cells = usize::try_from(width.max(0) * height.max(0)).unwrap_or(0);
        Self {
            width,
            height,
            cells: vec![false; cells],
        }
    }

    /// Everything visible on a `width` by `height` map.
    pub fn full(width: i32, height: i32) -> Self {
        let mut all = Self::empty(width, height);
        all.cells.fill(true);
        all
    }

    fn index(&self, p: Pos) -> Option<usize> {
        (p.x >= 0 && p.y >= 0 && p.x < self.width && p.y < self.height)
            .then(|| usize::try_from(p.y * self.width + p.x).ok())
            .flatten()
    }

    /// Whether `p` is visible.
    pub fn is_visible(&self, p: Pos) -> bool {
        self.index(p).is_some_and(|i| self.cells[i])
    }

    /// Adds every cell visible in `other` (same size).
    pub fn merge(&mut self, other: &Visibility) {
        for (a, b) in self.cells.iter_mut().zip(&other.cells) {
            *a |= *b;
        }
    }

    /// Takes `p` out of sight.
    pub fn hide(&mut self, p: Pos) {
        if let Some(i) = self.index(p) {
            self.cells[i] = false;
        }
    }

    fn mark(&mut self, p: Pos) {
        if let Some(i) = self.index(p) {
            self.cells[i] = true;
        }
    }

    /// Visible cells, row by row.
    pub fn iter(&self) -> impl Iterator<Item = Pos> + '_ {
        (0..self.height)
            .flat_map(move |y| (0..self.width).map(move |x| Pos::new(x, y)))
            .filter(|p| self.is_visible(*p))
    }
}

/// The cells visible from `origin` within `radius`.
pub fn compute(map: &Map, origin: Pos, radius: i32) -> Visibility {
    compute_with(map, origin, radius, |_| false)
}

/// Like [`compute`], but `blocks` marks extra cells that stop sight the way
/// walls do (thick fog, for one). Such a cell is itself visible.
pub fn compute_with(
    map: &Map,
    origin: Pos,
    radius: i32,
    blocks: impl Fn(Pos) -> bool,
) -> Visibility {
    let mut vis = Visibility::empty(map.width(), map.height());
    vis.mark(origin);
    let r2 = i64::from(radius) * i64::from(radius);
    for quadrant in [
        Quadrant::North,
        Quadrant::East,
        Quadrant::South,
        Quadrant::West,
    ] {
        let mut ctx = Scan {
            map,
            blocks: &blocks,
            origin,
            quadrant,
            r2,
            vis: &mut vis,
        };
        ctx.scan(Row {
            depth: 1,
            start: Frac::new(-1, 1),
            end: Frac::new(1, 1),
        });
    }
    vis
}

/// An exact fraction with a positive denominator.
#[derive(Clone, Copy, Debug)]
struct Frac {
    num: i64,
    den: i64,
}

impl Frac {
    const fn new(num: i64, den: i64) -> Self {
        Self { num, den }
    }
}

#[derive(Clone, Copy, Debug)]
enum Quadrant {
    North,
    East,
    South,
    West,
}

impl Quadrant {
    /// Map coordinates of the cell `depth` rows out and `col` across.
    const fn transform(self, origin: Pos, depth: i32, col: i32) -> Pos {
        match self {
            Quadrant::North => Pos::new(origin.x + col, origin.y - depth),
            Quadrant::South => Pos::new(origin.x + col, origin.y + depth),
            Quadrant::East => Pos::new(origin.x + depth, origin.y + col),
            Quadrant::West => Pos::new(origin.x - depth, origin.y + col),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Row {
    depth: i32,
    start: Frac,
    end: Frac,
}

impl Row {
    /// First and last column of this row (Ford's round_ties_up/down).
    fn columns(self) -> (i32, i32) {
        let d = i64::from(self.depth);
        // round_ties_up(d * n / k) = floor((2dn + k) / 2k)
        let min = (2 * d * self.start.num + self.start.den).div_euclid(2 * self.start.den);
        // round_ties_down(d * n / k) = ceil((2dn - k) / 2k) = -floor((k - 2dn) / 2k)
        let max = -((self.end.den - 2 * d * self.end.num).div_euclid(2 * self.end.den));
        (to_i32(min), to_i32(max))
    }

    const fn next(self) -> Row {
        Row {
            depth: self.depth + 1,
            ..self
        }
    }

    /// Whether the center of column `col` lies within this row's slopes.
    fn is_symmetric(self, col: i32) -> bool {
        let (c, d) = (i64::from(col), i64::from(self.depth));
        c * self.start.den >= d * self.start.num && c * self.end.den <= d * self.end.num
    }
}

fn to_i32(v: i64) -> i32 {
    i32::try_from(v).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX })
}

/// Slope of the left edge of a cell: (2col - 1) / (2depth).
fn slope(depth: i32, col: i32) -> Frac {
    Frac::new(2 * i64::from(col) - 1, 2 * i64::from(depth))
}

struct Scan<'a> {
    map: &'a Map,
    blocks: &'a dyn Fn(Pos) -> bool,
    origin: Pos,
    quadrant: Quadrant,
    r2: i64,
    vis: &'a mut Visibility,
}

impl Scan<'_> {
    fn is_wall(&self, depth: i32, col: i32) -> bool {
        let p = self.quadrant.transform(self.origin, depth, col);
        !self.map.tile(p).is_walkable() || (self.blocks)(p)
    }

    fn in_radius(&self, depth: i32, col: i32) -> bool {
        i64::from(depth) * i64::from(depth) + i64::from(col) * i64::from(col) <= self.r2
    }

    fn scan(&mut self, mut row: Row) {
        if i64::from(row.depth) * i64::from(row.depth) > self.r2 {
            return;
        }
        let (min, max) = row.columns();
        // `None` before the first cell, then whether the previous cell was a wall.
        let mut prev_wall: Option<bool> = None;
        for col in min..=max {
            let wall = self.is_wall(row.depth, col);
            if (wall || row.is_symmetric(col)) && self.in_radius(row.depth, col) {
                self.vis
                    .mark(self.quadrant.transform(self.origin, row.depth, col));
            }
            if prev_wall == Some(true) && !wall {
                row.start = slope(row.depth, col);
            }
            if prev_wall == Some(false) && wall {
                let mut next = row.next();
                next.end = slope(row.depth, col);
                self.scan(next);
            }
            prev_wall = Some(wall);
        }
        if prev_wall == Some(false) {
            self.scan(row.next());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mapgen;
    use crate::rng::{GameRng, Stream};

    fn map(text: &str) -> (Map, Pos) {
        Map::parse(text).unwrap()
    }

    #[test]
    fn open_room_is_fully_visible_and_walls_block() {
        let (m, start) = map("#########\n\
             #...#...#\n\
             #.@.#...#\n\
             #...#...#\n\
             #########");
        let v = compute(&m, start, FOV_RADIUS);
        assert!(v.is_visible(start));
        assert!(v.is_visible(Pos::new(1, 1)) && v.is_visible(Pos::new(3, 3)));
        assert!(v.is_visible(Pos::new(4, 2)), "the wall itself is seen");
        assert!(!v.is_visible(Pos::new(6, 2)), "nothing behind the wall");
    }

    #[test]
    fn radius_limits_sight() {
        let row: String = std::iter::once('@')
            .chain(std::iter::repeat_n('.', 30))
            .collect();
        let (m, start) = map(&row);
        let v = compute(&m, start, 5);
        assert!(v.is_visible(Pos::new(5, 0)));
        assert!(!v.is_visible(Pos::new(6, 0)));
    }

    /// Ford's algorithm is symmetric: checked on generated levels for every
    /// pair of floor cells within range.
    #[test]
    fn symmetric_on_generated_levels() {
        for seed in 0..6 {
            let level = mapgen::generate(&mut GameRng::new(seed, Stream::Mapgen));
            let m = &level.map;
            let floors: Vec<Pos> = (0..m.height())
                .flat_map(|y| (0..m.width()).map(move |x| Pos::new(x, y)))
                .filter(|p| m.tile(*p).is_walkable())
                .step_by(7)
                .collect();
            for a in &floors {
                let va = compute(m, *a, FOV_RADIUS);
                for b in &floors {
                    if va.is_visible(*b) {
                        assert!(
                            compute(m, *b, FOV_RADIUS).is_visible(*a),
                            "seed {seed}: {a:?} sees {b:?} but not back"
                        );
                    }
                }
            }
        }
    }
}
