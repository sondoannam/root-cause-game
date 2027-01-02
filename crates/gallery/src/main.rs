//! `root-cause-gallery [--out DIR] [--size WxH] [--mode truecolor|256|16]`
//!
//! Plays to a fixed set of screens (the title, the role picker, one scene per depth with
//! a bug in sight, the Root Cause, a death, a win, the keys, and the pixel
//! canvas's sample scene for every depth: full color on the left, the depth's
//! dithered palette as sent over SSH on the right) and writes each
//! as a cell dump, `NAME.cells`, that `scripts/gallery-render.py` turns into a
//! PNG. Every scene comes from fixed seeds, so two builds give comparable
//! pictures: run it on `main` and on a branch for a before and after.
//!
//! A dump has one line per cell, tab-separated: column, row, foreground and
//! background as `#rrggbb` (`-` for the terminal's own), bold, reversed,
//! underlined and dim as 0 or 1, then the symbol.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};
use root_cause_core::cli::{Parsed, version_line};
use root_cause_core::{Action, BossState, Dir, Game, Kind, MAX_DEPTH, Outcome, Pos};
use root_cause_ui::pixels::{DepthPalette, Grade, sample};
use root_cause_ui::{ColorMode, Command, Effect, GameView, Key, Motion, Options, Palette, Play};

struct Args {
    out: PathBuf,
    width: u16,
    height: u16,
    mode: ColorMode,
}

/// What `--help` prints.
const HELP: &str = "\
The Root Cause screenshot gallery: draws every screen to cell files.

usage: root-cause-gallery [--out DIR] [--size WxH] [--mode truecolor|256|16]

  --out DIR       where the files go (default target/gallery)
  --size WxH      the screen size (default 100x30)
  --mode MODE     the color mode: truecolor, 256 or 16
  -h, --help      print this and stop
  -V, --version   print the version and stop";

fn parse_args() -> Result<Parsed<Args>, String> {
    parse(std::env::args().skip(1))
}

fn parse(mut it: impl Iterator<Item = String>) -> Result<Parsed<Args>, String> {
    let mut args = Args {
        out: PathBuf::from("target/gallery"),
        width: 100,
        height: 30,
        mode: ColorMode::TrueColor,
    };
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--out" => args.out = it.next().ok_or("--out needs a directory")?.into(),
            "--size" => {
                let size = it.next().ok_or("--size needs WxH")?;
                let (w, h) = size.split_once('x').ok_or("--size: WxH, like 100x30")?;
                args.width = w.parse().map_err(|_| "--size: bad width")?;
                args.height = h.parse().map_err(|_| "--size: bad height")?;
            }
            "--mode" => {
                args.mode = match it.next().as_deref() {
                    Some("truecolor") => ColorMode::TrueColor,
                    Some("256") => ColorMode::Ansi256,
                    Some("16") => ColorMode::Ansi16,
                    _ => return Err("--mode: truecolor, 256 or 16".into()),
                }
            }
            "-h" | "--help" => return Ok(Parsed::Print(HELP.into())),
            "-V" | "--version" => return Ok(Parsed::Print(version_line("root-cause-gallery"))),
            other => return Err(format!("unknown argument: {other} (try --help)")),
        }
    }
    Ok(Parsed::Run(args))
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(Parsed::Run(args)) => args,
        Ok(Parsed::Print(text)) => {
            println!("{text}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    if let Err(e) = std::fs::create_dir_all(&args.out) {
        eprintln!("can't create {}: {e}", args.out.display());
        return ExitCode::FAILURE;
    }
    let mut missing = Vec::new();
    for (name, scene) in scenes() {
        match scene() {
            Some(shot) => {
                let path = args.out.join(format!("{name}.cells"));
                let dump = dump(&shot, &args);
                if let Err(e) = std::fs::write(&path, dump) {
                    eprintln!("can't write {}: {e}", path.display());
                    return ExitCode::FAILURE;
                }
                println!("{}", path.display());
            }
            None => missing.push(name),
        }
    }
    if missing.is_empty() {
        ExitCode::SUCCESS
    } else {
        eprintln!("no seed reached: {}", missing.join(", "));
        ExitCode::FAILURE
    }
}

/// What a scene shows: a session's screen, or the pixel sample of a depth.
enum Shot {
    Play(Box<Play>),
    Pixels(u32),
}

type Scene = fn() -> Option<Shot>;

fn scenes() -> Vec<(&'static str, Scene)> {
    vec![
        ("00-title", || play(Some(Play::titled(7)))),
        ("01-role-picker", || play(Some(Play::choosing(7)))),
        ("01a-role-frontend", || picked(0)),
        ("01b-role-backend", || picked(1)),
        ("01c-role-sre", || picked(2)),
        ("01d-role-data", || picked(3)),
        ("02-start", || play(Some(start(7, '1', 1)))),
        ("11-depth-1", || play(layer(1))),
        ("12-depth-2", || play(layer(2))),
        ("13-depth-3", || play(layer(3))),
        ("14-depth-4", || play(layer(4))),
        ("15-depth-5", || play(layer(5))),
        ("16-depth-6", || play(layer(6))),
        ("17-depth-7", || play(layer(7))),
        ("18-root-cause", || play(boss())),
        ("18a-root-heartbeat", || {
            // The roots with a heartbeat running out along them (p8-boss).
            let mut play = boss()?;
            play.set_options(Options::default());
            play.tick(0);
            play.tick(roots_beat_ms());
            Some(Shot::Play(Box::new(play)))
        }),
        ("18b-root-exposed", || play(exposed())),
        ("19-overview-depth-3", || {
            let mut play = layer(3)?;
            play.key(Key::Char('z'), || 0);
            Some(Shot::Play(Box::new(play)))
        }),
        ("30-death", || {
            // The panic plays first; a key skips it to the screen.
            let mut play = death()?;
            play.effects_mut().skip();
            Some(Shot::Play(Box::new(play)))
        }),
        ("32-panic-freeze", || panic_at(2)),
        ("33-panic-glitch", || panic_at(8)),
        ("34-panic-fall", || panic_at(20)),
        ("35-panic-typing", || panic_at(31)),
        ("36-build-rise", || build_at(5)),
        ("37-build-sweep", || build_at(24)),
        ("38-build-pipeline", || build_at(52)),
        ("31-win", || {
            // The build plays first; a key skips it to the screen.
            let mut play = win()?;
            play.effects_mut().skip();
            Some(Shot::Play(Box::new(play)))
        }),
        ("39-hot-reload", || skill('1', 4)),
        ("3a-retry-armed", || skill('2', 0)),
        ("3b-retry-echo", || skill('2', 3)),
        ("3c-rollback", || skill('3', 4)),
        ("3d-rollback-ring", || skill('3', 12)),
        ("3e-query", || skill('4', 8)),
        ("3f-query-after", || skill('4', 40)),
        ("3g-air-over-fire", || {
            // Dust, ripples and embers over a fire (p8-atmosphere).
            let mut play = fire()?;
            play.set_options(Options::default());
            play.tick(0);
            play.tick(430);
            Some(Shot::Play(Box::new(play)))
        }),
        ("40-keys", || {
            let mut play = start(7, '1', 1);
            play.key(Key::Char('?'), || 0);
            Some(Shot::Play(Box::new(play)))
        }),
        ("51-pixels-depth-1", || Some(Shot::Pixels(1))),
        ("52-pixels-depth-2", || Some(Shot::Pixels(2))),
        ("53-pixels-depth-3", || Some(Shot::Pixels(3))),
        ("54-pixels-depth-4", || Some(Shot::Pixels(4))),
        ("55-pixels-depth-5", || Some(Shot::Pixels(5))),
        ("56-pixels-depth-6", || Some(Shot::Pixels(6))),
        ("57-pixels-depth-7", || Some(Shot::Pixels(7))),
        ("58-pixels-depth-8", || Some(Shot::Pixels(8))),
    ]
}

fn play(play: Option<Play>) -> Option<Shot> {
    play.map(|p| Shot::Play(Box::new(p)))
}

/// A run as `role_key` from the picker, with still motion so walks finish
/// at once, moved down to `depth`.
fn start(seed: u64, role_key: char, depth: u32) -> Play {
    let mut play = Play::choosing(seed);
    play.key(Key::Char(role_key), || 0);
    // A first run offers staging; the shots start at the incident itself.
    play.key(Key::Char('s'), || 0);
    let options = Options {
        motion: Motion::Still,
        ..Options::default()
    };
    play.set_options(options);
    if depth > 1 {
        play.skip_to(depth);
    }
    play
}

fn act(play: &mut Play, action: Action) {
    play.handle(Command::Act(action), || 0);
}

/// The nearest bug the player can see, if any.
fn bug_in_sight(game: &Game) -> Option<Pos> {
    let me = game.player_pos();
    game.entities()
        .filter(|(id, e)| {
            e.kind != Kind::Player
                && e.kind != Kind::LeakedBlock
                && game.shows(*id)
                && game.visible().is_visible(e.pos)
        })
        .map(|(_, e)| e.pos)
        .min_by_key(|p| p.chebyshev(me))
}

/// The first step on a shortest walk from `from` to `to`.
fn step(game: &Game, from: Pos, to: Pos) -> Option<Dir> {
    let map = game.map();
    let (w, h) = (map.width(), map.height());
    let index = |p: Pos| usize::try_from(p.y * w + p.x).unwrap_or(0);
    let cells = usize::try_from(w * h).unwrap_or(0);
    let mut seen = vec![false; cells];
    let mut first: Vec<Option<Dir>> = vec![None; cells];
    let mut queue = VecDeque::from([from]);
    seen[index(from)] = true;
    while let Some(p) = queue.pop_front() {
        if p == to {
            return first[index(p)];
        }
        for d in Dir::ALL {
            let n = p.step(d);
            if map.contains(n) && map.tile(n).is_walkable() && !seen[index(n)] {
                seen[index(n)] = true;
                first[index(n)] = first[index(p)].or(Some(d));
                queue.push_back(n);
            }
        }
    }
    None
}

/// Explores until a bug is in sight, then walks at it for `blows` actions.
/// False once the run is over or nothing turns up.
fn meet(play: &mut Play, blows: usize) -> bool {
    for _ in 0..80 {
        if play.game().is_over() {
            return false;
        }
        if let Some(at) = bug_in_sight(play.game()) {
            for _ in 0..blows {
                if play.game().is_over() {
                    break;
                }
                let target = bug_in_sight(play.game()).unwrap_or(at);
                let me = play.game().player_pos();
                let action = step(play.game(), me, target).map_or(Action::Wait, Action::Move);
                act(play, action);
            }
            return !play.game().is_over();
        }
        play.handle(Command::Explore, || 0);
    }
    false
}

/// Of a few seeds, the scene on `depth` with the most of the map known and
/// a bug in sight. Roles take turns from depth to depth.
fn layer(depth: u32) -> Option<Play> {
    let roles = ['1', '2', '3', '4'];
    let role = roles[usize::try_from(depth).unwrap_or(0) % roles.len()];
    let mut best: Option<(usize, Play)> = None;
    for seed in 0..25 {
        let mut play = start(100 + seed + u64::from(depth) * 1000, role, depth);
        for _ in 0..6 {
            if !meet(&mut play, 4) {
                break;
            }
        }
        let game = play.game();
        if game.is_over() || bug_in_sight(game).is_none() {
            continue;
        }
        let (w, h) = (game.map().width(), game.map().height());
        let known = (0..h)
            .flat_map(|y| (0..w).map(move |x| Pos::new(x, y)))
            .filter(|p| game.explored().is_visible(*p))
            .count();
        if best.as_ref().is_none_or(|(k, _)| known > *k) {
            best = Some((known, play));
        }
    }
    best.map(|(_, play)| play)
}

/// The Root Cause in sight, showing where its next symptoms will appear or
/// with its symptoms out.
fn boss() -> Option<Play> {
    for seed in 0..60 {
        let mut play = start(500 + seed, '2', MAX_DEPTH);
        for _ in 0..200 {
            let game = play.game();
            if game.is_over() {
                break;
            }
            let Some((id, _)) = game.boss() else { break };
            let boss = game.entity(id)?.pos;
            let me = game.player_pos();
            if me.chebyshev(boss) <= 6 && game.visible().is_visible(boss) {
                let symptoms = bug_in_sight(game).is_some_and(|p| p != boss) && game.turn() > 20;
                if !game.summon_spots().is_empty() || symptoms {
                    return Some(play);
                }
                act(&mut play, Action::Wait);
            } else if let Some(d) = step(game, me, boss) {
                act(&mut play, Action::Move(d));
            } else {
                break;
            }
        }
    }
    None
}

/// The role picker with the `n`th role chosen, its portrait and its
/// skill's preview part way through (feature `p8-roles`).
fn picked(n: usize) -> Option<Shot> {
    let mut play = Play::choosing(7);
    for _ in 0..n {
        play.key(Key::Down, || 0);
    }
    play.tick(0);
    play.tick(1_000);
    Some(Shot::Play(Box::new(play)))
}

/// A fire in sight: staging's malware, picked up and thrown a few tiles
/// off.
fn fire() -> Option<Play> {
    use root_cause_core::items::{ItemKind, PackageKind};
    let mut play = Play::choosing(7);
    play.key(Key::Char('1'), || 0);
    play.key(Key::Enter, || 0);
    play.set_options(Options {
        motion: Motion::Still,
        ..Options::default()
    });
    let malware = root_cause_core::staging::MALWARE;
    for _ in 0..80 {
        let me = play.game().player_pos();
        if me == malware {
            break;
        }
        let d = step(play.game(), me, malware)?;
        act(&mut play, Action::Move(d));
    }
    act(&mut play, Action::PickUp);
    let slot = play
        .game()
        .inventory()
        .iter()
        .position(|i| *i == ItemKind::Package(PackageKind::Malware))?;
    let me = play.game().player_pos();
    let at = [(-3, 0), (3, 0), (0, 3), (0, -3), (-3, 2), (3, 2)]
        .into_iter()
        .map(|(dx, dy)| Pos::new(me.x + dx, me.y + dy))
        .find(|p| {
            play.game().map().contains(*p)
                && play.game().map().tile(*p).is_walkable()
                && play.game().visible().is_visible(*p)
        })?;
    act(&mut play, Action::Throw { slot, at });
    play.effects_mut().skip();
    Some(play)
}

/// A moment into the Root Cause's heartbeat, in milliseconds.
const fn roots_beat_ms() -> u64 {
    root_cause_ui::ROOT_BEAT_MS + 300
}

/// The Root Cause with its symptoms fixed, exposed: dry roots and a white
/// outline.
fn exposed() -> Option<Play> {
    for seed in 0..200 {
        let mut play = start(seed, '2', MAX_DEPTH);
        for _ in 0..5_000 {
            let game = play.game();
            if game.is_over() {
                break;
            }
            let seen = game.boss().is_some_and(|(id, state)| {
                matches!(state, BossState::Exposed(_)) && game.shows(id)
            });
            if seen {
                return Some(play);
            }
            let me = game.player_pos();
            let symptom = game
                .entities()
                .filter(|(_, e)| {
                    e.pos != me && !matches!(e.kind, Kind::LeakedBlock | Kind::RootCause)
                })
                .min_by_key(|(_, e)| e.pos.chebyshev(me))
                .map(|(_, e)| e.pos);
            let action = symptom
                .and_then(|at| step(game, me, at))
                .map_or(Action::Wait, Action::Move);
            act(&mut play, action);
        }
    }
    None
}

/// A death on depth 4, from walking into whatever is there.
fn death() -> Option<Play> {
    for seed in 0..60 {
        let mut play = start(900 + seed, '3', 4);
        for _ in 0..60 {
            if play.game().is_over() || !meet(&mut play, 20) {
                break;
            }
        }
        if matches!(play.game().outcome(), Some(Outcome::Died { .. })) {
            return Some(play);
        }
    }
    None
}

/// The death's kernel panic on `frame` (feature `p8-death`).
fn panic_at(frame: u64) -> Option<Shot> {
    let mut play = death()?;
    // The shots walk with still motion, which has no panic: play one.
    play.set_options(Options::default());
    play.effects_mut().push(Effect::Panic { seed: 7 });
    play.tick(0);
    play.tick(frame * 1000 / 30 + 10);
    Some(Shot::Play(Box::new(play)))
}

/// A role's skill on `frame` of its effect (feature `p8-skills`): Hot
/// Reload onto the nearest bug, Retry's second blow (frame 0: armed, before
/// it), Rollback after a few hurt steps, Query at the top of a depth.
fn skill(role: char, frame: u64) -> Option<Shot> {
    for seed in 0..40 {
        let mut play = start(300 + seed, role, 2);
        // Walk until the skill has something to do.
        let ready = match role {
            '1' => (0..60).any(|_| {
                if let Some(at) = bug_in_sight(play.game())
                    && at.chebyshev(play.game().player_pos()) > 1
                {
                    return true;
                }
                play.handle(Command::Explore, || 0);
                false
            }),
            '2' => {
                act(&mut play, Action::Skill { at: None });
                (0..80).any(|_| {
                    let me = play.game().player_pos();
                    match bug_in_sight(play.game()) {
                        Some(at) if at.chebyshev(me) == 1 => true,
                        Some(at) => {
                            let action =
                                step(play.game(), me, at).map_or(Action::Wait, Action::Move);
                            act(&mut play, action);
                            false
                        }
                        None => {
                            play.handle(Command::Explore, || 0);
                            false
                        }
                    }
                }) && play.game().retry_armed()
            }
            '3' => {
                // A few steps, then a hit or two to take back.
                let mut steps = 0;
                (0..80).any(|_| {
                    if play.game().is_over() {
                        return false;
                    }
                    let (hp, max) = play.game().player_hp();
                    if steps >= 4 && hp < max {
                        // Then three steps away, to take back.
                        let away = Dir::ALL.into_iter().find(|d| {
                            let mut at = play.game().player_pos();
                            (0..3).all(|_| {
                                at = at.step(*d);
                                play.game().map().tile(at).is_walkable()
                                    && play.game().entities().all(|(_, e)| e.pos != at)
                            })
                        });
                        let Some(d) = away else { return false };
                        for _ in 0..3 {
                            act(&mut play, Action::Move(d));
                        }
                        return !play.game().is_over();
                    }
                    let me = play.game().player_pos();
                    let action = bug_in_sight(play.game())
                        .and_then(|at| step(play.game(), me, at))
                        .map_or(Action::Wait, Action::Move);
                    if action == Action::Wait {
                        play.handle(Command::Explore, || 0);
                    } else {
                        act(&mut play, action);
                    }
                    steps += 1;
                    false
                })
            }
            _ => true,
        };
        if !ready || play.game().is_over() {
            continue;
        }
        // The walk ran still; the skill plays in full.
        play.set_options(Options::default());
        play.effects_mut().skip();
        let action = match role {
            '1' => Action::Skill {
                at: bug_in_sight(play.game()),
            },
            '2' => {
                let me = play.game().player_pos();
                let at = bug_in_sight(play.game())?;
                if frame == 0 {
                    play.tick(0);
                    return Some(Shot::Play(Box::new(play)));
                }
                Action::Move(step(play.game(), me, at)?)
            }
            _ => Action::Skill { at: None },
        };
        act(&mut play, action);
        // Keep the seed whose skill shows best: a second blow that landed,
        // a rewind over a few tiles.
        let shows = play.effects_mut().active().any(|(effect, _)| match effect {
            Effect::Echo { .. } | Effect::Scan { .. } => true,
            Effect::Swap { from, to, .. } => from.chebyshev(to) <= 6,
            Effect::Rewind { from, to, .. } => from.chebyshev(to) >= 2,
            _ => false,
        });
        if !shows {
            continue;
        }
        play.tick(0);
        play.tick(frame * 1000 / 30 + 10);
        return Some(Shot::Play(Box::new(play)));
    }
    None
}

/// The win's green build on `frame` (feature `p8-win`), rising from where
/// the player struck the Root Cause.
fn build_at(frame: u64) -> Option<Shot> {
    let mut play = win()?;
    let at = play.game().player_pos();
    play.set_options(Options::default());
    play.effects_mut().push(Effect::Build {
        at: root_cause_core::Pos::new(at.x + 1, at.y),
        seed: 7,
        still: false,
    });
    play.tick(0);
    play.tick(frame * 1000 / 30 + 10);
    Some(Shot::Play(Box::new(play)))
}

/// A win: start at the bottom, take the nearest symptom, then the Root
/// Cause.
fn win() -> Option<Play> {
    for seed in 0..200 {
        let mut play = start(seed, '2', MAX_DEPTH);
        for _ in 0..5_000 {
            let game = play.game();
            if game.is_over() {
                break;
            }
            let me = game.player_pos();
            let bugs: Vec<_> = game
                .entities()
                .filter(|(_, e)| e.pos != me && e.kind != Kind::LeakedBlock)
                .collect();
            let symptom = bugs
                .iter()
                .filter(|(_, e)| e.kind != Kind::RootCause)
                .min_by_key(|(_, e)| e.pos.chebyshev(me));
            let goal = symptom.or_else(|| bugs.first()).map(|(_, e)| e.pos);
            let action = goal
                .and_then(|at| step(game, me, at))
                .map_or(Action::Wait, Action::Move);
            act(&mut play, action);
        }
        if play.game().outcome() == Some(Outcome::Won) {
            return Some(play);
        }
    }
    None
}

/// `#rrggbb` for a color, or `-` for the terminal's own.
fn hex(color: Color) -> String {
    const NAMED: [(u8, u8, u8); 16] = [
        (0, 0, 0),
        (205, 49, 49),
        (13, 188, 121),
        (229, 229, 16),
        (36, 114, 200),
        (188, 63, 188),
        (17, 168, 205),
        (229, 229, 229),
        (102, 102, 102),
        (241, 76, 76),
        (35, 209, 139),
        (245, 245, 67),
        (59, 142, 234),
        (214, 112, 214),
        (41, 184, 219),
        (255, 255, 255),
    ];
    let indexed = |i: u8| -> (u8, u8, u8) {
        match i {
            0..=15 => NAMED[usize::from(i)],
            16..=231 => {
                let i = i - 16;
                let level = |x: u8| if x == 0 { 0 } else { 55 + x * 40 };
                (level(i / 36), level((i / 6) % 6), level(i % 6))
            }
            _ => {
                let g = 8 + (i - 232) * 10;
                (g, g, g)
            }
        }
    };
    let (r, g, b) = match color {
        Color::Reset => return "-".into(),
        Color::Rgb(r, g, b) => (r, g, b),
        Color::Indexed(i) => indexed(i),
        Color::Black => NAMED[0],
        Color::Red => NAMED[1],
        Color::Green => NAMED[2],
        Color::Yellow => NAMED[3],
        Color::Blue => NAMED[4],
        Color::Magenta => NAMED[5],
        Color::Cyan => NAMED[6],
        Color::Gray => NAMED[7],
        Color::DarkGray => NAMED[8],
        Color::LightRed => NAMED[9],
        Color::LightGreen => NAMED[10],
        Color::LightYellow => NAMED[11],
        Color::LightBlue => NAMED[12],
        Color::LightMagenta => NAMED[13],
        Color::LightCyan => NAMED[14],
        Color::White => NAMED[15],
    };
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The screen `shot` draws, one line per cell.
fn dump(shot: &Shot, args: &Args) -> String {
    let palette = Palette::new(args.mode);
    let mut terminal = match Terminal::new(TestBackend::new(args.width, args.height)) {
        Ok(t) => t,
        Err(e) => return format!("# no terminal: {e}\n"),
    };
    let drawn = terminal.draw(|f| match shot {
        Shot::Play(play) => f.render_widget(GameView::of(play, palette), f.area()),
        Shot::Pixels(depth) => {
            let area = f.area();
            let half = Rect {
                width: area.width / 2,
                ..area
            };
            let rest = Rect {
                x: half.width,
                width: area.width - half.width,
                ..area
            };
            let colors = DepthPalette::for_depth(*depth);
            let canvas = sample(
                *depth,
                usize::from(half.width),
                usize::from(area.height) * 2,
                0.0,
            );
            canvas.blit(
                half,
                f.buffer_mut(),
                Grade::for_mode(args.mode, false, &colors),
            );
            canvas.blit(
                rest,
                f.buffer_mut(),
                Grade::for_mode(args.mode, true, &colors),
            );
        }
    });
    if let Err(e) = drawn {
        return format!("# draw failed: {e}\n");
    }
    let buf = terminal.backend().buffer();
    let mut out = String::new();
    for y in 0..args.height {
        for x in 0..args.width {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_and_version_print_and_stop() {
        let parse_list = |list: &[&str]| parse(list.iter().map(|s| (*s).to_string()));
        assert!(matches!(parse_list(&["--help"]), Ok(Parsed::Print(text)) if text == HELP));
        assert!(matches!(
            parse_list(&["-V"]),
            Ok(Parsed::Print(text))
                if text == format!("root-cause-gallery {}", env!("CARGO_PKG_VERSION"))
        ));
        assert!(matches!(parse_list(&["--size", "80x24"]), Ok(Parsed::Run(a)) if a.width == 80));
        insta::assert_snapshot!("help", HELP);
    }
}
