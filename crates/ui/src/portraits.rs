//! The role picker's art (feature `p8-roles`): a 24x24 pixel portrait of
//! each role with an idle of its own, and a looping preview of its skill.
//!
//! Each frame is a function of the role and the time on the effect clock,
//! in milliseconds, so the same moment looks the same twice.

use root_cause_core::{Kind, Role};

use crate::closeup::{Edge, stamp};
use crate::floors::mix;
use crate::pixels::{Canvas, Rgb};
use crate::skillfx;

/// A portrait's side, in pixels.
pub const SIDE: usize = 24;
/// The preview's size in pixels: ten tiles by four, close up.
pub const PREVIEW: (usize, usize) = (40, 16);
/// How long one loop of a preview lasts, in milliseconds.
pub const LOOP_MS: u64 = 2_400;

/// Each role's face at 12x12, drawn at two pixels a dot. `o` are the eyes
/// (they blink), `L` the SRE's lamp, `K` the Backend's keys and `T` the
/// Data role's chart (both move).
const FACES: [[&str; 12]; 4] = [
    // Frontend: headphones, a teal hoodie with the duck on it.
    [
        "...kkkkkk...",
        "..kcccccck..",
        ".kckYYYYkck.",
        "kkkYYYYYYkkk",
        "kkkYoYYoYkkk",
        "kk.YYYYYY.kk",
        "...YYkkYY...",
        "..ccYYYYcc..",
        ".cccccccccc.",
        "cccOOccccccc",
        "ccOOOOcccccc",
        "cccOOcccccc.",
    ],
    // Backend: a beard, a red shirt and the mechanical keyboard.
    [
        "...YYYYYY...",
        "..YYYYYYYY..",
        ".gYYYYYYYYg.",
        ".gYoYYYYoYg.",
        ".gYYYYYYYYg.",
        ".gbbYYYYbbg.",
        "..gbbbbbbb..",
        "...gbbbbb...",
        "..rrrrrrrr..",
        ".rrrrrrrrrr.",
        "gKgKgKgKgKgK",
        "gggggggggggg",
    ],
    // SRE: a hard hat with a lamp, a hi-vis jacket, the extinguisher.
    [
        "....OLLO....",
        "..OOOOOOOO..",
        ".OOOOOOOOOO.",
        "..YYYYYYYY..",
        "..YoYYYYoY..",
        "..YYYYYYYY..",
        "...YYkkYY...",
        "..OOOOOOOOr.",
        ".OOgOOOOgOrr",
        ".OOOOOOOOOrr",
        ".OOgOOOOgOrr",
        ".OOOOOOOOOr.",
    ],
    // Data: glasses, a violet sweater, a chart either side.
    [
        "T..........T",
        "T..YYYYYY..T",
        "T.YYYYYYYY.T",
        "T.kkkYYkkk.T",
        "TkkokkkkokkT",
        "T.kkkYYkkk.T",
        "TT.YYYYYY.TT",
        "TT..YkkY..TT",
        "TT.vvvvvv.TT",
        ".vvvvvvvvvv.",
        "vvvvvvvvvvvv",
        "vvvvvvvvvvvv",
    ],
];

/// The color of a dot.
fn color(ch: u8) -> Option<Rgb> {
    let rgb = |r: u8, g: u8, b: u8| Rgb::from_bytes([r, g, b]);
    Some(match ch {
        b'Y' => rgb(255, 207, 106),
        b'o' | b'w' => rgb(255, 255, 255),
        b'k' => rgb(22, 20, 26),
        b'c' => rgb(96, 200, 240),
        b'O' => rgb(255, 160, 40),
        b'g' => rgb(120, 124, 136),
        b'b' => rgb(150, 92, 52),
        b'r' => rgb(235, 70, 70),
        b'T' => rgb(72, 230, 190),
        b'v' => rgb(178, 132, 255),
        b'L' => rgb(255, 244, 200),
        b'K' => rgb(226, 226, 232),
        _ => return None,
    })
}

const fn index(role: Role) -> usize {
    match role {
        Role::Frontend => 0,
        Role::Backend => 1,
        Role::Sre => 2,
        Role::Data => 3,
    }
}

/// `role`'s portrait at `ms` on the effect clock; `idle` false holds it
/// still (over SSH and under still motion). The Frontend blinks, the
/// Backend types, the SRE's lamp blinks and the Data role's chart jumps.
#[allow(clippy::cast_precision_loss)]
pub fn portrait(role: Role, ms: u64, idle: bool) -> Canvas {
    let mut c = Canvas::new(SIDE, SIDE);
    // A warm glow behind, brightest at the middle.
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (dx, dy) = (x as f32 - 11.5, y as f32 - 13.0);
            let d = (dx * dx + dy * dy).sqrt();
            let glow = (1.0 - d / 17.0).max(0.0) * 0.9;
            let floor = Rgb::from_bytes([20, 22, 26]);
            c.set(x, y, floor.mix(Rgb::from_bytes([60, 50, 30]), glow));
        }
    }
    let ms = if idle { ms } else { 0 };
    let blink = idle && ms % 3_200 < 140;
    // The Backend types a key at a time.
    let key = (ms / 110) % 6;
    let lamp_on = !idle || (ms / 450) % 2 == 0;
    let face = &FACES[index(role)];
    for (j, row) in face.iter().enumerate() {
        for (i, ch) in row.bytes().enumerate() {
            let mut ch = ch;
            if ch == b'o' && blink {
                ch = b'Y';
            }
            if ch == b'L' && !lamp_on {
                ch = b'O';
            }
            // The chart's bars rise and fall, each its own height.
            if ch == b'T' {
                let side = u64::from(i > 5);
                let height = 6 + mix(ms / 400 * 2 + side) % 6;
                let from_bottom = 12 - j as u64;
                if idle && from_bottom > height + 1 {
                    continue;
                }
            }
            let Some(mut rgb) = color(ch) else { continue };
            if ch == b'K' && idle && (i / 2) as u64 == key {
                rgb = Rgb::from_bytes([255, 207, 106]);
            }
            // Lit from the top left.
            let shade = 1.08 - 0.28 * (i + j) as f32 / 24.0;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                c.set(i * 2 + dx, j * 2 + dy, rgb * shade);
            }
        }
    }
    c
}

/// A floor ten tiles by four, for the preview.
fn floor() -> Canvas {
    let (w, h) = PREVIEW;
    let mut c = Canvas::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let tile = ((x / 4) + (y / 4)) % 2;
            let grain = (mix((x * 64 + y) as u64) % 5) as f32 * 0.008;
            let v = if tile == 0 { 0.13 } else { 0.11 } + grain;
            c.set(x, y, Rgb::new(v * 1.15, v, v * 0.7));
        }
    }
    c
}

/// A tile's top-left pixel in the preview.
const fn at(tile: usize) -> (usize, usize) {
    (tile * 4, 6)
}

/// The preview of `role`'s skill at `ms`, looping every [`LOOP_MS`]; over
/// SSH (`slow`) it steps ten times a second and never tints the floor.
/// `None` for `ms` holds it on one frame, for still motion.
#[allow(clippy::cast_possible_wrap)]
pub fn preview(role: Role, ms: Option<u64>, slow: bool) -> Canvas {
    let mut c = floor();
    // Still: a frame in the middle of the skill.
    let ms = ms.map_or(1_000, |ms| if slow { ms / 100 * 100 } else { ms });
    let t = ms % LOOP_MS;
    let me = crate::sprites::of_kind(Kind::Player, Some(role));
    let me_rows: Vec<&str> = me.rows.to_vec();
    let me_body = Rgb::from_bytes(me.body) * 1.1;
    let bug = crate::sprites::of_kind(Kind::Heisenbug, Some(role));
    let bug_rows: Vec<&str> = bug.rows.to_vec();
    let bug_body = Rgb::from_bytes(bug.body) * 1.1;
    // Frames at 30 a second from `start` ms, if the loop is past it.
    let frame = |start: u64| t.checked_sub(start).map(|d| d * 30 / 1_000);
    let signed = |(x, y): (usize, usize)| (x as isize, y as isize);
    match role {
        Role::Frontend => {
            // Swap from 700 ms, then back the next loop.
            let swapped = (ms / LOOP_MS) % 2 == 1;
            let (left, right) = (at(1), at(8));
            // Both land where they are going as the pixels leave.
            let done = frame(700).is_some();
            let (me_at, bug_at) = if swapped != done {
                (right, left)
            } else {
                (left, right)
            };
            stamp(&mut c, bug_at, &bug_rows, bug_body, Edge::Dark, 0);
            stamp(&mut c, me_at, &me_rows, me_body, Edge::Dark, 0);
            if let Some(f) = frame(700).filter(|f| *f < skillfx::SWAP_FRAMES + 8) {
                let (from, to) = if swapped {
                    (right, left)
                } else {
                    (left, right)
                };
                skillfx::swap(
                    &mut c,
                    (signed(from), &me_rows, me_body),
                    (signed(to), &bug_rows, bug_body),
                    f,
                    7,
                    false,
                );
            }
        }
        Role::Backend => {
            let (me_at, bug_at) = (at(4), at(5));
            stamp(&mut c, bug_at, &bug_rows, bug_body, Edge::Dark, 0);
            stamp(&mut c, me_at, &me_rows, me_body, Edge::Dark, 0);
            match frame(1_000) {
                Some(f) if f < skillfx::ECHO_FRAMES + 4 => {
                    skillfx::echo(&mut c, &me_rows, signed(me_at), signed(bug_at), f.min(7));
                }
                Some(_) => {}
                None => skillfx::armed(&mut c, signed(me_at), 4, t / 60),
            }
        }
        Role::Sre => {
            let (from, to) = (at(7), at(2));
            let f = frame(700);
            let back = f.is_some_and(|f| f >= skillfx::REWIND_FRAMES * 2 / 3);
            if let Some(f) = f.filter(|f| *f < skillfx::REWIND_FRAMES) {
                if !slow {
                    skillfx::rewind_board(&mut c, f, 7);
                }
                if back {
                    stamp(&mut c, to, &me_rows, me_body, Edge::Dark, 0);
                }
                skillfx::rewind_trail(&mut c, &me_rows, signed(from), signed(to), f, false);
            } else {
                stamp(
                    &mut c,
                    if back { to } else { from },
                    &me_rows,
                    me_body,
                    Edge::Dark,
                    0,
                );
            }
        }
        Role::Data => {
            let (me_at, bug_at) = (at(1), at(8));
            stamp(&mut c, me_at, &me_rows, me_body, Edge::Dark, 0);
            let center = (me_at.0 as f32 + 2.0, me_at.1 as f32 + 2.0);
            let reach = 40.0;
            let f = frame(500);
            #[allow(clippy::cast_precision_loss)]
            let dist = (bug_at.0 as f32 + 2.0 - center.0).abs();
            let glow = match f {
                Some(f) if f < skillfx::SCAN_FRAMES => {
                    skillfx::scan(&mut c, center, reach, f, 4, !slow);
                    skillfx::scan_outline(dist, reach, Some(f))
                }
                Some(_) => skillfx::scan_outline(dist, reach, None),
                None => 0.0,
            };
            if glow > 0.0 {
                stamp(
                    &mut c,
                    bug_at,
                    &bug_rows,
                    bug_body,
                    Edge::Colored(skillfx::TEAL * glow),
                    0,
                );
            }
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_role_has_its_own_face_and_idle() {
        let faces: Vec<Canvas> = Role::ALL.iter().map(|r| portrait(*r, 0, true)).collect();
        for (i, a) in faces.iter().enumerate() {
            assert_eq!((a.width(), a.height()), (SIDE, SIDE));
            for b in &faces[i + 1..] {
                assert_ne!(a, b, "four different faces");
            }
        }
        for role in Role::ALL {
            let moves = (0..40).any(|k| portrait(role, k * 100, true) != portrait(role, 0, true));
            assert!(moves, "{role:?} has an idle");
            let still = (0..40).all(|k| portrait(role, k * 100, false) == portrait(role, 0, false));
            assert!(still, "{role:?} holds still when asked");
        }
    }

    #[test]
    fn previews_loop_step_slower_over_ssh_and_hold_still() {
        for role in Role::ALL {
            assert_eq!(
                preview(role, Some(300), false),
                preview(role, Some(300 + 2 * LOOP_MS), false),
                "{role:?} loops"
            );
            let frames: std::collections::HashSet<Vec<u8>> = (0..24)
                .map(|k| bytes(&preview(role, Some(k * LOOP_MS / 24), false)))
                .collect();
            assert!(frames.len() > 3, "{role:?}'s skill plays");
            // Over SSH a frame holds for 100 ms.
            assert_eq!(
                preview(role, Some(1_210), true),
                preview(role, Some(1_290), true)
            );
            assert_eq!(preview(role, None, false), preview(role, None, false));
        }
    }

    fn bytes(c: &Canvas) -> Vec<u8> {
        let mut out = Vec::new();
        for y in 0..c.height() {
            for x in 0..c.width() {
                out.extend(c.get(x, y).to_bytes());
            }
        }
        out
    }
}
