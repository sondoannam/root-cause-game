//! The Message Queue: long horizontal lanes, one above the other, joined by
//! narrow shafts. Each lane is cut into segments, and each segment is a room.

use super::{Level, Rect, carve, finish};
use crate::geom::Pos;
use crate::map::{Map, Tile};
use crate::rng::GameRng;

/// How many lanes, and how tall each one is.
const LANES: i32 = 4;
const LANE_H: i32 = 3;
/// Shafts between two neighbouring lanes, at least.
const MIN_SHAFTS: u32 = 2;

/// The Message Queue level, `width` by `height`.
pub(super) fn generate(rng: &mut GameRng, width: i32, height: i32) -> Level {
    let mut map = Map::filled(width, height, Tile::Wall);
    // Lanes spread evenly from top to bottom, each a little shorter or
    // longer at the ends.
    let gap = (height - 2 - LANES * LANE_H) / (LANES + 1);
    let mut lanes = Vec::new();
    for i in 0..LANES {
        let y = 1 + gap + i * (LANE_H + gap);
        let x = rng.range_inclusive(2, 6);
        let right = width - 1 - rng.range_inclusive(2, 6);
        let lane = Rect {
            x,
            y,
            w: right - x,
            h: LANE_H,
        };
        carve(&mut map, lane);
        lanes.push(lane);
    }
    // Shafts: straight down from one lane to the next, one or two wide.
    for pair in lanes.windows(2) {
        let (upper, lower) = (pair[0], pair[1]);
        let lo = upper.x.max(lower.x) + 1;
        let hi = (upper.x + upper.w).min(lower.x + lower.w) - 3;
        let shafts = MIN_SHAFTS + rng.below(2);
        for _ in 0..shafts {
            let x = rng.range_inclusive(lo, hi);
            let w = rng.range_inclusive(1, 2);
            for y in upper.y + upper.h..lower.y {
                for dx in 0..w {
                    map.set(Pos::new(x + dx, y), Tile::Floor);
                }
            }
        }
    }
    // Rooms: each lane in two or three segments, the start in the top
    // lane's first.
    let mut rooms = Vec::new();
    for lane in &lanes {
        let parts = rng.range_inclusive(2, 3);
        let part_w = lane.w / parts;
        for p in 0..parts {
            let x = lane.x + p * part_w;
            let w = if p == parts - 1 {
                lane.x + lane.w - x
            } else {
                part_w
            };
            rooms.push(Rect {
                x,
                y: lane.y,
                w,
                h: lane.h,
            });
        }
    }
    finish(map, rooms)
}
