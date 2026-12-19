//! Cost of a full 80x40 truecolor redraw (feature p0-render-budget).
//!
//! Run with `cargo bench -p root-cause-tui --bench render`. Measures, with the
//! real crossterm backend writing to memory:
//! 1. the game screen widget drawing into a buffer;
//! 2. a worst-case frame where every cell changes glyph, foreground and
//!    background (diff + ANSI encoding of all 3200 cells);
//! 3. a typical turn: the player moves one cell;
//! 4. a screen shake: the whole game screen shifts one column and back.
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
use root_cause_ui::{ColorMode, GameView, Palette};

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

fn report(name: &str, samples: Vec<Duration>, bytes: Option<usize>) {
    let (median, p99) = median(samples);
    let bytes = bytes.map_or(String::new(), |b| format!(", {b} bytes per frame"));
    println!(
        "{name:<44} median {:>8.1} us, p99 {:>8.1} us{bytes}",
        us(median),
        us(p99)
    );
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
    let iterations = 2000;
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
    report("game screen widget into a buffer", samples, None);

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
    report(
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
    report("one move: widget + diff + ANSI", samples, Some(bytes));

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
    report(
        "screen shake: game screen shifted a column",
        samples,
        Some(bytes),
    );
}
