//! Board-wide passes for the close-up's big moments (phase 8): a death, a
//! win, a skill. Each takes the board as drawn and rewrites it in place.
//!
//! A pass reads no clock and no game stream: it takes how far along it is
//! (`t`, 0 to 1, or a frame number) and a seed from the cosmetic stream, so
//! the same frame gives the same pixels on every surface (decision 0004).
//! Most passes touch every pixel, which costs far more than an SSH frame may
//! (decision 0008); [`Pass::allowed`] says where each may run, and the
//! effects that use them take their lighter or still form elsewhere.

use crate::floors::mix;
use crate::fx::Motion;
use crate::pixels::{Canvas, Rgb};

/// How much of the board a pass changes, which decides where it may run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// A few pixels here and there: cheap enough for SSH.
    Sparse,
    /// Most of the board: locally and in the browser only.
    Board,
}

/// Each pass, for the bench and for effects that ask where it may run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    /// [`tint`]: every pixel toward one color, keeping its brightness.
    Tint,
    /// [`glitch`]: bands of rows slipping sideways.
    Glitch,
    /// [`split`]: red and blue pulled apart.
    Split,
    /// [`fall`]: bright pixels falling into a pile.
    Fall,
    /// [`sparks`]: a few points of light.
    Sparks,
    /// [`wave`]: a front sweeping up the board, recoloring what it passed.
    Wave,
    /// [`edge`]: a glow round the board's edge.
    Edge,
    /// [`scanlines`]: every other row of pixels dimmed.
    Scanlines,
}

impl Pass {
    /// Every pass.
    pub const ALL: [Self; 8] = [
        Self::Tint,
        Self::Glitch,
        Self::Split,
        Self::Fall,
        Self::Sparks,
        Self::Wave,
        Self::Edge,
        Self::Scanlines,
    ];

    /// How much of the board the pass changes.
    pub const fn reach(self) -> Reach {
        match self {
            Self::Sparks => Reach::Sparse,
            _ => Reach::Board,
        }
    }

    /// Whether the pass may run: never under still motion (effects show
    /// their still form instead), and over SSH only when it is sparse.
    pub const fn allowed(self, motion: Motion, ssh: bool) -> bool {
        match motion {
            Motion::Still => false,
            Motion::Full => !ssh || matches!(self.reach(), Reach::Sparse),
        }
    }

    /// A name for the bench's table.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Tint => "tint",
            Self::Glitch => "glitch",
            Self::Split => "color split",
            Self::Fall => "fall",
            Self::Sparks => "sparks",
            Self::Wave => "wave",
            Self::Edge => "edge glow",
            Self::Scanlines => "scanlines",
        }
    }

    /// The pass halfway through, as the bench measures it.
    #[allow(clippy::cast_precision_loss)]
    pub fn sample(self, canvas: &mut Canvas, seed: u64) {
        match self {
            Self::Tint => tint(canvas, Rgb::new(0.3, 0.9, 1.0), 0.6),
            Self::Glitch => glitch(canvas, seed, 3, 6),
            Self::Split => split(canvas, 2),
            Self::Fall => fall(canvas, 0.5, seed, 0.08),
            Self::Sparks => {
                let (w, h) = (canvas.width() as f32, canvas.height() as f32);
                let points = (0..24u64).map(|i| {
                    let x = unit(mix(seed ^ i)) * w;
                    let y = unit(mix(seed ^ i ^ 0xABCD)) * h;
                    (x, y, Rgb::new(1.0, 0.9, 0.6), 0.8)
                });
                sparks(canvas, points);
            }
            Self::Wave => wave(canvas, 0.5, Rgb::new(0.35, 0.95, 0.55), seed),
            Self::Edge => edge(canvas, Rgb::new(0.9, 0.35, 0.9), 0.6, 6),
            Self::Scanlines => scanlines(canvas, 0.2),
        }
    }
}

/// A number from 0 to 1, from `h`.
#[allow(clippy::cast_precision_loss)]
fn unit(h: u64) -> f32 {
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// `c` recolored as `color` at the same brightness.
fn recolor(c: Rgb, color: Rgb) -> Rgb {
    color * (c.luma() / color.luma().max(1e-3))
}

/// Every pixel moved `amount` of the way (0 to 1) toward `color` at its own
/// brightness: the board desaturated into one hue.
pub fn tint(canvas: &mut Canvas, color: Rgb, amount: f32) {
    for y in 0..canvas.height() {
        for x in 0..canvas.width() {
            let c = canvas.get(x, y);
            canvas.set(x, y, c.mix(recolor(c, color), amount));
        }
    }
}

/// Pixel rows `from..to` moved `dx` pixels sideways; what comes in at the
/// edge repeats the edge pixel.
#[allow(clippy::cast_possible_wrap, clippy::cast_sign_loss)]
pub fn shift_rows(canvas: &mut Canvas, from: usize, to: usize, dx: i32) {
    let w = canvas.width();
    if w == 0 || dx == 0 {
        return;
    }
    for y in from..to.min(canvas.height()) {
        let row: Vec<Rgb> = (0..w).map(|x| canvas.get(x, y)).collect();
        for x in 0..w {
            let src = (x as i64 - i64::from(dx)).clamp(0, w as i64 - 1) as usize;
            canvas.set(x, y, row[src]);
        }
    }
}

/// Bands of one to four pixel rows slipping sideways by up to `most` pixels,
/// about a third of them on `frame`; the bands change every frame, the same
/// for the same seed.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub fn glitch(canvas: &mut Canvas, seed: u64, frame: u64, most: i32) {
    let mut y = 0;
    let mut band = 0u64;
    while y < canvas.height() {
        let h = mix(seed ^ frame.wrapping_mul(0x9E37_79B9) ^ band.rotate_left(21));
        let tall = 1 + (h % 4) as usize;
        if most > 0 && (h >> 8).is_multiple_of(3) {
            let span = 2 * most as u64 + 1;
            let dx = ((h >> 16) % span) as i32 - most;
            shift_rows(canvas, y, y + tall, dx);
        }
        y += tall;
        band += 1;
    }
}

/// Red taken from `dx` pixels to the right and blue from `dx` to the left:
/// the color channels pulled apart.
pub fn split(canvas: &mut Canvas, dx: usize) {
    let w = canvas.width();
    if dx == 0 || w == 0 {
        return;
    }
    for y in 0..canvas.height() {
        let row: Vec<Rgb> = (0..w).map(|x| canvas.get(x, y)).collect();
        for x in 0..w {
            let r = row[(x + dx).min(w - 1)].r;
            let b = row[x.saturating_sub(dx)].b;
            canvas.set(x, y, Rgb::new(r, row[x].g, b));
        }
    }
}

/// The board coming apart, `t` of the way (0 to 1): pixels brighter than
/// `bright` fall, each column at its own speed and one in five lost, and
/// pile up at the bottom; the rest goes dark. At 0 nothing has moved; by 1
/// every falling pixel lies in the pile.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn fall(canvas: &mut Canvas, t: f32, seed: u64, bright: f32) {
    let (w, h) = (canvas.width(), canvas.height());
    if t <= 0.0 || h == 0 {
        return;
    }
    let t = t.min(1.0);
    let dark = Rgb::new(0.02, 0.02, 0.028);
    for x in 0..w {
        let column: Vec<Rgb> = (0..h).map(|y| canvas.get(x, y)).collect();
        // Each column falls at its own pace: up to twice the board by the
        // end, so everything reaches the pile.
        let speed = 1.0 + unit(mix(seed ^ (x as u64 / 2))) * 1.0;
        let drop = t * t * speed * h as f32 * 2.0;
        for y in 0..h {
            canvas.set(x, y, dark);
        }
        // From the bottom up, so the lowest lands first and the rest stack.
        let mut top = h;
        for y in (0..h).rev() {
            let c = column[y];
            let lost = mix(seed ^ ((x as u64) << 20) ^ y as u64).is_multiple_of(5);
            if c.luma() <= bright || lost {
                continue;
            }
            if top == 0 {
                break;
            }
            let to = ((y as f32 + drop) as usize).min(top - 1);
            canvas.set(x, to, c * (1.0 - 0.25 * t));
            top = to;
        }
    }
}

/// Points of light at `(x, y)` in pixels, each mixed in by its `alpha`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn sparks(canvas: &mut Canvas, points: impl IntoIterator<Item = (f32, f32, Rgb, f32)>) {
    for (x, y, color, alpha) in points {
        if x < 0.0 || y < 0.0 {
            continue;
        }
        let (x, y) = (x as usize, y as usize);
        let c = canvas.get(x, y);
        canvas.set(x, y, c.mix(color, alpha.clamp(0.0, 1.0)));
    }
}

/// A front sweeping up the board, `t` of the way (0 at the bottom edge, 1
/// past the top): below it every pixel is recolored as `color`, the front
/// itself is a bright line that rises and falls gently across the board, and
/// a glow spreads a few pixels ahead of it.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub fn wave(canvas: &mut Canvas, t: f32, color: Rgb, seed: u64) {
    let (w, h) = (canvas.width(), canvas.height());
    if t <= 0.0 {
        return;
    }
    let bright = color.mix(Rgb::new(1.0, 1.0, 1.0), 0.6) * 1.1;
    let shift = (seed % 97) as i64;
    for x in 0..w {
        // A triangle ripple three pixels high, no sines (decision 0004).
        let period = 23;
        let p = (x as i64 + shift).rem_euclid(period) as f32 / period as f32;
        let ripple = (4.0 * (p - 0.5).abs() - 1.0) * 3.0;
        let front = (h as f32 + 6.0) * (1.0 - t) + ripple;
        for y in 0..h {
            let d = y as f32 - front;
            let c = canvas.get(x, y);
            let out = if d > 1.0 {
                c.mix(recolor(c, color), 0.9)
            } else if d > -1.0 {
                bright
            } else if d > -6.0 {
                c.mix(color, 0.25 * (1.0 + d / 6.0))
            } else {
                continue;
            };
            canvas.set(x, y, out);
        }
    }
}

/// A glow of `color` round the board's edge, `width` pixels deep, strongest
/// at the rim: `amount` 0 leaves the board as it was.
#[allow(clippy::cast_precision_loss)]
pub fn edge(canvas: &mut Canvas, color: Rgb, amount: f32, width: usize) {
    let (w, h) = (canvas.width(), canvas.height());
    if amount <= 0.0 || width == 0 {
        return;
    }
    for y in 0..h {
        for x in 0..w {
            let e = x.min(y).min(w - 1 - x).min(h - 1 - y);
            if e >= width {
                continue;
            }
            let k = amount * (1.0 - e as f32 / width as f32);
            let c = canvas.get(x, y);
            canvas.set(x, y, c.mix(color, k * 0.8));
        }
    }
}

/// Every other row of pixels dimmed by `dim` (0 to 1), like an old screen.
pub fn scanlines(canvas: &mut Canvas, dim: f32) {
    for y in (0..canvas.height()).step_by(2) {
        for x in 0..canvas.width() {
            let c = canvas.get(x, y);
            canvas.set(x, y, c * (1.0 - dim));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A board with a lit stripe, a dark floor and a bright spot, a little
    /// brighter to the right.
    #[allow(clippy::cast_precision_loss)]
    fn board() -> Canvas {
        let mut c = Canvas::new(32, 20);
        for y in 0..20 {
            for x in 0..32 {
                let lit = if (8..12).contains(&y) { 0.7 } else { 0.03 };
                let v = lit * (0.6 + 0.4 * x as f32 / 32.0);
                c.set(x, y, Rgb::new(v, v * 0.8, v * 0.6));
            }
        }
        c.set(5, 3, Rgb::new(1.0, 0.9, 0.4));
        c
    }

    fn differs(a: &Canvas, b: &Canvas) -> usize {
        let mut n = 0;
        for y in 0..a.height() {
            for x in 0..a.width() {
                if a.get(x, y) != b.get(x, y) {
                    n += 1;
                }
            }
        }
        n
    }

    #[test]
    fn the_same_input_gives_the_same_pixels() {
        for pass in Pass::ALL {
            let (mut a, mut b) = (board(), board());
            pass.sample(&mut a, 7);
            pass.sample(&mut b, 7);
            assert_eq!(a, b, "{}", pass.name());
            assert!(
                differs(&a, &board()) > 0,
                "{} changes something",
                pass.name()
            );
        }
    }

    #[test]
    fn still_motion_runs_no_pass_and_ssh_only_sparse_ones() {
        for pass in Pass::ALL {
            assert!(!pass.allowed(Motion::Still, false), "{}", pass.name());
            assert!(!pass.allowed(Motion::Still, true), "{}", pass.name());
            assert!(pass.allowed(Motion::Full, false), "{}", pass.name());
            assert_eq!(
                pass.allowed(Motion::Full, true),
                pass.reach() == Reach::Sparse,
                "{}",
                pass.name()
            );
        }
    }

    #[test]
    fn a_tint_keeps_brightness() {
        let mut c = board();
        tint(&mut c, Rgb::new(0.2, 0.9, 1.0), 1.0);
        let (was, now) = (board().get(3, 9).luma(), c.get(3, 9).luma());
        assert!((was - now).abs() < 1e-3, "{was} vs {now}");
        assert!(c.get(3, 9).b > c.get(3, 9).r, "toward the tint's hue");
    }

    #[test]
    fn shifted_rows_move_and_others_stay() {
        let mut c = board();
        shift_rows(&mut c, 3, 4, 2);
        assert_eq!(c.get(7, 3), board().get(5, 3), "the spot moved two right");
        assert_eq!(c.get(0, 3), board().get(0, 3), "the edge repeats");
        assert_eq!(c.get(5, 2), board().get(5, 2), "other rows stay");
    }

    #[test]
    fn a_glitch_changes_with_the_frame() {
        let (mut a, mut b) = (board(), board());
        glitch(&mut a, 3, 0, 6);
        glitch(&mut b, 3, 1, 6);
        assert_ne!(a, b);
        let mut still = board();
        glitch(&mut still, 3, 0, 0);
        assert_eq!(still, board(), "no reach, no change");
    }

    #[test]
    fn a_split_pulls_red_and_blue_apart() {
        let mut c = board();
        split(&mut c, 2);
        assert!(c.get(3, 3).r > 0.9, "red from the spot, two to the right");
        assert!(c.get(7, 3).b > 0.3, "blue from the spot, two to the left");
    }

    #[test]
    fn falling_pixels_end_in_a_pile() {
        let mut none = board();
        fall(&mut none, 0.0, 1, 0.1);
        assert_eq!(none, board(), "nothing moves at the start");
        let mut c = board();
        fall(&mut c, 1.0, 1, 0.1);
        let lit =
            |c: &Canvas, y: usize| (0..c.width()).filter(|&x| c.get(x, y).luma() > 0.1).count();
        let top: usize = (0..10).map(|y| lit(&c, y)).sum();
        let bottom: usize = (14..20).map(|y| lit(&c, y)).sum();
        assert_eq!(top, 0, "nothing bright left up top");
        assert!(bottom > 60, "the stripe lies at the bottom: {bottom}");
    }

    #[test]
    fn sparks_touch_only_their_pixels() {
        let mut c = board();
        sparks(
            &mut c,
            [
                (4.5, 2.2, Rgb::new(1.0, 1.0, 1.0), 1.0),
                (-1.0, 0.0, Rgb::BLACK, 1.0),
            ],
        );
        assert_eq!(differs(&c, &board()), 1);
        assert_eq!(c.get(4, 2), Rgb::new(1.0, 1.0, 1.0));
    }

    #[test]
    fn a_wave_recolors_what_it_passed() {
        let mut none = board();
        wave(&mut none, 0.0, Rgb::new(0.3, 1.0, 0.5), 1);
        assert_eq!(none, board());
        let mut all = board();
        wave(&mut all, 1.0, Rgb::new(0.3, 1.0, 0.5), 1);
        let c = all.get(10, 9);
        assert!(c.g > c.r && c.g > c.b, "green below the front: {c:?}");
        let mut half = board();
        wave(&mut half, 0.4, Rgb::new(0.3, 1.0, 0.5), 1);
        assert_eq!(
            half.get(10, 0),
            board().get(10, 0),
            "the top is not reached yet"
        );
    }

    #[test]
    fn an_edge_glow_leaves_the_middle() {
        let mut c = board();
        edge(&mut c, Rgb::new(1.0, 0.0, 1.0), 1.0, 4);
        assert_eq!(c.get(16, 10), board().get(16, 10));
        assert_ne!(c.get(0, 10), board().get(0, 10));
    }

    #[test]
    fn scanlines_dim_every_other_row() {
        let mut c = board();
        scanlines(&mut c, 0.5);
        assert!(c.get(3, 8).luma() < board().get(3, 8).luma());
        assert_eq!(c.get(3, 9), board().get(3, 9));
    }
}
