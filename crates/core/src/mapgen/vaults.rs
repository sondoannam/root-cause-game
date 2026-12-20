//! Vaults: small hand-made rooms with something worth having inside,
//! stamped into a roomy room of some levels.

use super::{Level, Rect, distances_from, index};
use crate::geom::Pos;
use crate::map::{Map, Tile};
use crate::rng::GameRng;

/// Chance, out of 2, that a level gets a vault.
const VAULT_CHANCE: u32 = 1;

/// Vault shapes: `#` wall, `.` floor, `$` floor with the loot, `+` the way
/// in. Each fits inside a room with a tile of floor all round.
const VAULTS: [&[&str]; 3] = [
    &["#######", "#.....#", "+..$..#", "#.....#", "#######"],
    &["#####", "#...#", "#.$.#", "#...#", "##+##"],
    &["###+###", "#.#.#.#", "#..$..#", "#.#.#.#", "#######"],
];

/// Maybe stamps a vault into one room big enough for it, away from the start
/// and the stairs. That room stops being a room: nothing else is placed in
/// it, and its loot spot is added to the level's vaults.
pub(super) fn place(rng: &mut GameRng, level: &mut Level) {
    if !rng.chance(VAULT_CHANCE, 2) {
        return;
    }
    let shape = VAULTS[rng.below(u32::try_from(VAULTS.len()).unwrap_or(1)) as usize];
    let (w, h) = (
        i32::try_from(shape[0].len()).unwrap_or(0),
        i32::try_from(shape.len()).unwrap_or(0),
    );
    let fits: Vec<usize> = (1..level.rooms.len())
        .filter(|&i| {
            let r = level.rooms[i];
            r.w >= w + 2 && r.h >= h + 2 && !r.contains(level.stairs) && !r.contains(level.start)
        })
        .collect();
    if fits.is_empty() {
        return;
    }
    // Try the rooms from a random one on; a vault that would cut part of
    // the level off (a pillar pocket, a corridor through the room) is skipped.
    let first = rng.below(u32::try_from(fits.len()).unwrap_or(1)) as usize;
    for k in 0..fits.len() {
        let i = fits[(first + k) % fits.len()];
        if let Some((map, loot)) = stamp(level, level.rooms[i], shape, w, h) {
            level.map = map;
            level.vaults.push(loot);
            level.rooms.remove(i);
            return;
        }
    }
}

/// The level's map with `shape` stamped in the middle of `room`, and the loot
/// spot, if every walkable tile can still be reached from the start.
fn stamp(level: &Level, room: Rect, shape: &[&str], w: i32, h: i32) -> Option<(Map, Pos)> {
    let mut map = level.map.clone();
    let mut loot = None;
    let (x0, y0) = (room.x + (room.w - w) / 2, room.y + (room.h - h) / 2);
    for (dy, row) in shape.iter().enumerate() {
        for (dx, ch) in row.chars().enumerate() {
            let p = Pos::new(
                x0 + i32::try_from(dx).unwrap_or(0),
                y0 + i32::try_from(dy).unwrap_or(0),
            );
            map.set(p, if ch == '#' { Tile::Wall } else { Tile::Floor });
            if ch == '$' {
                loot = Some(p);
            }
        }
    }
    let dist = distances_from(&map, level.start);
    let cut_off = (0..map.height())
        .flat_map(|y| (0..map.width()).map(move |x| Pos::new(x, y)))
        .any(|p| map.tile(p).is_walkable() && dist[index(&map, p)] == u32::MAX);
    if cut_off {
        None
    } else {
        loot.map(|l| (map, l))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_vault_has_one_loot_spot_and_a_door_on_its_edge() {
        for rows in VAULTS {
            let (w, h) = (rows[0].len(), rows.len());
            assert!(rows.iter().all(|r| r.len() == w));
            let all: String = rows.concat();
            assert_eq!(all.matches('$').count(), 1);
            assert_eq!(all.matches('+').count(), 1);
            let edge = |x: usize, y: usize| x == 0 || y == 0 || x == w - 1 || y == h - 1;
            for (y, row) in rows.iter().enumerate() {
                for (x, ch) in row.chars().enumerate() {
                    if ch == '+' {
                        assert!(edge(x, y), "door inside the vault");
                    }
                }
            }
        }
    }
}
