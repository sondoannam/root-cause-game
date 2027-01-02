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
//!    (that comes with decision 0008);
//! 9. the SSH budget at the two sizes phase 7 is held to, 80x24 and 120x40
//!    (feature p7-budget): bytes per move, the largest effect frame, and
//!    bytes per second of effect, at 20 frames per second.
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
use root_cause_ui::passes::{Pass, Reach};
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
    terminal_sized(W, H)
}

fn terminal_sized(width: u16, height: u16) -> (Terminal<CrosstermBackend<Counter>>, Counter) {
    let area = Rect::new(0, 0, width, height);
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
    // 6b. Fire close up, locally: the fields flicker and the air moves
    // over it, dust, ripples and embers (feature p8-atmosphere).
    {
        let palette = Palette::new(ColorMode::TrueColor);
        let (mut term, out) = terminal();
        let mut play = Play::new(42);
        let me = play.game().player_pos();
        for dy in -1..=1 {
            play.game_mut()
                .fields_mut()
                .ignite(root_cause_core::Pos::new(me.x + 3, me.y + dy), 50);
        }
        let step = FrameRate::LOCAL.interval_ms();
        play.tick(0);
        term.draw(|f| f.render_widget(GameView::of(&play, palette), f.area()))
            .unwrap();
        let mut samples = Vec::with_capacity(iterations);
        let mut bytes = 0;
        for i in 0..iterations {
            play.tick((i as u64 + 1) * step);
            out.take();
            let t = Instant::now();
            term.draw(|f| f.render_widget(GameView::of(&play, palette), f.area()))
                .unwrap();
            samples.push(t.elapsed());
            bytes = bytes.max(out.take());
        }
        within &= report("idle frame: fire close up (local)", samples, Some(bytes));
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

    // 9. The SSH budget per screen size.
    let worst = budget(SSH_SIZES);
    over_ssh |= worst.frame > SSH_FRAME_BUDGET;
    let over_rate = worst.second > SSH_SECOND_BUDGET;
    if over_rate {
        println!("an SSH effect is over {SSH_SECOND_BUDGET} bytes per second");
    }
    over_ssh |= over_rate;
    if worst.moved > SSH_MOVE_BUDGET {
        println!("a move over SSH is over {SSH_MOVE_BUDGET} bytes (decision 0008)");
        over_ssh = true;
    }
    if worst.idle > SSH_IDLE_BUDGET {
        println!(
            "a second of idle motion over SSH is over {SSH_IDLE_BUDGET} bytes (decision 0008)"
        );
        over_ssh = true;
    }

    if over_ssh {
        println!("an SSH effect frame is over the budget of {SSH_FRAME_BUDGET} bytes");
    }

    if check && (!within || over_ssh) {
        println!("over the frame budget (decisions 0007 and 0008)");
        std::process::exit(1);
    }
}

/// The screen sizes the SSH budget is measured at: the smallest the close-up
/// is shown at, and a roomy terminal.
const SSH_SIZES: &[(u16, u16)] = &[(80, 24), (120, 40)];

/// Most bytes an SSH effect may send in a second, on average (decision 0007).
const SSH_SECOND_BUDGET: usize = 64 * 1024;

/// Most bytes one move may send over SSH, close up (decision 0008).
const SSH_MOVE_BUDGET: usize = 16 * 1024;

/// Most bytes a second of idle motion (fields, flicker, bobbing) may send
/// over SSH, close up (decision 0008).
const SSH_IDLE_BUDGET: usize = 16 * 1024;

/// The worst of each SSH measure over every size.
#[derive(Default)]
struct Worst {
    /// An effect frame.
    frame: usize,
    /// A second of an effect.
    second: usize,
    /// One move.
    moved: usize,
    /// A second of idle motion.
    idle: usize,
}

/// Bytes a front end sends over SSH at each size: per move, per effect
/// frame, per second of effect and per second of idle motion. Prints a
/// table and returns the worst of each over every size.
fn budget(sizes: &[(u16, u16)]) -> Worst {
    let palette = Palette::new(ColorMode::Ansi256);
    let rate = FrameRate::SSH;
    let step = rate.interval_ms();
    let frames_a_second = 1000 / step;
    let mut worst = Worst::default();
    println!(
        "SSH budget (256 colors, {} frames per second):",
        1000 / step
    );
    for &(w, h) in sizes {
        let draw = |term: &mut Terminal<CrosstermBackend<Counter>>, play: &Play| {
            term.draw(|f| f.render_widget(GameView::of(play, palette), f.area()))
                .unwrap();
        };
        // A move: the player steps east and back, at rest.
        let (mut term, out) = terminal_sized(w, h);
        let mut play = Play::new(42);
        play.effects_mut().set_rate(rate);
        play.effects_mut().set_motion(root_cause_ui::Motion::Still);
        draw(&mut term, &play);
        let mut moved = 0;
        for i in 0..8 {
            let dir = if i % 2 == 0 { Dir::E } else { Dir::W };
            play.handle(root_cause_ui::Command::Act(Action::Move(dir)), || 0);
            play.effects_mut().skip();
            out.take();
            draw(&mut term, &play);
            moved = moved.max(out.take());
        }
        // Effects: a second of each, frame by frame.
        let mut effect = |name: &str, mut play: Play, push: &dyn Fn(&mut Play)| {
            let (mut term, out) = terminal_sized(w, h);
            play.effects_mut().set_rate(rate);
            play.tick(0);
            draw(&mut term, &play);
            out.take();
            push(&mut play);
            let (mut frame, mut second) = (0, 0);
            for f in 1..=frames_a_second {
                play.tick(f * step);
                draw(&mut term, &play);
                let bytes = out.take();
                frame = frame.max(bytes);
                second += bytes;
            }
            println!(
                "  {w}x{h} {name:<30} {frame:>6} bytes a frame at most, {second:>6} in a second"
            );
            worst.frame = worst.frame.max(frame);
            worst.second = worst.second.max(second);
        };
        effect("hit flash", Play::new(42), &|p| {
            let at = p.game().player_pos();
            p.effects_mut().push(Effect::HitFlash { at, player: true });
        });
        effect("hurt pulse", Play::new(42), &|p| {
            p.effects_mut().push(Effect::Hurt)
        });
        let mut descended = Play::new(42);
        descended.skip_to(2);
        effect("sweep into a new depth", descended, &|p| {
            p.effects_mut().push(Effect::DepthCard { depth: 2 });
        });
        // The role skills (feature p8-skills), in their SSH forms.
        let near = |p: &Play, dx: i32| {
            let me = p.game().player_pos();
            (me, root_cause_core::Pos::new(me.x + dx, me.y))
        };
        effect("rollback", Play::new(42), &|p| {
            let (me, back) = near(p, -3);
            let hp = p.game().player_hp().0 - 4;
            p.effects_mut().push(Effect::Rewind {
                from: back,
                to: me,
                hp,
            });
        });
        effect("query", Play::new(42), &|p| {
            let at = p.game().player_pos();
            p.effects_mut().push(Effect::Scan { at });
        });
        effect("hot reload", Play::new(42), &|p| {
            let (me, there) = near(p, 3);
            p.effects_mut().push(Effect::Swap {
                from: there,
                to: me,
                bug: root_cause_core::Kind::Heisenbug,
            });
        });
        effect("retry", Play::new(42), &|p| {
            let (from, at) = near(p, 1);
            p.effects_mut().push(Effect::Echo { from, at });
        });
        println!("  {w}x{h} {:<30} {moved:>6} bytes", "one move");
        worst.moved = worst.moved.max(moved);
        // Idle: a second at rest with fire, water and fog in sight, which
        // move on their own.
        let mut play = Play::new(42);
        let me = play.game().player_pos();
        for dy in -1..=1 {
            let around = |dx: i32| root_cause_core::Pos::new(me.x + dx, me.y + dy);
            play.game_mut().fields_mut().ignite(around(3), 50);
            play.game_mut().fields_mut().add_flood(around(-3), 50);
            play.game_mut().fields_mut().add_fog(around(dy), 3);
        }
        play.effects_mut().set_rate(rate);
        play.tick(0);
        assert!(play.is_animating(), "the fields move");
        let (mut term, out) = terminal_sized(w, h);
        draw(&mut term, &play);
        out.take();
        let mut idle = 0;
        for f in 1..=frames_a_second {
            play.tick(1000 + f * step);
            draw(&mut term, &play);
            idle += out.take();
        }
        println!(
            "  {w}x{h} {:<30} {idle:>6} bytes in a second",
            "idle: fire, water, fog"
        );
        worst.idle = worst.idle.max(idle);
        // Idle on the Root Cause's floor: the second with a heartbeat in it
        // (feature p8-boss).
        let mut play = Play::new(42);
        play.skip_to(root_cause_core::MAX_DEPTH);
        // Up the corridor until the Root Cause and its grown roots are in
        // sight.
        play.effects_mut().set_motion(root_cause_ui::Motion::Still);
        for _ in 0..40 {
            let game = play.game();
            let boss = game
                .boss()
                .and_then(|(id, _)| game.entity(id))
                .map(|e| e.pos);
            if boss.is_some_and(|b| {
                game.visible().is_visible(b) && game.player_pos().chebyshev(b) <= 8
            }) {
                break;
            }
            play.handle(root_cause_ui::Command::Act(Action::Move(Dir::E)), || 0);
        }
        let boss = play
            .game()
            .boss()
            .and_then(|(id, _)| play.game().entity(id))
            .map(|e| e.pos);
        assert!(
            boss.is_some_and(|b| play.game().visible().is_visible(b)),
            "the Root Cause and its roots in sight"
        );
        play.effects_mut().skip();
        play.effects_mut().set_motion(root_cause_ui::Motion::Full);
        play.effects_mut().set_rate(rate);
        let start = root_cause_ui::ROOT_SSH_BEAT_MS - 100;
        play.tick(start);
        let (mut term, out) = terminal_sized(w, h);
        draw(&mut term, &play);
        out.take();
        let mut beating = 0;
        for f in 1..=frames_a_second {
            play.tick(start + f * step);
            draw(&mut term, &play);
            beating += out.take();
        }
        println!(
            "  {w}x{h} {:<30} {beating:>6} bytes in a second",
            "idle: the Root Cause's floor"
        );
        worst.idle = worst.idle.max(beating);
        // Idle on the role picker: the skill preview at ten frames a second
        // (feature p8-roles).
        let mut play = Play::choosing(42);
        play.effects_mut().set_rate(rate);
        play.tick(0);
        let (mut term, out) = terminal_sized(w, h);
        draw(&mut term, &play);
        out.take();
        let mut picking = 0;
        for f in 1..=frames_a_second {
            play.tick(f * step);
            draw(&mut term, &play);
            picking += out.take();
        }
        println!(
            "  {w}x{h} {:<30} {picking:>6} bytes in a second",
            "idle: the role picker"
        );
        worst.idle = worst.idle.max(picking);
        // The pixel sample with its light moving every frame: a lit scene
        // with no camera, for comparison. Printed, not held to the limits.
        let colors = DepthPalette::for_depth(3);
        let (mut term, out) = terminal_sized(w, h);
        let (pw, ph) = (usize::from(w), usize::from(h) * 2);
        let grade = Grade::Indexed(&colors);
        term.draw(|f| sample(3, pw, ph, 0.0).blit(f.area(), f.buffer_mut(), grade))
            .unwrap();
        let full = out.take();
        let (mut frame, mut second) = (0, 0);
        for f in 1..=frames_a_second {
            let t = f as f32 * 0.15;
            term.draw(|fr| sample(3, pw, ph, t).blit(fr.area(), fr.buffer_mut(), grade))
                .unwrap();
            let bytes = out.take();
            frame = frame.max(bytes);
            second += bytes;
        }
        println!(
            "  {w}x{h} {:<30} {frame:>6} bytes a frame at most, {second:>6} in a second, {full} full",
            "pixels, light moving (info)"
        );
        // Each board-wide pass of phase 8, halfway through, over that lit
        // scene: what one frame of it would send. Printed, not held to the
        // limits: a pass that touches the whole board never runs over SSH
        // (`Pass::allowed`), and each effect is measured on its own.
        for pass in Pass::ALL {
            let (mut term, out) = terminal_sized(w, h);
            term.draw(|f| sample(3, pw, ph, 0.0).blit(f.area(), f.buffer_mut(), grade))
                .unwrap();
            out.take();
            let mut canvas = sample(3, pw, ph, 0.0);
            pass.sample(&mut canvas, 42);
            term.draw(|f| canvas.blit(f.area(), f.buffer_mut(), grade))
                .unwrap();
            let bytes = out.take();
            let reach = match pass.reach() {
                Reach::Sparse => "runs over SSH",
                Reach::Board => "local only",
            };
            println!(
                "  {w}x{h} {:<30} {bytes:>6} bytes a frame ({reach}, info)",
                format!("pass: {}", pass.name())
            );
        }
    }
    worst
}
