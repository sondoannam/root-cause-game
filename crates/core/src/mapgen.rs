//! Map generation: binary space partition into rooms joined by corridors.
//!
//! Every draw comes from the run's map stream, so a seed and a depth always
//! give the same level (decision 0004).

use crate::geom::Pos;
use crate::map::{Map, Tile};
use crate::rng::GameRng;

/// Map width in cells. Decision 0007 measured redraw cost at this size.
pub const MAP_WIDTH: i32 = 80;
/// Map height in cells.
pub const MAP_HEIGHT: i32 = 40;

/// A generated level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    /// The tiles, with one down staircase.
    pub map: Map,
    /// Rooms, in generation order; the first holds the start.
    pub rooms: Vec<Rect>,
    /// Where the player arrives.
    pub start: Pos,
    /// The down staircase.
    pub stairs: Pos,
}

/// An axis-aligned rectangle of cells, `x..x+w` by `y..y+h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    /// Left column.
    pub x: i32,
    /// Top row.
    pub y: i32,
    /// Width.
    pub w: i32,
    /// Height.
    pub h: i32,
}

impl Rect {
    /// The cell nearest the middle.
    pub const fn center(self) -> Pos {
        Pos::new(self.x + self.w / 2, self.y + self.h / 2)
    }

    /// Whether `pos` is inside.
    pub const fn contains(self, pos: Pos) -> bool {
        pos.x >= self.x && pos.y >= self.y && pos.x < self.x + self.w && pos.y < self.y + self.h
    }
}

/// Smallest leaf the partition will split into, including a one-cell margin.
const MIN_LEAF_W: i32 = 12;
const MIN_LEAF_H: i32 = 8;
/// Smallest room interior.
const MIN_ROOM_W: i32 = 4;
const MIN_ROOM_H: i32 = 3;
/// Extra corridors between random rooms, so the map is not a tree of dead ends.
const EXTRA_LOOPS: u32 = 3;
/// Chance, out of 4, that a room other than the first has legacy floor.
const LEGACY_ROOM_CHANCE: u32 = 1;

/// Generates a level of [`MAP_WIDTH`] by [`MAP_HEIGHT`].
pub fn generate(rng: &mut GameRng) -> Level {
    generate_sized(rng, MAP_WIDTH, MAP_HEIGHT)
}

/// Generates a level of `width` by `height` (at least 24 by 16).
pub fn generate_sized(rng: &mut GameRng, width: i32, height: i32) -> Level {
    assert!(
        width >= 2 * MIN_LEAF_W && height >= 2 * MIN_LEAF_H,
        "map too small"
    );
    let mut map = Map::filled(width, height, Tile::Wall);
    let mut rooms = Vec::new();
    let root = Rect {
        x: 1,
        y: 1,
        w: width - 2,
        h: height - 2,
    };
    split(rng, root, &mut map, &mut rooms);

    for _ in 0..EXTRA_LOOPS {
        let a = rooms[rng.below(len_u32(&rooms)) as usize];
        let b = rooms[rng.below(len_u32(&rooms)) as usize];
        if a != b {
            corridor(rng, &mut map, a.center(), b.center());
        }
    }

    let start = rooms[0].center();
    let distances = distances_from(&map, start);
    // Stairs in the room whose center is farthest to walk to.
    let stairs = rooms
        .iter()
        .map(|r| r.center())
        .max_by_key(|c| (distances[index(&map, *c)], std::cmp::Reverse((c.y, c.x))))
        .unwrap_or(start);
    map.set(stairs, Tile::StairsDown);
    // Drawn after everything else, so legacy floor never moves a room.
    for room in rooms.iter().skip(1) {
        if rng.chance(LEGACY_ROOM_CHANCE, 4) {
            lay_legacy_floor(&mut map, *room);
        }
    }
    Level {
        map,
        rooms,
        start,
        stairs,
    }
}

/// Turns the plain floor of `room` into legacy floor, which burns.
fn lay_legacy_floor(map: &mut Map, room: Rect) {
    for y in room.y..room.y + room.h {
        for x in room.x..room.x + room.w {
            let p = Pos::new(x, y);
            if map.tile(p) == Tile::Floor {
                map.set(p, Tile::Legacy);
            }
        }
    }
}

fn len_u32<T>(v: &[T]) -> u32 {
    u32::try_from(v.len()).unwrap_or(u32::MAX)
}

/// Splits `area` recursively; carves one room per leaf and joins siblings.
/// Returns the rooms carved under `area`, for joining at the parent.
fn split(rng: &mut GameRng, area: Rect, map: &mut Map, rooms: &mut Vec<Rect>) -> Vec<Rect> {
    let can_split_w = area.w >= 2 * MIN_LEAF_W;
    let can_split_h = area.h >= 2 * MIN_LEAF_H;
    let vertical = match (can_split_w, can_split_h) {
        (false, false) => return vec![carve_room(rng, area, map, rooms)],
        (true, false) => true,
        (false, true) => false,
        // Split across the longer side, with a coin flip when close to square.
        (true, true) => {
            if area.w * 3 > area.h * 4 * 2 {
                true
            } else if area.h * 2 > area.w {
                false
            } else {
                rng.chance(1, 2)
            }
        }
    };
    let (a, b) = if vertical {
        let cut = rng.range_inclusive(MIN_LEAF_W, area.w - MIN_LEAF_W);
        (
            Rect { w: cut, ..area },
            Rect {
                x: area.x + cut,
                w: area.w - cut,
                ..area
            },
        )
    } else {
        let cut = rng.range_inclusive(MIN_LEAF_H, area.h - MIN_LEAF_H);
        (
            Rect { h: cut, ..area },
            Rect {
                y: area.y + cut,
                h: area.h - cut,
                ..area
            },
        )
    };
    let left = split(rng, a, map, rooms);
    let right = split(rng, b, map, rooms);
    let from = left[rng.below(len_u32(&left)) as usize].center();
    let to = right[rng.below(len_u32(&right)) as usize].center();
    corridor(rng, map, from, to);
    left.into_iter().chain(right).collect()
}

/// Carves a random room inside `leaf`, leaving a wall margin.
fn carve_room(rng: &mut GameRng, leaf: Rect, map: &mut Map, rooms: &mut Vec<Rect>) -> Rect {
    let max_w = leaf.w - 2;
    let max_h = leaf.h - 2;
    let w = rng.range_inclusive(MIN_ROOM_W, max_w);
    let h = rng.range_inclusive(MIN_ROOM_H, max_h);
    let x = leaf.x + 1 + rng.range_inclusive(0, max_w - w);
    let y = leaf.y + 1 + rng.range_inclusive(0, max_h - h);
    let room = Rect { x, y, w, h };
    for yy in y..y + h {
        for xx in x..x + w {
            map.set(Pos::new(xx, yy), Tile::Floor);
        }
    }
    rooms.push(room);
    room
}

/// An L-shaped corridor from `a` to `b`, horizontal or vertical leg first.
fn corridor(rng: &mut GameRng, map: &mut Map, a: Pos, b: Pos) {
    let corner = if rng.chance(1, 2) {
        Pos::new(b.x, a.y)
    } else {
        Pos::new(a.x, b.y)
    };
    dig_line(map, a, corner);
    dig_line(map, corner, b);
}

fn dig_line(map: &mut Map, a: Pos, b: Pos) {
    let (dx, dy) = ((b.x - a.x).signum(), (b.y - a.y).signum());
    let mut p = a;
    loop {
        if map.tile(p) == Tile::Wall {
            map.set(p, Tile::Floor);
        }
        if p == b {
            break;
        }
        p = Pos::new(p.x + dx, p.y + dy);
    }
}

fn index(map: &Map, p: Pos) -> usize {
    usize::try_from(p.y * map.width() + p.x).unwrap_or(0)
}

/// Walking distance (4-way) from `from` to every cell; `u32::MAX` where
/// unreachable.
pub fn distances_from(map: &Map, from: Pos) -> Vec<u32> {
    let cells = usize::try_from(map.width() * map.height()).unwrap_or(0);
    let mut dist = vec![u32::MAX; cells];
    let mut queue = std::collections::VecDeque::new();
    dist[index(map, from)] = 0;
    queue.push_back(from);
    while let Some(p) = queue.pop_front() {
        let d = dist[index(map, p)];
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let q = Pos::new(p.x + dx, p.y + dy);
            if map.contains(q) && map.tile(q).is_walkable() && dist[index(map, q)] == u32::MAX {
                dist[index(map, q)] = d + 1;
                queue.push_back(q);
            }
        }
    }
    dist
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Stream;

    fn level(seed: u64) -> Level {
        generate(&mut GameRng::new(seed, Stream::Mapgen))
    }

    fn render(map: &Map) -> String {
        (0..map.height())
            .map(|y| {
                (0..map.width())
                    .map(|x| match map.tile(Pos::new(x, y)) {
                        Tile::Wall => '#',
                        Tile::Floor => '.',
                        Tile::StairsDown => '>',
                        Tile::Legacy => ':',
                    })
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn every_walkable_tile_is_reachable_for_many_seeds() {
        for seed in 0..300 {
            let l = level(seed);
            let dist = distances_from(&l.map, l.start);
            for y in 0..l.map.height() {
                for x in 0..l.map.width() {
                    let p = Pos::new(x, y);
                    if l.map.tile(p).is_walkable() {
                        assert_ne!(
                            dist[index(&l.map, p)],
                            u32::MAX,
                            "seed {seed}: {p:?} unreachable"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn border_is_wall_and_stairs_differ_from_start() {
        for seed in 0..300 {
            let l = level(seed);
            let m = &l.map;
            for x in 0..m.width() {
                assert_eq!(m.tile(Pos::new(x, 0)), Tile::Wall);
                assert_eq!(m.tile(Pos::new(x, m.height() - 1)), Tile::Wall);
            }
            for y in 0..m.height() {
                assert_eq!(m.tile(Pos::new(0, y)), Tile::Wall);
                assert_eq!(m.tile(Pos::new(m.width() - 1, y)), Tile::Wall);
            }
            assert_eq!(m.tile(l.stairs), Tile::StairsDown, "seed {seed}");
            assert_ne!(l.stairs, l.start, "seed {seed}");
            assert!(
                l.rooms.len() >= 4,
                "seed {seed}: only {} rooms",
                l.rooms.len()
            );
        }
    }

    #[test]
    fn same_seed_same_level() {
        assert_eq!(level(99), level(99));
        assert_ne!(level(99).map, level(100).map);
    }

    /// Pins what seed 42 generates: a change here changes every seed, which
    /// needs a RULES_VERSION bump.
    #[test]
    fn snapshot_seed_42() {
        insta::assert_snapshot!(render(&level(42).map));
    }
}
