//! The crafted look of everything walkable: floors textured from the run's
//! seed, and a glyph of its own for each special tile.
//!
//! The texture is a hash of the seed, the depth and the cell, so the same
//! run looks the same in the terminal, over SSH and in the browser, and a
//! floor doesn't change as the player walks on it. Code dust is rare and
//! drawn in the floor's color, and its glyphs are kept apart from every
//! glyph that means something (a test holds them apart).

use root_cause_core::{Pos, Tile};

use crate::style::LayerStyle;

/// Glyphs that already mean something on the map: bugs, items, tiles,
/// fields and markers. Texture never uses them.
#[cfg(test)]
const MEANINGFUL: &str = "@ABCDEFGHJKLMNOPQRSTUVWXZhΩ1%$?/&([=,+!*~^≈░·:§≡»«#.>zcdxbkplmf◊◇▼▓›‹▪";

/// One in this many floor cells is a gap.
const GAP_ONE_IN: u64 = 7;
/// One in this many floor cells carries a speck of code dust.
const DUST_ONE_IN: u64 = 40;

/// SplitMix64, enough to scatter texture evenly.
pub(crate) const fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A stable number for one cell of one floor of one run.
#[allow(clippy::cast_sign_loss)]
pub(crate) fn cell_hash(seed: u64, depth: u32, at: Pos) -> u64 {
    let place = (u64::from(at.x as u32) << 32) | u64::from(at.y as u32);
    mix(mix(seed ^ u64::from(depth).rotate_left(48)) ^ place)
}

/// The floor's character at `at`: a dot, a gap, or now and then dust.
pub fn floor(style: &LayerStyle, seed: u64, depth: u32, at: Pos) -> char {
    let h = cell_hash(seed, depth, at);
    if h.is_multiple_of(DUST_ONE_IN) {
        let dust: Vec<char> = style.dust.chars().collect();
        let pick = (h >> 32) % dust.len() as u64;
        return dust[usize::try_from(pick).unwrap_or(0)];
    }
    if (h >> 8).is_multiple_of(GAP_ONE_IN) {
        ' '
    } else {
        '.'
    }
}

/// Whether a floor out of sight keeps its grain: about half do, so what
/// the player remembers reads as sparser than what they see.
pub fn remembered(seed: u64, depth: u32, at: Pos) -> bool {
    (cell_hash(seed, depth, at) >> 16).is_multiple_of(2)
}

/// The crafted character of a tile other than a wall or a floor.
pub const fn glyph(tile: Tile) -> char {
    match tile {
        Tile::StairsDown => '▼',
        Tile::ConveyorEast => '›',
        Tile::ConveyorWest => '‹',
        Tile::Privileged => '◇',
        Tile::Firewall => '▓',
        // The fog is `░`, so burnable old code keeps its colons.
        Tile::Legacy => ':',
        Tile::Tangle => '§',
        Tile::Door => '/',
        Tile::ShutDoor => '+',
        // Drawn by `walls` and [`floor`]; these are the plain glyphs.
        Tile::Wall => '#',
        Tile::Floor => '.',
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::layer_style;
    use root_cause_core::Layer;

    const TILES: [Tile; 11] = [
        Tile::Floor,
        Tile::Wall,
        Tile::StairsDown,
        Tile::Legacy,
        Tile::ConveyorEast,
        Tile::ConveyorWest,
        Tile::Privileged,
        Tile::Door,
        Tile::ShutDoor,
        Tile::Tangle,
        Tile::Firewall,
    ];

    #[test]
    fn every_tile_kind_has_its_own_glyph() {
        let glyphs: Vec<char> = TILES.iter().map(|t| glyph(*t)).collect();
        for (i, g) in glyphs.iter().enumerate() {
            assert!(!g.is_whitespace(), "{:?} has no glyph", TILES[i]);
            assert_eq!(
                glyphs.iter().filter(|o| *o == g).count(),
                1,
                "{:?} shares its glyph",
                TILES[i]
            );
        }
    }

    #[test]
    fn dust_never_looks_like_something() {
        for layer in Layer::ALL {
            for c in layer_style(layer).dust.chars() {
                assert!(!MEANINGFUL.contains(c), "{}: dust {c:?}", layer.name());
                assert!(!c.is_ascii_alphanumeric(), "{}: dust {c:?}", layer.name());
            }
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_texture() {
        let style = layer_style(Layer::Services);
        let draw = |seed, depth| -> String {
            (0..40)
                .flat_map(|y| (0..40).map(move |x| Pos::new(x, y)))
                .map(|p| floor(&style, seed, depth, p))
                .collect()
        };
        assert_eq!(draw(7, 3), draw(7, 3));
        assert_ne!(draw(7, 3), draw(8, 3));
        assert_ne!(draw(7, 3), draw(7, 4));
    }

    #[test]
    fn texture_is_mostly_dots() {
        let style = layer_style(Layer::Frontend);
        let cells: Vec<char> = (0..100)
            .flat_map(|y| (0..100).map(move |x| Pos::new(x, y)))
            .map(|p| floor(&style, 42, 1, p))
            .collect();
        let count = |f: &dyn Fn(char) -> bool| cells.iter().filter(|c| f(**c)).count();
        let dots = count(&|c| c == '.');
        let gaps = count(&|c| c == ' ');
        let dust = cells.len() - dots - gaps;
        // About 6 in 7 dots, 1 in 7 gaps, 1 in 40 dust.
        assert!((8000..8800).contains(&dots), "dots {dots}");
        assert!((1000..1700).contains(&gaps), "gaps {gaps}");
        assert!((150..400).contains(&dust), "dust {dust}");
    }
}
