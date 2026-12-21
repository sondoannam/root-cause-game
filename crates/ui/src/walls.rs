//! Walls joined into lines: each wall the player knows of is drawn with the
//! box-drawing character that links it to the walls beside it, in its
//! layer's [`LineStyle`].
//!
//! Two walls link only where they face the same known floor. So a room's
//! wall runs as one line round it, while the two faces of a thick wall
//! between rooms stay two lines instead of a ladder, and a wall the player
//! hasn't seen past adds nothing. Walls with no known floor beside them are
//! the inside of solid rock and are drawn blank. Doors and firewalls sit in
//! the wall line, so the walls on either side link to them.

use root_cause_core::{Dir, Pos, Tile};

use crate::style::LineStyle;

/// A link to the wall above.
pub const N: u8 = 1;
/// A link to the wall on the right.
pub const E: u8 = 2;
/// A link to the wall below.
pub const S: u8 = 4;
/// A link to the wall on the left.
pub const W: u8 = 8;

/// What a cell holds, as far as the player knows.
pub type Known<'a> = &'a dyn Fn(Pos) -> Option<Tile>;

const fn is_wall(tile: Tile) -> bool {
    matches!(tile, Tile::Wall)
}

/// Tiles that stand in a wall line, which walls link to.
const fn in_line(tile: Tile) -> bool {
    matches!(
        tile,
        Tile::Wall | Tile::Door | Tile::ShutDoor | Tile::Firewall
    )
}

/// A known cell something could stand on (or will, once a door opens).
fn is_open(known: Known, at: Pos) -> bool {
    known(at).is_some_and(|t| !is_wall(t))
}

/// Whether the wall at `at` borders a known floor, so it is a face and not
/// solid rock.
pub fn is_face(known: Known, at: Pos) -> bool {
    Dir::ALL.into_iter().any(|d| is_open(known, at.step(d)))
}

/// Which way the wall at `at` links, as [`N`], [`E`], [`S`] and [`W`] bits.
pub fn mask(known: Known, at: Pos) -> u8 {
    let mut mask = 0;
    for (dir, bit) in [(Dir::N, N), (Dir::E, E), (Dir::S, S), (Dir::W, W)] {
        let next = at.step(dir);
        let Some(tile) = known(next) else { continue };
        let links = if is_wall(tile) {
            shares_floor(known, at, next)
        } else {
            in_line(tile)
        };
        if links {
            mask |= bit;
        }
    }
    mask
}

/// Whether two side-by-side walls both touch one known floor. A door
/// doesn't count, or the two faces of a wall a door goes through would
/// link across it.
fn shares_floor(known: Known, a: Pos, b: Pos) -> bool {
    Dir::ALL.into_iter().map(|d| a.step(d)).any(|p| {
        p != b && p.chebyshev(b) <= 1 && known(p).is_some_and(|t| t.is_walkable() && !in_line(t))
    })
}

/// The character for a wall linking `mask` ways in `lines`.
pub const fn glyph(mask: u8, lines: LineStyle) -> char {
    // Straights, corners, tees and the cross, per style.
    let set: [char; 11] = match lines {
        LineStyle::Round => ['─', '│', '╭', '╮', '╰', '╯', '├', '┤', '┬', '┴', '┼'],
        LineStyle::Thin => ['─', '│', '┌', '┐', '└', '┘', '├', '┤', '┬', '┴', '┼'],
        LineStyle::Double => ['═', '║', '╔', '╗', '╚', '╝', '╠', '╣', '╦', '╩', '╬'],
        LineStyle::Heavy => ['━', '┃', '┏', '┓', '┗', '┛', '┣', '┫', '┳', '┻', '╋'],
        LineStyle::Broken => ['┅', '┇', '┏', '┓', '┗', '┛', '┣', '┫', '┳', '┻', '╋'],
    };
    match mask & 0b1111 {
        // A pillar.
        0 => '▪',
        // Lines, and their loose ends.
        E | W | 0b1010 => set[0],
        N | S | 0b0101 => set[1],
        0b0110 => set[2],
        0b1100 => set[3],
        0b0011 => set[4],
        0b1001 => set[5],
        0b0111 => set[6],
        0b1101 => set[7],
        0b1110 => set[8],
        0b1011 => set[9],
        _ => set[10],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use root_cause_core::Map;

    const STYLES: [LineStyle; 5] = [
        LineStyle::Round,
        LineStyle::Thin,
        LineStyle::Double,
        LineStyle::Heavy,
        LineStyle::Broken,
    ];

    /// Which ways a glyph reaches, read off its shape.
    fn reaches(c: char) -> u8 {
        match c {
            '▪' => 0,
            '─' | '═' | '━' | '┅' => E | W,
            '│' | '║' | '┃' | '┇' => N | S,
            '╭' | '┌' | '╔' | '┏' => E | S,
            '╮' | '┐' | '╗' | '┓' => S | W,
            '╰' | '└' | '╚' | '┗' => N | E,
            '╯' | '┘' | '╝' | '┛' => N | W,
            '├' | '╠' | '┣' => N | E | S,
            '┤' | '╣' | '┫' => N | S | W,
            '┬' | '╦' | '┳' => E | S | W,
            '┴' | '╩' | '┻' => N | E | W,
            '┼' | '╬' | '╋' => N | E | S | W,
            other => panic!("unexpected wall glyph {other:?}"),
        }
    }

    #[test]
    fn every_mask_joins_where_it_links() {
        for lines in STYLES {
            for mask in 0..16u8 {
                let reach = reaches(glyph(mask, lines));
                // A wall with one link is drawn as a whole line through it.
                let want = match mask {
                    N | S => N | S,
                    E | W => E | W,
                    m => m,
                };
                assert_eq!(reach, want, "{lines:?} mask {mask:04b}");
            }
        }
    }

    #[test]
    fn every_style_has_its_own_line() {
        let lines: Vec<char> = STYLES.iter().map(|l| glyph(E | W, *l)).collect();
        assert_eq!(lines, ['─', '─', '═', '━', '┅']);
        assert_ne!(
            glyph(E | S, LineStyle::Round),
            glyph(E | S, LineStyle::Thin)
        );
    }

    /// Draws every known wall of `text` joined, the rest as it is.
    fn draw(text: &str, lines: LineStyle) -> String {
        let (map, _) = Map::parse(text).expect("map");
        let known = |p: Pos| map.contains(p).then(|| map.tile(p));
        let mut out = String::new();
        for y in 0..map.height() {
            for x in 0..map.width() {
                let at = Pos::new(x, y);
                let tile = map.tile(at);
                out.push(if tile != Tile::Wall {
                    tile.glyph()
                } else if is_face(&known, at) {
                    glyph(mask(&known, at), lines)
                } else {
                    ' '
                });
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn a_room() {
        insta::assert_snapshot!(draw(
            "\
#######
#.....#
#.@...#
#.....#
###/###",
            LineStyle::Round,
        ));
    }

    #[test]
    fn a_corridor() {
        insta::assert_snapshot!(draw(
            "\
###########
#...#######
#.@.......#
#...###.###
#####.#.#..
#####.....#
###########",
            LineStyle::Thin,
        ));
    }

    #[test]
    fn two_rooms_back_to_back() {
        insta::assert_snapshot!(draw(
            "\
##########
#...##...#
#.@.##...#
#...+#...#
#...##...#
##########",
            LineStyle::Double,
        ));
    }

    #[test]
    fn a_cave() {
        insta::assert_snapshot!(draw(
            "\
############
###....#####
##..@....###
#...##.....#
##.####...##
#....#....##
###......###
############",
            LineStyle::Heavy,
        ));
    }

    #[test]
    fn a_vault() {
        insta::assert_snapshot!(draw(
            "\
###########
#.........#
#.#######.#
#.#.....#.#
#.#..@..≡.#
#.#.....#.#
#.#######.#
#.........#
###########",
            LineStyle::Broken,
        ));
    }

    #[test]
    fn an_open_door_in_a_thick_wall_is_not_shared_floor() {
        let (map, _) = Map::parse(
            "\
##########
#...##...#
#.@./#...#
#...##...#
##########",
        )
        .expect("map");
        let known = |p: Pos| map.contains(p).then(|| map.tile(p));
        // The two faces above the door don't link across the wall...
        assert_eq!(mask(&known, Pos::new(4, 1)) & E, 0);
        assert_eq!(mask(&known, Pos::new(5, 1)) & W, 0);
        // ...but the wall beside the door links to it.
        assert_eq!(mask(&known, Pos::new(4, 1)) & S, S);
        assert_eq!(mask(&known, Pos::new(5, 2)) & W, W);
    }

    #[test]
    fn unknown_cells_link_nothing() {
        let (map, _) = Map::parse("#####\n#.@.#\n#####").expect("map");
        // Only the middle of the room is known.
        let known = |p: Pos| (p.x == 2).then(|| map.tile(p));
        let at = Pos::new(2, 0);
        assert!(is_face(&known, at));
        assert_eq!(mask(&known, at), 0);
    }
}
