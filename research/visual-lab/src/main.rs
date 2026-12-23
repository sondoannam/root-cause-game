//! Prototypes for a bolder look, drawn with the game's real floors where it
//! matters. Each scene is written as a gallery `.cells` dump, so
//! `scripts/gallery-render.py` turns it into a PNG.
//!
//!     cargo run --release -- OUT_DIR
//!
//! Also prints how many bytes each scene and each animation step would send
//! to a real terminal, through Ratatui's own crossterm backend.

use std::fmt::Write as _;
use std::path::PathBuf;

use ratatui::backend::{CrosstermBackend, TestBackend};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::{Terminal, TerminalOptions, Viewport};
use root_cause_core::{Dir, Game, Kind, Pos, Tile};
use root_cause_ui::{ColorMode, GameView, Key, Motion, Options, Palette, Play};

const W: u16 = 120;
const H: u16 = 40;

// ---------------------------------------------------------------- pixels

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct V3(f32, f32, f32);

impl V3 {
    fn add(self, o: V3) -> V3 {
        V3(self.0 + o.0, self.1 + o.1, self.2 + o.2)
    }
    fn sub(self, o: V3) -> V3 {
        V3(self.0 - o.0, self.1 - o.1, self.2 - o.2)
    }
    fn mul(self, k: f32) -> V3 {
        V3(self.0 * k, self.1 * k, self.2 * k)
    }
    fn hadamard(self, o: V3) -> V3 {
        V3(self.0 * o.0, self.1 * o.1, self.2 * o.2)
    }
    fn dot(self, o: V3) -> f32 {
        self.0 * o.0 + self.1 * o.1 + self.2 * o.2
    }
    fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    fn norm(self) -> V3 {
        let l = self.len().max(1e-6);
        self.mul(1.0 / l)
    }
    fn mix(self, o: V3, t: f32) -> V3 {
        self.mul(1.0 - t).add(o.mul(t))
    }
    fn luma(self) -> f32 {
        0.2126 * self.0 + 0.7152 * self.1 + 0.0722 * self.2
    }
}

fn rgb(hex: u32) -> V3 {
    V3(
        ((hex >> 16) & 255) as f32 / 255.0,
        ((hex >> 8) & 255) as f32 / 255.0,
        (hex & 255) as f32 / 255.0,
    )
}

fn color(c: V3) -> Color {
    // A soft tone curve, so bright light rolls off instead of clipping.
    let tone = |x: f32| {
        let x = x.max(0.0);
        let y = x / (1.0 + 0.35 * x) * 1.35;
        let v = (y.min(1.0).powf(1.0 / 1.1) * 255.0).round() as u8;
        // ROOT_CAUSE_LAB_STEP=24 rounds colours, to see what that saves.
        let step: u8 = std::env::var("ROOT_CAUSE_LAB_STEP").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
        v / step * step
    };
    Color::Rgb(tone(c.0), tone(c.1), tone(c.2))
}

struct Pixels {
    w: usize,
    h: usize,
    px: Vec<V3>,
}

impl Pixels {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![V3::default(); w * h] }
    }
    fn get(&self, x: usize, y: usize) -> V3 {
        self.px[y * self.w + x]
    }
    fn set(&mut self, x: usize, y: usize, c: V3) {
        if x < self.w && y < self.h {
            self.px[y * self.w + x] = c;
        }
    }
    fn add(&mut self, x: usize, y: usize, c: V3) {
        if x < self.w && y < self.h {
            let i = y * self.w + x;
            self.px[i] = self.px[i].add(c);
        }
    }

    /// Two pixels a cell, top in the foreground of `▀`, bottom behind it.
    fn blit(&self, area: Rect, buf: &mut Buffer) {
        for cy in 0..area.height {
            for cx in 0..area.width {
                let (x, y) = (usize::from(cx), usize::from(cy) * 2);
                if x >= self.w || y + 1 >= self.h {
                    continue;
                }
                let top = color(self.get(x, y));
                let bottom = color(self.get(x, y + 1));
                let cell = &mut buf[(area.x + cx, area.y + cy)];
                if top == bottom {
                    cell.set_symbol(" ").set_bg(bottom);
                } else {
                    cell.set_symbol("▀").set_fg(top).set_bg(bottom);
                }
            }
        }
    }

    /// A cheap bloom: what is bright bleeds into its neighbours.
    fn bloom(&mut self, threshold: f32, strength: f32, radius: i32) {
        let src = self.px.clone();
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                let c = src[(y as usize) * self.w + x as usize];
                let over = c.luma() - threshold;
                if over <= 0.0 {
                    continue;
                }
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        let d2 = (dx * dx + dy * dy) as f32;
                        let k = strength * over * (-d2 / (radius as f32)).exp();
                        if x + dx >= 0 && y + dy >= 0 {
                            self.add((x + dx) as usize, (y + dy) as usize, c.mul(k));
                        }
                    }
                }
            }
        }
    }
}

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

fn hash2(a: i32, b: i32, c: u32) -> u32 {
    hash((a as u32).wrapping_mul(73_856_093) ^ (b as u32).wrapping_mul(19_349_663) ^ c)
}

fn unit(h: u32) -> f32 {
    (h & 0xffff) as f32 / 65535.0
}

// ---------------------------------------------------------------- text

fn text(buf: &mut Buffer, x: u16, y: u16, s: &str, style: Style) {
    buf.set_string(x, y, s, style);
}

/// Text over pixels: each glyph keeps the picture behind it as its
/// background.
fn label(buf: &mut Buffer, x: u16, y: u16, s: &str, fg: Color, bold: bool) {
    for (i, ch) in s.chars().enumerate() {
        let cell = &mut buf[(x + i as u16, y)];
        let bg = match (cell.fg, cell.bg, cell.symbol()) {
            (Color::Rgb(a, b, c), Color::Rgb(d, e, f), "▀") => Color::Rgb(
                ((u16::from(a) + u16::from(d)) / 2) as u8,
                ((u16::from(b) + u16::from(e)) / 2) as u8,
                ((u16::from(c) + u16::from(f)) / 2) as u8,
            ),
            (_, bg, _) => bg,
        };
        cell.set_char(ch).set_fg(fg).set_bg(bg);
        if bold {
            cell.modifier.insert(Modifier::BOLD);
        }
    }
}

// ---------------------------------------------------------------- scene 1

const KIND_COLORS: [u32; 8] = [
    0xff5c7a, 0x6cf2c2, 0xffb454, 0x8f7bff, 0x4fd0ff, 0xf2e86c, 0xff7bd5, 0x9dff6c,
];

fn kind_color(kind: Kind) -> V3 {
    rgb(KIND_COLORS[(kind as usize) % KIND_COLORS.len()])
}

struct Camera {
    pos: (f32, f32),
    dir: (f32, f32),
    plane: (f32, f32),
}

fn camera(game: &Game, facing: Dir, forward: f32) -> Camera {
    let me = game.player_pos();
    let (dx, dy) = match facing {
        Dir::N => (0.0, -1.0),
        Dir::S => (0.0, 1.0),
        Dir::E => (1.0, 0.0),
        _ => (-1.0, 0.0),
    };
    Camera {
        pos: (me.x as f32 + 0.5 + dx * forward, me.y as f32 + 0.5 + dy * forward),
        dir: (dx, dy),
        // A wide lens: roughly 80 degrees, so side passages show.
        plane: (-dy * 0.84, dx * 0.84),
    }
}

/// Towards the nearest bug in sight, else the longest run of floor ahead.
fn best_facing(game: &Game) -> Dir {
    let me = game.player_pos();
    if let Some((_, e)) = game
        .entities()
        .filter(|(_, e)| e.kind != Kind::Player && game.visible().is_visible(e.pos))
        .min_by_key(|(_, e)| e.pos.chebyshev(me))
    {
        let (dx, dy) = (e.pos.x - me.x, e.pos.y - me.y);
        return if dx.abs() >= dy.abs() {
            if dx > 0 { Dir::E } else { Dir::W }
        } else if dy > 0 {
            Dir::S
        } else {
            Dir::N
        };
    }
    let mut best = (0, Dir::E);
    for d in [Dir::N, Dir::E, Dir::S, Dir::W] {
        let (dx, dy) = d.delta();
        let mut n = 0;
        while game.map().tile(Pos::new(me.x + dx * (n + 1), me.y + dy * (n + 1))).is_walkable() {
            n += 1;
        }
        if n > best.0 {
            best = (n, d);
        }
    }
    best.1
}

/// Walls are listings: lines of code in panels, coloured like syntax.
fn wall_texture(tile: Pos, side: u8, u: f32, v: f32, depth: u32) -> V3 {
    let base = match depth {
        1..=2 => rgb(0x1d2633),
        3..=4 => rgb(0x262033),
        5..=6 => rgb(0x2e2420),
        _ => rgb(0x311a22),
    };
    let frame = u < 0.035 || u > 0.965 || v < 0.03;
    if frame {
        return base.mul(0.45);
    }
    if v > 0.9 {
        // A skirting board that carries a thin status light.
        let led = (u * 10.0).fract() < 0.12 && hash2(tile.x, tile.y, u32::from(side)) % 3 == 0;
        return if led { rgb(0x6cf2c2).mul(1.1) } else { base.mul(0.6) };
    }
    let lines = 13.0;
    let row = (v * lines) as i32;
    let fy = (v * lines).fract();
    let h = hash2(tile.x * 4 + i32::from(side), tile.y * 31 + row, 7);
    if fy < 0.22 || fy > 0.7 {
        return base;
    }
    let indent = 0.08 + (h % 4) as f32 * 0.07;
    let len = 0.15 + unit(hash(h)) * 0.6;
    if u < indent || u > indent + len {
        return base.mul(1.05);
    }
    // Tokens: gaps between words, each word its own colour.
    let word = ((u - indent) * 18.0) as i32;
    let wh = hash2(row, word, h);
    if wh % 7 == 0 {
        return base;
    }
    let ink = match wh % 5 {
        0 => rgb(0xc792ea),
        1 => rgb(0x89ddff),
        2 => rgb(0xc3e88d),
        3 => rgb(0xf78c6c),
        _ => rgb(0x9aa4b2),
    };
    base.mix(ink, 0.55)
}

fn floor_texture(tile: Tile, fx: f32, fy: f32, wx: i32, wy: i32, t: f32) -> (V3, V3) {
    // (albedo, emitted light)
    let grid = fx < 0.04 || fy < 0.04;
    let plain = if grid { rgb(0x2b3442) } else { rgb(0x151a22) };
    match tile {
        Tile::StairsDown => {
            let ring = ((fx - 0.5).hypot(fy - 0.5) * 9.0 - t * 2.0).sin() * 0.5 + 0.5;
            (rgb(0x0c2a33), rgb(0x4fd0ff).mul(0.9 + ring * 1.4))
        }
        Tile::Legacy => (rgb(0x3a2a10), rgb(0xffb454).mul(0.15 * (hash2(wx, wy, 3) % 3) as f32)),
        Tile::Privileged => (rgb(0x3a1018), rgb(0xff5c7a).mul(0.35)),
        Tile::ConveyorEast | Tile::ConveyorWest => {
            let stripe = ((fx + fy * 0.0 + t) * 4.0).fract() < 0.5;
            (if stripe { rgb(0x30303a) } else { rgb(0x1a1a22) }, V3::default())
        }
        _ => (plain, V3::default()),
    }
}

fn raycast(game: &Game, facing: Dir, forward: f32, t: f32, px: &mut Pixels) -> Vec<f32> {
    let cam = camera(game, facing, forward);
    let (w, h) = (px.w, px.h);
    let mut zbuf = vec![f32::MAX; w];
    let depth = game.layer().depth();
    let fog = rgb(0x07090d);
    let flicker = 1.0 + 0.06 * (t * 13.0).sin() + 0.04 * (t * 29.0).sin();
    let torch = |d: f32| flicker * 1.6 / (1.0 + 0.09 * d * d);
    let horizon = h as f32 * 0.5;
    // Every bug in sight is a coloured light; so is the way down.
    let mut lights: Vec<((f32, f32), V3)> = game
        .entities()
        .filter(|(_, e)| e.kind != Kind::Player && game.visible().is_visible(e.pos))
        .map(|(_, e)| ((e.pos.x as f32 + 0.5, e.pos.y as f32 + 0.5), kind_color(e.kind).mul(1.4)))
        .collect();
    let (mw, mh) = (game.map().width(), game.map().height());
    for y in 0..mh {
        for x in 0..mw {
            let at = Pos::new(x, y);
            if game.map().tile(at) == Tile::StairsDown && game.explored().is_visible(at) {
                lights.push(((x as f32 + 0.5, y as f32 + 0.5), rgb(0x4fd0ff).mul(1.6)));
            }
        }
    }
    let lit_by = |wx: f32, wy: f32| {
        lights.iter().fold(V3::default(), |acc, ((lx, ly), c)| {
            let d2 = (wx - lx).powi(2) + (wy - ly).powi(2);
            acc.add(c.mul(0.6 / (1.0 + d2 * 0.9)))
        })
    };
    // Floor and ceiling first, row by row.
    for y in 0..h {
        let p = y as f32 - horizon + 0.5;
        let row_dist = (h as f32 * 0.5) / p.abs();
        for x in 0..w {
            let camx = 2.0 * x as f32 / w as f32 - 1.0;
            let rx = cam.dir.0 + cam.plane.0 * camx;
            let ry = cam.dir.1 + cam.plane.1 * camx;
            let wx = cam.pos.0 + rx * row_dist;
            let wy = cam.pos.1 + ry * row_dist;
            let (tx, ty) = (wx.floor() as i32, wy.floor() as i32);
            let (fx, fy) = (wx - wx.floor(), wy - wy.floor());
            let at = Pos::new(tx, ty);
            let lit = torch(row_dist);
            let c = if p > 0.0 {
                let (albedo, glow) = floor_texture(game.map().tile(at), fx, fy, tx, ty, t);
                let seen = game.explored().is_visible(at);
                let k = if seen { 1.0 } else { 0.35 };
                let extra = lit_by(wx, wy);
                albedo.mul(lit * k).add(albedo.hadamard(extra).mul(1.6)).add(glow.mul(k))
            } else {
                // Ceiling: cable trays every other tile.
                let tray = (fx - 0.5).abs() < 0.05 && tx % 2 == 0;
                let base = if tray { rgb(0x262c36) } else { rgb(0x0e1117) };
                base.mul(lit * 0.8)
            };
            let f = 1.0 - (-row_dist * 0.11).exp();
            px.set(x, y, c.mix(fog, f));
        }
    }
    // Walls, one ray a column.
    for x in 0..w {
        let camx = 2.0 * x as f32 / w as f32 - 1.0;
        let rx = cam.dir.0 + cam.plane.0 * camx;
        let ry = cam.dir.1 + cam.plane.1 * camx;
        let (mut mx, mut my) = (cam.pos.0.floor() as i32, cam.pos.1.floor() as i32);
        let ddx = if rx == 0.0 { f32::MAX } else { (1.0 / rx).abs() };
        let ddy = if ry == 0.0 { f32::MAX } else { (1.0 / ry).abs() };
        let (sx, mut sdx) = if rx < 0.0 {
            (-1, (cam.pos.0 - mx as f32) * ddx)
        } else {
            (1, (mx as f32 + 1.0 - cam.pos.0) * ddx)
        };
        let (sy, mut sdy) = if ry < 0.0 {
            (-1, (cam.pos.1 - my as f32) * ddy)
        } else {
            (1, (my as f32 + 1.0 - cam.pos.1) * ddy)
        };
        let mut side = 0u8;
        let mut hit = false;
        for _ in 0..64 {
            if sdx < sdy {
                sdx += ddx;
                mx += sx;
                side = 0;
            } else {
                sdy += ddy;
                my += sy;
                side = 1;
            }
            if game.map().tile(Pos::new(mx, my)) == Tile::Wall {
                hit = true;
                break;
            }
        }
        if !hit {
            continue;
        }
        let dist = if side == 0 { sdx - ddx } else { sdy - ddy };
        zbuf[x] = dist;
        let line_h = h as f32 / dist;
        let top = horizon - line_h * 0.5;
        let mut u = if side == 0 { cam.pos.1 + dist * ry } else { cam.pos.0 + dist * rx };
        u -= u.floor();
        if (side == 0 && rx > 0.0) || (side == 1 && ry < 0.0) {
            u = 1.0 - u;
        }
        let tile = Pos::new(mx, my);
        let seen = game.explored().is_visible(tile);
        let shade = if side == 1 { 0.78 } else { 1.0 };
        for y in 0..h {
            let fy = y as f32 + 0.5;
            if fy < top || fy > top + line_h {
                continue;
            }
            let v = (fy - top) / line_h;
            let alb = wall_texture(tile, side + if rx < 0.0 { 2 } else { 0 }, u, v, depth);
            let ao = 1.0 - 0.35 * (1.0 - (v.min(1.0 - v) * 8.0).min(1.0));
            let k = if seen { 1.0 } else { 0.3 };
            let (hx, hy) = (cam.pos.0 + rx * dist, cam.pos.1 + ry * dist);
            let extra = lit_by(hx, hy).mul(shade * 1.2);
            let mut c = alb.mul(torch(dist) * shade * ao * k).add(alb.hadamard(extra));
            // Syntax ink glows a little on its own.
            if alb.luma() > 0.3 && seen {
                c = c.add(alb.mul(0.25));
            }
            let f = 1.0 - (-dist * 0.11).exp();
            px.set(x, y, c.mix(fog, f));
        }
    }
    zbuf
}

/// Bugs as glowing sprites, with the game's letter floating above each.
fn sprites(
    game: &Game,
    facing: Dir,
    forward: f32,
    t: f32,
    zbuf: &[f32],
    px: &mut Pixels,
) -> Vec<(usize, usize, Kind)> {
    let cam = camera(game, facing, forward);
    let (w, h) = (px.w as f32, px.h as f32);
    let inv = 1.0 / (cam.plane.0 * cam.dir.1 - cam.dir.0 * cam.plane.1);
    let mut list: Vec<_> = game
        .entities()
        .filter(|(_, e)| e.kind != Kind::Player && game.visible().is_visible(e.pos))
        .map(|(_, e)| (e.kind, e.pos))
        .collect();
    let dist = |p: &Pos| {
        (p.x as f32 + 0.5 - cam.pos.0).hypot(p.y as f32 + 0.5 - cam.pos.1)
    };
    list.sort_by(|a, b| dist(&b.1).total_cmp(&dist(&a.1)));
    let mut labels = Vec::new();
    for (kind, pos) in list {
        let (rx, ry) = (pos.x as f32 + 0.5 - cam.pos.0, pos.y as f32 + 0.5 - cam.pos.1);
        let tx = inv * (cam.dir.1 * rx - cam.dir.0 * ry);
        let ty = inv * (-cam.plane.1 * rx + cam.plane.0 * ry);
        if ty <= 0.2 {
            continue;
        }
        let sx = (w / 2.0) * (1.0 + tx / ty);
        let size = (h / ty) * 0.42;
        let bob = (t * 3.0 + pos.x as f32).sin() * size * 0.04;
        let cy = h * 0.5 + size * 0.18 + bob;
        let tint = kind_color(kind);
        let x0 = (sx - size).max(0.0) as usize;
        let x1 = (sx + size).min(w - 1.0) as usize;
        let y0 = (cy - size).max(0.0) as usize;
        let y1 = (cy + size).min(h - 1.0) as usize;
        for x in x0..=x1 {
            if zbuf[x] < ty {
                continue;
            }
            for y in y0..=y1 {
                let nx = (x as f32 + 0.5 - sx) / (size * 0.5);
                let ny = (y as f32 + 0.5 - cy) / (size * 0.5);
                let ang = ny.atan2(nx);
                let spikes = match (kind as usize) % 3 {
                    0 => 1.0,
                    1 => 1.0 + 0.16 * (ang * 7.0 + t * 2.0).sin(),
                    _ => 1.0 + 0.08 * (ang * 3.0).sin(),
                };
                let r = nx.hypot(ny * 1.15) / spikes;
                let fog_k = (-ty * 0.09).exp();
                if r < 1.0 {
                    // A lit blob: brighter towards its top-left, a dark rim.
                    let light = 0.55 + 0.45 * (-(nx + ny) * 0.7).max(-1.0);
                    let mut c = tint.mul(light * 0.9);
                    if r > 0.85 {
                        c = c.mul(0.4);
                    }
                    let eyes: &[f32] = match (kind as usize) % 4 {
                        0 => &[-0.32, 0.32],
                        1 => &[0.0],
                        2 => &[-0.4, 0.0, 0.4],
                        _ => &[-0.25, 0.25],
                    };
                    if eyes.iter().any(|ex| (nx - ex).hypot(ny + 0.15) < 0.15) {
                        c = rgb(0xffffff).mul(1.6);
                    }
                    if (nx.abs() < 0.3) && (ny - 0.38).abs() < 0.05 {
                        c = rgb(0x05060a);
                    }
                    px.set(x, y, c.mul(fog_k).add(px.get(x, y).mul(1.0 - fog_k)));
                } else if r < 1.6 {
                    let halo = (1.6 - r) / 0.6;
                    px.add(x, y, tint.mul(0.25 * halo * halo * fog_k));
                }
            }
        }
        if sx < 0.0 || sx >= w {
            continue;
        }
        let lx = sx as usize;
        let ly = ((cy - size * 0.75) / 2.0).max(0.0) as usize;
        labels.push((lx, ly, kind));
    }
    labels
}

fn braille_map(game: &Game, area: Rect, buf: &mut Buffer) {
    // Each cell holds 2x4 tiles; a dot is a tile you have seen.
    let me = game.player_pos();
    let (mw, mh) = (game.map().width(), game.map().height());
    let cols = i32::from(area.width);
    let rows = i32::from(area.height);
    let ox = (me.x - cols).clamp(0, (mw - cols * 2).max(0));
    let oy = (me.y - rows * 2).clamp(0, (mh - rows * 4).max(0));
    const BITS: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
    for cy in 0..rows {
        for cx in 0..cols {
            let mut bits = 0u32;
            let mut wall = false;
            let mut here = false;
            let mut stairs = false;
            for (dy, row) in BITS.iter().enumerate() {
                for (dx, bit) in row.iter().enumerate() {
                    let p = Pos::new(ox + cx * 2 + dx as i32, oy + cy * 4 + dy as i32);
                    if !game.explored().is_visible(p) {
                        continue;
                    }
                    let tile = game.map().tile(p);
                    if tile == Tile::Wall {
                        bits |= bit;
                        wall = true;
                    }
                    if tile == Tile::StairsDown {
                        bits |= bit;
                        stairs = true;
                    }
                    if p == me {
                        bits |= bit;
                        here = true;
                    }
                }
            }
            let ch = char::from_u32(0x2800 + bits).unwrap_or(' ');
            let fg = if here {
                Color::Rgb(255, 214, 102)
            } else if stairs {
                Color::Rgb(79, 208, 255)
            } else if wall {
                Color::Rgb(90, 104, 128)
            } else {
                Color::Rgb(40, 46, 56)
            };
            let cell = &mut buf[(area.x + cx as u16, area.y + cy as u16)];
            cell.set_char(ch).set_fg(fg).set_bg(Color::Rgb(10, 12, 16));
        }
    }
}

fn bar(buf: &mut Buffer, x: u16, y: u16, width: u16, frac: f32, hot: V3) {
    // Eight steps a cell with the left blocks.
    const STEPS: [&str; 9] = [" ", "▏", "▎", "▍", "▌", "▋", "▊", "▉", "█"];
    let fill = frac.clamp(0.0, 1.0) * f32::from(width) * 8.0;
    for i in 0..width {
        let k = (fill - f32::from(i) * 8.0).clamp(0.0, 8.0) as usize;
        let g = f32::from(i) / f32::from(width);
        let c = rgb(0xff5c7a).mix(hot, g);
        buf[(x + i, y)]
            .set_symbol(STEPS[k])
            .set_fg(color(c))
            .set_bg(Color::Rgb(24, 27, 34));
    }
}

fn frame_box(buf: &mut Buffer, area: Rect, title: &str, accent: Color) {
    let dim = Style::new().fg(Color::Rgb(58, 66, 82)).bg(Color::Rgb(10, 12, 16));
    for x in area.x..area.right() {
        for y in area.y..area.bottom() {
            buf[(x, y)].set_symbol(" ").set_style(dim);
        }
    }
    for x in area.x + 1..area.right() - 1 {
        buf[(x, area.y)].set_symbol("─");
        buf[(x, area.bottom() - 1)].set_symbol("─");
    }
    for y in area.y + 1..area.bottom() - 1 {
        buf[(area.x, y)].set_symbol("│");
        buf[(area.right() - 1, y)].set_symbol("│");
    }
    buf[(area.x, area.y)].set_symbol("╭");
    buf[(area.right() - 1, area.y)].set_symbol("╮");
    buf[(area.x, area.bottom() - 1)].set_symbol("╰");
    buf[(area.right() - 1, area.bottom() - 1)].set_symbol("╯");
    text(
        buf,
        area.x + 2,
        area.y,
        &format!(" {title} "),
        Style::new().fg(accent).bg(Color::Rgb(10, 12, 16)).add_modifier(Modifier::BOLD),
    );
}

fn kind_name(kind: Kind) -> String {
    let s = format!("{kind:?}");
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && ch.is_uppercase() {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

fn first_person(game: &Game, facing: Dir, forward: f32, t: f32) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, W, H));
    let view = Rect::new(0, 0, 84, 31);
    let mut px = Pixels::new(usize::from(view.width), usize::from(view.height) * 2);
    let zbuf = raycast(game, facing, forward, t, &mut px);
    let labels = sprites(game, facing, forward, t, &zbuf, &mut px);
    px.bloom(0.55, 0.22, 2);
    // A vignette pulls the eye to the centre.
    for y in 0..px.h {
        for x in 0..px.w {
            let nx = x as f32 / px.w as f32 - 0.5;
            let ny = y as f32 / px.h as f32 - 0.5;
            let k = 1.0 - 0.9 * (nx * nx + ny * ny);
            px.set(x, y, px.get(x, y).mul(k));
        }
    }
    px.blit(view, &mut buf);
    for (x, y, kind) in &labels {
        let name = kind_name(*kind);
        let tint = color(kind_color(*kind));
        let x = (*x as u16).saturating_sub(name.len() as u16 / 2).min(view.width - name.len() as u16);
        label(&mut buf, x, (*y as u16).min(view.height - 1), &name, tint, true);
    }
    // A crosshair-free compass along the top edge.
    let heading = match facing {
        Dir::N => "N",
        Dir::E => "E",
        Dir::S => "S",
        _ => "W",
    };
    label(&mut buf, 40, 0, &format!("◂ {heading} ▸"), Color::Rgb(255, 214, 102), true);

    // Side panel.
    let side = Rect::new(84, 0, 36, 31);
    frame_box(&mut buf, side, "ON CALL", Color::Rgb(255, 214, 102));
    let dim = Style::new().fg(Color::Rgb(120, 130, 148)).bg(Color::Rgb(10, 12, 16));
    let bright = Style::new().fg(Color::Rgb(230, 234, 240)).bg(Color::Rgb(10, 12, 16));
    let (hp, max) = game.player_hp();
    text(&mut buf, 86, 2, "HP", dim);
    bar(&mut buf, 89, 2, 22, hp as f32 / max.max(1) as f32, rgb(0x6cf2c2));
    text(&mut buf, 112, 2, &format!("{hp}/{max}"), bright);
    text(&mut buf, 86, 3, &format!("depth {}   turn {}", game.layer().depth(), game.turn()), dim);
    braille_map(game, Rect::new(86, 5, 32, 13), &mut buf);
    text(&mut buf, 86, 19, "in sight", dim);
    let mut row = 20;
    for (_, e) in game.entities().filter(|(_, e)| {
        e.kind != Kind::Player && game.visible().is_visible(e.pos)
    }) {
        if row > 28 {
            break;
        }
        let tint = color(kind_color(e.kind));
        text(&mut buf, 86, row, "●", Style::new().fg(tint).bg(Color::Rgb(10, 12, 16)));
        text(&mut buf, 88, row, &kind_name(e.kind), bright);
        bar(&mut buf, 108, row, 9, e.hp as f32 / game.max_hp_of(e.kind).max(1) as f32, tint_v(e.kind));
        row += 1;
    }

    // Log.
    let log = Rect::new(0, 31, W, 9);
    frame_box(&mut buf, log, "LOG", Color::Rgb(79, 208, 255));
    let lines = [
        ("The corridor hums. Somewhere ahead, a test keeps failing.", 0x9aa4b2),
        ("You hear a Flaky Test pass, then fail, then pass.", 0xf2e86c),
        ("The Null Pointer turns towards you.", 0xff5c7a),
    ];
    for (i, (s, c)) in lines.iter().enumerate() {
        text(&mut buf, 2, 33 + i as u16, s, Style::new().fg(color(rgb(*c))).bg(Color::Rgb(10, 12, 16)));
    }
    text(
        &mut buf,
        2,
        38,
        "w/↑ step   a d turn   q e strafe   f hit   i inventory   tab top-down map",
        dim,
    );
    buf
}

fn tint_v(kind: Kind) -> V3 {
    kind_color(kind)
}

// ---------------------------------------------------------------- scene 2

/// A 5x7 font, only the letters the title needs.
fn glyph5x7(ch: char) -> [u8; 7] {
    match ch {
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'C' => [0b01111, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b01111],
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        _ => [0; 7],
    }
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b * (1.0 - h) + a * h - k * h * (1.0 - h)
}

fn capsule(p: V3, a: V3, b: V3, r: f32) -> f32 {
    let pa = p.sub(a);
    let ba = b.sub(a);
    let h = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0);
    pa.sub(ba.mul(h)).len() - r
}

/// Roots that grow from a core, writhing slowly with `t`.
fn roots_sdf(p: V3, t: f32) -> (f32, f32) {
    let core = V3(0.0, 0.55, 0.0);
    let wob = 0.05 * (p.1 * 6.0 + t * 2.0).sin() * (p.0 * 5.0 + t).cos();
    let mut d = p.sub(core).len() - 0.42 - wob;
    let mut glow_d = d;
    for i in 0..7 {
        let a0 = i as f32 * std::f32::consts::TAU / 7.0 + 0.3;
        let mut prev = core;
        let mut r = 0.15;
        for s in 1..7 {
            let s = s as f32;
            let spread = 0.33 * s;
            let ang = a0 + 0.35 * (s * 0.9 + t * 0.7 + i as f32).sin();
            let next = V3(
                ang.cos() * spread,
                0.55 - 0.32 * s + 0.08 * (s + t + i as f32 * 1.7).sin(),
                ang.sin() * spread,
            );
            let seg = capsule(p, prev, next, r);
            d = smin(d, seg, 0.12);
            prev = next;
            r *= 0.78;
        }
        glow_d = glow_d.min(d);
    }
    // The floor the roots break through.
    let floor = p.1 + 1.25 + 0.03 * (p.0 * 3.0).sin() * (p.2 * 3.0).cos();
    let _ = glow_d;
    (d.min(floor), if floor < d { 1.0 } else { 0.0 })
}

fn roots_scene(t: f32) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, W, H));
    let (w, h) = (usize::from(W), usize::from(H) * 2);
    let mut px = Pixels::new(w, h);
    let ang = 0.6 + t * 0.15;
    let eye = V3(ang.sin() * 3.6, 0.9, ang.cos() * 3.6);
    let target = V3(0.0, -0.35, 0.0);
    let fwd = target.sub(eye).norm();
    let right = V3(fwd.2, 0.0, -fwd.0).norm();
    let up = V3(
        right.1 * fwd.2 - right.2 * fwd.1,
        right.2 * fwd.0 - right.0 * fwd.2,
        right.0 * fwd.1 - right.1 * fwd.0,
    )
    .mul(-1.0);
    let core = V3(0.0, 0.55, 0.0);
    let pulse = 1.0 + 0.25 * (t * 3.0).sin();
    let core_light = rgb(0xff4d6d).mul(2.2 * pulse);
    // Cells are about twice as tall as wide, so a pixel is roughly square.
    let aspect = w as f32 / h as f32;
    for y in 0..h {
        for x in 0..w {
            let u = (2.0 * (x as f32 + 0.5) / w as f32 - 1.0) * aspect * 0.55;
            let v = -(2.0 * (y as f32 + 0.5) / h as f32 - 1.0) * 0.55;
            let dir = fwd.add(right.mul(u)).add(up.mul(v)).norm();
            let mut dist = 0.0;
            let mut glow = 0.0;
            let mut hit = None;
            for _ in 0..90 {
                let p = eye.add(dir.mul(dist));
                let (d, mat) = roots_sdf(p, t);
                let to_core = p.sub(core).len();
                glow += 0.018 / (0.08 + to_core * to_core);
                if d < 0.002 {
                    hit = Some((p, mat));
                    break;
                }
                dist += d * 0.8;
                if dist > 9.0 {
                    break;
                }
            }
            let mut c = rgb(0x05060b).mix(rgb(0x120a1c), (1.0 - y as f32 / h as f32) * 0.8);
            if let Some((p, mat)) = hit {
                let e = 0.002;
                let n = V3(
                    roots_sdf(V3(p.0 + e, p.1, p.2), t).0 - roots_sdf(V3(p.0 - e, p.1, p.2), t).0,
                    roots_sdf(V3(p.0, p.1 + e, p.2), t).0 - roots_sdf(V3(p.0, p.1 - e, p.2), t).0,
                    roots_sdf(V3(p.0, p.1, p.2 + e), t).0 - roots_sdf(V3(p.0, p.1, p.2 - e), t).0,
                )
                .norm();
                let l = core.sub(p);
                let ld = l.len();
                let diff = n.dot(l.norm()).max(0.0);
                let fall = 1.0 / (1.0 + ld * ld * 1.2);
                let rim = (1.0 - n.dot(dir.mul(-1.0)).max(0.0)).powf(3.0);
                if mat > 0.5 {
                    // Floor: a faint grid lit by the core.
                    let grid = ((p.0 * 4.0).fract() < 0.04) || ((p.2 * 4.0).fract() < 0.04);
                    let alb = if grid { rgb(0x2a2440) } else { rgb(0x0d0b14) };
                    c = alb.add(core_light.hadamard(alb).mul(diff * fall * 3.0));
                } else {
                    let inside = p.sub(core).len() < 0.5;
                    let bark = rgb(0x1c1424).mul(0.8 + 0.4 * (p.1 * 40.0).sin().abs());
                    // Veins: thin bright lines that crawl along the roots.
                    let vein = ((p.1 * 18.0 - t * 4.0 + p.0 * 6.0).sin()).abs() < 0.06;
                    c = bark.add(core_light.hadamard(rgb(0x6a5080)).mul(diff * fall * 2.5));
                    c = c.add(rgb(0x8f7bff).mul(rim * 0.6));
                    if vein {
                        c = c.add(rgb(0xff5c7a).mul(1.4 * fall));
                    }
                    if inside {
                        c = core_light.mul(0.8 + 0.6 * (1.0 - n.dot(dir.mul(-1.0)).max(0.0)));
                    }
                }
                let f = 1.0 - (-(dist - 2.0).max(0.0) * 0.25).exp();
                c = c.mix(rgb(0x05060b), f);
            }
            c = c.add(rgb(0xff4d6d).mul(glow * 0.5 * pulse));
            // Dust in the beam.
            if hash2(x as i32, y as i32, (t * 8.0) as u32) % 997 == 0 {
                c = c.add(rgb(0xffd6a0).mul(0.6));
            }
            px.set(x, y, c);
        }
    }
    // The logo, in light.
    let title = "ROOT CAUSE";
    let scale = 2usize;
    let tw = title.len() * 6 * scale - scale;
    let ox = (w - tw) / 2;
    let oy = h - 30;
    for (i, ch) in title.chars().enumerate() {
        let g = glyph5x7(ch);
        for (row, bits) in g.iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) == 0 {
                    continue;
                }
                for sy in 0..scale {
                    for sx in 0..scale {
                        let x = ox + (i * 6 + col) * scale + sx;
                        let y = oy + row * scale + sy;
                        let shine = 0.85 + 0.4 * (((x as f32) * 0.08 - t * 2.0).sin()).max(0.0);
                        px.set(x, y, rgb(0xffe6b0).mul(shine));
                    }
                }
            }
        }
    }
    px.bloom(0.75, 0.12, 2);
    px.blit(Rect::new(0, 0, W, H), &mut buf);
    let sub = "a roguelike about the bug under every bug";
    label(&mut buf, (W - sub.len() as u16) / 2, 35, sub, Color::Rgb(200, 180, 220), false);
    let keys = "Enter start    d daily    c codex    o options    q quit";
    label(&mut buf, (W - keys.len() as u16) / 2, 38, keys, Color::Rgb(255, 214, 102), true);
    buf
}

// ---------------------------------------------------------------- scene 3

fn game_frame(play: &Play) -> Buffer {
    let palette = Palette::new(ColorMode::TrueColor);
    let mut terminal = Terminal::new(TestBackend::new(W, H)).expect("terminal");
    terminal
        .draw(|f| f.render_widget(GameView::of(play, palette), f.area()))
        .expect("draw");
    terminal.backend().buffer().clone()
}

fn v3_of(c: Color) -> V3 {
    match c {
        Color::Rgb(r, g, b) => V3(f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0),
        _ => V3(0.08, 0.09, 0.1),
    }
}

/// The floor tears apart on its way down: a deploy that breaks prod.
fn glitch(src: &Buffer, t: f32) -> Buffer {
    let mut out = src.clone();
    let area = src.area;
    for y in 0..area.height {
        let band = hash2(i32::from(y) / 3, 0, (t * 10.0) as u32);
        let shift = if band % 3 == 0 { (band % 13) as i32 - 6 } else { 0 };
        let shift = (shift as f32 * t.min(1.0) * 1.6) as i32;
        for x in 0..area.width {
            let sx = (i32::from(x) - shift).rem_euclid(i32::from(area.width)) as u16;
            let cell = src[(sx, y)].clone();
            // Split red and blue apart on torn rows.
            let left = &src[(sx.saturating_sub(1), y)];
            let right = &src[((sx + 1).min(area.width - 1), y)];
            let mut fg = v3_of(cell.fg);
            if shift != 0 {
                fg = V3(v3_of(left.fg).0.max(fg.0), fg.1, v3_of(right.fg).2.max(fg.2));
            }
            let mut bg = v3_of(cell.bg);
            if shift != 0 {
                bg = bg.add(V3(0.06, 0.0, 0.09));
            }
            // Scanlines.
            let scan = if y % 2 == 1 { 0.82 } else { 1.0 };
            let o = &mut out[(x, y)];
            o.set_symbol(cell.symbol());
            o.set_fg(color(fg.mul(scan)));
            o.set_bg(color(bg.mul(scan)));
            o.modifier = cell.modifier;
        }
    }
    // Corrupted blocks.
    for i in 0..14 {
        let h = hash2(i, (t * 10.0) as i32, 99);
        let x = (h % u32::from(area.width - 12)) as u16;
        let y = ((h >> 8) % u32::from(area.height)) as u16;
        let len = 4 + (h >> 16) % 9;
        for k in 0..len as u16 {
            let g = ["▓", "▒", "░", "█", "▚", "▞"][(hash(h + u32::from(k)) % 6) as usize];
            let c = if h % 2 == 0 { Color::Rgb(255, 92, 122) } else { Color::Rgb(79, 208, 255) };
            out[(x + k, y)].set_symbol(g).set_fg(c);
        }
    }
    let banner = " BREAKING CHANGE  ·  depth 4 → 5  ·  migrating… ";
    let bx = (area.width - banner.chars().count() as u16) / 2;
    text(
        &mut out,
        bx,
        area.height / 2,
        banner,
        Style::new()
            .fg(Color::Rgb(10, 12, 16))
            .bg(Color::Rgb(255, 214, 102))
            .add_modifier(Modifier::BOLD),
    );
    out
}

// ---------------------------------------------------------------- output

fn hex(c: Color) -> String {
    match c {
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Reset => "-".into(),
        other => {
            let v = v3_of(other);
            format!("#{:02x}{:02x}{:02x}", (v.0 * 255.0) as u8, (v.1 * 255.0) as u8, (v.2 * 255.0) as u8)
        }
    }
}

fn dump(buf: &Buffer) -> String {
    let mut out = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            let cell = &buf[(x, y)];
            let m = cell.modifier;
            let flag = |f: Modifier| u8::from(m.contains(f));
            let _ = writeln!(
                out,
                "{x}\t{y}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                hex(cell.fg),
                hex(cell.bg),
                flag(Modifier::BOLD),
                flag(Modifier::REVERSED),
                flag(Modifier::UNDERLINED),
                flag(Modifier::DIM),
                cell.symbol().replace(['\t', '\n'], " "),
            );
        }
    }
    out
}

/// Bytes a real terminal gets for `next`, after it already shows `prev`.
fn bytes(prev: Option<&Buffer>, next: &Buffer) -> usize {
    let area = next.area;
    let options = TerminalOptions { viewport: Viewport::Fixed(area) };
    let sink = Sink::default();
    let mut term =
        Terminal::with_options(CrosstermBackend::new(sink.clone()), options).expect("terminal");
    let paint = |term: &mut Terminal<CrosstermBackend<Sink>>, b: &Buffer| {
        term.draw(|f| {
            let dst = f.buffer_mut();
            for y in 0..area.height {
                for x in 0..area.width {
                    dst[(x, y)] = b[(x, y)].clone();
                }
            }
        })
        .expect("draw");
    };
    if let Some(p) = prev {
        paint(&mut term, p);
    }
    let before = sink.0.borrow().len();
    paint(&mut term, next);
    let after = sink.0.borrow().len();
    after - before
}

#[derive(Clone, Default)]
struct Sink(std::rc::Rc<std::cell::RefCell<Vec<u8>>>);

impl std::io::Write for Sink {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// How far behind the player the camera may stand, so a bug two tiles away
/// is not filling the screen: up to two tiles, never inside a wall.
fn pull_back(game: &Game, facing: Dir) -> f32 {
    let me = game.player_pos();
    let (dx, dy) = facing.delta();
    let mut back = 0.0;
    for n in 1..=2 {
        if game.map().tile(Pos::new(me.x - dx * n, me.y - dy * n)).is_walkable() {
            back = -(n as f32);
        } else {
            break;
        }
    }
    back
}

fn floor_at(depth: u32) -> Play {
    let mut play = Play::choosing(5);
    play.key(Key::Char('1'), || 0);
    play.key(Key::Char('s'), || 0);
    play.set_options(Options { motion: Motion::Still, ..Options::default() });
    if depth > 1 {
        play.skip_to(depth);
    }
    // Play on a while: explore, and fight what gets in the way, until the
    // floor is well known and a bug stands a few tiles off.
    for _ in 0..400 {
        let game = play.game();
        if game.is_over() || game.player_hp().0 < 8 {
            break;
        }
        let me = game.player_pos();
        let near = game
            .entities()
            .filter(|(_, e)| e.kind != Kind::Player && game.visible().is_visible(e.pos))
            .map(|(_, e)| e.pos)
            .min_by_key(|p| p.chebyshev(me));
        if let Some(target) = near {
            let d = target.chebyshev(me);
            if game.turn() >= 70 && (3..=7).contains(&d) {
                break;
            }
            // Step towards it, or hit it.
            let keys = [('h', -1, 0), ('l', 1, 0), ('k', 0, -1), ('j', 0, 1), ('y', -1, -1), ('u', 1, -1), ('b', -1, 1), ('n', 1, 1)];
            let best = keys
                .iter()
                .filter(|(_, dx, dy)| {
                    let p = Pos::new(me.x + dx, me.y + dy);
                    p == target || game.map().tile(p).is_walkable()
                })
                .min_by_key(|(_, dx, dy)| Pos::new(me.x + dx, me.y + dy).chebyshev(target));
            if let Some((k, _, _)) = best {
                play.key(Key::Char(*k), || 0);
            }
        } else {
            let before = game.turn();
            play.key(Key::Char('x'), || 0);
            for step in 1..200u64 {
                play.tick(step * 100);
            }
            if play.game().turn() == before {
                break;
            }
        }
    }
    play
}

fn main() {
    let out: PathBuf = std::env::args().nth(1).unwrap_or_else(|| "target/lab".into()).into();
    std::fs::create_dir_all(&out).expect("out dir");
    let write = |name: &str, buf: &Buffer| {
        std::fs::write(out.join(format!("{name}.cells")), dump(buf)).expect("write");
    };

    for depth in [1u32, 3, 6] {
        let play = floor_at(depth);
        let game = play.game();
        let facing = best_facing(game);
        let back = pull_back(game, facing);
        let a = first_person(game, facing, back, 0.0);
        let b = first_person(game, facing, back, 0.1);
        let step = first_person(game, facing, back + 1.0, 0.2);
        write(&format!("fp-depth-{depth}"), &a);
        println!(
            "first person, depth {depth}: full {} B, torch flicker {} B, one step {} B",
            bytes(None, &a),
            bytes(Some(&a), &b),
            bytes(Some(&a), &step)
        );
        let top = game_frame(&play);
        if depth == 3 {
            write("topdown-depth-3", &top);
            println!("today's top-down view, depth 3: full {} B", bytes(None, &top));
        }
    }
    let r0 = roots_scene(0.0);
    let r1 = roots_scene(1.0 / 15.0);
    write("title-roots", &r0);
    println!(
        "title: full {} B, next frame at 15 fps {} B",
        bytes(None, &r0),
        bytes(Some(&r0), &r1)
    );
    for depth in [3u32, 6, 8] {
        let play = floor_at(depth);
        let a = topdown_screen(play.game(), 0.0);
        let b = topdown_screen(play.game(), 0.1);
        write(&format!("td2-depth-{depth}"), &a);
        println!(
            "top-down 2.0, depth {depth}: full {} B, flicker {} B",
            bytes(None, &a),
            bytes(Some(&a), &b)
        );
    }
    for depth in [3u32, 6, 8] {
        let play = floor_at(depth);
        let a = closeup_screen(play.game(), 0.0);
        let b = closeup_screen(play.game(), 0.1);
        write(&format!("close-depth-{depth}"), &a);
        println!("close-up, depth {depth}: full {} B, next frame {} B", bytes(None, &a), bytes(Some(&a), &b));
    }
    // Frames for an animated preview.
    let anim = out.join("anim");
    std::fs::create_dir_all(&anim).expect("anim dir");
    let six = floor_at(6);
    for i in 0..30 {
        let f = closeup_screen(six.game(), i as f32 / 10.0);
        std::fs::write(anim.join(format!("c{i:02}.cells")), dump(&f)).expect("write");
    }
    for i in 0..30 {
        let f = topdown_screen(six.game(), i as f32 / 10.0);
        std::fs::write(anim.join(format!("a{i:02}.cells")), dump(&f)).expect("write");
    }
    let old = topdown_screen(floor_at(4).game(), 0.0);
    let new = topdown_screen(floor_at(5).game(), 0.0);
    let new5 = topdown_screen(floor_at(5).game(), 0.0);
    for i in 0..22 {
        let f = diff_melt(&old, &new5, i as f32 / 16.0, 4);
        std::fs::write(anim.join(format!("b{i:02}.cells")), dump(&f)).expect("write");
    }
    for (i, p) in [0.25f32, 0.5, 0.75].iter().enumerate() {
        write(&format!("diff-melt-{}", i + 1), &diff_melt(&old, &new, *p, 4));
    }
    let play = floor_at(4);
    let frame = game_frame(&play);
    let g = glitch(&frame, 0.8);
    write("breaking-change", &g);
    println!("glitch transition frame: {} B over the old floor", bytes(Some(&frame), &g));
}

// ---------------------------------------------------------------- top-down 2.0

/// Whether `to` can see `from`, walls blocking (the end tiles excepted).
fn line_clear(game: &Game, from: Pos, to: Pos) -> bool {
    let (mut x, mut y) = (from.x, from.y);
    let (dx, dy) = ((to.x - x).abs(), -(to.y - y).abs());
    let (sx, sy) = (if x < to.x { 1 } else { -1 }, if y < to.y { 1 } else { -1 });
    let mut err = dx + dy;
    loop {
        if (x, y) == (to.x, to.y) {
            return true;
        }
        if (x, y) != (from.x, from.y) && game.map().tile(Pos::new(x, y)) == Tile::Wall {
            return false;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

struct Light {
    at: Pos,
    color: V3,
    reach: f32,
}

fn lights_of(game: &Game, t: f32) -> Vec<Light> {
    let me = game.player_pos();
    let flicker = 1.0 + 0.07 * (t * 11.0).sin() + 0.05 * (t * 23.0).sin();
    let mut lights = vec![Light { at: me, color: rgb(0xffc98a).mul(1.25 * flicker), reach: 7.5 }];
    for (_, e) in game.entities() {
        if e.kind != Kind::Player && game.visible().is_visible(e.pos) {
            lights.push(Light { at: e.pos, color: kind_color(e.kind).mul(0.9), reach: 3.2 });
        }
    }
    let map = game.map();
    for y in 0..map.height() {
        for x in 0..map.width() {
            let at = Pos::new(x, y);
            if !game.explored().is_visible(at) {
                continue;
            }
            match map.tile(at) {
                Tile::StairsDown => lights.push(Light {
                    at,
                    color: rgb(0x4fd0ff).mul(1.2 + 0.3 * (t * 2.5).sin()),
                    reach: 4.0,
                }),
                Tile::Privileged => lights.push(Light { at, color: rgb(0xff3355).mul(0.25), reach: 1.6 }),
                _ => {}
            }
            if game.fields().is_burning(at) {
                lights.push(Light { at, color: rgb(0xff8a3d).mul(1.1 * flicker), reach: 3.0 });
            }
        }
    }
    lights
}

fn light_at(game: &Game, lights: &[Light], tile: Pos, wx: f32, wy: f32) -> V3 {
    let mut sum = V3::default();
    for l in lights {
        let (lx, ly) = (l.at.x as f32 + 0.5, l.at.y as f32 + 0.5);
        let d2 = (wx - lx).powi(2) + (wy - ly).powi(2);
        if d2 > l.reach * l.reach * 4.0 {
            continue;
        }
        if !line_clear(game, l.at, tile) {
            continue;
        }
        let k = 1.0 / (1.0 + d2 / (l.reach * 0.55).powi(2));
        let edge = (1.0 - d2.sqrt() / (l.reach * 2.0)).clamp(0.0, 1.0);
        sum = sum.add(l.color.mul(k * edge));
    }
    sum
}

fn desaturate(c: V3, k: f32) -> V3 {
    let l = c.luma();
    c.mix(V3(l, l, l), k)
}

const ITEM_GLYPHS: &[(char, u32)] = &[('&', 0xc792ea), ('c', 0xffb454), ('$', 0xf2e86c), ('?', 0x89ddff)];

/// The board as pixels: two a cell, lit by every light with real shadows,
/// walls with a lit top and a darker face, things kept as letters on top.
fn topdown(game: &Game, area: Rect, t: f32, buf: &mut Buffer) {
    let me = game.player_pos();
    let map = game.map();
    let (cols, rows) = (i32::from(area.width) / 2, i32::from(area.height));
    let ox = (me.x - cols / 2).clamp(0, (map.width() - cols).max(0));
    let oy = (me.y - rows / 2).clamp(0, (map.height() - rows).max(0));
    let lights = lights_of(game, t);
    let mut px = Pixels::new(usize::from(area.width), usize::from(area.height) * 2);
    let depth = game.layer().depth();
    let (cap, face, ground) = match depth {
        1..=2 => (rgb(0x46546b), rgb(0x1a2130), rgb(0x161b24)),
        3..=4 => (rgb(0x4f4668), rgb(0x1e1a2c), rgb(0x18161f)),
        5..=6 => (rgb(0x5e4c40), rgb(0x261d18), rgb(0x1c1815)),
        _ => (rgb(0x5e3a4a), rgb(0x2a141c), rgb(0x1d1216)),
    };
    let wall = |p: Pos| map.tile(p) == Tile::Wall;
    let tele: Vec<Pos> = game
        .entities()
        .filter(|(_, e)| game.visible().is_visible(e.pos))
        .filter_map(|(id, _)| game.intent(id))
        .filter(|i| matches!(i.kind, root_cause_core::IntentKind::Attack))
        .map(|i| i.target)
        .collect();
    for py in 0..px.h {
        for pxx in 0..px.w {
            let tile = Pos::new(ox + (pxx / 2) as i32, oy + (py / 2) as i32);
            let sub = py % 2;
            let seen_now = game.visible().is_visible(tile);
            let known = game.explored().is_visible(tile);
            if !known {
                px.set(pxx, py, rgb(0x040508));
                continue;
            }
            let (wx, wy) = (
                tile.x as f32 + 0.25 + 0.5 * (pxx % 2) as f32,
                tile.y as f32 + 0.25 + 0.5 * sub as f32,
            );
            let h = hash2(tile.x, tile.y, 11);
            let (albedo, glow, lit_from) = if wall(tile) {
                let below = Pos::new(tile.x, tile.y + 1);
                if !wall(below) && sub == 1 {
                    // The face: a line of code, one coloured run per tile.
                    let ink = [0xc792ea, 0x89ddff, 0xc3e88d, 0xf78c6c][(h % 4) as usize];
                    let stripe = (pxx as u32 + h) % 5 < 3 && h % 3 != 0;
                    let a = if stripe { face.mix(rgb(ink), 0.35) } else { face };
                    (a, V3::default(), below)
                } else {
                    // The top: lit from whichever open side faces a light.
                    let rim = sub == 0 && !wall(Pos::new(tile.x, tile.y - 1));
                    let a = if rim { cap.mul(1.25) } else { cap };
                    let from = [Dir::S, Dir::N, Dir::E, Dir::W]
                        .into_iter()
                        .map(|d| {
                            let (dx, dy) = d.delta();
                            Pos::new(tile.x + dx, tile.y + dy)
                        })
                        .find(|p| !wall(*p))
                        .unwrap_or(tile);
                    (a, V3::default(), from)
                }
            } else {
                let checker = if (tile.x + tile.y) % 2 == 0 { 1.0 } else { 0.9 };
                let mut a = ground.mul(checker * (0.94 + 0.12 * unit(h)));
                // A seam on each tile's top-left, so the grid reads.
                if pxx % 2 == 0 && sub == 0 {
                    a = a.mul(0.78);
                }
                // Walls cast a short shadow onto the floor below them.
                if sub == 0 && wall(Pos::new(tile.x, tile.y - 1)) {
                    a = a.mul(0.45);
                }
                let mut g = V3::default();
                match map.tile(tile) {
                    Tile::StairsDown => {
                        let r = ((wx - tile.x as f32 - 0.5).abs() + (sub as f32 - 0.5).abs()) * 6.0;
                        g = rgb(0x4fd0ff).mul(0.6 + 0.5 * (r - t * 4.0).sin().max(0.0));
                    }
                    Tile::Legacy => a = rgb(0x3a2a12).mul(0.9 + 0.2 * unit(h)),
                    Tile::Privileged => a = rgb(0x3d1420),
                    Tile::ConveyorEast | Tile::ConveyorWest => {
                        let dir = if map.tile(tile) == Tile::ConveyorEast { -1.0 } else { 1.0 };
                        let s = ((pxx as f32 + dir * t * 6.0) / 3.0).floor() as i32;
                        if s.rem_euclid(2) == 0 {
                            a = a.mul(1.6);
                        }
                    }
                    _ => {}
                }
                if game.fields().is_flooded(tile) {
                    let ripple = 0.5 + 0.5 * ((wx * 3.0 + wy * 2.0 + t * 3.0).sin());
                    a = a.mix(rgb(0x1d4f7a), 0.6).add(rgb(0x3a8ad0).mul(0.12 * ripple));
                }
                let fog = game.fields().fog(tile);
                if fog > 0 {
                    let n = unit(hash2(pxx as i32 / 2, py as i32 / 2 + (t * 2.0) as i32, 5));
                    a = a.mix(rgb(0x8a93a6), (0.25 + 0.2 * n) * f32::from(fog.min(3)) / 3.0);
                }
                if game.fields().is_burning(tile) {
                    let n = unit(hash2(pxx as i32, py as i32 + (t * 12.0) as i32, 9));
                    g = g.add(rgb(0xff6a1f).mix(rgb(0xffd23d), n).mul(0.8 + 0.6 * n));
                }
                if tele.contains(&tile) {
                    g = g.add(rgb(0xff2b4a).mul(0.35 + 0.25 * (t * 8.0).sin().max(0.0)));
                }
                (a, g, tile)
            };
            let c = if seen_now {
                let l = light_at(game, &lights, lit_from, wx, wy).add(V3(0.22, 0.23, 0.27));
                albedo.hadamard(l).mul(2.3).add(glow)
            } else {
                // Remembered: cold, flat and faint.
                desaturate(albedo, 0.8).hadamard(rgb(0x8a9ad0)).mul(1.1)
            };
            px.set(pxx, py, c);
        }
    }
    // Dust in the light near the player.
    for i in 0..40u32 {
        let h = hash(i * 7919 + 13);
        let ang = unit(h) * std::f32::consts::TAU + t * 0.3;
        let r = 1.0 + unit(hash(h)) * 5.0;
        let x = (me.x - ox) as f32 * 2.0 + 1.0 + ang.cos() * r * 2.0;
        let y = (me.y - oy) as f32 * 2.0 + 1.0 + ang.sin() * r + (t * 0.7 + unit(h) * 6.0).sin();
        if x >= 0.0 && y >= 0.0 {
            let (x, y) = (x as usize, y as usize);
            if x < px.w && y < px.h && px.get(x, y).luma() > 0.05 {
                px.add(x, y, rgb(0xffe2b0).mul(0.18 / (1.0 + r * 0.3)));
            }
        }
    }
    px.bloom(0.5, 0.16, 2);
    px.blit(area, buf);
    // Where nothing is known yet, faint code drifts down, like a log no one reads.
    const TOKENS: [&str; 12] = ["fn", "0x1f", "nil", "}", "if", "&&", "err", "ok", "!=", "->", "[]", "//"];
    for cx in 0..area.width {
        let col = hash(u32::from(cx) * 31 + 5);
        if col % 3 != 0 {
            continue;
        }
        let speed = 0.6 + unit(col) * 1.4;
        let head = ((t * speed * 3.0 + unit(hash(col)) * 60.0) as u16) % (area.height + 12);
        for k in 0..10u16 {
            let Some(cy) = head.checked_sub(k) else { break };
            if cy >= area.height {
                continue;
            }
            let tile = Pos::new(ox + i32::from(cx / 2), oy + i32::from(cy));
            if game.explored().is_visible(tile) {
                continue;
            }
            let tok = TOKENS[(hash(col + u32::from(cy)) % 12) as usize];
            let ch = tok.chars().nth(usize::from(cx) % tok.len()).unwrap_or(' ');
            let fade = 1.0 - f32::from(k) / 10.0;
            let c = rgb(0x3dff8a).mix(rgb(0x4fd0ff), unit(col)).mul(0.14 * fade + if k == 0 { 0.12 } else { 0.0 });
            let cell = &mut buf[(area.x + cx, area.y + cy)];
            cell.set_char(ch).set_fg(color(c)).set_bg(Color::Rgb(4, 5, 8));
        }
    }
    // Things, as letters over the lit floor.
    let mut put = |p: Pos, ch: char, fg: V3| {
        let (sx, sy) = (p.x - ox, p.y - oy);
        if sx < 0 || sy < 0 || sx >= cols || sy >= rows {
            return;
        }
        let (x, y) = (area.x + sx as u16 * 2, area.y + sy as u16);
        let avg = |cell: &ratatui::buffer::Cell| match (cell.fg, cell.bg, cell.symbol()) {
            (Color::Rgb(..), b, "▀") => v3_of(cell.fg).mix(v3_of(b), 0.5),
            (_, b, _) => v3_of(b),
        };
        let back = avg(&buf[(x, y)]).mix(avg(&buf[(x + 1, y)]), 0.5).add(fg.mul(0.18));
        buf[(x, y)].set_char(ch).set_fg(color(fg)).set_bg(color(back));
        buf[(x, y)].modifier.insert(Modifier::BOLD);
        buf[(x + 1, y)].set_char(' ').set_bg(color(back));
    };
    for (pos, item) in game.items() {
        if game.visible().is_visible(pos) {
            let g = format!("{item:?}");
            let (ch, c) = ITEM_GLYPHS
                .iter()
                .copied()
                .find(|(c, _)| g.starts_with("Package") && *c == '&')
                .unwrap_or(('!', 0xe8e8e8));
            put(pos, ch, rgb(c).mul(1.3));
        }
    }
    for (_, e) in game.entities() {
        if e.kind == Kind::Player {
            put(e.pos, '@', rgb(0xffe08a).mul(1.4));
        } else if game.visible().is_visible(e.pos) {
            let ch = format!("{:?}", e.kind).chars().next().unwrap_or('?');
            put(e.pos, ch, kind_color(e.kind).mul(1.5));
        }
    }
    let _ = &ITEM_GLYPHS;
}

/// A bug's portrait for the side panel: big, lit, alive.
fn portrait(kind: Kind, t: f32, w: usize, h: usize) -> Pixels {
    let mut px = Pixels::new(w, h);
    let tint = kind_color(kind);
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0 + 1.0);
    let size = h as f32 * 0.36;
    for y in 0..h {
        for x in 0..w {
            let fy = y as f32 / h as f32;
            let mut c = rgb(0x0a0b12).mix(tint.mul(0.12), fy * 0.8);
            // A scan grid behind, like a debugger's.
            if x % 6 == 0 || y % 6 == 0 {
                c = c.add(tint.mul(0.05));
            }
            let nx = (x as f32 + 0.5 - cx) / size;
            let ny = (y as f32 + 0.5 - cy) / size;
            let ang = ny.atan2(nx);
            let spikes = match (kind as usize) % 3 {
                0 => 1.0 + 0.05 * (ang * 5.0 + t * 3.0).sin(),
                1 => 1.0 + 0.18 * (ang * 9.0 + t * 2.0).sin(),
                _ => 1.0 + 0.1 * (ang * 3.0 - t).sin(),
            };
            let r = nx.hypot(ny * 1.1) / spikes;
            if r < 1.0 {
                let zn = (1.0 - r * r).sqrt();
                let n = V3(nx, ny, zn).norm();
                let l = V3(-0.5, -0.6, 0.7).norm();
                let diff = n.dot(l).max(0.0);
                let spec = n.dot(V3(-0.2, -0.3, 1.0).norm()).max(0.0).powf(40.0) * 0.5;
                c = tint.mul(0.15 + 0.85 * diff).add(V3(1.0, 1.0, 1.0).mul(spec * 0.8));
                let eyes: &[f32] = match (kind as usize) % 4 {
                    0 => &[-0.35, 0.35],
                    1 => &[0.0],
                    2 => &[-0.45, 0.0, 0.45],
                    _ => &[-0.28, 0.28],
                };
                for ex in eyes {
                    let d = (nx - ex).hypot(ny + 0.2);
                    if d < 0.17 {
                        c = rgb(0xf4f4f4);
                        if d < 0.08 {
                            c = rgb(0x05060a);
                        }
                    }
                }
                if nx.abs() < 0.35 && (ny - 0.35).abs() < 0.05 + 0.03 * (nx * 12.0 + t * 6.0).sin() {
                    c = rgb(0x05060a);
                }
            } else if r < 1.5 {
                let k = (1.5 - r) / 0.5;
                c = c.add(tint.mul(0.35 * k * k));
            }
            px.set(x, y, c);
        }
    }
    px.bloom(0.85, 0.1, 2);
    px
}

fn topdown_screen(game: &Game, t: f32) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, W, H));
    topdown(game, Rect::new(0, 0, 84, 31), t, &mut buf);
    let side = Rect::new(84, 0, 36, 31);
    frame_box(&mut buf, side, "ON CALL", Color::Rgb(255, 214, 102));
    let dim = Style::new().fg(Color::Rgb(120, 130, 148)).bg(Color::Rgb(10, 12, 16));
    let bright = Style::new().fg(Color::Rgb(230, 234, 240)).bg(Color::Rgb(10, 12, 16));
    let (hp, max) = game.player_hp();
    text(&mut buf, 86, 2, "HP", dim);
    bar(&mut buf, 89, 2, 22, hp as f32 / max.max(1) as f32, rgb(0x6cf2c2));
    text(&mut buf, 112, 2, &format!("{hp}/{max}"), bright);
    text(&mut buf, 86, 3, &format!("depth {}   turn {}", game.layer().depth(), game.turn()), dim);
    let me = game.player_pos();
    let focus = game
        .entities()
        .filter(|(_, e)| e.kind != Kind::Player && game.visible().is_visible(e.pos))
        .min_by_key(|(_, e)| e.pos.chebyshev(me));
    if let Some((id, e)) = focus {
        let p = portrait(e.kind, t, 32, 26);
        p.blit(Rect::new(86, 5, 32, 13), &mut buf);
        let tint = color(kind_color(e.kind));
        text(&mut buf, 86, 19, &kind_name(e.kind), Style::new().fg(tint).bg(Color::Rgb(10, 12, 16)).add_modifier(Modifier::BOLD));
        bar(&mut buf, 86, 20, 30, e.hp as f32 / game.max_hp_of(e.kind).max(1) as f32, kind_color(e.kind));
        let what = match game.intent(id).map(|i| i.kind) {
            Some(root_cause_core::IntentKind::Attack) => "about to hit the marked tile",
            Some(root_cause_core::IntentKind::Step) => "moving",
            _ => "watching",
        };
        text(&mut buf, 86, 21, what, dim);
    }
    let log = Rect::new(0, 31, W, 9);
    frame_box(&mut buf, log, "LOG", Color::Rgb(79, 208, 255));
    let lines = [
        ("The corridor hums. Somewhere ahead, a test keeps failing.", 0x9aa4b2),
        ("You hear a Flaky Test pass, then fail, then pass.", 0xf2e86c),
        ("The Null Pointer turns towards you.", 0xff5c7a),
    ];
    for (i, (s, c)) in lines.iter().enumerate() {
        text(&mut buf, 2, 33 + i as u16, s, Style::new().fg(color(rgb(*c))).bg(Color::Rgb(10, 12, 16)));
    }
    text(&mut buf, 2, 38, "hjkl move   x explore   > descend   g get   i inventory   ? keys", dim);
    buf
}

/// The way down as a diff: the old floor melts away column by column, its
/// lines struck red, and the new floor arrives in green under a hunk header.
fn diff_melt(old: &Buffer, new: &Buffer, p: f32, from: u32) -> Buffer {
    // Only the board melts; the panel and the log stay put.
    let area = Rect::new(0, 0, 84, 31);
    let mut out = new.clone();
    for y in 0..old.area.height {
        for x in 0..old.area.width {
            if !(x < area.width && y < area.height) {
                out[(x, y)] = old[(x, y)].clone();
            }
        }
    }
    let rows = f32::from(area.height);
    for x in 0..area.width {
        // Two cells a tile, so columns melt a tile at a time; neighbours
        // keep close, as in a wave.
        let col = u32::from(x) / 2;
        let delay = 0.18 * (0.5 + 0.5 * (col as f32 * 0.37).sin()) + unit(hash(col + 7)) * 0.08;
        let speed = 1.0 + unit(hash(col + 99)) * 0.25;
        let drop = ((((p - delay).max(0.0) * speed) * rows * 1.5) as u16).min(area.height);
        for y in 0..area.height {
            if y >= drop {
                let src = &old[(x, y - drop)];
                if drop == 0 {
                    out[(x, y)] = src.clone();
                    continue;
                }
                let cell = &mut out[(x, y)];
                *cell = src.clone();
                // The melt's edge: struck out, in red.
                if y - drop < 3 && drop > 0 {
                    let k = 0.55 - 0.15 * f32::from(y - drop);
                    cell.set_fg(color(v3_of(src.fg).mix(rgb(0xff2b4a), k)));
                    cell.set_bg(color(v3_of(src.bg).mix(rgb(0x5a0f1c), k)));
                }
            } else if drop > 0 && drop - y <= 3 {
                // Just written: added, in green.
                let k = 0.45 - 0.12 * f32::from(drop - y - 1);
                let cell = &mut out[(x, y)];
                cell.set_fg(color(v3_of(cell.fg).mix(rgb(0x3dff8a), k)));
                cell.set_bg(color(v3_of(cell.bg).mix(rgb(0x0d4a24), k)));
            }
        }
    }
    // A gutter of + and -, as in a diff.
    for y in 0..area.height {
        let added = out[(1, y)].bg != old[(1, y)].bg;
        let (ch, c) = if added { ('+', Color::Rgb(61, 255, 138)) } else { ('-', Color::Rgb(255, 43, 74)) };
        out[(0, y)].set_char(ch).set_fg(c).set_bg(Color::Rgb(8, 9, 12));
    }
    let header = format!(" @@ -{from},31 +{},31 @@  root-cause/floor.rs  depth {from} → {} ", from + 1, from + 1);
    let hx = 2;
    text(
        &mut out,
        hx,
        0,
        &header,
        Style::new().fg(Color::Rgb(137, 221, 255)).bg(Color::Rgb(14, 30, 44)).add_modifier(Modifier::BOLD),
    );
    out
}
#[allow(dead_code)]
fn map_size_probe() {
    let play = floor_at(3);
    let m = play.game().map();
    println!("map {}x{}", m.width(), m.height());
}

// ---------------------------------------------------------------- close-up

/// Four by four pixels a tile. '#' body, 'o' eye, 'x' dark, '.' clear.
const SHAPES: [[&str; 4]; 6] = [
    [".##.", "#oo#", "####", "#..#"],
    ["#..#", ".##.", "#oo#", ".##."],
    [".##.", "#o##", "####", ".#.#"],
    ["####", "#oo#", "#xx#", "####"],
    ["..#.", ".###", "#o#o", ".###"],
    ["#.#.", "####", "#oo#", ".##."],
];
const PLAYER: [&str; 4] = [".##.", ".oo.", "####", ".#.#"];

fn closeup(game: &Game, area: Rect, t: f32, buf: &mut Buffer) -> (i32, i32) {
    let me = game.player_pos();
    let map = game.map();
    let (cols, rows) = (i32::from(area.width) / 4, i32::from(area.height) / 2);
    let ox = (me.x - cols / 2).clamp(0, (map.width() - cols).max(0));
    let oy = (me.y - rows / 2).clamp(0, (map.height() - rows).max(0));
    let lights = lights_of(game, t);
    let mut px = Pixels::new(usize::from(area.width), usize::from(area.height) * 2);
    let depth = game.layer().depth();
    let (cap, face, ground) = match depth {
        1..=2 => (rgb(0x4a5a72), rgb(0x1a2130), rgb(0x171c25)),
        3..=4 => (rgb(0x564c70), rgb(0x1e1a2c), rgb(0x19171f)),
        5..=6 => (rgb(0x66523f), rgb(0x261d18), rgb(0x1d1915)),
        _ => (rgb(0x663e50), rgb(0x2a141c), rgb(0x1e1316)),
    };
    let wall = |p: Pos| map.tile(p) == Tile::Wall;
    let tele: Vec<Pos> = game
        .entities()
        .filter(|(_, e)| game.visible().is_visible(e.pos))
        .filter_map(|(id, _)| game.intent(id))
        .filter(|i| matches!(i.kind, root_cause_core::IntentKind::Attack))
        .map(|i| i.target)
        .collect();
    for py in 0..px.h {
        for pxx in 0..px.w {
            let tile = Pos::new(ox + (pxx / 4) as i32, oy + (py / 4) as i32);
            let (lx, ly) = (pxx % 4, py % 4);
            let seen_now = game.visible().is_visible(tile);
            if !game.explored().is_visible(tile) {
                px.set(pxx, py, rgb(0x040508));
                continue;
            }
            let (wx, wy) = (tile.x as f32 + (lx as f32 + 0.5) / 4.0, tile.y as f32 + (ly as f32 + 0.5) / 4.0);
            let h = hash2(tile.x, tile.y, 11);
            let (albedo, glow, lit_from) = if wall(tile) {
                let below = Pos::new(tile.x, tile.y + 1);
                let open_below = !wall(below);
                if open_below && ly >= 2 {
                    // The face: two lines of code in syntax colours.
                    let ink = [0xc792ea, 0x89ddff, 0xc3e88d, 0xf78c6c];
                    let run = hash2(tile.x * 4 + lx as i32, tile.y * 2 + ly as i32, 3);
                    let a = if run % 3 != 0 {
                        face.mix(rgb(ink[(run % 4) as usize]), 0.4)
                    } else {
                        face
                    };
                    (if ly == 3 { a.mul(0.7) } else { a }, V3::default(), below)
                } else {
                    // The top: a bevel lit on its upper edge.
                    let mut a = cap.mul(0.92 + 0.1 * unit(hash2(pxx as i32, py as i32, 2)));
                    if ly == 0 && !wall(Pos::new(tile.x, tile.y - 1)) {
                        a = a.mul(1.3);
                    }
                    if lx == 0 && !wall(Pos::new(tile.x - 1, tile.y)) || lx == 3 && !wall(Pos::new(tile.x + 1, tile.y)) {
                        a = a.mul(0.8);
                    }
                    let from = [Dir::S, Dir::N, Dir::E, Dir::W]
                        .into_iter()
                        .map(|d| {
                            let (dx, dy) = d.delta();
                            Pos::new(tile.x + dx, tile.y + dy)
                        })
                        .find(|p| !wall(*p))
                        .unwrap_or(tile);
                    (a, V3::default(), from)
                }
            } else {
                let mut a = ground.mul(0.92 + 0.14 * unit(h));
                if lx == 0 || ly == 0 {
                    a = a.mul(0.8);
                }
                // Circuit traces on some tiles.
                if h % 11 == 0 && (ly == 2 && lx >= 1 || lx == 2 && ly >= 2) {
                    a = a.add(rgb(0x2a3a4a).mul(0.3));
                }
                // Contact shadow below walls and on the west of a wall.
                if ly == 0 && wall(Pos::new(tile.x, tile.y - 1)) {
                    a = a.mul(0.4);
                } else if ly == 1 && wall(Pos::new(tile.x, tile.y - 1)) {
                    a = a.mul(0.7);
                }
                let mut g = V3::default();
                match map.tile(tile) {
                    Tile::StairsDown => {
                        // Steps going down, a light at the bottom.
                        let step = 1.0 - ly as f32 / 4.0;
                        a = rgb(0x1c2c3a).mul(0.5 + step);
                        g = rgb(0x4fd0ff).mul((0.3 + 0.4 * (t * 3.0 - ly as f32).sin().max(0.0)) * (1.0 - step + 0.3));
                    }
                    Tile::Legacy => a = rgb(0x3a2a12).mul(0.85 + 0.3 * unit(hash2(pxx as i32, py as i32, 4))),
                    Tile::Privileged => {
                        a = rgb(0x3d1420);
                        if (lx + ly) % 2 == 0 {
                            g = rgb(0xff2b4a).mul(0.12);
                        }
                    }
                    Tile::ConveyorEast | Tile::ConveyorWest => {
                        let dir = if map.tile(tile) == Tile::ConveyorEast { -1.0 } else { 1.0 };
                        let s = ((pxx as f32 + dir * t * 8.0 + ly as f32) / 2.0).floor() as i32;
                        if s.rem_euclid(2) == 0 && ly % 3 != 0 {
                            a = a.mul(1.8);
                        }
                    }
                    _ => {}
                }
                if game.fields().is_flooded(tile) {
                    let ripple = 0.5 + 0.5 * (wx * 5.0 + wy * 3.0 + t * 3.0).sin();
                    a = a.mix(rgb(0x1d4f7a), 0.6).add(rgb(0x6ab8ff).mul(0.15 * ripple));
                }
                let fog = game.fields().fog(tile);
                if fog > 0 {
                    let n = unit(hash2(pxx as i32 / 2 + (t * 3.0) as i32, py as i32 / 2, 5));
                    a = a.mix(rgb(0x8a93a6), (0.25 + 0.25 * n) * f32::from(fog.min(3)) / 3.0);
                }
                if game.fields().is_burning(tile) {
                    let n = unit(hash2(pxx as i32, py as i32 + (t * 12.0) as i32, 9));
                    let up = 1.0 - ly as f32 / 4.0;
                    g = g.add(rgb(0xff5a1f).mix(rgb(0xffe03d), n * up).mul(0.7 + 0.8 * n));
                }
                if tele.contains(&tile) && (lx == 0 || ly == 0 || lx == 3 || ly == 3) {
                    g = g.add(rgb(0xff2b4a).mul(0.5 + 0.4 * (t * 8.0).sin().max(0.0)));
                }
                (a, g, tile)
            };
            let c = if seen_now {
                let l = light_at(game, &lights, lit_from, wx, wy).add(V3(0.2, 0.21, 0.25));
                albedo.hadamard(l).mul(1.8).add(glow)
            } else {
                desaturate(albedo, 0.8).hadamard(rgb(0x8a9ad0)).mul(1.0)
            };
            px.set(pxx, py, c);
        }
    }
    px.bloom(0.55, 0.14, 2);
    // Things, as small sprites with a shadow and a dark outline.
    let mut sprite = |p: Pos, shape: &[&str; 4], body: V3, bob: usize| {
        let (sx, sy) = ((p.x - ox) * 4, (p.y - oy) * 4);
        if sx < 0 || sy < 0 || sx >= cols * 4 || sy >= rows * 4 {
            return;
        }
        let (sx, sy) = (sx as usize, sy as usize);
        // Shadow under the feet.
        for dx in 0..4 {
            let (x, y) = (sx + dx, sy + 3);
            if y < px.h && x < px.w {
                px.set(x, y, px.get(x, y).mul(0.55));
            }
        }
        let solid = |r: i32, c: i32| {
            (0..4).contains(&r) && (0..4).contains(&c) && shape[r as usize].as_bytes()[c as usize] != b'.'
        };
        for r in 0..4i32 {
            for c in 0..4i32 {
                if solid(r, c) {
                    continue;
                }
                let near = [(0, 1), (0, -1), (1, 0), (-1, 0)].iter().any(|(dr, dc)| solid(r + dr, c + dc));
                if near {
                    let (x, y) = (sx + c as usize, (sy + r as usize).saturating_sub(bob));
                    if x < px.w && y < px.h {
                        px.set(x, y, px.get(x, y).mul(0.35));
                    }
                }
            }
        }
        for (r, row) in shape.iter().enumerate() {
            for (c, ch) in row.chars().enumerate() {
                let (x, y) = (sx + c, (sy + r).saturating_sub(bob));
                let col = match ch {
                    '#' => {
                        // Lit from the top-left, as the panel portrait.
                        let k = 1.05 - 0.12 * (r + c) as f32 / 3.0;
                        body.mul(k)
                    }
                    'o' => rgb(0xffffff),
                    'x' => rgb(0x07080c),
                    _ => continue,
                };
                px.set(x, y, col);
            }
        }
    };
    for (pos, item) in game.items() {
        if game.visible().is_visible(pos) {
            let c = if format!("{item:?}").starts_with("Package") { rgb(0xc792ea) } else { rgb(0xf2e86c) };
            sprite(pos, &["....", ".##.", ".##.", "...."], c.mul(1.3), 0);
        }
    }
    let bobbing = ((t * 4.0) as usize) % 2;
    for (_, e) in game.entities() {
        if e.kind == Kind::Player {
            sprite(e.pos, &PLAYER, rgb(0xffcf6a).mul(1.2), 0);
        } else if game.visible().is_visible(e.pos) {
            let shape = &SHAPES[(e.kind as usize) % SHAPES.len()];
            sprite(e.pos, shape, kind_color(e.kind).mul(1.15), bobbing * ((e.kind as usize) % 2));
        }
    }
    px.blit(area, buf);
    (ox, oy)
}

fn closeup_screen(game: &Game, t: f32) -> Buffer {
    let mut buf = Buffer::empty(Rect::new(0, 0, W, H));
    closeup(game, Rect::new(0, 0, 84, 30), t, &mut buf);
    for x in 0..84 {
        buf[(x, 30)].set_symbol(" ").set_bg(Color::Rgb(10, 12, 16));
    }
    let side = Rect::new(84, 0, 36, 31);
    frame_box(&mut buf, side, "ON CALL", Color::Rgb(255, 214, 102));
    let dim = Style::new().fg(Color::Rgb(120, 130, 148)).bg(Color::Rgb(10, 12, 16));
    let bright = Style::new().fg(Color::Rgb(230, 234, 240)).bg(Color::Rgb(10, 12, 16));
    let (hp, max) = game.player_hp();
    text(&mut buf, 86, 1, "HP", dim);
    bar(&mut buf, 89, 1, 22, hp as f32 / max.max(1) as f32, rgb(0x6cf2c2));
    text(&mut buf, 112, 1, &format!("{hp}/{max}"), bright);
    text(&mut buf, 86, 2, &format!("depth {}   turn {}   z: whole floor", game.layer().depth(), game.turn()), dim);
    braille_map(game, Rect::new(86, 3, 32, 9), &mut buf);
    let me = game.player_pos();
    let focus = game
        .entities()
        .filter(|(_, e)| e.kind != Kind::Player && game.visible().is_visible(e.pos))
        .min_by_key(|(_, e)| e.pos.chebyshev(me));
    if let Some((id, e)) = focus {
        portrait(e.kind, t, 32, 22).blit(Rect::new(86, 13, 32, 11), &mut buf);
        let tint = color(kind_color(e.kind));
        text(&mut buf, 86, 25, &kind_name(e.kind), Style::new().fg(tint).bg(Color::Rgb(10, 12, 16)).add_modifier(Modifier::BOLD));
        bar(&mut buf, 86, 26, 30, e.hp as f32 / game.max_hp_of(e.kind).max(1) as f32, kind_color(e.kind));
        let what = match game.intent(id).map(|i| i.kind) {
            Some(root_cause_core::IntentKind::Attack) => "about to hit the outlined tile",
            Some(root_cause_core::IntentKind::Step) => "moving",
            _ => "watching",
        };
        text(&mut buf, 86, 27, what, dim);
    }
    let log = Rect::new(0, 31, W, 9);
    frame_box(&mut buf, log, "LOG", Color::Rgb(79, 208, 255));
    let lines = [
        ("The corridor hums. Somewhere ahead, a test keeps failing.", 0x9aa4b2),
        ("You hear a Flaky Test pass, then fail, then pass.", 0xf2e86c),
        ("The Null Pointer turns towards you.", 0xff5c7a),
    ];
    for (i, (s, c)) in lines.iter().enumerate() {
        text(&mut buf, 2, 33 + i as u16, s, Style::new().fg(color(rgb(*c))).bg(Color::Rgb(10, 12, 16)));
    }
    text(&mut buf, 2, 38, "hjkl move   x explore   z whole floor   ; look   ? keys", dim);
    buf
}
