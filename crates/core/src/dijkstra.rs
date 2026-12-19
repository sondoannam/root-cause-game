//! Dijkstra maps (Brian Walker, Brogue): one distance field shared by every
//! bug that wants the same thing.
//!
//! Each cell holds the walking distance to the nearest goal, counting a
//! diagonal step as one. A bug steps to the neighbour with the lowest value
//! to approach; [`DijkstraMap::flee`] turns a chase field into one that leads
//! away without trapping the runner in a corner. Integers only (decision 0004).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::geom::{Dir, Pos};
use crate::map::Map;

/// Value of a cell no goal can reach.
pub const UNREACHED: i32 = i32::MAX;

/// A distance per map cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DijkstraMap {
    width: i32,
    height: i32,
    values: Vec<i32>,
}

impl DijkstraMap {
    /// Distances from `goals` over cells where `passable` holds. A goal
    /// starts at its given value: zero for a plain target, negative for one
    /// worth a detour ("desire").
    pub fn compute(map: &Map, goals: &[(Pos, i32)], passable: impl Fn(Pos) -> bool) -> Self {
        let (width, height) = (map.width(), map.height());
        let size = usize::try_from(width * height).unwrap_or(0);
        let mut field = Self {
            width,
            height,
            values: vec![UNREACHED; size],
        };
        let mut queue = BinaryHeap::new();
        for &(pos, value) in goals {
            if let Some(i) = field.index(pos)
                && value < field.values[i]
            {
                field.values[i] = value;
                queue.push(Reverse((value, pos)));
            }
        }
        field.relax(&mut queue, &passable);
        field
    }

    /// A field that leads away from this one's goals: every reached value
    /// times -6/5, then settled again so that a runner prefers open space
    /// over the nearest dead end (Brogue's -1.2 rule, in integers).
    pub fn flee(&self, passable: impl Fn(Pos) -> bool) -> Self {
        let mut field = Self {
            width: self.width,
            height: self.height,
            values: vec![UNREACHED; self.values.len()],
        };
        let mut queue = BinaryHeap::new();
        for (i, &v) in self.values.iter().enumerate() {
            if v == UNREACHED {
                continue;
            }
            let value = v.saturating_mul(-6) / 5;
            field.values[i] = value;
            queue.push(Reverse((value, field.pos(i))));
        }
        field.relax(&mut queue, &passable);
        field
    }

    /// Settles the field from the cells in `queue`.
    fn relax(
        &mut self,
        queue: &mut BinaryHeap<Reverse<(i32, Pos)>>,
        passable: &impl Fn(Pos) -> bool,
    ) {
        while let Some(Reverse((value, pos))) = queue.pop() {
            if self.get(pos) < value {
                continue;
            }
            for dir in Dir::ALL {
                let next = pos.step(dir);
                let Some(i) = self.index(next) else { continue };
                let candidate = value.saturating_add(1);
                if candidate < self.values[i] && passable(next) {
                    self.values[i] = candidate;
                    queue.push(Reverse((candidate, next)));
                }
            }
        }
    }

    /// The value at `pos`; [`UNREACHED`] off the map or out of reach.
    pub fn get(&self, pos: Pos) -> i32 {
        self.index(pos).map_or(UNREACHED, |i| self.values[i])
    }

    /// The step that lowers the value the most from `from`, if any does.
    /// `open` says which neighbours can be entered now (not walls, not
    /// occupied). Ties go to the first direction in [`Dir::ALL`], so the
    /// choice is deterministic.
    pub fn downhill(&self, from: Pos, open: impl Fn(Pos) -> bool) -> Option<Dir> {
        let here = self.get(from);
        let mut best: Option<(i32, Dir)> = None;
        for dir in Dir::ALL {
            let next = from.step(dir);
            let v = self.get(next);
            if v >= here || v == UNREACHED || !open(next) {
                continue;
            }
            if best.is_none_or(|(b, _)| v < b) {
                best = Some((v, dir));
            }
        }
        best.map(|(_, dir)| dir)
    }

    fn index(&self, pos: Pos) -> Option<usize> {
        if pos.x < 0 || pos.y < 0 || pos.x >= self.width || pos.y >= self.height {
            return None;
        }
        usize::try_from(pos.y * self.width + pos.x).ok()
    }

    fn pos(&self, i: usize) -> Pos {
        let i = i32::try_from(i).unwrap_or(0);
        Pos::new(i % self.width, i / self.width)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::Tile;

    fn field(text: &str, goal: Pos) -> (Map, DijkstraMap) {
        let (map, _) = Map::parse(text).unwrap();
        let d = DijkstraMap::compute(&map, &[(goal, 0)], |p| map.tile(p).is_walkable());
        (map, d)
    }

    const ROOM: &str = "\
#######
#@....#
#.....#
#.....#
#######";

    #[test]
    fn distance_counts_diagonals_as_one_step() {
        let (_, d) = field(ROOM, Pos::new(1, 1));
        assert_eq!(d.get(Pos::new(1, 1)), 0);
        assert_eq!(d.get(Pos::new(5, 1)), 4);
        assert_eq!(d.get(Pos::new(3, 3)), 2);
        assert_eq!(d.get(Pos::new(0, 0)), UNREACHED, "walls are never reached");
        assert_eq!(d.get(Pos::new(-1, 9)), UNREACHED, "off the map");
    }

    #[test]
    fn walls_force_the_long_way_round() {
        let text = "\
#######
#@#...#
#.#.#.#
#...#.#
#######";
        let (_, d) = field(text, Pos::new(1, 1));
        // Down and through the gap at the bottom, then up.
        assert_eq!(d.get(Pos::new(3, 1)), 4);
        assert_eq!(d.get(Pos::new(5, 1)), 5);
        assert_eq!(d.get(Pos::new(5, 3)), 6, "round the second wall");
    }

    #[test]
    fn downhill_approaches_the_goal_and_respects_blockers() {
        let (map, d) = field(ROOM, Pos::new(1, 1));
        let start = Pos::new(5, 3);
        let walkable = |p: Pos| map.tile(p).is_walkable();
        // W and NW both lower 4 to 3; ties go to the first in Dir::ALL.
        assert_eq!(d.downhill(start, walkable), Some(Dir::W));
        let blocked = Pos::new(4, 2);
        let dir = d.downhill(start, |p| walkable(p) && p != blocked).unwrap();
        assert_ne!(start.step(dir), blocked);
        assert!(d.get(start.step(dir)) < d.get(start));
        assert_eq!(d.downhill(Pos::new(1, 1), walkable), None, "already there");
    }

    #[test]
    fn desire_pulls_harder_than_distance() {
        let (map, _) = Map::parse(ROOM).unwrap();
        let near = Pos::new(2, 1);
        let far = Pos::new(5, 3);
        let d = DijkstraMap::compute(&map, &[(near, 0), (far, -10)], |p| {
            map.tile(p).is_walkable()
        });
        let from = Pos::new(1, 1);
        let dir = d.downhill(from, |p| map.tile(p).is_walkable()).unwrap();
        assert!(
            from.step(dir).chebyshev(far) < from.chebyshev(far),
            "goes for the bigger prize"
        );
    }

    #[test]
    fn fleeing_heads_for_open_space_not_the_nearest_corner() {
        // A dead-end pocket next to the threat, open hall far from it.
        let text = "\
###########
#.#.......#
#.#.......#
#@........#
###########";
        let (map, chase) = field(text, Pos::new(1, 3));
        let walkable = |p: Pos| map.tile(p).is_walkable();
        let flee = chase.flee(walkable);
        // From just right of the threat, fleeing goes right, into the hall,
        // and not up into the pocket at column 1.
        let from = Pos::new(2, 3);
        let dir = flee.downhill(from, walkable).unwrap();
        assert!(from.step(dir).x > from.x, "{dir:?}");
        assert_eq!(map.tile(Pos::new(1, 1)), Tile::Floor);
    }

    #[test]
    fn same_inputs_same_field() {
        let (map, _) = Map::parse(ROOM).unwrap();
        let goals = [(Pos::new(3, 2), 0), (Pos::new(1, 3), -2)];
        let a = DijkstraMap::compute(&map, &goals, |p| map.tile(p).is_walkable());
        let b = DijkstraMap::compute(&map, &goals, |p| map.tile(p).is_walkable());
        assert_eq!(a, b);
        assert_eq!(
            a.flee(|p| map.tile(p).is_walkable()),
            b.flee(|p| map.tile(p).is_walkable())
        );
    }
}
