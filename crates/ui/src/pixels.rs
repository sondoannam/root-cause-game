//! A pixel canvas drawn with characters: two pixels a cell, the top one in the
//! foreground of `▀` and the bottom one behind it.
//!
//! Pixels hold light, not bytes: a value of 1.0 is a color at its own
//! brightness, and more than that is brighter still. A soft tone curve turns
//! light into a color when the canvas is drawn, so a bright light rolls off
//! toward white instead of clipping. Bloom lets what is bright bleed into its
//! neighbours.
//!
//! How a pixel becomes a terminal color is a [`Grade`]: every pixel its own
//! truecolor, or dithered to the depth's [`DepthPalette`]. The palette keeps
//! the number of distinct colors small, so neighbouring cells repeat colors
//! and the terminal is sent fewer bytes; an ordered (Bayer) dither keeps
//! gradients from banding. Over SSH and in 256 colors the palette is used;
//! locally and in the browser, the full colors.
//!
//! Everything here is plain arithmetic on the pixels it is given: the same
//! scene draws the same cells on every surface.

use std::ops::{Add, AddAssign, Mul};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use root_cause_core::Layer;

use crate::light::{nearest_256, to_rgb};
use crate::palette::{ColorMode, Palette};
use crate::style::{BACKGROUND, layer_style};

/// An amount of light in red, green and blue. 1.0 is a color at its own
/// brightness; values above it are brighter than that, below zero mean
/// nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgb {
    /// Red.
    pub r: f32,
    /// Green.
    pub g: f32,
    /// Blue.
    pub b: f32,
}

impl Rgb {
    /// No light.
    pub const BLACK: Self = Self::new(0.0, 0.0, 0.0);

    /// A color from its three channels.
    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b }
    }

    /// A color from its bytes, at its own brightness.
    pub fn from_bytes([r, g, b]: [u8; 3]) -> Self {
        Self::new(
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
        )
    }

    /// A color from `0xRRGGBB`.
    pub fn hex(hex: u32) -> Self {
        let [_, r, g, b] = hex.to_be_bytes();
        Self::from_bytes([r, g, b])
    }

    /// Each channel times the other's: light falling on a surface.
    #[must_use]
    pub fn tint(self, other: Self) -> Self {
        Self::new(self.r * other.r, self.g * other.g, self.b * other.b)
    }

    /// `self` moved toward `other` by `t` (0 is `self`, 1 is `other`).
    #[must_use]
    pub fn mix(self, other: Self, t: f32) -> Self {
        self * (1.0 - t) + other * t
    }

    /// How bright it looks.
    pub fn luma(self) -> f32 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }

    /// The color it shows as, through the tone curve.
    pub fn to_bytes(self) -> [u8; 3] {
        tone(self)
    }
}

impl Add for Rgb {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.r + o.r, self.g + o.g, self.b + o.b)
    }
}

impl AddAssign for Rgb {
    fn add_assign(&mut self, o: Self) {
        *self = *self + o;
    }
}

impl Mul<f32> for Rgb {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        Self::new(self.r * k, self.g * k, self.b * k)
    }
}

/// Light as bytes. Up to full brightness a color is exactly itself; past it
/// the color keeps its hue at full and fades toward white the further over it
/// is, so a bright light rolls off instead of clipping each channel apart.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn tone(c: Rgb) -> [u8; 3] {
    let (r, g, b) = (c.r.max(0.0), c.g.max(0.0), c.b.max(0.0));
    let top = r.max(g).max(b);
    let (r, g, b) = if top > 1.0 {
        let white = 1.0 - (-(top - 1.0) * 1.2).exp();
        let k = (1.0 - white) / top;
        (r * k + white, g * k + white, b * k + white)
    } else {
        (r, g, b)
    };
    [r, g, b].map(|v| (v.min(1.0) * 255.0).round() as u8)
}

/// A grid of pixels, `width` wide and `height` tall; two rows of pixels fill
/// one row of cells.
#[derive(Clone, Debug, PartialEq)]
pub struct Canvas {
    width: usize,
    height: usize,
    px: Vec<Rgb>,
}

impl Canvas {
    /// A dark canvas.
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            px: vec![Rgb::BLACK; width * height],
        }
    }

    /// A canvas that fills `area`: as wide as it and twice as tall.
    pub fn for_area(area: Rect) -> Self {
        Self::new(usize::from(area.width), usize::from(area.height) * 2)
    }

    /// How many pixels across.
    pub const fn width(&self) -> usize {
        self.width
    }

    /// How many pixels down.
    pub const fn height(&self) -> usize {
        self.height
    }

    /// The pixel at `(x, y)`, or black outside the canvas.
    pub fn get(&self, x: usize, y: usize) -> Rgb {
        if x < self.width && y < self.height {
            self.px[y * self.width + x]
        } else {
            Rgb::BLACK
        }
    }

    /// Sets the pixel at `(x, y)`; outside the canvas, nothing.
    pub fn set(&mut self, x: usize, y: usize, c: Rgb) {
        if x < self.width && y < self.height {
            self.px[y * self.width + x] = c;
        }
    }

    /// Adds light to the pixel at `(x, y)`; outside the canvas, nothing.
    pub fn add(&mut self, x: usize, y: usize, c: Rgb) {
        if x < self.width && y < self.height {
            self.px[y * self.width + x] += c;
        }
    }

    /// Every pixel set to `c`.
    pub fn fill(&mut self, c: Rgb) {
        self.px.fill(c);
    }

    /// Light above `threshold` (in brightness) spreads to the pixels within
    /// `radius`, `strength` times what it is over the threshold, fading with
    /// distance. Pixels are read before any of them changes, so the order of
    /// the sweep doesn't matter.
    #[allow(
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss
    )]
    pub fn bloom(&mut self, threshold: f32, strength: f32, radius: usize) {
        if radius == 0 || strength <= 0.0 {
            return;
        }
        let r = radius as isize;
        let src = self.px.clone();
        for y in 0..self.height as isize {
            for x in 0..self.width as isize {
                let c = src[y as usize * self.width + x as usize];
                let over = c.luma() - threshold;
                if over <= 0.0 {
                    continue;
                }
                for dy in -r..=r {
                    for dx in -r..=r {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let (nx, ny) = (x + dx, y + dy);
                        if nx < 0 || ny < 0 {
                            continue;
                        }
                        let d2 = (dx * dx + dy * dy) as f32;
                        let k = strength * over * (-d2 / r as f32).exp();
                        self.add(nx as usize, ny as usize, c * k);
                    }
                }
            }
        }
    }

    /// Draws the canvas into `area` of `buf`, its top left pixel at the
    /// area's top left cell. Cells past the canvas are left as they are; a
    /// canvas with an odd height leaves its last row of pixels out.
    pub fn blit(&self, area: Rect, buf: &mut Buffer, grade: Grade<'_>) {
        let area = area.intersection(buf.area);
        let cols = area
            .width
            .min(u16::try_from(self.width).unwrap_or(u16::MAX));
        let rows = area
            .height
            .min(u16::try_from(self.height / 2).unwrap_or(u16::MAX));
        for cy in 0..rows {
            for cx in 0..cols {
                let (x, y) = (usize::from(cx), usize::from(cy) * 2);
                let top = grade.color(x, y, self.get(x, y));
                let bottom = grade.color(x, y + 1, self.get(x, y + 1));
                let cell = &mut buf[(area.x + cx, area.y + cy)];
                cell.reset();
                if top == bottom {
                    cell.set_symbol(" ").set_bg(bottom);
                } else {
                    cell.set_symbol("▀").set_fg(top).set_bg(bottom);
                }
            }
        }
    }
}

/// How the canvas's light becomes the colors a terminal is sent.
#[derive(Clone, Copy, Debug)]
pub enum Grade<'a> {
    /// Every pixel its own truecolor: locally and in the browser.
    Full,
    /// Dithered to the depth's palette and sent as truecolor: fewer distinct
    /// colors, so fewer bytes (over SSH).
    Palette(&'a DepthPalette),
    /// Dithered to the depth's palette and sent as 256-color indices.
    Indexed(&'a DepthPalette),
}

impl<'a> Grade<'a> {
    /// The grade for `mode`: full color in truecolor, unless `slow` asks for
    /// the palette (over SSH); the palette's indices in 256 colors and below.
    pub const fn for_mode(mode: ColorMode, slow: bool, palette: &'a DepthPalette) -> Self {
        match mode {
            ColorMode::TrueColor if slow => Self::Palette(palette),
            ColorMode::TrueColor => Self::Full,
            ColorMode::Ansi256 | ColorMode::Ansi16 => Self::Indexed(palette),
        }
    }

    /// The color of `c` at pixel `(x, y)` (the place picks the dither step).
    pub fn color(self, x: usize, y: usize, c: Rgb) -> Color {
        match self {
            Self::Full => {
                let [r, g, b] = c.to_bytes();
                Color::Rgb(r, g, b)
            }
            Self::Palette(p) => {
                let [r, g, b] = p.colors[p.dithered(x, y, c)];
                Color::Rgb(r, g, b)
            }
            Self::Indexed(p) => Color::Indexed(p.indexed[p.dithered(x, y, c)]),
        }
    }
}

/// A 4x4 ordered-dither matrix: each step is how far a pixel is pushed before
/// it picks its nearest color, so a gradient between two palette colors
/// becomes a fine, steady pattern instead of a band.
const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// How far, in bytes per channel, the dither pushes a pixel at most. Small
/// enough that flat areas keep one color, which is where the bytes are saved.
const DITHER_SPREAD: f32 = 8.0;

/// How much each channel counts when colors are compared, roughly as eyes
/// weigh them.
const WEIGHT: [f32; 3] = [2.0, 4.0, 3.0];

/// Whether two palette colors are far enough apart that each, pushed any
/// way the dither pushes, is still nearer itself than the other; colors
/// closer than that would turn a flat area into a speckle.
fn apart(a: [u8; 3], b: [u8; 3]) -> bool {
    let d = [0, 1, 2].map(|i| f32::from(a[i]) - f32::from(b[i]));
    let square: f32 = (0..3).map(|i| WEIGHT[i] * d[i] * d[i]).sum();
    let along: f32 = (0..3).map(|i| WEIGHT[i] * d[i]).sum();
    let wide = (0..3).any(|i| a[i].abs_diff(b[i]) >= 6);
    wide && square > 2.0 * DITHER_SPREAD * along.abs() + 1.0
}

/// How bright each step of a lit surface's ramp is, as light: from deep
/// shadow to past full. Steps closer than the palette keeps apart drop out.
const LIT: [f32; 12] = [
    0.12, 0.2, 0.3, 0.42, 0.56, 0.72, 0.9, 1.1, 1.35, 1.7, 2.2, 2.9,
];

/// The few colors one depth is drawn in once graded: ramps of its floor and
/// walls under its light, its light, its plain floor and walls, the cold of what is
/// remembered, and the colors that mean the same on every depth (the
/// player, danger, items, bugs, the stairs, white) at full strength only, so
/// a dim floor never picks up a speck of one of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DepthPalette {
    colors: Vec<[u8; 3]>,
    indexed: Vec<u8>,
}

impl DepthPalette {
    /// No colors, for a [`Grade::Full`] that never reads them.
    pub(crate) const fn empty() -> Self {
        Self {
            colors: Vec::new(),
            indexed: Vec::new(),
        }
    }

    /// The palette of the layer at `depth`.
    pub fn for_depth(depth: u32) -> Self {
        Self::for_layer(Layer::at_depth(depth))
    }

    /// The palette of `layer`.
    pub fn for_layer(layer: Layer) -> Self {
        let style = layer_style(layer);
        let shared = Palette::new(ColorMode::TrueColor);
        let byte = |c: Color| to_rgb(c).unwrap_or(BACKGROUND);
        let floor = Rgb::from_bytes(style.floor);
        let wall = Rgb::from_bytes(style.wall);
        let light = Rgb::from_bytes(style.light);
        let mut colors: Vec<[u8; 3]> = Vec::new();
        let mut keep = |c: [u8; 3]| {
            if colors.iter().all(|&o| apart(c, o)) {
                colors.push(c);
            }
        };
        // What means the same on every depth comes first, so it always stays.
        for accent in [
            shared.player,
            shared.danger,
            shared.item,
            shared.bug,
            shared.stairs,
        ] {
            let c = Rgb::from_bytes(byte(accent));
            keep(c.to_bytes());
        }
        keep([255, 255, 255]);
        // Nothing on the map is darker than the screen behind it, so dark
        // light stays one flat color instead of a speckle of near blacks.
        keep(BACKGROUND);
        let mut ramp = |c: Rgb, steps: &[f32]| {
            for k in steps {
                keep((c * *k).to_bytes());
            }
        };
        // Most of a map is a surface under the layer's light, so those ramps
        // are dense; plain surface colors and the cold of what is
        // remembered need only a couple of steps.
        ramp(floor.tint(light), &LIT);
        ramp(wall.tint(light), &LIT);
        ramp(light, &[0.6, 1.0, 1.6]);
        ramp(floor, &[0.45, 1.0]);
        ramp(wall, &[0.45, 1.0]);
        ramp(Rgb::from_bytes([52, 62, 84]), &[0.6, 1.0]);
        let indexed = colors
            .iter()
            .map(|&[r, g, b]| nearest_256(r, g, b))
            .collect();
        Self { colors, indexed }
    }

    /// Its colors, as truecolor bytes.
    pub fn colors(&self) -> &[[u8; 3]] {
        &self.colors
    }

    /// The index of the color nearest `c` as it shows (after the tone curve).
    pub fn nearest(&self, c: Rgb) -> usize {
        self.nearest_bytes(c.to_bytes().map(f32::from))
    }

    /// The index of the color for `c` at pixel `(x, y)`: pushed by the dither
    /// step there, then the nearest.
    pub fn dithered(&self, x: usize, y: usize, c: Rgb) -> usize {
        let step = f32::from(BAYER[y % 4][x % 4]);
        let push = (step + 0.5) / 16.0 - 0.5;
        self.nearest_bytes(
            c.to_bytes()
                .map(|v| f32::from(v) + push * 2.0 * DITHER_SPREAD),
        )
    }

    /// The nearest color to `[r, g, b]`, weighted the way eyes weigh the
    /// channels; ties go to the earlier color.
    fn nearest_bytes(&self, [r, g, b]: [f32; 3]) -> usize {
        let mut best = (f32::MAX, 0);
        for (i, &[cr, cg, cb]) in self.colors.iter().enumerate() {
            let (dr, dg, db) = (r - f32::from(cr), g - f32::from(cg), b - f32::from(cb));
            let d = WEIGHT[0] * dr * dr + WEIGHT[1] * dg * dg + WEIGHT[2] * db * db;
            if d < best.0 {
                best = (d, i);
            }
        }
        best.1
    }
}

/// A fixed scene in the colors of `depth`: a room of textured floor under a
/// warm light, a wall with a lit top across it, the player, a bug and a
/// bright glow. The gallery draws it for every depth, and the render bench
/// measures it; `t` moves the light a little.
#[allow(clippy::cast_precision_loss)]
pub fn sample(depth: u32, width: usize, height: usize, t: f32) -> Canvas {
    let style = layer_style(Layer::at_depth(depth));
    let shared = Palette::new(ColorMode::TrueColor);
    let accent = |c: Color| Rgb::from_bytes(to_rgb(c).unwrap_or(BACKGROUND));
    let (floor, wall, light) = (
        Rgb::from_bytes(style.floor),
        Rgb::from_bytes(style.wall),
        Rgb::from_bytes(style.light),
    );
    let mut canvas = Canvas::new(width, height);
    let (lx, ly) = (width as f32 * (0.35 + 0.02 * t.sin()), height as f32 * 0.6);
    let wall_top = height / 4;
    for y in 0..height {
        for x in 0..width {
            let (fx, fy) = (x as f32, y as f32);
            let d2 = (fx - lx).powi(2) + (2.0 * (fy - ly)).powi(2);
            let lit = light * (2.2 / (1.0 + d2 / 220.0)) + Rgb::new(0.08, 0.09, 0.12);
            let c = if y < wall_top {
                // Code-striped face, darker toward the top.
                let stripe = if (x / 2 + y).is_multiple_of(5) {
                    0.75
                } else {
                    1.0
                };
                wall.tint(lit) * (stripe * (0.5 + 0.5 * y as f32 / wall_top as f32))
            } else if y == wall_top {
                wall.tint(lit) * 1.6
            } else {
                // A tile grid and a little grain.
                let edge = x.is_multiple_of(4) || (y - wall_top).is_multiple_of(4);
                let grain = (((x * 31 + y * 17) % 7) as f32) / 40.0;
                floor.tint(lit) * (if edge { 0.7 } else { 0.95 + grain })
            };
            canvas.set(x, y, c);
        }
    }
    let mut dot = |cx: usize, cy: usize, c: Rgb| {
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            canvas.set(cx + dx, cy + dy, c);
        }
    };
    dot(
        width * 35 / 100,
        height * 60 / 100,
        accent(shared.player) * 1.3,
    );
    dot(
        width * 62 / 100,
        height * 55 / 100,
        accent(shared.bug) * 1.2,
    );
    dot(
        width * 80 / 100,
        height * 75 / 100,
        accent(shared.danger) * 1.2,
    );
    dot(width * 15 / 100, height * 80 / 100, accent(shared.item));
    dot(width * 85 / 100, height * 40 / 100, light * 4.0);
    canvas.bloom(1.1, 0.12, 3);
    canvas
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(canvas: &Canvas, grade: Grade<'_>) -> Buffer {
        let area = Rect::new(0, 0, u16::try_from(canvas.width()).unwrap(), 10);
        let mut buf = Buffer::empty(area);
        canvas.blit(area, &mut buf, grade);
        buf
    }

    #[test]
    fn a_cell_holds_two_pixels_top_in_front() {
        let mut c = Canvas::new(2, 2);
        c.set(0, 0, Rgb::new(1.0, 0.0, 0.0));
        c.set(0, 1, Rgb::new(0.0, 0.0, 1.0));
        c.set(1, 0, Rgb::new(0.0, 1.0, 0.0));
        c.set(1, 1, Rgb::new(0.0, 1.0, 0.0));
        let mut buf = Buffer::empty(Rect::new(3, 1, 2, 1));
        c.blit(Rect::new(3, 1, 2, 1), &mut buf, Grade::Full);
        let split = &buf[(3, 1)];
        assert_eq!(split.symbol(), "▀");
        assert_eq!(split.fg, Color::Rgb(255, 0, 0));
        assert_eq!(split.bg, Color::Rgb(0, 0, 255));
        // Two equal pixels need no glyph, only a background.
        let flat = &buf[(4, 1)];
        assert_eq!(flat.symbol(), " ");
        assert_eq!(flat.bg, Color::Rgb(0, 255, 0));
    }

    #[test]
    fn blit_stays_inside_the_area_and_the_buffer() {
        let mut c = Canvas::new(10, 10);
        c.fill(Rgb::new(1.0, 1.0, 1.0));
        let mut buf = Buffer::empty(Rect::new(0, 0, 4, 2));
        buf[(3, 1)].set_symbol("x");
        c.blit(Rect::new(1, 0, 2, 9), &mut buf, Grade::Full);
        assert_eq!(buf[(0, 0)].symbol(), " ");
        assert_eq!(buf[(0, 0)].bg, Color::Reset);
        assert_eq!(buf[(2, 1)].bg, Color::Rgb(255, 255, 255));
        assert_eq!(buf[(3, 1)].symbol(), "x");
        // Off the canvas, nothing changes either.
        Canvas::new(1, 1).blit(Rect::new(0, 0, 4, 2), &mut buf, Grade::Full);
        assert_eq!(buf[(2, 1)].bg, Color::Rgb(255, 255, 255));
    }

    #[test]
    fn the_tone_curve_keeps_full_colors_and_rolls_off_light() {
        assert_eq!(Rgb::from_bytes([255, 128, 0]).to_bytes()[0], 255);
        assert_eq!(Rgb::BLACK.to_bytes(), [0, 0, 0]);
        // Brighter light is never darker, and far past full is white.
        let mut last = 0;
        for i in 0..=40 {
            let v = Rgb::new(i as f32 / 10.0, 0.0, 0.0).to_bytes()[0];
            assert!(v >= last);
            last = v;
        }
        assert_eq!(Rgb::new(9.0, 9.0, 9.0).to_bytes(), [255, 255, 255]);
    }

    #[test]
    fn bloom_spreads_bright_light_and_leaves_dim_light_alone() {
        let mut c = Canvas::new(9, 9);
        c.fill(Rgb::new(0.2, 0.2, 0.2));
        let before = c.clone();
        c.bloom(1.0, 0.2, 2);
        assert_eq!(c, before, "nothing is over the threshold");
        c.set(4, 4, Rgb::new(3.0, 3.0, 3.0));
        c.bloom(1.0, 0.2, 2);
        let near = c.get(5, 4).luma();
        let far = c.get(6, 6).luma();
        assert!(near > far && far > 0.2, "{near} {far}");
        assert!((c.get(0, 0).luma() - 0.2).abs() < 1e-6, "out of reach");
        assert_eq!(
            c.get(4, 4),
            Rgb::new(3.0, 3.0, 3.0),
            "the source keeps its own light"
        );
    }

    #[test]
    fn every_depth_has_a_small_palette_with_the_shared_colors() {
        let player = to_rgb(Palette::new(ColorMode::TrueColor).player).unwrap();
        for depth in 1..=8 {
            let p = DepthPalette::for_depth(depth);
            assert!(
                (16..=48).contains(&p.colors().len()),
                "{depth}: {}",
                p.colors().len()
            );
            assert!(p.colors().contains(&player), "{depth}");
            assert_eq!(p.indexed.len(), p.colors.len());
        }
        assert_ne!(DepthPalette::for_depth(1), DepthPalette::for_depth(6));
    }

    #[test]
    fn a_palette_color_maps_to_itself_and_others_to_the_nearest() {
        let p = DepthPalette::for_depth(3);
        for (i, &c) in p.colors().iter().enumerate() {
            let back = p.colors()[p.nearest(Rgb::from_bytes(c))];
            assert_eq!(back, c, "color {i}");
        }
        let white = p.nearest(Rgb::new(0.97, 0.98, 1.0));
        assert_eq!(p.colors()[white], [255, 255, 255]);
    }

    #[test]
    fn dither_turns_a_gradient_into_steps_not_bands() {
        for depth in 1..=8 {
            let p = DepthPalette::for_depth(depth);
            let patch = |c: Rgb| {
                let mut seen = std::collections::BTreeSet::new();
                for y in 0..4 {
                    for x in 0..4 {
                        seen.insert(p.colors()[p.dithered(x, y, c)]);
                    }
                }
                seen
            };
            // A palette color stays flat under the dither: that is where
            // the bytes are saved.
            for &c in p.colors() {
                assert_eq!(
                    patch(Rgb::from_bytes(c)).into_iter().collect::<Vec<_>>(),
                    [c]
                );
            }
            // Between two close palette colors, a 4x4 patch mixes both
            // instead of snapping to one.
            let (a, b) = (p.colors()[0], p.colors()[1]);
            let near = p
                .colors()
                .iter()
                .copied()
                .filter(|&c| c != a)
                .min_by_key(|c| {
                    (0..3)
                        .map(|i| u32::from(c[i].abs_diff(a[i])).pow(2))
                        .sum::<u32>()
                });
            let near = near.unwrap_or(b);
            let mid = Rgb::from_bytes(a).mix(Rgb::from_bytes(near), 0.5);
            assert!(patch(mid).len() >= 2, "depth {depth}: {a:?} {near:?}");
        }
    }

    #[test]
    fn the_same_scene_draws_the_same_cells() {
        for depth in [1, 4, 8] {
            let p = DepthPalette::for_depth(depth);
            for grade in [Grade::Full, Grade::Palette(&p), Grade::Indexed(&p)] {
                let one = draw(&sample(depth, 40, 20, 0.5), grade);
                let two = draw(&sample(depth, 40, 20, 0.5), grade);
                assert_eq!(one, two);
            }
        }
    }

    #[test]
    fn the_palette_grade_uses_only_palette_colors() {
        let p = DepthPalette::for_depth(5);
        let buf = draw(&sample(5, 40, 20, 0.0), Grade::Palette(&p));
        let indexed = draw(&sample(5, 40, 20, 0.0), Grade::Indexed(&p));
        for (cell, ix) in buf.content.iter().zip(&indexed.content) {
            let mut pairs = vec![(cell.bg, ix.bg)];
            if cell.symbol() == "▀" && ix.symbol() == "▀" {
                pairs.push((cell.fg, ix.fg));
            }
            for (c, i) in pairs {
                if let Color::Rgb(r, g, b) = c {
                    let at = p.colors().iter().position(|&x| x == [r, g, b]).unwrap();
                    assert_eq!(i, Color::Indexed(p.indexed[at]));
                }
            }
        }
    }

    #[test]
    fn the_grade_follows_the_color_mode() {
        let p = DepthPalette::for_depth(2);
        assert!(matches!(
            Grade::for_mode(ColorMode::TrueColor, false, &p),
            Grade::Full
        ));
        assert!(matches!(
            Grade::for_mode(ColorMode::TrueColor, true, &p),
            Grade::Palette(_)
        ));
        assert!(matches!(
            Grade::for_mode(ColorMode::Ansi256, false, &p),
            Grade::Indexed(_)
        ));
    }
}
