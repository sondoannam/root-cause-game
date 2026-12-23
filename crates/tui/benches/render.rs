//! Cost of a full 80x40 truecolor redraw (feature p0-render-budget).
//!
//! Run with `cargo bench -p root-cause --bench render`. Measures, with the
//! real crossterm backend writing to memory:
//! 1. the game screen widget drawing into a buffer;
//! 2. a worst-case frame where every cell changes glyph, foreground and
//!    background (diff + ANSI encoding of all 3200 cells);
//! 3. a typical turn: the player moves one cell;
//! 4. a screen shake: the whole game screen shifts one column and back;
//! 5. an effect frame: a hit flash appears and goes;
//! 6. being hurt: the map tint locally, the edge pulse over SSH;
//! 7. motion over SSH;
//! 8. the pixel canvas (feature p7-pixels): a full scene and a frame where its
//!    light moves, in full color, dithered to the depth's palette, and as
//!    256-color indices. Its bytes are printed, not yet held to a limit
//!    (that comes with decision 0008).
//!
//! With `--check` it runs fewer iterations and fails if any median is over
//! the 4 ms frame budget, or an effect frame is over the SSH byte budget
//! (decision 0007). CI runs it that way.
//!
//! What it cannot measure is the terminal emulator parsing the bytes; the byte
//! counts are printed so that cost (and SSH bandwidth) can be estimated.

use std::hint::black_box;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ratatui::backend::CrosstermBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::widgets::Widget;
use ratatui::{Terminal, TerminalOptions, Viewport};
use root_cause_core::{Action, Dir, Game};
use root_cause_ui::pixels::{DepthPalette, Grade, sample};
use root_cause_ui::{ColorMode, Effect, FrameRate, GameView, Palette, Play, SSH_FRAME_BUDGET};

const W: u16 = 80;
const H: u16 = 40;

/// A writer that keeps what the backend wrote, readable from a clone.
#[derive(Clone, Default)]
struct Counter(Arc<Mutex<Vec<u8>>>);

impl Counter {
    fn take(&self) -> usize {
        std::mem::take(&mut *self.0.lock().unwrap()).len()
    }
}

impl std::io::Write for Counter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn terminal() -> (Terminal<CrosstermBackend<Counter>>, Counter) {
    let area = Rect::new(0, 0, W, H);
    let out = Counter::default();
    let term = Terminal::with_options(
        CrosstermBackend::new(out.clone()),
        TerminalOptions {
            viewport: Viewport::Fixed(area),
        },
    )
    .unwrap();
    (term, out)
}

fn median(mut samples: Vec<Duration>) -> (Duration, Duration) {
    samples.sort();
    (
        samples[samples.len() / 2],
        samples[samples.len() * 99 / 100],
    )
}

/// Most CPU one frame may take (decision 0007). With `--check`, a median
/// over it fails the run; CI runs that as a regression signal.
const FRAME_CPU_BUDGET: Duration = Duration::from_millis(4);

/// Prints a result and returns whether its median is within the frame budget.
fn report(name: &str, samples: Vec<Duration>, bytes: Option<usize>) -> bool {
    let (median, p99) = median(samples);
    let bytes = bytes.map_or(String::new(), |b| format!(", {b} bytes per frame"));
    println!(
        "{name:<44} median {:>8.1} us, p99 {:>8.1} us{bytes}",
        us(median),
        us(p99)
    );
    median <= FRAME_CPU_BUDGET
}

fn us(d: Duration) -> f64 {
    d.as_secs_f64() * 1e6
}

/// A frame where every cell has its own glyph and colors, different per `phase`.
fn noise(buf: &mut Buffer, phase: u8) {
    for y in 0..H {
        for x in 0..W {
            let v = (u32::from(x) * 7 + u32::from(y) * 13 + u32::from(phase) * 101) % 251;
            let c = |k: u32| u8::try_from((v * k) % 256).unwrap();
            let glyph = char::from(b'!' + u8::try_from(v % 90).unwrap());
            buf[(x, y)]
                .set_char(glyph)
                .set_fg(Color::Rgb(c(3), c(5), c(7)))
                .set_bg(Color::Rgb(c(11), c(13), c(17)));
        }
    }
}

fn main() {
    let check = std::env::args().any(|a| a == "--check");
    let iterations = if check { 300 } else { 2000 };
    let mut within = true;
    let palette = Palette::new(ColorMode::TrueColor);

    // 1. Widget only.
    let game = Game::sandbox(42).unwrap();
    let area = Rect::new(0, 0, W, H);
    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let mut buf = Buffer::empty(area);
        let t = Instant::now();
        GameView::new(&game, palette).render(area, &mut buf);
        samples.push(t.elapsed());
        black_box(&buf);
    }
    within &= report("game screen widget into a buffer", samples, None);

    // 2. Worst case: every cell changes.
    let (mut term, out) = terminal();
    let mut samples = Vec::with_capacity(iterations);
    let mut bytes = 0;
    for i in 0..iterations {
        let phase = u8::try_from(i % 2).unwrap();
        out.take();
        let t = Instant::now();
        term.draw(|f| noise(f.buffer_mut(), phase)).unwrap();
        samples.push(t.elapsed());
        bytes = out.take();
    }
    within &= report(
        "full redraw, every cell changes (truecolor)",
        samples,
        Some(bytes),
    );
    if let Some(path) = std::env::args().find_map(|a| a.strip_prefix("--dump=").map(String::from)) {
        // Two full frames, to replay into a real terminal emulator.
        let mut frames = Vec::new();
        for phase in 0..2 {
            out.take();
            term.draw(|f| noise(f.buffer_mut(), phase)).unwrap();
            frames.extend(std::mem::take(&mut *out.0.lock().unwrap()));
        }
        std::fs::write(path, frames).unwrap();
    }

    // 3. Typical turn: the player steps east and back.
    let (mut term, out) = terminal();
    let mut game = Game::sandbox(42).unwrap();
    term.draw(|f| f.render_widget(GameView::new(&game, palette), f.area()))
        .unwrap();
    let mut samples = Vec::with_capacity(iterations);
    let mut bytes = 0;
    for i in 0..iterations {
        game.apply(Action::Move(if i % 2 == 0 { Dir::E } else { Dir::W }));
        out.take();
        let t = Instant::now();
        term.draw(|f| f.render_widget(GameView::new(&game, palette), f.area()))
            .unwrap();
        samples.push(t.elapsed());
        bytes = out.take();
    }
    within &= report("one move: widget + diff + ANSI", samples, Some(bytes));

    // 4. Screen shake: draw the game one column to the right, then back.
    let (mut term, out) = terminal();
    let game = Game::sandbox(42).unwrap();
    term.draw(|f| f.render_widget(GameView::new(&game, palette), f.area()))
        .unwrap();
    let mut samples = Vec::with_capacity(iterations);
    let mut bytes = 0;
    for i in 0..iterations {
        let shift = u16::try_from(i % 2).unwrap();
        out.take();
        let t = Instant::now();
        term.draw(|f| {
            let area = Rect {
                x: shift,
                width: W - 1,
                ..f.area()
            };
            f.render_widget(GameView::new(&game, palette), area);
        })
        .unwrap();
        samples.push(t.elapsed());
        bytes = out.take();
    }
    within &= report(
        "screen shake: game screen shifted a column",
        samples,
        Some(bytes),
    );

    // 5. An effect frame: a hit flash on the player comes and goes.
    let (mut term, out) = terminal();
    let mut play = Play::new(42);
    let at = play.game().player_pos();
    term.draw(|f| f.render_widget(GameView::of(&play, palette), f.area()))
        .unwrap();
    let mut samples = Vec::with_capacity(iterations);
    let mut bytes = 0;
    for i in 0..iterations {
        if i % 2 == 0 {
            play.effects_mut()
                .push(Effect::HitFlash { at, player: true });
        } else {
            play.effects_mut().skip();
        }
        out.take();
        let t = Instant::now();
        term.draw(|f| f.render_widget(GameView::of(&play, palette), f.area()))
            .unwrap();
        samples.push(t.elapsed());
        bytes = bytes.max(out.take());
    }
    within &= report("effect frame: a hit flash", samples, Some(bytes));
    let mut over_ssh = bytes > SSH_FRAME_BUDGET;

    // 6. Being hurt: the map tints locally, its edges pulse over SSH.
    for (name, mode, rate) in [
        (
            "effect frame: hurt tint (local)",
            ColorMode::TrueColor,
            FrameRate::LOCAL,
        ),
        (
            "effect frame: hurt pulse (SSH)",
            ColorMode::Ansi256,
            FrameRate::SSH,
        ),
    ] {
        let palette = Palette::new(mode);
        let (mut term, out) = terminal();
        let mut play = Play::new(42);
        play.effects_mut().set_rate(rate);
        term.draw(|f| f.render_widget(GameView::of(&play, palette), f.area()))
            .unwrap();
        let mut samples = Vec::with_capacity(iterations);
        let mut bytes = 0;
        for i in 0..iterations {
            if i % 2 == 0 {
                play.effects_mut().push(Effect::Hurt);
            } else {
                play.effects_mut().skip();
            }
            out.take();
            let t = Instant::now();
            term.draw(|f| f.render_widget(GameView::of(&play, palette), f.area()))
                .unwrap();
            samples.push(t.elapsed());
            bytes = bytes.max(out.take());
        }
        within &= report(name, samples, Some(bytes));
        if rate == FrameRate::SSH {
            over_ssh |= bytes > SSH_FRAME_BUDGET;
        }
    }
    // 7. Motion over SSH (feature p45-motion): each frame of the sweep into
    // a new depth, and the title's log stepping a line.
    let ssh_frames = |name: &str, mut play: Play, ms: &[u64]| -> usize {
        let (mut term, out) = terminal();
        play.effects_mut().set_rate(FrameRate::SSH);
        play.tick(0);
        term.draw(|f| f.render_widget(GameView::of(&play, palette), f.area()))
            .unwrap();
        let mut bytes = 0;
        for &t in ms {
            out.take();
            play.tick(t);
            term.draw(|f| f.render_widget(GameView::of(&play, palette), f.area()))
                .unwrap();
            bytes = bytes.max(out.take());
        }
        println!("{name:<44} {bytes} bytes per frame at most");
        bytes
    };
    let mut descended = Play::new(42);
    descended.skip_to(2);
    descended.effects_mut().push(Effect::DepthCard { depth: 2 });
    let step = FrameRate::SSH.interval_ms();
    let sweep: Vec<u64> = (1..=root_cause_ui::SWEEP_FRAMES + 2)
        .map(|f| f * step)
        .collect();
    over_ssh |=
        ssh_frames("motion (SSH): sweep into a new depth", descended, &sweep) > SSH_FRAME_BUDGET;
    let scroll: Vec<u64> = (1..=8).map(|s| s * 750).collect();
    over_ssh |= ssh_frames(
        "motion (SSH): the title's log scrolls",
        Play::titled(42),
        &scroll,
    ) > SSH_FRAME_BUDGET;

    // 8. The pixel canvas: a scene drawn and blitted, then its light moved.
    let depth_palette = DepthPalette::for_depth(3);
    for (name, grade) in [
        ("pixels: full color", Grade::Full),
        (
            "pixels: depth palette, dithered",
            Grade::Palette(&depth_palette),
        ),
        (
            "pixels: depth palette, 256 colors",
            Grade::Indexed(&depth_palette),
        ),
    ] {
        let (mut term, out) = terminal();
        let (w, h) = (usize::from(W), usize::from(H) * 2);
        out.take();
        term.draw(|f| sample(3, w, h, 0.0).blit(f.area(), f.buffer_mut(), grade))
            .unwrap();
        let full = out.take();
        let mut samples = Vec::with_capacity(iterations);
        let mut moved = 0;
        for i in 0..iterations {
            let t = if i % 2 == 0 { 1.5 } else { 0.0 };
            out.take();
            let start = Instant::now();
            term.draw(|f| sample(3, w, h, t).blit(f.area(), f.buffer_mut(), grade))
                .unwrap();
            samples.push(start.elapsed());
            moved = moved.max(out.take());
        }
        within &= report(&format!("{name}, light moves"), samples, Some(moved));
        println!("{:<44} {full} bytes", format!("{name}, full scene"));
    }

    if over_ssh {
        println!("an SSH effect frame is over the budget of {SSH_FRAME_BUDGET} bytes");
    }

    if check && (!within || over_ssh) {
        println!("over the frame budget (decision 0007)");
        std::process::exit(1);
    }
}
