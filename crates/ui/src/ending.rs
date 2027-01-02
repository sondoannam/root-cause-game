//! How a run ends on the pixel board (phase 8): a death as a kernel panic,
//! a win as a green build.
//!
//! Each stage is a few of the board-wide passes in [`crate::passes`], picked
//! by the frame the effect is on, so a frame looks the same on every surface
//! and in every test.

use crate::floors::mix;
use crate::fx::{BUILD_FRAMES, PANIC_BREAK};
use crate::passes;
use crate::pixels::{Canvas, Rgb};

/// Where the panic is on a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    /// The board stops and its colors split, a little more each frame.
    Freeze,
    /// Rows slip sideways and memory garbage flickers over the board.
    Glitch,
    /// The board falls apart, this far along (0 to 1).
    Fall(f32),
    /// The panic screen types its stack trace, this far along (0 to 1).
    Typing(f32),
}

/// The first frame of the glitch.
const GLITCH_FROM: u64 = 5;
/// The first frame of the fall.
const FALL_FROM: u64 = 13;

/// The stage of the panic on `frame`.
#[allow(clippy::cast_precision_loss)]
pub fn stage(frame: u64) -> Stage {
    if frame < GLITCH_FROM {
        Stage::Freeze
    } else if frame < FALL_FROM {
        Stage::Glitch
    } else if frame < PANIC_BREAK {
        Stage::Fall((frame - FALL_FROM + 1) as f32 / (PANIC_BREAK - FALL_FROM) as f32)
    } else {
        let left = crate::fx::PANIC_FRAMES - PANIC_BREAK;
        Stage::Typing(((frame - PANIC_BREAK + 1) as f32 / left as f32).min(1.0))
    }
}

/// The panic's red, which the board turns toward.
const RED: Rgb = Rgb::new(1.0, 0.28, 0.26);

/// The board on `frame` of a panic seeded `seed`. Nothing changes once the
/// panic screen types.
#[allow(clippy::cast_possible_truncation)]
pub fn paint_panic(canvas: &mut Canvas, frame: u64, seed: u64) {
    match stage(frame) {
        Stage::Freeze => {
            passes::tint(canvas, RED, 0.3 + 0.08 * frame as f32);
            passes::split(canvas, 1 + frame as usize / 3);
        }
        Stage::Glitch => {
            passes::tint(canvas, RED, 0.4);
            passes::glitch(canvas, seed, frame, 9);
            passes::split(canvas, 2);
        }
        Stage::Fall(t) => {
            passes::tint(canvas, RED, 0.45);
            passes::fall(canvas, t, seed, 0.06);
        }
        Stage::Typing(_) => {}
    }
}

/// What the panic prints over the board while it glitches: memory garbage.
const GARBAGE: [&str; 8] = [
    "0xDEADBEEF",
    "SIGSEGV",
    "0x7ffe3a10",
    "core dumped",
    "0000",
    "FFFF",
    "0xBAD",
    "segfault",
];

/// The garbage on `frame` of a panic seeded `seed`, on a board of `cols` by
/// `rows` cells: each word with its column and row, and whether it is the
/// bright kind. None outside the glitch; a new scatter every frame.
#[allow(clippy::cast_possible_truncation)]
pub fn garbage(frame: u64, seed: u64, cols: u16, rows: u16) -> Vec<(u16, u16, &'static str, bool)> {
    if stage(frame) != Stage::Glitch || cols < 12 || rows == 0 {
        return Vec::new();
    }
    // About one word for every 60 cells of board.
    let count = (u64::from(cols) * u64::from(rows) / 60).clamp(3, 24);
    let mut words: Vec<(u16, u16, &'static str, bool)> = Vec::new();
    for i in 0..count {
        let h = mix(seed ^ frame.wrapping_mul(0x9E37_79B9) ^ i.rotate_left(13));
        let word = GARBAGE[(h % GARBAGE.len() as u64) as usize];
        let room = u64::from(cols) - word.len() as u64;
        let x = ((h >> 8) % room.max(1)) as u16;
        let y = ((h >> 24) % u64::from(rows)) as u16;
        let end = x + word.len() as u16;
        // A word that would run into another on its row is left out.
        let clash = words
            .iter()
            .any(|&(ox, oy, w, _)| oy == y && x <= ox + w.len() as u16 && ox <= end);
        if !clash {
            words.push((x, y, word, (h >> 40).is_multiple_of(3)));
        }
    }
    words
}

/// Where the green build is on a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Build {
    /// The Root Cause rises apart in pixels, this far along (0 to 1).
    Rise(f32),
    /// A green wave sweeps the floor from the bottom, this far along.
    Sweep(f32),
    /// The floor is green; the pipeline ticks and checks fall, this many
    /// frames in.
    Pipeline(u64),
}

/// The first frame of the sweep.
const SWEEP_FROM: u64 = 12;
/// The first frame of the pipeline.
const PIPELINE_FROM: u64 = 36;

/// The stage of the build on `frame`.
#[allow(clippy::cast_precision_loss)]
pub fn build_stage(frame: u64) -> Build {
    if frame < SWEEP_FROM {
        Build::Rise((frame + 1) as f32 / SWEEP_FROM as f32)
    } else if frame < PIPELINE_FROM {
        Build::Sweep((frame - SWEEP_FROM + 1) as f32 / (PIPELINE_FROM - SWEEP_FROM) as f32)
    } else {
        Build::Pipeline(frame - PIPELINE_FROM)
    }
}

/// A number from 0 to 1, from `h`.
#[allow(clippy::cast_precision_loss)]
fn unit_of(h: u64) -> f32 {
    (h & 0xFFFF) as f32 / 65_536.0
}

/// The build's green.
pub const GREEN: Rgb = Rgb::new(0.3, 0.95, 0.5);

/// The board on `frame` of a build seeded `seed`, the Root Cause's middle
/// at pixel `center` if it is on the board. `still` is the still form: the
/// floor green, nothing moving.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn paint_build(
    canvas: &mut Canvas,
    frame: u64,
    seed: u64,
    center: Option<(usize, usize)>,
    still: bool,
) {
    if still {
        passes::tint(canvas, GREEN, 0.85);
        return;
    }
    match build_stage(frame) {
        Build::Rise(t) => {
            if let Some((cx, cy)) = center {
                let body = Rgb::from_bytes(crate::sprites::ROOT_CAUSE_BODY);
                let points = (0..48u64).map(|i| {
                    let h = mix(seed ^ i.wrapping_mul(0x9E37_79B9));
                    let dx = (h % 9) as f32 - 4.0;
                    let dy = ((h >> 8) % 9) as f32 - 4.0;
                    let speed = 4.0 + ((h >> 16) % 8) as f32;
                    let drift = ((h >> 24) % 5) as f32 - 2.0;
                    let x = cx as f32 + dx + drift * t;
                    let y = cy as f32 + dy - speed * t * 2.0;
                    // Each pixel turns from the Root Cause's violet to green
                    // at its own moment.
                    let turned = t > unit_of(h >> 32);
                    let color = if turned { GREEN * 1.2 } else { body * 1.1 };
                    (x, y, color, 1.0 - t * 0.5)
                });
                passes::sparks(canvas, points);
            }
        }
        Build::Sweep(t) => passes::wave(canvas, t, GREEN, seed),
        // The wave has passed: the same green, with no front left.
        Build::Pipeline(_) => passes::tint(canvas, GREEN, 0.9),
    }
}

/// The pipeline's stages, as the strip across the top shows them.
pub const PIPELINE: [&str; 4] = ["build", "test", "lint", "deploy"];

/// How many of the pipeline's stages have ticked green on `frame`; over
/// SSH (`light`) the strip is all there is, so it ticks across the whole
/// build.
pub fn ticked(frame: u64, light: bool) -> usize {
    let n = PIPELINE.len() as u64;
    let done = if light {
        (frame + 1) * n / BUILD_FRAMES
    } else {
        match build_stage(frame) {
            Build::Pipeline(f) => (f / 5 + 1).min(n),
            _ => 0,
        }
    };
    usize::try_from(done.min(n)).unwrap_or(0)
}

/// The checks falling on `frame`, on a board of `cols` by `rows` cells:
/// each one's column and row. Only while the pipeline ticks.
#[allow(clippy::cast_possible_truncation)]
pub fn checks(frame: u64, seed: u64, cols: u16, rows: u16) -> Vec<(u16, u16)> {
    let Build::Pipeline(f) = build_stage(frame) else {
        return Vec::new();
    };
    if cols == 0 || rows < 3 {
        return Vec::new();
    }
    let count = (u64::from(cols) / 4).clamp(4, 24);
    (0..count)
        .map(|i| {
            let h = mix(seed ^ 0xC4EC ^ i.rotate_left(7));
            let x = (h % u64::from(cols)) as u16;
            let start = (h >> 16) % u64::from(rows);
            let speed = 1 + (h >> 32) % 2;
            let y = 2 + (start + f * speed) % u64::from(rows - 2);
            (x, y as u16)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::PANIC_FRAMES;

    fn board() -> Canvas {
        let mut c = Canvas::new(40, 24);
        for y in 0..24 {
            for x in 0..40 {
                let lit = if (10..14).contains(&y) { 0.6 } else { 0.04 };
                c.set(
                    x,
                    y,
                    Rgb::new(lit, lit * (0.5 + x as f32 / 80.0), lit * 0.7),
                );
            }
        }
        c
    }

    #[test]
    fn the_stages_come_in_order() {
        let stages: Vec<Stage> = (0..PANIC_FRAMES).map(stage).collect();
        assert_eq!(stages[0], Stage::Freeze);
        assert_eq!(stages[GLITCH_FROM as usize], Stage::Glitch);
        assert!(matches!(stages[FALL_FROM as usize], Stage::Fall(t) if t > 0.0));
        assert!(
            matches!(stages[PANIC_BREAK as usize - 1], Stage::Fall(t) if (t - 1.0).abs() < 1e-6)
        );
        assert!(matches!(stages[PANIC_BREAK as usize], Stage::Typing(t) if t > 0.0));
        assert!(
            matches!(stages[PANIC_FRAMES as usize - 1], Stage::Typing(t) if (t - 1.0).abs() < 1e-6)
        );
    }

    #[test]
    fn a_frame_is_the_same_every_time() {
        for frame in [0, 6, 14, 20, 26] {
            let (mut a, mut b) = (board(), board());
            paint_panic(&mut a, frame, 9);
            paint_panic(&mut b, frame, 9);
            assert_eq!(a, b, "frame {frame}");
            assert_ne!(a, board(), "frame {frame} changes the board");
        }
        let mut typing = board();
        paint_panic(&mut typing, PANIC_BREAK, 9);
        assert_eq!(typing, board(), "the board is left alone once it types");
    }

    #[test]
    fn the_board_turns_red_then_falls_to_the_bottom() {
        let mut c = board();
        paint_panic(&mut c, 2, 1);
        let p = c.get(20, 11);
        assert!(p.r > p.g && p.r > p.b, "red: {p:?}");
        let mut fallen = board();
        paint_panic(&mut fallen, PANIC_BREAK - 1, 1);
        let lit = |y: usize| (0..40).filter(|&x| fallen.get(x, y).luma() > 0.1).count();
        assert_eq!(
            (0..14).map(lit).sum::<usize>(),
            0,
            "nothing lit is left up top"
        );
        assert!(
            (18..24).map(lit).sum::<usize>() > 60,
            "the stripe lies at the bottom"
        );
    }

    #[test]
    fn garbage_shows_only_while_the_board_glitches() {
        assert!(garbage(0, 3, 80, 20).is_empty());
        assert!(garbage(FALL_FROM, 3, 80, 20).is_empty());
        let words = garbage(GLITCH_FROM, 3, 80, 20);
        assert!(!words.is_empty());
        assert_ne!(
            words,
            garbage(GLITCH_FROM + 1, 3, 80, 20),
            "a new scatter each frame"
        );
        for (x, y, word, _) in words {
            assert!(usize::from(x) + word.len() <= 80 && y < 20, "{word} fits");
        }
    }

    #[test]
    fn the_build_rises_sweeps_then_ticks() {
        assert!(matches!(build_stage(0), Build::Rise(_)));
        assert!(matches!(build_stage(SWEEP_FROM), Build::Sweep(_)));
        assert!(matches!(build_stage(BUILD_FRAMES - 1), Build::Pipeline(_)));
        assert_eq!(ticked(0, false), 0);
        assert_eq!(ticked(PIPELINE_FROM, false), 1);
        assert_eq!(ticked(BUILD_FRAMES - 1, false), PIPELINE.len());
        assert_eq!(ticked(BUILD_FRAMES - 1, true), PIPELINE.len());
        assert!(
            ticked(0, true) < PIPELINE.len(),
            "over SSH it ticks from the start"
        );
    }

    #[test]
    fn the_floor_turns_green_and_checks_fall() {
        let mut swept = board();
        paint_build(&mut swept, PIPELINE_FROM, 2, Some((20, 12)), false);
        let p = swept.get(20, 11);
        assert!(p.g > p.r && p.g > p.b, "green: {p:?}");
        let mut still = board();
        paint_build(&mut still, 0, 2, Some((20, 12)), true);
        let q = still.get(20, 11);
        assert!(q.g > q.r, "the still form is green too: {q:?}");
        let mut rising = board();
        paint_build(&mut rising, 3, 2, Some((20, 12)), false);
        assert_ne!(rising, board(), "pixels rise from the Root Cause");
        assert!(checks(0, 2, 80, 20).is_empty());
        let a = checks(PIPELINE_FROM, 2, 80, 20);
        let b = checks(PIPELINE_FROM + 1, 2, 80, 20);
        assert!(!a.is_empty());
        assert_ne!(a, b, "the checks fall");
        assert!(a.iter().all(|&(x, y)| x < 80 && (2..20).contains(&y)));
    }
}
