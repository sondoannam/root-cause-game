//! Map generation, one generator per layer of the call stack.
//!
//! Every draw comes from the run's map stream, so a seed and a depth always
//! give the same level (decision 0004). Whatever the shape, a level's rooms
//! are rectangles of plain floor: bugs and items are placed in them.

mod arena;
mod caves;
mod grid;
mod lanes;
mod vaults;

use crate::door::DoorKind;
use crate::geom::{Dir, Pos};
use crate::layer::Layer;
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
    /// Where vaults keep their loot: one tile inside each vault.
    pub vaults: Vec<Pos>,
    /// Doors that answer back, in reading order.
    pub doors: Vec<(Pos, DoorKind)>,
    /// Rooms whose doors lock while the player fights inside.
    pub locks: Vec<Rect>,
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
    /// The rectangle one cell bigger all round.
    pub const fn grown(self) -> Self {
        Self {
            x: self.x - 1,
            y: self.y - 1,
            w: self.w + 2,
            h: self.h + 2,
        }
    }

    /// Whether the two share a cell.
    pub const fn overlaps(self, other: Self) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }

    /// The cell nearest the middle.
    pub const fn center(self) -> Pos {
        Pos::new(self.x + self.w / 2, self.y + self.h / 2)
    }

    /// Whether `pos` is inside.
    pub const fn contains(self, pos: Pos) -> bool {
        pos.x >= self.x && pos.y >= self.y && pos.x < self.x + self.w && pos.y < self.y + self.h
    }
}

/// The shape of a binary space partition.
#[derive(Clone, Copy, Debug)]
struct Bsp {
    /// Smallest leaf the partition will split into, including a one-cell
    /// margin.
    min_leaf_w: i32,
    min_leaf_h: i32,
    /// Smallest room interior.
    min_room_w: i32,
    min_room_h: i32,
    /// Extra corridors between random rooms, so the map is not a tree of dead
    /// ends.
    extra_loops: u32,
    /// Chance, out of 4, that a room other than the first has legacy floor.
    legacy_chance: u32,
}

impl Bsp {
    /// The Frontend: a few roomy rooms.
    const FRONTEND: Self = Self {
        min_leaf_w: 12,
        min_leaf_h: 8,
        min_room_w: 4,
        min_room_h: 3,
        extra_loops: 3,
        legacy_chance: 1,
    };
    /// Services: many small rooms, many loops.
    const SERVICES: Self = Self {
        min_leaf_w: 9,
        min_leaf_h: 7,
        min_room_w: 3,
        min_room_h: 3,
        extra_loops: 6,
        legacy_chance: 1,
    };
    /// Legacy: middling rooms, and nearly every one of them burns.
    const LEGACY: Self = Self {
        min_leaf_w: 11,
        min_leaf_h: 8,
        min_room_w: 4,
        min_room_h: 3,
        extra_loops: 4,
        legacy_chance: 4,
    };
}

/// Generates a Frontend level of [`MAP_WIDTH`] by [`MAP_HEIGHT`].
pub fn generate(rng: &mut GameRng) -> Level {
    generate_layer(rng, Layer::Frontend)
}

/// Generates the level for `layer`, [`MAP_WIDTH`] by [`MAP_HEIGHT`].
pub fn generate_layer(rng: &mut GameRng, layer: Layer) -> Level {
    let (w, h) = (MAP_WIDTH, MAP_HEIGHT);
    let mut level = match layer {
        Layer::Frontend => return bsp(rng, Bsp::FRONTEND, w, h),
        Layer::ApiGateway => grid::generate(rng, w, h),
        Layer::Services => bsp(rng, Bsp::SERVICES, w, h),
        Layer::MessageQueue => lanes::generate(rng, w, h),
        Layer::Database => caves::cavern(rng, w, h),
        Layer::Kernel => caves::tunnels(rng, w, h),
        Layer::Legacy => {
            let mut level = bsp(rng, Bsp::LEGACY, w, h);
            caves::erode(rng, &mut level);
            level
        }
        Layer::RootCause => return arena::generate(),
    };
    vaults::place(rng, &mut level);
    match layer {
        Layer::ApiGateway => {
            for p in doorways(&level) {
                level.map.set(p, Tile::Door);
                level.doors.push((p, DoorKind::RateLimit));
            }
        }
        Layer::Services => timeouts(rng, &mut level),
        Layer::Database => caves::lock_rooms(rng, &mut level),
        _ => {}
    }
    level
}

/// Most doors a Services depth gets that time out.
const TIMEOUT_DOORS: usize = 3;

/// Turns up to [`TIMEOUT_DOORS`] doorways into doors that time out, but only
/// ones the level can lose: with all of them shut, the stairs and every
/// room still connect to the start.
fn timeouts(rng: &mut GameRng, level: &mut Level) {
    let mut candidates = doorways(level);
    let mut chosen: Vec<Pos> = Vec::new();
    while chosen.len() < TIMEOUT_DOORS && !candidates.is_empty() {
        let n = u32::try_from(candidates.len()).unwrap_or(1);
        let p = candidates.swap_remove(rng.below(n) as usize);
        let mut shut = level.map.clone();
        for q in chosen.iter().chain([&p]) {
            shut.set(*q, Tile::ShutDoor);
        }
        let dist = distances_from(&shut, level.start);
        let reached = |q: Pos| dist[index(&shut, q)] != u32::MAX;
        if reached(level.stairs) && level.rooms.iter().all(|r| reached(r.center())) {
            chosen.push(p);
        }
    }
    chosen.sort_by_key(|p| (p.y, p.x));
    for p in chosen {
        level.map.set(p, Tile::Door);
        level.doors.push((p, DoorKind::Timeout));
    }
}

/// One-tile gaps where a corridor meets a room: plain floor outside every
/// room, next to one, with wall on both sides across the way through. In
/// reading order.
fn doorways(level: &Level) -> Vec<Pos> {
    let map = &level.map;
    let in_room = |p: Pos| level.rooms.iter().any(|r| r.contains(p));
    let wall = |p: Pos| map.tile(p) == Tile::Wall;
    let mut found = Vec::new();
    for y in 1..map.height() - 1 {
        for x in 1..map.width() - 1 {
            let p = Pos::new(x, y);
            if map.tile(p) != Tile::Floor || in_room(p) || p == level.start || p == level.stairs {
                continue;
            }
            let [n, s, e, w] = [Dir::N, Dir::S, Dir::E, Dir::W].map(|d| p.step(d));
            let gap = (wall(e) && wall(w) && (in_room(n) || in_room(s)))
                || (wall(n) && wall(s) && (in_room(e) || in_room(w)));
            if gap {
                found.push(p);
            }
        }
    }
    found
}

/// Generates a Frontend level of `width` by `height` (at least 24 by 16).
pub fn generate_sized(rng: &mut GameRng, width: i32, height: i32) -> Level {
    bsp(rng, Bsp::FRONTEND, width, height)
}

/// A binary space partition into rooms joined by corridors.
fn bsp(rng: &mut GameRng, shape: Bsp, width: i32, height: i32) -> Level {
    assert!(
        width >= 2 * shape.min_leaf_w && height >= 2 * shape.min_leaf_h,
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
    split(rng, shape, root, &mut map, &mut rooms);

    for _ in 0..shape.extra_loops {
        let a = rooms[rng.below(len_u32(&rooms)) as usize];
        let b = rooms[rng.below(len_u32(&rooms)) as usize];
        if a != b {
            corridor(rng, &mut map, a.center(), b.center());
        }
    }
    let mut level = finish(map, rooms);
    // Drawn after everything else, so legacy floor never moves a room.
    for room in level.rooms.iter().skip(1) {
        if rng.chance(shape.legacy_chance, 4) {
            lay_legacy_floor(&mut level.map, *room);
        }
    }
    level
}

/// Puts the start in the first room and the stairs in the room whose center
/// is farthest to walk to; floor the start can't reach is walled up, and
/// rooms cut off that way are dropped.
fn finish(mut map: Map, mut rooms: Vec<Rect>) -> Level {
    let start = rooms[0].center();
    let distances = distances_from(&map, start);
    for y in 0..map.height() {
        for x in 0..map.width() {
            let p = Pos::new(x, y);
            if map.tile(p).is_walkable() && distances[index(&map, p)] == u32::MAX {
                map.set(p, Tile::Wall);
            }
        }
    }
    rooms.retain(|r| distances[index(&map, r.center())] != u32::MAX);
    let stairs = rooms
        .iter()
        .map(|r| r.center())
        .max_by_key(|c| (distances[index(&map, *c)], std::cmp::Reverse((c.y, c.x))))
        .unwrap_or(start);
    map.set(stairs, Tile::StairsDown);
    Level {
        map,
        rooms,
        start,
        stairs,
        vaults: Vec::new(),
        doors: Vec::new(),
        locks: Vec::new(),
    }
}

/// Fills `rect` with plain floor.
fn carve(map: &mut Map, rect: Rect) {
    for y in rect.y..rect.y + rect.h {
        for x in rect.x..rect.x + rect.w {
            map.set(Pos::new(x, y), Tile::Floor);
        }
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
fn split(
    rng: &mut GameRng,
    shape: Bsp,
    area: Rect,
    map: &mut Map,
    rooms: &mut Vec<Rect>,
) -> Vec<Rect> {
    let can_split_w = area.w >= 2 * shape.min_leaf_w;
    let can_split_h = area.h >= 2 * shape.min_leaf_h;
    let vertical = match (can_split_w, can_split_h) {
        (false, false) => return vec![carve_room(rng, shape, area, map, rooms)],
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
        let cut = rng.range_inclusive(shape.min_leaf_w, area.w - shape.min_leaf_w);
        (
            Rect { w: cut, ..area },
            Rect {
                x: area.x + cut,
                w: area.w - cut,
                ..area
            },
        )
    } else {
        let cut = rng.range_inclusive(shape.min_leaf_h, area.h - shape.min_leaf_h);
        (
            Rect { h: cut, ..area },
            Rect {
                y: area.y + cut,
                h: area.h - cut,
                ..area
            },
        )
    };
    let left = split(rng, shape, a, map, rooms);
    let right = split(rng, shape, b, map, rooms);
    let from = left[rng.below(len_u32(&left)) as usize].center();
    let to = right[rng.below(len_u32(&right)) as usize].center();
    corridor(rng, map, from, to);
    left.into_iter().chain(right).collect()
}

/// Carves a random room inside `leaf`, leaving a wall margin.
fn carve_room(
    rng: &mut GameRng,
    shape: Bsp,
    leaf: Rect,
    map: &mut Map,
    rooms: &mut Vec<Rect>,
) -> Rect {
    let max_w = leaf.w - 2;
    let max_h = leaf.h - 2;
    let w = rng.range_inclusive(shape.min_room_w, max_w);
    let h = rng.range_inclusive(shape.min_room_h, max_h);
    let x = leaf.x + 1 + rng.range_inclusive(0, max_w - w);
    let y = leaf.y + 1 + rng.range_inclusive(0, max_h - h);
    let room = Rect { x, y, w, h };
    carve(map, room);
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
                    .map(|x| map.tile(Pos::new(x, y)).glyph())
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

    fn layer_level(seed: u64, layer: Layer) -> Level {
        generate_layer(&mut GameRng::new(seed, Stream::Mapgen), layer)
    }

    /// The checks every layer passes on every seed: walled border, all floor
    /// reachable from the start, stairs elsewhere, rooms whose edge and
    /// center are floor (bugs walk them), vault loot reachable.
    fn check(l: &Level, what: &str) {
        let m = &l.map;
        for x in 0..m.width() {
            assert_eq!(m.tile(Pos::new(x, 0)), Tile::Wall, "{what}: top edge");
            assert_eq!(m.tile(Pos::new(x, m.height() - 1)), Tile::Wall, "{what}");
        }
        for y in 0..m.height() {
            assert_eq!(m.tile(Pos::new(0, y)), Tile::Wall, "{what}: left edge");
            assert_eq!(m.tile(Pos::new(m.width() - 1, y)), Tile::Wall, "{what}");
        }
        let dist = distances_from(m, l.start);
        for y in 0..m.height() {
            for x in 0..m.width() {
                let p = Pos::new(x, y);
                if m.tile(p).is_walkable() {
                    assert_ne!(dist[index(m, p)], u32::MAX, "{what}: {p:?} unreachable");
                }
            }
        }
        assert_eq!(m.tile(l.stairs), Tile::StairsDown, "{what}");
        assert_ne!(l.stairs, l.start, "{what}");
        assert!(l.rooms.len() >= 2, "{what}: {} rooms", l.rooms.len());
        assert!(l.rooms[0].contains(l.start), "{what}: start outside room 0");
        for r in &l.rooms {
            let edge = (r.x..r.x + r.w)
                .flat_map(|x| [Pos::new(x, r.y), Pos::new(x, r.y + r.h - 1)])
                .chain(
                    (r.y..r.y + r.h).flat_map(|y| [Pos::new(r.x, y), Pos::new(r.x + r.w - 1, y)]),
                );
            for p in edge.chain([r.center()]) {
                assert!(
                    m.tile(p).is_walkable(),
                    "{what}: room {r:?} has wall at {p:?}"
                );
            }
        }
        for v in &l.vaults {
            assert_ne!(
                dist[index(m, *v)],
                u32::MAX,
                "{what}: vault loot unreachable"
            );
        }
    }

    /// Each layer's hazard is there, only there, and never in the way of
    /// arriving or leaving.
    fn hazards(l: &Level, layer: Layer, what: &str) {
        let tiles: Vec<(Pos, Tile)> = (0..l.map.height())
            .flat_map(|y| (0..l.map.width()).map(move |x| Pos::new(x, y)))
            .map(|p| (p, l.map.tile(p)))
            .collect();
        let has = |t: Tile| tiles.iter().any(|(_, x)| *x == t);
        // Doors: rate-limited on the API Gateway, timing out on Services,
        // nowhere else, and each listed one is a door tile.
        for (p, kind) in &l.doors {
            assert_eq!(l.map.tile(*p), Tile::Door, "{what}: door at {p:?}");
            let want = match layer {
                Layer::ApiGateway => DoorKind::RateLimit,
                Layer::Services => DoorKind::Timeout,
                Layer::Database => DoorKind::Lock,
                _ => panic!("{what}: doors on {layer:?}"),
            };
            if *kind == DoorKind::Lock {
                // On the outline of a locked room.
                assert!(
                    l.locks
                        .iter()
                        .any(|r| r.grown().contains(*p) && !r.contains(*p)),
                    "{what}: stray lock at {p:?}"
                );
            }
            assert_eq!(*kind, want, "{what}");
        }
        let door_tiles = tiles.iter().filter(|(_, t)| *t == Tile::Door).count();
        assert_eq!(door_tiles, l.doors.len(), "{what}: stray door tiles");
        if layer == Layer::ApiGateway {
            assert!(!l.doors.is_empty(), "{what}: no rate limits");
        }
        assert_eq!(
            layer == Layer::Database,
            !l.locks.is_empty() || layer == Layer::Database
        );
        for r in &l.locks {
            assert!(
                !r.contains(l.start) && !r.contains(l.stairs),
                "{what}: lock on the way"
            );
            // Nothing gets in or out but through a door.
            let ring = r.grown();
            for y in ring.y..ring.y + ring.h {
                for x in ring.x..ring.x + ring.w {
                    let p = Pos::new(x, y);
                    if !r.contains(p) {
                        let t = l.map.tile(p);
                        assert!(t == Tile::Wall || t == Tile::Door, "{what}: gap at {p:?}");
                    }
                }
            }
        }
        // With every timeout door shut, the stairs and rooms still connect.
        let mut shut = l.map.clone();
        for (p, _) in &l.doors {
            if layer == Layer::Services {
                shut.set(*p, Tile::ShutDoor);
            }
        }
        let dist = distances_from(&shut, l.start);
        assert_ne!(dist[index(&shut, l.stairs)], u32::MAX, "{what}: timed out");
        for r in &l.rooms {
            assert_ne!(
                dist[index(&shut, r.center())],
                u32::MAX,
                "{what}: room shut off"
            );
        }
        let conveyors = has(Tile::ConveyorEast) || has(Tile::ConveyorWest);
        assert_eq!(conveyors, layer == Layer::MessageQueue, "{what}: conveyors");
        if layer != Layer::Kernel {
            assert!(!has(Tile::Privileged), "{what}: Kernel space");
        }
        for (p, t) in &tiles {
            if t.conveys().is_some() || *t == Tile::Privileged {
                assert!(
                    p.chebyshev(l.start) > 0 && *p != l.stairs,
                    "{what}: {t:?} at {p:?}"
                );
            }
        }
        // The stairs can be reached without riding a conveyor or crossing
        // Kernel space; off the Kernel, so can every other tile.
        let safe = |t: Tile| t.is_walkable() && t != Tile::Privileged && t.conveys().is_none();
        let way =
            crate::dijkstra::DijkstraMap::compute(&l.map, &[(l.start, 0)], |p| safe(l.map.tile(p)));
        assert_ne!(
            way.get(l.stairs),
            crate::dijkstra::UNREACHED,
            "{what}: forced through"
        );
        if layer != Layer::Kernel {
            for (p, t) in &tiles {
                if safe(*t) {
                    assert_ne!(
                        way.get(*p),
                        crate::dijkstra::UNREACHED,
                        "{what}: {p:?} cut off"
                    );
                }
            }
        }
        if layer == Layer::Kernel {
            for r in &l.rooms {
                assert_ne!(
                    l.map.tile(r.center()),
                    Tile::Privileged,
                    "{what}: spawns in it"
                );
            }
        }
    }

    #[test]
    fn most_databases_have_a_transaction() {
        let with = (0..200)
            .filter(|s| !layer_level(*s, Layer::Database).locks.is_empty())
            .count();
        assert!(with >= 100, "{with} of 200");
    }

    #[test]
    fn kernel_space_shows_up_on_most_kernels() {
        let with = (0..200)
            .filter(|s| {
                let l = layer_level(*s, Layer::Kernel);
                (0..l.map.height()).any(|y| {
                    (0..l.map.width()).any(|x| l.map.tile(Pos::new(x, y)) == Tile::Privileged)
                })
            })
            .count();
        assert!(with >= 100, "{with} of 200");
    }

    #[test]
    fn every_layer_is_sound_on_a_thousand_seeds() {
        for layer in Layer::ALL {
            for seed in 0..1_000 {
                let l = layer_level(seed, layer);
                check(&l, &format!("{layer:?} seed {seed}"));
                if layer != Layer::RootCause {
                    assert!(l.rooms.len() >= 4, "{layer:?} seed {seed}: few rooms");
                }
                hazards(&l, layer, &format!("{layer:?} seed {seed}"));
            }
        }
    }

    #[test]
    fn layers_differ_and_vaults_show_up() {
        let maps: Vec<_> = Layer::ALL.iter().map(|l| layer_level(7, *l).map).collect();
        for (i, a) in maps.iter().enumerate() {
            for b in &maps[i + 1..] {
                assert_ne!(a, b);
            }
        }
        let with_vault = (0..200)
            .filter(|s| !layer_level(*s, Layer::Services).vaults.is_empty())
            .count();
        assert!(
            (40..=160).contains(&with_vault),
            "{with_vault} of 200 had a vault"
        );
        assert!(
            layer_level(3, Layer::Frontend).vaults.is_empty(),
            "none on the first layer"
        );
    }

    #[test]
    fn legacy_floor_is_most_of_the_legacy_layer() {
        let l = layer_level(5, Layer::Legacy);
        let count = |t: Tile| {
            (0..l.map.height())
                .flat_map(|y| (0..l.map.width()).map(move |x| Pos::new(x, y)))
                .filter(|p| l.map.tile(*p) == t)
                .count()
        };
        assert!(count(Tile::Legacy) > 2 * count(Tile::Floor));
    }

    /// One picture per layer, seed 42.
    #[test]
    fn snapshot_every_layer() {
        for layer in Layer::ALL {
            insta::assert_snapshot!(
                format!("layer_{layer:?}"),
                render(&layer_level(42, layer).map)
            );
        }
    }
}
