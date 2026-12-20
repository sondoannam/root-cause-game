//! The Root Cause: a hand-made arena at the bottom of the stack. A small room
//! to arrive in, a corridor, and a wide hall with four pillars for cover.

use super::{Level, MAP_HEIGHT, MAP_WIDTH, Rect, carve, dig_line, finish};
use crate::geom::Pos;
use crate::map::{Map, Tile};

/// Where the player arrives.
const ENTRY: Rect = Rect {
    x: 4,
    y: 17,
    w: 10,
    h: 6,
};
/// The hall.
const HALL: Rect = Rect {
    x: 24,
    y: 8,
    w: 37,
    h: 25,
};
/// The pillars' top-left corners, each two by two.
const PILLARS: [(i32, i32); 4] = [(32, 13), (51, 13), (32, 26), (51, 26)];

/// The Root Cause level. It is the same every run: the fight is the puzzle.
pub(super) fn generate() -> Level {
    let mut map = Map::filled(MAP_WIDTH, MAP_HEIGHT, Tile::Wall);
    carve(&mut map, ENTRY);
    carve(&mut map, HALL);
    for (x, y) in PILLARS {
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            map.set(Pos::new(x + dx, y + dy), Tile::Wall);
        }
    }
    let y = ENTRY.center().y;
    dig_line(
        &mut map,
        Pos::new(ENTRY.x + ENTRY.w, y),
        Pos::new(HALL.x, y),
    );
    finish(map, vec![ENTRY, HALL])
}
