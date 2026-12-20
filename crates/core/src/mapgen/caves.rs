//! Organic shapes: the Database's caverns, the Kernel's tunnels and the
//! Legacy layer's crumbling walls. Caverns and tunnels get rectangular
//! chambers cut into them, which are the level's rooms.

use super::{Level, Rect, carve, corridor, finish};
use crate::dijkstra::{DijkstraMap, UNREACHED};
use crate::geom::Pos;
use crate::map::{Map, Tile};
use crate::rng::GameRng;

/// Chance, out of 100, that a cell starts as wall before smoothing.
const CAVE_FILL: u32 = 45;
/// Smoothing passes over the cavern.
const CAVE_PASSES: u32 = 4;
/// Share of the interior, out of 100, that the tunnel digger opens.
const TUNNEL_SHARE: usize = 30;
/// Chance, out of 4, that a crumbling wall next to floor falls in.
const ERODE_CHANCE: u32 = 1;
/// Chance, out of 4, that plain floor on the Legacy layer is legacy floor.
const LEGACY_SHARE: u32 = 3;
/// Kernel chambers turned into Kernel space, at most, keeping at least
/// [`KEEP_ROOMS`] ordinary rooms for bugs and items.
const PRIVILEGED_ROOMS: usize = 2;
const KEEP_ROOMS: usize = 5;

/// The Database: smoothed random caverns with tables cut into them.
pub(super) fn cavern(rng: &mut GameRng, width: i32, height: i32) -> Level {
    let mut map = Map::filled(width, height, Tile::Wall);
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            if !rng.chance(CAVE_FILL, 100) {
                map.set(Pos::new(x, y), Tile::Floor);
            }
        }
    }
    for _ in 0..CAVE_PASSES {
        let before = map.clone();
        for y in 1..height - 1 {
            for x in 1..width - 1 {
                let walls = (-1..=1)
                    .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
                    .filter(|&(dx, dy)| before.tile(Pos::new(x + dx, y + dy)) == Tile::Wall)
                    .count();
                let tile = if walls >= 5 { Tile::Wall } else { Tile::Floor };
                map.set(Pos::new(x, y), tile);
            }
        }
    }
    let rooms = chambers(rng, &mut map);
    finish(map, rooms)
}

/// The Kernel: tunnels dug by a random walk, with chambers along them.
pub(super) fn tunnels(rng: &mut GameRng, width: i32, height: i32) -> Level {
    let mut map = Map::filled(width, height, Tile::Wall);
    let inside = usize::try_from((width - 4) * (height - 4)).unwrap_or(0);
    let start = Pos::new(width / 2, height / 2);
    let mut at = start;
    let mut dug = 0;
    while dug * 100 < inside * TUNNEL_SHARE {
        if map.tile(at) == Tile::Wall {
            map.set(at, Tile::Floor);
            dug += 1;
        }
        let (dx, dy) = [(1, 0), (-1, 0), (0, 1), (0, -1)][rng.below(4) as usize];
        at = Pos::new(
            (at.x + dx).clamp(2, width - 3),
            (at.y + dy).clamp(2, height - 3),
        );
    }
    let rooms = chambers(rng, &mut map);
    // The walk is one piece; tie it to the chambers.
    corridor(rng, &mut map, rooms[0].center(), start);
    let mut level = finish(map, rooms);
    privilege(rng, &mut level);
    level
}

/// Turns up to two chambers into Kernel space, which hurts anything without
/// root. Never the start's or the stairs' chamber, and never one the way to
/// the stairs has to cross. Those chambers stop being rooms, so nothing
/// spawns in them. Where a chamber overlaps another, the overlap stays
/// ordinary floor.
fn privilege(rng: &mut GameRng, level: &mut Level) {
    let wanted = PRIVILEGED_ROOMS.min(level.rooms.len().saturating_sub(KEEP_ROOMS));
    for _ in 0..wanted {
        let picks: Vec<usize> = (1..level.rooms.len())
            .filter(|&i| !level.rooms[i].contains(level.stairs))
            .collect();
        if picks.is_empty() {
            return;
        }
        let i = picks[rng.below(u32::try_from(picks.len()).unwrap_or(1)) as usize];
        let room = level.rooms[i];
        let mut map = level.map.clone();
        for y in room.y..room.y + room.h {
            for x in room.x..room.x + room.w {
                let p = Pos::new(x, y);
                let shared = level
                    .rooms
                    .iter()
                    .enumerate()
                    .any(|(j, r)| j != i && r.contains(p));
                if map.tile(p) == Tile::Floor && !shared {
                    map.set(p, Tile::Privileged);
                }
            }
        }
        let way = DijkstraMap::compute(&map, &[(level.stairs, 0)], |p| {
            map.tile(p).is_walkable() && map.tile(p) != Tile::Privileged
        });
        if way.get(level.start) == UNREACHED {
            continue;
        }
        level.map = map;
        level.rooms.remove(i);
    }
}

/// Cuts six to eight rectangular chambers and joins each to the one before.
fn chambers(rng: &mut GameRng, map: &mut Map) -> Vec<Rect> {
    let (width, height) = (map.width(), map.height());
    let count = rng.range_inclusive(6, 8);
    let mut rooms: Vec<Rect> = Vec::new();
    for _ in 0..count {
        let w = rng.range_inclusive(5, 9);
        let h = rng.range_inclusive(3, 5);
        let room = Rect {
            x: rng.range_inclusive(2, width - 3 - w),
            y: rng.range_inclusive(2, height - 3 - h),
            w,
            h,
        };
        carve(map, room);
        if let Some(last) = rooms.last() {
            corridor(rng, map, last.center(), room.center());
        }
        rooms.push(room);
    }
    rooms
}

/// The Legacy layer: walls next to floor crumble now and then, and most of
/// the floor outside the first room turns to legacy floor, which burns.
pub(super) fn erode(rng: &mut GameRng, level: &mut Level) {
    let map = &mut level.map;
    let before = map.clone();
    for y in 2..map.height() - 2 {
        for x in 2..map.width() - 2 {
            let p = Pos::new(x, y);
            let open = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .filter(|&(dx, dy)| before.tile(Pos::new(x + dx, y + dy)).is_walkable())
                .count();
            if before.tile(p) == Tile::Wall && open >= 2 && rng.chance(ERODE_CHANCE, 4) {
                map.set(p, Tile::Floor);
            }
        }
    }
    let first = level.rooms[0];
    for y in 0..map.height() {
        for x in 0..map.width() {
            let p = Pos::new(x, y);
            if map.tile(p) == Tile::Floor && !first.contains(p) && rng.chance(LEGACY_SHARE, 4) {
                map.set(p, Tile::Legacy);
            }
        }
    }
}
