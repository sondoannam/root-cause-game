//! The API Gateway: a grid of rooms cut from templates, with a guaranteed
//! route from the top row to the bottom row, the way Spelunky lays out its
//! levels.

use super::{Level, Rect, carve, corridor, finish};
use crate::geom::Pos;
use crate::map::{Map, Tile};
use crate::rng::GameRng;

/// Cells across and down.
const COLS: i32 = 4;
const ROWS: i32 = 3;
/// Extra doors between neighbouring cells, beyond what connects them.
const EXTRA_LINKS: u32 = 2;

/// Room shapes: `.` floor, `#` a pillar. Every template's edge and center are
/// floor, so bugs can walk round it and stand in the middle.
const TEMPLATES: [&[&str]; 3] = [
    &[
        ".............",
        ".............",
        "..#.#...#.#..",
        ".............",
        "..#.#...#.#..",
        ".............",
        ".............",
    ],
    &[
        "...............",
        ".#####...#####.",
        "...............",
        ".#####...#####.",
        "...............",
        ".#####...#####.",
        "...............",
        "...............",
    ],
    &[
        "...........",
        ".###...###.",
        ".#.......#.",
        "...........",
        ".#.......#.",
        ".###...###.",
        "...........",
    ],
];

/// The API Gateway level, `width` by `height`.
pub(super) fn generate(rng: &mut GameRng, width: i32, height: i32) -> Level {
    let mut map = Map::filled(width, height, Tile::Wall);
    let (cell_w, cell_h) = ((width - 4) / COLS, (height - 4) / ROWS);
    let cell = |c: i32, r: i32| Rect {
        x: 2 + c * cell_w,
        y: 2 + r * cell_h,
        w: cell_w,
        h: cell_h,
    };
    // One room per cell, in grid order.
    let mut rooms = Vec::new();
    for r in 0..ROWS {
        for c in 0..COLS {
            rooms.push(room_in(rng, &mut map, cell(c, r)));
        }
    }
    let at = |c: i32, r: i32| usize::try_from(r * COLS + c).unwrap_or(0);

    // The route: start anywhere on the top row, wander sideways, drop a row
    // now and then, end on the bottom row.
    let mut route = vec![(rng.range_inclusive(0, COLS - 1), 0)];
    loop {
        let (c, r) = *route.last().unwrap_or(&(0, 0));
        let roll = rng.range_inclusive(1, 5);
        let next = match roll {
            1 | 2 if c > 0 && !route.contains(&(c - 1, r)) => (c - 1, r),
            3 | 4 if c < COLS - 1 && !route.contains(&(c + 1, r)) => (c + 1, r),
            _ if r == ROWS - 1 => break,
            _ => (c, r + 1),
        };
        route.push(next);
    }
    let mut linked = vec![false; rooms.len()];
    for pair in route.windows(2) {
        let (a, b) = (at(pair[0].0, pair[0].1), at(pair[1].0, pair[1].1));
        corridor(rng, &mut map, rooms[a].center(), rooms[b].center());
        linked[a] = true;
        linked[b] = true;
    }
    linked[at(route[0].0, route[0].1)] = true;
    // Every other cell joins a neighbour that is already joined.
    while linked.iter().any(|l| !l) {
        for r in 0..ROWS {
            for c in 0..COLS {
                if linked[at(c, r)] {
                    continue;
                }
                let joined: Vec<(i32, i32)> = [(c - 1, r), (c + 1, r), (c, r - 1), (c, r + 1)]
                    .into_iter()
                    .filter(|&(x, y)| (0..COLS).contains(&x) && (0..ROWS).contains(&y))
                    .filter(|&(x, y)| linked[at(x, y)])
                    .collect();
                if joined.is_empty() {
                    continue;
                }
                let pick = rng.below(u32::try_from(joined.len()).unwrap_or(1)) as usize;
                let (x, y) = joined[pick];
                corridor(
                    rng,
                    &mut map,
                    rooms[at(c, r)].center(),
                    rooms[at(x, y)].center(),
                );
                linked[at(c, r)] = true;
            }
        }
    }
    for _ in 0..EXTRA_LINKS {
        let (c, r) = (
            rng.range_inclusive(0, COLS - 2),
            rng.range_inclusive(0, ROWS - 1),
        );
        corridor(
            rng,
            &mut map,
            rooms[at(c, r)].center(),
            rooms[at(c + 1, r)].center(),
        );
    }
    // The route's first room is where the player starts.
    let first = at(route[0].0, route[0].1);
    rooms.swap(0, first);
    finish(map, rooms)
}

/// Lays a room in `cell`: a template, or a plain hall the template set
/// lacks, at a random spot with a wall margin. Returns the room's rectangle.
fn room_in(rng: &mut GameRng, map: &mut Map, cell: Rect) -> Rect {
    let pick = rng.below(u32::try_from(TEMPLATES.len()).unwrap_or(1) + 1) as usize;
    let rows: Option<&[&str]> = TEMPLATES.get(pick).copied();
    let (w, h) = match rows {
        Some(rows) => (
            i32::try_from(rows[0].len()).unwrap_or(1),
            i32::try_from(rows.len()).unwrap_or(1),
        ),
        None => (
            rng.range_inclusive(6, cell.w - 4),
            rng.range_inclusive(4, cell.h - 4),
        ),
    };
    let room = Rect {
        x: cell.x + 1 + rng.range_inclusive(0, (cell.w - 2 - w).max(0)),
        y: cell.y + 1 + rng.range_inclusive(0, (cell.h - 2 - h).max(0)),
        w,
        h,
    };
    carve(map, room);
    if let Some(rows) = rows {
        for (dy, row) in rows.iter().enumerate() {
            for (dx, ch) in row.chars().enumerate() {
                if ch == '#' {
                    let p = Pos::new(
                        room.x + i32::try_from(dx).unwrap_or(0),
                        room.y + i32::try_from(dy).unwrap_or(0),
                    );
                    map.set(p, Tile::Wall);
                }
            }
        }
    }
    room
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_keeps_its_edge_and_center_clear() {
        for rows in TEMPLATES {
            let (w, h) = (rows[0].len(), rows.len());
            assert!(rows.iter().all(|r| r.len() == w), "ragged template");
            let at = |x: usize, y: usize| rows[y].as_bytes()[x];
            for x in 0..w {
                assert_eq!(at(x, 0), b'.');
                assert_eq!(at(x, h - 1), b'.');
            }
            for y in 0..h {
                assert_eq!(at(0, y), b'.');
                assert_eq!(at(w - 1, y), b'.');
            }
            assert_eq!(at(w / 2, h / 2), b'.', "center");
        }
    }
}
