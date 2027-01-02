//! The role skills' effects on the pixel board (feature `p8-skills`):
//! Rollback rewinds like tape, Query's ring runs through walls, Hot Reload
//! flies both sprites across, Retry's echo strikes again.
//!
//! Each works on pixel positions the view gives it and on how far along the
//! effect is, so a frame looks the same on every surface. Only Rollback's
//! tint touches the whole board; the view keeps it off over SSH.

use crate::floors::mix;
use crate::passes;
use crate::pixels::{Canvas, Rgb};

/// Frames of Rollback's rewind: half a second locally.
pub const REWIND_FRAMES: u64 = 15;
/// Frames of Query's ring crossing the board.
pub const SCAN_FRAMES: u64 = 16;
/// Frames of Hot Reload's swap.
pub const SWAP_FRAMES: u64 = 10;
/// Frames of Retry's second blow.
pub const ECHO_FRAMES: u64 = 8;

/// Rollback's tape cyan.
pub const CYAN: Rgb = Rgb::new(0.35, 0.9, 1.0);
/// Query's ring and outlines.
pub const TEAL: Rgb = Rgb::new(0.28, 0.95, 0.78);
/// Retry's sparks and echo.
pub const ORANGE: Rgb = Rgb::new(1.0, 0.62, 0.2);

/// A tile's top-left pixel; either part may be off the board (negative or
/// past its edge), where nothing is drawn.
pub type At = (isize, isize);

/// Mixes `color` into the pixel at `(x, y)` by `alpha`; off the board,
/// nothing.
#[allow(clippy::cast_sign_loss)]
fn put(canvas: &mut Canvas, (x, y): At, color: Rgb, alpha: f32) {
    if x >= 0 && y >= 0 {
        let (x, y) = (x as usize, y as usize);
        let old = canvas.get(x, y);
        canvas.set(x, y, old.mix(color, alpha));
    }
}

/// How far along `frame` of `frames` is, 0 to 1.
#[allow(clippy::cast_precision_loss)]
fn along(frame: u64, frames: u64) -> f32 {
    ((frame + 1) as f32 / frames as f32).min(1.0)
}

/// Rollback over the whole board: cyan like an old tape, scanlines and a few
/// torn rows, fading out by the end.
pub fn rewind_board(canvas: &mut Canvas, frame: u64, seed: u64) {
    let fade = 1.0 - along(frame, REWIND_FRAMES);
    passes::tint(canvas, CYAN, 0.55 * fade);
    if frame < REWIND_FRAMES / 2 {
        passes::glitch(canvas, seed, frame, 3);
        passes::scanlines(canvas, 0.2);
    }
}

/// `rows` (a sprite mask) drawn in `color` with its top left at `(x, y)` in
/// pixels, mixed in by `alpha`; `x` and `y` may be off the board.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub fn ghost(canvas: &mut Canvas, rows: &[&str], (x, y): (f32, f32), color: Rgb, alpha: f32) {
    for (r, row) in rows.iter().enumerate() {
        for (c, ch) in row.bytes().enumerate() {
            if ch == b'.' {
                continue;
            }
            let (px, py) = (x + c as f32, y + r as f32);
            if px < 0.0 || py < 0.0 {
                continue;
            }
            let shade = if ch == b'o' {
                Rgb::new(1.0, 1.0, 1.0)
            } else {
                color
            };
            let (px, py) = (px as usize, py as usize);
            let old = canvas.get(px, py);
            canvas.set(px, py, old.mix(shade, alpha));
        }
    }
}

/// A ring of `color` round `(cx, cy)` in pixels, `radius` out and about a
/// pixel and a half thick, mixed in by `alpha`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub fn ring(canvas: &mut Canvas, (cx, cy): (f32, f32), radius: f32, color: Rgb, alpha: f32) {
    if radius <= 0.0 {
        return;
    }
    let reach = radius + 2.0;
    let (x0, x1) = ((cx - reach).max(0.0) as usize, (cx + reach) as usize);
    let (y0, y1) = ((cy - reach).max(0.0) as usize, (cy + reach) as usize);
    for y in y0..=y1.min(canvas.height().saturating_sub(1)) {
        for x in x0..=x1.min(canvas.width().saturating_sub(1)) {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let d = (dx * dx + dy * dy).sqrt();
            if (d - radius).abs() < 0.8 {
                let old = canvas.get(x, y);
                canvas.set(x, y, old.mix(color, alpha));
            }
        }
    }
}

/// Rollback's trail on `frame`: the player's sprite `rows` sliding back
/// from `from` to `to` (top-left pixels) with fading ghosts behind it, then
/// a ring where it stops. `still` draws the ring alone.
#[allow(clippy::cast_precision_loss)]
pub fn rewind_trail(canvas: &mut Canvas, rows: &[&str], from: At, to: At, frame: u64, still: bool) {
    let n = rows.len() as f32;
    let center = (to.0 as f32 + n / 2.0, to.1 as f32 + n / 2.0);
    if still {
        ring(canvas, center, n, CYAN, 0.8);
        return;
    }
    let slide = REWIND_FRAMES * 2 / 3;
    let lerp = |t: f32| {
        (
            from.0 as f32 + (to.0 as f32 - from.0 as f32) * t,
            from.1 as f32 + (to.1 as f32 - from.1 as f32) * t,
        )
    };
    if frame < slide {
        let t = along(frame, slide);
        for k in 1..=3 {
            let behind = (t - 0.12 * k as f32).max(0.0);
            ghost(canvas, rows, lerp(behind), CYAN, 0.55 - 0.13 * k as f32);
        }
        ghost(canvas, rows, lerp(t), CYAN, 0.85);
    } else {
        let t = (frame - slide) as f32 / (REWIND_FRAMES - slide) as f32;
        ring(
            canvas,
            center,
            n * (0.8 + t * 1.2),
            CYAN,
            0.9 * (1.0 - t * 0.6),
        );
    }
}

/// Query's ring on `frame`, from `(cx, cy)` in pixels across a board whose
/// farthest corner is `reach` away: the ring itself, and, when `grid` (not
/// over SSH), a fainter ring inside it and a faint grid on every tile edge
/// (every `n` pixels) it has passed.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub fn scan(
    canvas: &mut Canvas,
    (cx, cy): (f32, f32),
    reach: f32,
    frame: u64,
    n: usize,
    grid: bool,
) {
    let t = along(frame, SCAN_FRAMES);
    let radius = reach * t;
    if grid && n > 0 {
        let fade = 0.12 * (1.0 - t * 0.5);
        for y in 0..canvas.height() {
            for x in 0..canvas.width() {
                if x % n != 0 && y % n != 0 {
                    continue;
                }
                let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                if dx * dx + dy * dy < radius * radius {
                    let old = canvas.get(x, y);
                    canvas.set(x, y, old.mix(TEAL, fade));
                }
            }
        }
    }
    ring(canvas, (cx, cy), radius, TEAL, 0.9);
    if grid {
        ring(canvas, (cx, cy), (radius - 1.5).max(0.0), TEAL, 0.4);
    }
}

/// How bright a bug's outline is while Query's ring passes: brightest as
/// the ring crosses it, `dist` pixels from where the ring started, then
/// settling; before the ring reaches it, nothing.
#[allow(clippy::cast_precision_loss)]
pub fn scan_outline(dist: f32, reach: f32, frame: Option<u64>) -> f32 {
    let Some(frame) = frame else {
        return 0.7;
    };
    let radius = reach * along(frame, SCAN_FRAMES);
    if dist > radius {
        0.0
    } else {
        0.7 + 0.3 * (1.0 - ((radius - dist) / 6.0).min(1.0))
    }
}

/// Hot Reload on `frame`: each pixel of the two sprites flies from its old
/// place to its new one on a curve, the player's over, the bug's under; the
/// tiles they land on fill in as they arrive; at the end both flash cyan.
/// `a` and `b` are the two tiles' top-left pixels; `a_rows` was at `a` and
/// goes to `b`, `b_rows` the other way. `still` draws the flash alone.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::too_many_arguments
)]
pub fn swap(
    canvas: &mut Canvas,
    (a, a_rows, a_color): (At, &[&str], Rgb),
    (b, b_rows, b_color): (At, &[&str], Rgb),
    frame: u64,
    seed: u64,
    still: bool,
) {
    let n = a_rows.len().cast_signed();
    let flash = |canvas: &mut Canvas, at: At, alpha: f32| {
        // The outline sits a pixel outside the tile.
        for i in -1..=n {
            for p in [
                (at.0 + i, at.1 - 1),
                (at.0 + i, at.1 + n),
                (at.0 - 1, at.1 + i),
                (at.0 + n, at.1 + i),
            ] {
                put(canvas, p, CYAN, alpha);
            }
        }
    };
    if still {
        flash(canvas, a, 0.8);
        flash(canvas, b, 0.8);
        return;
    }
    let fly = SWAP_FRAMES * 7 / 10;
    if frame >= fly {
        let t = (frame - fly) as f32 / (SWAP_FRAMES - fly) as f32;
        flash(canvas, a, 0.9 * (1.0 - t));
        flash(canvas, b, 0.9 * (1.0 - t));
        return;
    }
    let t = along(frame, fly);
    // The landing tiles fill in as the pixels arrive.
    for at in [a, b] {
        for y in at.1..at.1 + n {
            for x in at.0..at.0 + n {
                put(canvas, (x, y), Rgb::BLACK, 0.75 * (1.0 - t * t));
            }
        }
    }
    let lift = (n * 3) as f32;
    let mut fly_one = |rows: &[&str], from: At, to: At, color: Rgb, up: f32, salt: u64| {
        for (r, row) in rows.iter().enumerate() {
            for (c, ch) in row.bytes().enumerate() {
                if ch == b'.' {
                    continue;
                }
                // Each pixel leaves a little after the last.
                let lag = (mix(seed ^ salt ^ ((r * 8 + c) as u64)) % 100) as f32 / 400.0;
                let s = ((t - lag) / (1.0 - 0.25)).clamp(0.0, 1.0);
                let x = from.0 as f32 + c as f32 + (to.0 as f32 - from.0 as f32) * s;
                let y = from.1 as f32 + r as f32 + (to.1 as f32 - from.1 as f32) * s
                    - up * lift * 4.0 * s * (1.0 - s);
                let shade = if ch == b'o' {
                    Rgb::new(1.0, 1.0, 1.0)
                } else {
                    color
                };
                passes::sparks(canvas, [(x, y, shade * 1.1, 1.0)]);
            }
        }
    };
    fly_one(a_rows, a, b, a_color, 1.0, 0xA);
    fly_one(b_rows, b, a, b_color, -0.6, 0xB);
}

/// A pixel font for Retry's "x2": 3 wide, 5 tall.
const X2: [[&str; 5]; 2] = [
    ["...", "x.x", ".x.", "x.x", "..."],
    ["xx.", "..x", ".x.", "x..", "xxx"],
];

/// Retry's second blow on `frame`: an orange echo of the player's sprite
/// `rows` lunging from `me` toward `target` (top-left pixels), a burst of
/// sparks on the target and "x2" in pixels above it.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn echo(canvas: &mut Canvas, rows: &[&str], me: At, target: At, frame: u64) {
    let n = rows.len() as f32;
    let (dx, dy) = (
        (target.0 as f32 - me.0 as f32).signum(),
        (target.1 as f32 - me.1 as f32).signum(),
    );
    if (1..6).contains(&frame) {
        let reach = (frame as f32 / 5.0) * n * 0.6;
        let at = (me.0 as f32 + dx * reach, me.1 as f32 + dy * reach);
        ghost(canvas, rows, at, ORANGE, 0.55);
    }
    let center = (target.0 as f32 + n / 2.0, target.1 as f32 + n / 2.0);
    if (2..7).contains(&frame) {
        let r = n * 0.6 + (frame - 2) as f32 * 1.2;
        let points = (0..8u32).map(|k| {
            // Eight directions without angles: the corners and the sides.
            let (ux, uy) = [
                (1.0, 0.0),
                (0.7, 0.7),
                (0.0, 1.0),
                (-0.7, 0.7),
                (-1.0, 0.0),
                (-0.7, -0.7),
                (0.0, -1.0),
                (0.7, -0.7),
            ][k as usize];
            (center.0 + ux * r, center.1 + uy * r, ORANGE * 1.2, 1.0)
        });
        passes::sparks(canvas, points);
    }
    if frame >= 2 {
        let top = target.1 as f32 - 7.0;
        let left = center.0 - 3.5;
        for (g, glyph) in X2.iter().enumerate() {
            for (r, row) in glyph.iter().enumerate() {
                for (c, ch) in row.bytes().enumerate() {
                    if ch == b'x' {
                        let x = left + (g * 4 + c) as f32;
                        passes::sparks(canvas, [(x, top + r as f32, ORANGE * 1.2, 1.0)]);
                    }
                }
            }
        }
    }
}

/// Retry, armed: two sparks circling the player's tile (top-left `at`, `n`
/// pixels a side), a step further round each `phase`.
pub fn armed(canvas: &mut Canvas, at: At, n: usize, phase: u64) {
    // The ring of pixels just outside the tile, clockwise from the top left.
    let side = n.cast_signed() + 2;
    let around = 4 * (side - 1);
    let spot = |i: isize| {
        let i = i.rem_euclid(around);
        let (x, y) = if i < side - 1 {
            (i, 0)
        } else if i < 2 * (side - 1) {
            (side - 1, i - (side - 1))
        } else if i < 3 * (side - 1) {
            (side - 1 - (i - 2 * (side - 1)), side - 1)
        } else {
            (0, side - 1 - (i - 3 * (side - 1)))
        };
        (at.0 - 1 + x, at.1 - 1 + y)
    };
    let step = isize::try_from(phase % 64).unwrap_or(0) * 2;
    for k in [0, around / 2] {
        // Each spark with a tail of two fading pixels behind it.
        for (back, alpha) in [(0, 0.95), (1, 0.6), (2, 0.3)] {
            put(canvas, spot(step + k - back), ORANGE * 1.2, alpha);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: [&str; 4] = [".##.", ".oo.", "####", ".#.#"];

    fn board() -> Canvas {
        let mut c = Canvas::new(48, 32);
        for y in 0..32 {
            for x in 0..48 {
                let v = 0.1 + 0.2 * ((x / 4 + y / 4) % 2) as f32;
                c.set(x, y, Rgb::new(v, v * 0.9, v * 0.7));
            }
        }
        c
    }

    fn changed(a: &Canvas) -> usize {
        let b = board();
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
    fn rollback_tints_the_board_then_lets_go() {
        let mut first = board();
        rewind_board(&mut first, 0, 3);
        let p = first.get(10, 10);
        assert!(p.b > p.r, "cyan: {p:?}");
        let mut last = board();
        rewind_board(&mut last, REWIND_FRAMES - 1, 3);
        assert_eq!(changed(&last), 0, "the tint is gone by the end");
    }

    #[test]
    fn rollback_slides_back_then_rings() {
        let (from, to) = ((32, 12), (8, 12));
        let mut early = board();
        rewind_trail(&mut early, &ME, from, to, 0, false);
        assert!(
            early.get(33, 12) != board().get(33, 12),
            "ghosts near where it was"
        );
        let mut late = board();
        rewind_trail(&mut late, &ME, from, to, REWIND_FRAMES - 2, false);
        assert_eq!(late.get(33, 12), board().get(33, 12), "gone from there");
        assert!(changed(&late) > 0, "a ring where it stopped");
        let mut still = board();
        rewind_trail(&mut still, &ME, from, to, 0, true);
        assert_eq!(
            still.get(33, 12),
            board().get(33, 12),
            "still: the ring alone"
        );
        assert!(changed(&still) > 0);
    }

    #[test]
    fn the_ring_grows_and_outlines_light_as_it_passes() {
        let mut a = board();
        scan(&mut a, (24.0, 16.0), 40.0, 2, 4, true);
        let mut b = board();
        scan(&mut b, (24.0, 16.0), 40.0, 10, 4, true);
        assert!(changed(&b) > changed(&a), "a bigger ring touches more");
        let mut ring_only = board();
        scan(&mut ring_only, (24.0, 16.0), 40.0, 10, 4, false);
        assert!(changed(&ring_only) < changed(&b), "no grid over SSH");
        assert_eq!(scan_outline(30.0, 40.0, Some(0)), 0.0, "not reached yet");
        assert!(scan_outline(30.0, 40.0, Some(12)) > 0.7, "lit as it passes");
        assert!(
            (scan_outline(30.0, 40.0, None) - 0.7).abs() < 1e-6,
            "then steady"
        );
    }

    #[test]
    fn hot_reload_flies_both_ways_then_flashes() {
        let a = ((8, 8), &ME[..], Rgb::new(1.0, 0.8, 0.4));
        let bug = [".##.", "#..#", "#..#", ".##."];
        let b = ((28, 8), &bug[..], Rgb::new(1.0, 0.4, 0.8));
        let mut mid = board();
        swap(&mut mid, a, b, 3, 5, false);
        let between = (12..28).any(|x| (0..16).any(|y| mid.get(x, y) != board().get(x, y)));
        assert!(between, "pixels in flight between the tiles");
        let mut end = board();
        swap(&mut end, a, b, SWAP_FRAMES - 2, 5, false);
        assert!(end.get(7, 7) != board().get(7, 7), "a flash round the tile");
        let (mut x, mut y) = (board(), board());
        swap(&mut x, a, b, 3, 5, false);
        swap(&mut y, a, b, 3, 5, false);
        assert_eq!(x, y, "the same frame twice");
    }

    #[test]
    fn retry_echoes_and_shows_x2() {
        let mut c = board();
        echo(&mut c, &ME, (8, 12), (12, 12), 3);
        assert!(changed(&c) > 10);
        let above = (9..18).any(|x| (5..10).any(|y| c.get(x, y) != board().get(x, y)));
        assert!(above, "x2 above the target");
        let (mut a, mut b) = (board(), board());
        armed(&mut a, (8, 8), 4, 0);
        armed(&mut b, (8, 8), 4, 1);
        assert_eq!(changed(&a), 6, "two sparks, each with a tail");
        assert_ne!(a, b, "they go round");
    }
}
