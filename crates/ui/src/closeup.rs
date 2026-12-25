//! The close-up board: each tile 4x4 pixels, drawn as 4x2 cells of half
//! blocks (`crate::pixels`).
//!
//! Walls stand up with a lit cap and, where a floor lies in front of them, a
//! face of code; floors carry a grain from the run's seed; each special tile
//! has its own small picture. What is in sight is lit pixel by pixel by the
//! lamps (`crate::lamps`), walls casting shadows; what is remembered is cold
//! and flat; the unknown is dark, with faint code drifting through it.
//!
//! A camera with a dead zone picks which tiles show: it moves only when the
//! player comes near an edge of the view, so most moves change only the few
//! tiles round the player (and over SSH, only their bytes).

use ratatui::layout::Rect;
use ratatui::style::Color;
use root_cause_core::{Game, Kind, Pos, Tile};

use crate::floors::{cell_hash, mix};
use crate::lamps::Lamps;
use crate::light::to_rgb;
use crate::palette::Palette;
use crate::pixels::{Canvas, Rgb};
use crate::style::{BACKGROUND, LayerStyle};

/// How big a tile is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scale {
    /// Cells across one tile.
    pub cols: u16,
    /// Cells down one tile (two pixels each).
    pub rows: u16,
    /// Pixels a side of one tile.
    pub px: usize,
}

/// The close-up: 4x4 pixels a tile.
pub const CLOSE: Scale = Scale {
    cols: 4,
    rows: 2,
    px: 4,
};
/// The whole floor: 2x2 pixels a tile.
pub const WHOLE: Scale = Scale {
    cols: 2,
    rows: 1,
    px: 2,
};

/// Pixels a side of a close-up tile, which tile pictures are drawn for.
const PX: usize = 4;

/// Where the close-up was last drawn, so the camera can stay put and a
/// mouse click lands on the tile under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn {
    /// The depth it showed.
    pub depth: u32,
    /// The map tile at the top left of the view.
    pub origin: Pos,
    /// The screen area of the map.
    pub area: Rect,
    /// How big a tile was drawn.
    pub scale: Scale,
}

impl Drawn {
    /// The tile under screen cell `col`, `row`, if it is on the board.
    pub fn tile_at(&self, col: u16, row: u16) -> Option<Pos> {
        let (a, s) = (self.area, self.scale);
        let (cols, rows) = view_tiles(a, s);
        let inside =
            col >= a.x && row >= a.y && col < a.x + cols * s.cols && row < a.y + rows * s.rows;
        inside.then(|| {
            Pos::new(
                self.origin.x + i32::from((col - a.x) / s.cols),
                self.origin.y + i32::from((row - a.y) / s.rows),
            )
        })
    }

    /// The screen cell at the top left of `at`'s tile, if it shows.
    #[cfg(test)]
    pub fn cell_of(&self, at: Pos) -> Option<(u16, u16)> {
        let (s, (cols, rows)) = (self.scale, view_tiles(self.area, self.scale));
        let (tx, ty) = (at.x - self.origin.x, at.y - self.origin.y);
        let (Ok(tx), Ok(ty)) = (u16::try_from(tx), u16::try_from(ty)) else {
            return None;
        };
        (tx < cols && ty < rows).then(|| (self.area.x + tx * s.cols, self.area.y + ty * s.rows))
    }
}

/// How many whole tiles fit across and down `area` at `scale`.
pub const fn view_tiles(area: Rect, scale: Scale) -> (u16, u16) {
    (area.width / scale.cols, area.height / scale.rows)
}

/// The view's top left tile for a player at `player`, given where it was
/// last (`last`, on the same depth). Inside the dead zone (more than a
/// quarter of the view from every edge, at least two tiles) the view stays;
/// past it, it moves just enough. A map smaller than the view is centered.
pub fn follow(last: Option<Pos>, map: (i32, i32), view: (i32, i32), player: Pos) -> Pos {
    let axis = |last: Option<i32>, map: i32, view: i32, me: i32| {
        if map <= view {
            return -(view - map) / 2;
        }
        let margin = (view / 4).max(2).min((view - 1) / 2);
        let mut origin = last.unwrap_or(me - view / 2);
        if me - origin < margin {
            origin = me - margin;
        }
        if origin + view - 1 - me < margin {
            origin = me + margin + 1 - view;
        }
        origin.clamp(0, map - view)
    };
    Pos::new(
        axis(last.map(|p| p.x), map.0, view.0, player.x),
        axis(last.map(|p| p.y), map.1, view.1, player.y),
    )
}

/// The colors a board is painted with: the layer's own and the palette's
/// shared ones, as light.
struct Inks {
    floor: Rgb,
    wall: Rgb,
    light: Rgb,
    stairs: Rgb,
    item: Rgb,
    danger: Rgb,
    legacy: Rgb,
    fire: Rgb,
    ember: Rgb,
    water: Rgb,
    fog: Rgb,
}

impl Inks {
    fn new(style: &LayerStyle, palette: &Palette) -> Self {
        let of = |c: Color| Rgb::from_bytes(to_rgb(c).unwrap_or(BACKGROUND));
        Self {
            floor: Rgb::from_bytes(style.floor),
            wall: Rgb::from_bytes(style.wall),
            light: Rgb::from_bytes(style.light),
            stairs: of(palette.stairs),
            item: of(palette.item),
            danger: of(palette.danger),
            legacy: of(palette.legacy),
            fire: of(palette.fire),
            ember: of(palette.ember),
            water: of(palette.water),
            fog: of(palette.fog),
        }
    }
}

/// The dark where nothing is known.
const VOID: Rgb = Rgb::new(0.04, 0.047, 0.063);
/// What a remembered tile is seen through: cold and dim.
const COLD: Rgb = Rgb::new(0.36, 0.42, 0.6);

/// A number from 0 to 1, from `h`.
#[allow(clippy::cast_precision_loss)]
fn unit(h: u64) -> f32 {
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// The whole board seen from `origin`: `cols` by `rows` tiles of `game`,
/// lit by `lamps`. `phase` moves what drifts (code in the unknown,
/// conveyors, fire, water); it is 0 on a still screen.
#[allow(
    clippy::cast_possible_wrap,
    clippy::cast_possible_truncation,
    clippy::too_many_arguments
)]
pub fn paint(
    game: &Game,
    origin: Pos,
    (cols, rows): (u16, u16),
    scale: Scale,
    lamps: &Lamps,
    style: &LayerStyle,
    palette: &Palette,
    phase: u64,
) -> Canvas {
    let inks = Inks::new(style, palette);
    let n = scale.px;
    let mut canvas = Canvas::new(usize::from(cols) * n, usize::from(rows) * n);
    let map = game.map();
    let known = |at: Pos| {
        (map.contains(at) && (game.explored().is_visible(at) || game.visible().is_visible(at)))
            .then(|| map.tile(at))
    };
    let seed = game.seed();
    let depth = game.depth();
    // Looking for fields means a look at the whole map; once is enough.
    let calm = game.fields().is_calm();
    for ty in 0..i32::from(rows) {
        for tx in 0..i32::from(cols) {
            let at = Pos::new(origin.x + tx, origin.y + ty);
            let seen = game.visible().is_visible(at);
            let tile = known(at);
            // What the tile needs from round it and from the light, worked
            // out once for its 16 pixels.
            let near = Near::of(at, &known);
            let fog_edge = tile.is_none() && !seen && fog_edge(game, at);
            let h = cell_hash(seed, depth, at);
            for py in 0..n {
                for px_ in 0..n {
                    let (x, y) = (tx as usize * n + px_, ty as usize * n + py);
                    // The tile's picture is drawn for 4x4; a smaller scale
                    // samples it.
                    let (lx, ly) = (px_ * PX / n + PX / n / 2, py * PX / n + PX / n / 2);
                    let c = match tile {
                        None if fog_edge => inks.fog * 0.55,
                        None => unknown(at, lx, ly, phase, &inks),
                        Some(tile) => {
                            let px = mix(h ^ ((lx as u64) << 8 | ly as u64));
                            let here = Here {
                                at,
                                lx,
                                ly,
                                h,
                                px,
                                phase,
                            };
                            if seen {
                                let (albedo, glow) = surface(tile, &here, &near, &inks);
                                #[allow(clippy::cast_precision_loss)]
                                let (wx, wy) = (
                                    at.x as f32 + (px_ as f32 + 0.5) / n as f32,
                                    at.y as f32 + (py as f32 + 0.5) / n as f32,
                                );
                                let c = albedo.tint(lamps.at(game, at, wx, wy)) * 1.3 + glow;
                                if calm {
                                    c
                                } else {
                                    fields(game, &here, c, &inks)
                                }
                            } else {
                                // Remembered: flat (the tile's own color,
                                // without its grain) and cold; brighter on
                                // the whole floor, which is for finding
                                // your way.
                                let flat = surface(tile, &Here { px: 0, ..here }, &near, &inks).0;
                                flat.tint(COLD) * if n < PX { 1.6 } else { 0.85 }
                            }
                        }
                    };
                    canvas.set(x, y, c);
                }
            }
        }
    }
    canvas
}

/// One pixel of one tile: where it is and the numbers its texture comes
/// from.
#[derive(Clone, Copy)]
struct Here {
    at: Pos,
    lx: usize,
    ly: usize,
    /// The tile's hash, from the seed and depth.
    h: u64,
    /// The pixel's own hash; 0 for no grain.
    px: u64,
    phase: u64,
}

/// Whether `at`, unknown and out of sight, is fog standing next to a tile in
/// sight: the wall of fog the player sees, though not into.
fn fog_edge(game: &Game, at: Pos) -> bool {
    game.map().contains(at)
        && game.fields().blocks_sight(at)
        && root_cause_core::Dir::ALL
            .iter()
            .any(|d| game.visible().is_visible(at.step(*d)))
}

/// A pixel where nothing is known: dark, with now and then a speck of code
/// drifting down.
#[allow(clippy::cast_possible_wrap)]
fn unknown(at: Pos, lx: usize, ly: usize, phase: u64, inks: &Inks) -> Rgb {
    let wx = (at.x * 4 + lx as i32).unsigned_abs();
    let wy = i64::from(at.y) * 4 + ly as i64 - i64::try_from(phase).unwrap_or(0);
    let h = mix((u64::from(wx) << 32) ^ wy.unsigned_abs() ^ 0x5eed);
    if h.is_multiple_of(61) {
        inks.floor * 0.22
    } else {
        VOID
    }
}

/// What a tile's picture depends on round it.
#[derive(Clone, Copy)]
struct Near {
    /// A wall to the north, east and west.
    wall_n: bool,
    wall_e: bool,
    wall_w: bool,
    /// Something known and not a wall to the south: a wall there shows
    /// its face.
    open_s: bool,
    /// Something known and not a wall on any side: a wall is a face, not
    /// rock.
    open_any: bool,
}

impl Near {
    fn of(at: Pos, known: &dyn Fn(Pos) -> Option<Tile>) -> Self {
        use root_cause_core::Dir;
        let wall = |d: Dir| known(at.step(d)) == Some(Tile::Wall);
        let open = |d: Dir| known(at.step(d)).is_some_and(|t| t != Tile::Wall);
        Self {
            wall_n: wall(Dir::N),
            wall_e: wall(Dir::E),
            wall_w: wall(Dir::W),
            open_s: open(Dir::S),
            open_any: Dir::ALL.into_iter().any(open),
        }
    }
}

/// The color of a surface before light, and what it gives off itself.
fn surface(tile: Tile, h: &Here, near: &Near, inks: &Inks) -> (Rgb, Rgb) {
    let (lx, ly) = (h.lx, h.ly);
    let grain = |amount: f32| 1.0 - amount / 2.0 + amount * unit(h.px);
    let none = Rgb::BLACK;
    let floor = || {
        let mut a = inks.floor * (0.42 * (0.92 + 0.16 * unit(h.h)) * grain(0.12));
        if lx == 0 || ly == 0 {
            a = a * 0.78;
        }
        // Now and then a speck of the layer's code in the grain.
        if h.h.is_multiple_of(23) && ly == 2 && lx == 2 {
            a = a * 1.3;
        }
        // Contact shadow under a wall.
        if near.wall_n {
            a = a * [0.45, 0.75, 1.0, 1.0][ly];
        }
        a
    };
    match tile {
        Tile::Wall => {
            if !near.open_any {
                // Solid rock behind a face stays dark.
                return (VOID * 0.6, none);
            }
            if near.open_s && ly >= 2 {
                // The face: a line of code in the layer's colors.
                let run = mix(h.h ^ (lx as u64 / 2 + 1) ^ ((ly as u64) << 4));
                let ink = [inks.light, inks.floor * 2.0, inks.wall * 1.4]
                    [usize::try_from(run % 3).unwrap_or(0)];
                let base = inks.wall * 0.2;
                let a = if run.is_multiple_of(4) || h.px == 0 {
                    base
                } else {
                    base.mix(ink * 0.5, 0.45)
                };
                (if ly == 3 { a * 0.7 } else { a }, none)
            } else {
                let mut a = inks.wall * (0.42 * grain(0.1));
                if ly == 0 && !near.wall_n {
                    a = a * 1.25;
                }
                if (lx == 0 && !near.wall_w) || (lx == 3 && !near.wall_e) {
                    a = a * 0.8;
                }
                (a, none)
            }
        }
        Tile::Floor => (floor(), none),
        Tile::StairsDown => {
            // Steps going down, each edge lit, brighter toward a light at
            // the bottom; the sides darker.
            #[allow(clippy::cast_precision_loss)]
            let step = ly as f32 / 3.0;
            let side = if lx == 0 || lx == 3 { 0.6 } else { 1.0 };
            let edge = if ly % 2 == 0 { 1.0 } else { 0.55 };
            (
                inks.stairs * (0.12 * side),
                inks.stairs * ((0.2 + 0.6 * step) * side * edge),
            )
        }
        Tile::ConveyorEast | Tile::ConveyorWest => {
            // A chevron pointing the way it carries, moving along.
            let east = tile == Tile::ConveyorEast;
            let shift = usize::try_from(h.phase % 4).unwrap_or(0);
            let col = if east {
                (lx + PX - shift) % PX
            } else {
                (lx + shift) % PX
            };
            let arrow = [1, 2, 2, 1][ly];
            let at = if east { arrow } else { 3 - arrow };
            let a = if col == at {
                inks.wall * 0.9
            } else {
                floor() * 0.8
            };
            (a, none)
        }
        Tile::Legacy => (inks.legacy * (0.32 * grain(0.5)), none),
        Tile::Tangle => {
            let knot = (lx + ly) % 3 == 0 || (lx + 3 - ly) % 3 == 0;
            (
                if knot {
                    inks.legacy * 0.6
                } else {
                    floor() * 0.7
                },
                none,
            )
        }
        Tile::Privileged => {
            let check = (lx + ly) % 2 == 0;
            (inks.danger * if check { 0.34 } else { 0.2 }, none)
        }
        Tile::Firewall => {
            // Bricks, the rows offset.
            let mortar = ly % 2 == 0 || (lx + ly / 2 * 2) % 4 == 0;
            (inks.item * if mortar { 0.22 } else { 0.48 }, none)
        }
        Tile::Door => {
            // An open door: posts either side of the floor.
            if lx == 0 || lx == 3 {
                (inks.item * 0.55, none)
            } else {
                (floor(), none)
            }
        }
        Tile::ShutDoor => {
            let bar = ly == 1 || ly == 2;
            (inks.danger * if bar { 0.6 } else { 0.35 }, none)
        }
    }
}

/// Smooth noise in 0..1 over the plane, one lattice point every `cell`
/// pixels, blended between them: what moves fog and flames. Only sums and
/// products of hashes, so it is the same on every machine.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_wrap)]
fn smooth(seed: u64, x: i64, y: i64, cell: i64) -> f32 {
    let (cx, cy) = (x.div_euclid(cell), y.div_euclid(cell));
    let (fx, fy) = (
        x.rem_euclid(cell) as f32 / cell as f32,
        y.rem_euclid(cell) as f32 / cell as f32,
    );
    let corner = |dx: i64, dy: i64| {
        let k = ((cx + dx) as u64).wrapping_mul(0x9E37_79B9) ^ ((cy + dy) as u64).rotate_left(29);
        unit(mix(seed ^ k))
    };
    // Smoothstep, so the lattice does not show.
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let top = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * sx;
    let bottom = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * sx;
    top + (bottom - top) * sy
}

/// A triangle wave in -1..1 with period `period`: a ripple, without sines.
#[allow(clippy::cast_precision_loss)]
fn wave(v: i64, period: i64) -> f32 {
    let t = v.rem_euclid(period) as f32 / period as f32;
    4.0 * (t - 0.5).abs() - 1.0
}

/// `c` with the fields on its tile: flames that rise, water that ripples,
/// fog that drifts. Each is worked out on the whole floor's pixels, so it
/// flows across tiles; `h.phase` (four steps a second, 0 on a still screen)
/// moves it.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_wrap,
    clippy::cast_possible_truncation
)]
fn fields(game: &Game, h: &Here, c: Rgb, inks: &Inks) -> Rgb {
    let fields = game.fields();
    let mut c = c;
    let wx = i64::from(h.at.x) * PX as i64 + h.lx as i64;
    let wy = i64::from(h.at.y) * PX as i64 + h.ly as i64;
    let t = h.phase as i64;
    if fields.is_flooded(h.at) {
        // Two ripples crossing, slow and slanted; their crests catch light
        // and the troughs go dark.
        let a = wave(wx * 2 + wy + t, 11);
        let b = wave(wy * 3 - wx - t * 2, 13);
        let swell = (a + b) * 0.5;
        let deep = 0.6 + 0.1 * f32::from(fields.flood(h.at).min(4)) / 4.0;
        c = c.mix(inks.water * (0.95 + 0.4 * swell), deep);
        if swell > 0.45 {
            c += Rgb::new(0.3, 0.45, 0.55) * ((swell - 0.45) * 2.0);
        }
    }
    let fog = fields.fog(h.at);
    if fog > 0 {
        // Banks of fog sliding east: thick in some places, thin in others,
        // thicker overall where it is denser.
        let n = smooth(0xF06, wx - t, wy, 6) * 0.65 + smooth(0xF07, wx - t * 2, wy * 2, 3) * 0.35;
        let thick = 0.1 * f32::from(fog.min(3));
        c = c.mix(inks.fog * (0.7 + 0.4 * n), (thick + 0.8 * n * n).min(0.9));
    }
    if fields.is_burning(h.at) {
        // Tongues of flame: noise scrolling up, hottest at the tile's foot;
        // between the tongues the floor shows dark and scorched, and the
        // tips go white-hot where the noise peaks.
        let n = smooth(0xF1E, wx * 2, wy + t * 2, 3) * 0.75
            + unit(mix(h.px ^ (t as u64).wrapping_mul(0x9E37))) * 0.25;
        let foot = (h.ly as f32 + 1.0) / PX as f32;
        let heat = (n * 1.1 + foot * 0.4 - 0.2).clamp(0.0, 1.0);
        let flame = if heat > 0.75 {
            inks.fire + Rgb::new(0.6, 0.5, 0.3) * ((heat - 0.75) * 4.0)
        } else {
            inks.ember.mix(inks.fire, heat / 0.75)
        };
        c = c * (0.4 * (1.0 - heat)) + flame * (0.5 + 0.9 * heat);
    }
    c
}

/// How far down each pixel column of a `width` by `height` board the new
/// floor shows on `frame` of the melt: each column starts a little after
/// the one to its left, give or take a few frames, then falls at a steady
/// rate; by the melt's last frame every column is whole.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn melt_rows(width: usize, height: usize, frame: u64, seed: u64) -> Vec<usize> {
    let last = crate::fx::MELT_FRAMES - 1;
    // The latest a column starts: up to 6 frames for its place, 3 by chance.
    let lag_most = 9.0;
    (0..width)
        .map(|x| {
            let lag = (x * 6 / width.max(1)) as f32 + unit(mix(seed ^ (x as u64 / 2))) * 3.0;
            let done = (frame as f32 - lag) / (last as f32 - lag_most);
            if frame >= last {
                height
            } else {
                (done.clamp(0.0, 1.0) * height as f32) as usize
            }
        })
        .collect()
}

/// The old floor melting away as a diff, `rows[x]` pixels of each column
/// already the new floor: below that, deleted lines of code in red, a
/// bright edge where it drips, and a green wash over what just came in.
#[allow(clippy::cast_precision_loss)]
pub fn melt(canvas: &mut Canvas, rows: &[usize], seed: u64) {
    let deleted = Rgb::new(0.16, 0.03, 0.05);
    let text = Rgb::new(0.85, 0.3, 0.36);
    let edge = Rgb::new(1.1, 0.55, 0.55);
    let added = Rgb::new(0.25, 0.95, 0.45);
    let w = canvas.width();
    for (x, &shown) in rows.iter().enumerate().take(w) {
        for y in 0..canvas.height() {
            if y + 6 < shown {
                continue;
            }
            if y < shown {
                // Just came in: a green wash, fading upward.
                let fade = 1.0 - (shown - y) as f32 / 7.0;
                let c = canvas.get(x, y);
                canvas.set(x, y, c.mix(added, 0.4 * fade));
                continue;
            }
            if shown > 0 && y < shown + 2 {
                canvas.set(x, y, edge);
                continue;
            }
            // A line of deleted code on every other pixel row: an indent,
            // then words with gaps, ending somewhere along the board.
            let line = y / 2;
            let h = mix(seed ^ 0xD1FF ^ (line as u64).wrapping_mul(0x9E37_79B9));
            let indent = 2 + 3 * (h % 4) as usize;
            let len = w / 4 + (h >> 8) as usize % (w / 2).max(1);
            let word = !mix(h ^ (x / 5) as u64).is_multiple_of(6);
            let lit = y % 2 == 0 && x >= indent && x < indent + len && word;
            canvas.set(x, y, if lit { text } else { deleted });
        }
    }
}

/// A dying bug's sprite coming apart on `frame` of its dissolve: each pixel
/// flies out and up from where it was, fewer each frame, fading; the first
/// frame flashes white. `drawn` places the tile on the board.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]
pub fn dissolve(canvas: &mut Canvas, drawn: &Drawn, at: Pos, kind: Kind, seed: u32, frame: u64) {
    let n = drawn.scale.px;
    let (tx, ty) = (at.x - drawn.origin.x, at.y - drawn.origin.y);
    if tx < 0 || ty < 0 {
        return;
    }
    let (x0, y0) = (tx as f32 * n as f32, ty as f32 * n as f32);
    let sprite = crate::sprites::of_kind(kind, None);
    let body = Rgb::from_bytes(sprite.body);
    let f = frame as f32;
    let left = 1.0 - f / crate::fx::DISSOLVE_FRAMES as f32;
    let k = n as f32 / PX as f32;
    for (my, row) in sprite.rows.iter().enumerate() {
        for (mx, ch) in row.bytes().enumerate() {
            let Some(c) = crate::sprites::ink(ch, body) else {
                continue;
            };
            let h = mix(u64::from(seed) ^ ((mx as u64) << 8 | my as u64));
            if unit(h) > left {
                continue;
            }
            let dx = (unit(h >> 7) - 0.5) * 2.4;
            let dy = -0.5 - unit(h >> 13) * 1.3;
            let x = x0 + (mx as f32 + 0.5) * k + dx * f * k * 2.5;
            let y = y0 + (my as f32 + 0.5) * k + dy * f * k * 2.5;
            if x < 0.0 || y < 0.0 {
                continue;
            }
            let c = if frame == 0 {
                c.mix(Rgb::new(1.3, 1.3, 1.3), 0.5)
            } else {
                c * (0.6 + 0.7 * left)
            };
            canvas.set(x as usize, y as usize, c);
        }
    }
}

/// How a sprite's edge is drawn.
#[derive(Clone, Copy, Debug)]
pub enum Edge {
    /// A dark outline, so it reads on any floor.
    Dark,
    /// An outline in this color (danger, for a bug from deeper down or a
    /// player about to be hit).
    Colored(Rgb),
    /// No outline and no shadow: a faint thing, not quite there.
    None,
}

/// Draws the mask `rows` (see `crate::sprites`) with its top left pixel at
/// `(x0, y0)`, lifted `lift` pixels: a shadow under it, an outline round it,
/// then the body in `body`. Pixels off the canvas are skipped.
#[allow(clippy::cast_possible_wrap, clippy::cast_sign_loss)]
pub fn stamp(
    canvas: &mut Canvas,
    (x0, y0): (usize, usize),
    rows: &[&str],
    body: Rgb,
    edge: Edge,
    lift: usize,
) {
    let n = rows.len() as isize;
    let solid = |r: isize, c: isize| {
        (0..n).contains(&r)
            && rows[r as usize]
                .as_bytes()
                .get(c as usize)
                .is_some_and(|ch| *ch != b'.')
            && c >= 0
    };
    let at = |r: isize, c: isize| -> Option<(usize, usize)> {
        let (x, y) = (x0 as isize + c, y0 as isize + r - lift as isize);
        (x >= 0 && y >= 0).then_some((x as usize, y as usize))
    };
    if !matches!(edge, Edge::None) {
        // A shadow on the ground under the feet.
        for c in 0..n {
            let (x, y) = (x0 + c as usize, y0 + n as usize - 1);
            canvas.set(x, y, canvas.get(x, y) * 0.55);
        }
        for r in -1..=n {
            for c in -1..=n {
                if solid(r, c) {
                    continue;
                }
                let near = [(0, 1), (0, -1), (1, 0), (-1, 0)]
                    .iter()
                    .any(|(dr, dc)| solid(r + dr, c + dc));
                // The outline stays inside the sprite's own square.
                if near
                    && (0..n).contains(&r)
                    && (0..n).contains(&c)
                    && let Some((x, y)) = at(r, c)
                {
                    let c = match edge {
                        Edge::Colored(color) => color,
                        _ => canvas.get(x, y) * 0.3,
                    };
                    canvas.set(x, y, c);
                }
            }
        }
    }
    for (r, row) in rows.iter().enumerate() {
        for (c, ch) in row.bytes().enumerate() {
            if let (Some(ink), Some((x, y))) =
                (crate::sprites::ink(ch, body), at(r as isize, c as isize))
            {
                canvas.set(x, y, ink);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::ColorMode;
    use root_cause_core::Map;

    /// A small lit room holding every kind of tile, the player in it.
    fn room(seed: u64) -> Game {
        let text = "\
###########
#.>:§≡»«%/#
#....@....#
#.........#
#....+....#
###########";
        let (map, start) = Map::parse(text).unwrap();
        Game::new(seed, map, start)
    }

    fn painted(game: &Game) -> Canvas {
        let palette = Palette::new(ColorMode::TrueColor);
        let style = crate::style::layer_style(game.layer());
        let lamps = Lamps::of(game, &palette, style.light, 0);
        paint(
            game,
            Pos::new(0, 0),
            (11, 6),
            CLOSE,
            &lamps,
            &style,
            &palette,
            0,
        )
    }

    /// The 16 pixels of `at`'s tile, as bytes.
    fn tile(canvas: &Canvas, at: Pos) -> Vec<[u8; 3]> {
        let (x0, y0) = (
            usize::try_from(at.x).unwrap() * PX,
            usize::try_from(at.y).unwrap() * PX,
        );
        (0..PX * PX)
            .map(|i| canvas.get(x0 + i % PX, y0 + i / PX).to_bytes())
            .collect()
    }

    #[test]
    fn every_kind_of_tile_has_its_own_picture() {
        let game = room(7);
        let canvas = painted(&game);
        let kinds = [
            (Pos::new(1, 1), "floor"),
            (Pos::new(2, 1), "stairs"),
            (Pos::new(3, 1), "legacy"),
            (Pos::new(4, 1), "tangle"),
            (Pos::new(5, 1), "firewall"),
            (Pos::new(6, 1), "conveyor east"),
            (Pos::new(7, 1), "conveyor west"),
            (Pos::new(8, 1), "privileged"),
            (Pos::new(9, 1), "door"),
            (Pos::new(5, 4), "shut door"),
            (Pos::new(0, 3), "wall"),
        ];
        let pictures: Vec<_> = kinds.iter().map(|(at, _)| tile(&canvas, *at)).collect();
        for (i, (at, name)) in kinds.iter().enumerate() {
            let void = VOID.to_bytes();
            assert!(
                pictures[i].iter().any(|c| *c != void),
                "{name} at {at:?} is drawn"
            );
            for (j, (_, other)) in kinds.iter().enumerate().skip(i + 1) {
                assert_ne!(pictures[i], pictures[j], "{name} and {other}");
            }
        }
        // The rock behind a wall face, never seen from a floor, stays dark.
        let rock = Game::new(
            7,
            Map::parse("#####\n#####\n##@##\n#####").unwrap().0,
            Pos::new(2, 2),
        );
        let dark = painted(&rock);
        assert!(
            tile(&dark, Pos::new(0, 0))
                .iter()
                .all(|c| c.iter().all(|v| *v < 24))
        );
    }

    #[test]
    fn the_same_seed_paints_the_same_board_and_another_seed_another_grain() {
        let one = painted(&room(7));
        assert_eq!(one, painted(&room(7)));
        let other = painted(&room(8));
        let floor = |c: &Canvas| {
            (1..10)
                .flat_map(|x| tile(c, Pos::new(x, 3)))
                .collect::<Vec<_>>()
        };
        assert_ne!(floor(&one), floor(&other));
    }

    #[test]
    fn the_light_falls_off_from_the_player() {
        let canvas = painted(&room(7));
        let luma = |at| {
            tile(&canvas, at)
                .iter()
                .map(|c| u32::from(c[1]))
                .sum::<u32>()
        };
        assert!(
            luma(Pos::new(5, 3)) > luma(Pos::new(9, 3)),
            "near is brighter than far"
        );
    }

    #[test]
    fn the_camera_stays_inside_its_dead_zone() {
        let map = (100, 60);
        let view = (20, 12);
        let start = follow(None, map, view, Pos::new(50, 30));
        assert_eq!(start, Pos::new(40, 24), "centered at first");
        // Steps that keep the player away from the edges move nothing.
        for x in 46..=54 {
            assert_eq!(
                follow(Some(start), map, view, Pos::new(x, 30)),
                start,
                "x {x}"
            );
        }
        for y in 28..=32 {
            assert_eq!(
                follow(Some(start), map, view, Pos::new(50, y)),
                start,
                "y {y}"
            );
        }
        // Near an edge it moves just enough to keep the margin.
        let moved = follow(Some(start), map, view, Pos::new(55, 30));
        assert_eq!(moved, Pos::new(41, 24));
        let moved = follow(Some(start), map, view, Pos::new(44, 26));
        assert_eq!(moved, Pos::new(39, 23));
    }

    #[test]
    fn the_camera_keeps_to_the_map_and_centers_small_ones() {
        let view = (20, 12);
        assert_eq!(
            follow(None, (100, 60), view, Pos::new(1, 1)),
            Pos::new(0, 0)
        );
        assert_eq!(
            follow(None, (100, 60), view, Pos::new(99, 59)),
            Pos::new(80, 48)
        );
        assert_eq!(
            follow(Some(Pos::new(3, 3)), (10, 6), view, Pos::new(5, 3)),
            Pos::new(-5, -3)
        );
        // A jump far away (a new floor, a blink) brings the player back in.
        let far = follow(Some(Pos::new(0, 0)), (100, 60), view, Pos::new(70, 40));
        assert!(far.x <= 70 - 2 && far.x + 20 > 70 + 2, "{far:?}");
    }

    #[test]
    fn a_click_finds_the_tile_drawn_there() {
        let drawn = Drawn {
            depth: 1,
            origin: Pos::new(10, 5),
            area: Rect::new(2, 1, 41, 9),
            scale: CLOSE,
        };
        assert_eq!(drawn.tile_at(2, 1), Some(Pos::new(10, 5)));
        assert_eq!(drawn.tile_at(5, 2), Some(Pos::new(10, 5)));
        assert_eq!(drawn.tile_at(6, 3), Some(Pos::new(11, 6)));
        // The column past the last whole tile, and the row under it, are off.
        assert_eq!(drawn.tile_at(42, 1), None);
        assert_eq!(drawn.tile_at(2, 9), None);
        assert_eq!(drawn.cell_of(Pos::new(11, 6)), Some((6, 3)));
        assert_eq!(drawn.cell_of(Pos::new(9, 6)), None);
    }
}
