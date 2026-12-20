//! The tile map of one depth.

use crate::geom::Pos;

/// What a cell is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tile {
    /// Walkable.
    Floor,
    /// Blocks movement.
    Wall,
    /// Walkable; leads to the next depth.
    StairsDown,
    /// Walkable, and it burns: fire spreads across it.
    Legacy,
    /// Walkable; a Message Queue lane that carries whoever stands on it one
    /// tile east each turn.
    ConveyorEast,
    /// The same, carrying west.
    ConveyorWest,
    /// Walkable; Kernel space, which hurts anything that isn't root.
    Privileged,
    /// Walkable; an open door (see [`crate::door`]).
    Door,
    /// A shut door: blocks movement and sight like a wall.
    ShutDoor,
    /// Walkable; floor a Spaghetti Code tangled, which takes two turns to
    /// step onto.
    Tangle,
    /// A firewall the player put up: blocks movement and sight until it
    /// comes down.
    Firewall,
}

impl Tile {
    /// Whether an actor can stand here.
    pub const fn is_walkable(self) -> bool {
        !matches!(self, Tile::Wall | Tile::ShutDoor | Tile::Firewall)
    }

    /// Where a conveyor carries whoever stands on it.
    pub const fn conveys(self) -> Option<crate::geom::Dir> {
        match self {
            Tile::ConveyorEast => Some(crate::geom::Dir::E),
            Tile::ConveyorWest => Some(crate::geom::Dir::W),
            _ => None,
        }
    }

    /// The tile's character in text maps and on screen.
    pub const fn glyph(self) -> char {
        match self {
            Tile::Wall => '#',
            Tile::Floor => '.',
            Tile::StairsDown => '>',
            Tile::Legacy => ':',
            Tile::ConveyorEast => '»',
            Tile::ConveyorWest => '«',
            Tile::Privileged => '%',
            Tile::Door => '/',
            Tile::ShutDoor => '+',
            Tile::Tangle => '§',
            Tile::Firewall => '≡',
        }
    }
}

/// A rectangular grid of tiles. Cells outside it count as walls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Map {
    width: i32,
    height: i32,
    tiles: Vec<Tile>,
}

/// Why a text map could not be parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MapParseError {
    /// The text has no rows.
    Empty,
    /// Row `row` has a different width than the first row.
    Ragged {
        /// Zero-based row index.
        row: usize,
    },
    /// An unknown character.
    UnknownGlyph {
        /// The character.
        glyph: char,
        /// Where it is.
        at: Pos,
    },
    /// No `@` or more than one.
    StartCount(usize),
    /// The map does not fit in `i32` coordinates.
    TooLarge,
}

impl Map {
    /// A map of `width` by `height` walls.
    pub fn filled(width: i32, height: i32, tile: Tile) -> Self {
        let cells = usize::try_from(width.max(0)).unwrap_or(0)
            * usize::try_from(height.max(0)).unwrap_or(0);
        Self {
            width: width.max(0),
            height: height.max(0),
            tiles: vec![tile; cells],
        }
    }

    /// Parses [`Tile::glyph`] characters and one `@` (floor, the start).
    /// Returns the map and the start.
    pub fn parse(text: &str) -> Result<(Self, Pos), MapParseError> {
        // `lines()` already drops one final newline; an empty row inside the map is
        // kept so the width check rejects it.
        let rows: Vec<&str> = text.lines().collect();
        let first = rows.first().ok_or(MapParseError::Empty)?;
        let width = first.chars().count();
        let mut tiles = Vec::with_capacity(width * rows.len());
        let mut starts = Vec::new();
        for (y, row) in rows.iter().enumerate() {
            if row.chars().count() != width {
                return Err(MapParseError::Ragged { row: y });
            }
            for (x, glyph) in row.chars().enumerate() {
                let at = Pos::new(
                    i32::try_from(x).map_err(|_| MapParseError::TooLarge)?,
                    i32::try_from(y).map_err(|_| MapParseError::TooLarge)?,
                );
                tiles.push(match glyph {
                    '#' => Tile::Wall,
                    '.' => Tile::Floor,
                    '>' => Tile::StairsDown,
                    ':' => Tile::Legacy,
                    '§' => Tile::Tangle,
                    '≡' => Tile::Firewall,
                    '»' => Tile::ConveyorEast,
                    '«' => Tile::ConveyorWest,
                    '%' => Tile::Privileged,
                    '/' => Tile::Door,
                    '+' => Tile::ShutDoor,
                    '@' => {
                        starts.push(at);
                        Tile::Floor
                    }
                    _ => return Err(MapParseError::UnknownGlyph { glyph, at }),
                });
            }
        }
        if starts.len() != 1 {
            return Err(MapParseError::StartCount(starts.len()));
        }
        let map = Self {
            width: i32::try_from(width).map_err(|_| MapParseError::TooLarge)?,
            height: i32::try_from(rows.len()).map_err(|_| MapParseError::TooLarge)?,
            tiles,
        };
        Ok((map, starts[0]))
    }

    /// Columns.
    pub const fn width(&self) -> i32 {
        self.width
    }

    /// Rows.
    pub const fn height(&self) -> i32 {
        self.height
    }

    /// Whether `pos` is on the map.
    pub const fn contains(&self, pos: Pos) -> bool {
        pos.x >= 0 && pos.y >= 0 && pos.x < self.width && pos.y < self.height
    }

    fn index(&self, pos: Pos) -> Option<usize> {
        if !self.contains(pos) {
            return None;
        }
        usize::try_from(pos.y * self.width + pos.x).ok()
    }

    /// The tile at `pos`; walls outside the map.
    pub fn tile(&self, pos: Pos) -> Tile {
        self.index(pos).map_or(Tile::Wall, |i| self.tiles[i])
    }

    /// Sets the tile at `pos`; ignored outside the map.
    pub fn set(&mut self, pos: Pos, tile: Tile) {
        if let Some(i) = self.index(pos) {
            self.tiles[i] = tile;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_walls_floor_and_start() {
        let (map, start) = Map::parse("###\n#@#\n#.#\n###\n").unwrap();
        assert_eq!((map.width(), map.height()), (3, 4));
        assert_eq!(start, Pos::new(1, 1));
        assert_eq!(map.tile(start), Tile::Floor);
        assert_eq!(map.tile(Pos::new(1, 2)), Tile::Floor);
        assert_eq!(map.tile(Pos::new(0, 0)), Tile::Wall);
    }

    #[test]
    fn outside_is_wall() {
        let (map, _) = Map::parse("@.").unwrap();
        assert_eq!(map.tile(Pos::new(-1, 0)), Tile::Wall);
        assert_eq!(map.tile(Pos::new(2, 0)), Tile::Wall);
    }

    #[test]
    fn rejects_bad_maps() {
        assert_eq!(Map::parse(""), Err(MapParseError::Empty));
        assert_eq!(Map::parse("@.\n."), Err(MapParseError::Ragged { row: 1 }));
        assert_eq!(
            Map::parse("@.\n\n.."),
            Err(MapParseError::Ragged { row: 1 })
        );
        assert_eq!(Map::parse(".."), Err(MapParseError::StartCount(0)));
        assert_eq!(
            Map::parse("@x"),
            Err(MapParseError::UnknownGlyph {
                glyph: 'x',
                at: Pos::new(1, 0)
            })
        );
    }
}
