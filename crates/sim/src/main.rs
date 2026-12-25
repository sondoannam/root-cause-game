//! Headless runs: `root-cause-sim [--runs N] [--first-seed S] [--max-turns T]
//! [--explore]`.
//!
//! A simple bot plays seeded runs straight through the core, with no screen.
//! It drinks coffee when hurt, runs sudo before a fight, picks up what it
//! walks over, hits any bug next to it, otherwise heads for the stairs and
//! takes them. By default it sees the whole map and walks straight there (a
//! robustness check, not a fair player, and the balance baseline). With
//! `--explore` it only knows what it has seen, like a player: it walks to
//! stairs it has seen and auto-explores until then. Any panic in the rules
//! fails the process; the summary line is for balancing.
//!
//! `--cast FILE.rcr` plays nothing either: it records the replay, as the
//! game shows it, as an asciinema (asciicast v2) file on stdout.
//!
//! `--report FILE...` plays nothing: it reads players' history and summary
//! files and prints the same report for them, per level and role.

mod cast;
mod report;

use std::collections::VecDeque;
use std::process::ExitCode;

use root_cause_core::cli::{Parsed, version_line};

use root_cause_core::{
    Action, BossState, Cause, Dir, Game, ItemKind, Kind, Outcome, Pos, Role, Severity, Tile,
};

/// How one run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Won,
    Died(Cause),
    /// Hit the turn limit with the run still going.
    TimedOut,
}

struct Report {
    seed: u64,
    end: End,
    depth: u32,
    turns: u32,
    /// The run, to save or play again.
    replay: root_cause_core::Replay,
}

/// A bug the bot can fight: there, and not Legacy Code, which no blow
/// kills.
fn fightable(e: &root_cause_core::Entity) -> bool {
    e.is_present() && !e.kind.is_unkillable() && !matches!(e.kind, Kind::Player | Kind::LeakedBlock)
}

/// Whether Legacy Code stands on `p`.
fn legacy_at(game: &Game, p: Pos) -> bool {
    game.entities()
        .any(|(_, e)| e.pos == p && e.kind == Kind::LegacyCode)
}

/// At the Root Cause: hit it while it is exposed, else clear its symptoms
/// and keep out of its reach. `None` when there is no Root Cause here or
/// nothing in particular to do about it.
fn at_the_root(game: &Game) -> Option<Action> {
    let (id, state) = game.boss()?;
    let me = game.player_pos();
    let boss = game.entity(id)?.pos;
    if matches!(state, BossState::Exposed(_)) {
        if boss.chebyshev(me) == 1 {
            return Dir::ALL
                .into_iter()
                .find(|d| me.step(*d) == boss)
                .map(Action::Move);
        }
        return step_to(game, |e| e.kind == Kind::RootCause).map(Action::Move);
    }
    // Fight its symptoms where they come to us, never next to it.
    // Fetch a symptom that stands by its side from a tile out of its reach.
    let bug_at = |p: Pos| game.entities().any(|(_, e)| e.pos == p && fightable(e));
    if let Some(dir) = step_avoiding(game, fightable, |p| p.chebyshev(boss) <= 1 && !bug_at(p)) {
        return Some(Action::Move(dir));
    }
    // A symptom that stays by its side has to be fetched all the same, once
    // it has had time to come to us.
    if game.turn().is_multiple_of(4)
        && let Some(dir) = step_to_bug(game)
    {
        return Some(Action::Move(dir));
    }
    // A symptom that blinked out can't come back while we stand on it, and
    // it shields the Root Cause until it does: make room.
    let on_absent = game
        .entities()
        .any(|(_, e)| e.pos == me && e.kind != Kind::Player && !e.is_present());
    // Nothing to fight yet: wait out of its reach.
    if boss.chebyshev(me) <= 1 || on_absent {
        let away = Dir::ALL.into_iter().find(|d| {
            let p = me.step(*d);
            p.chebyshev(boss) > 1
                && game.map().tile(p).is_walkable()
                && game.entities().all(|(_, e)| e.pos != p)
        });
        return Some(away.map_or(Action::Wait, Action::Move));
    }
    Some(Action::Wait)
}

/// The bot's next action.
fn choose(game: &Game, explore: bool) -> Action {
    let me = game.player_pos();
    let slot_of = |kind| game.inventory().iter().position(|k| *k == kind);
    // Drink coffee when hurt.
    if game.player_hp().0 <= 8
        && let Some(slot) = slot_of(ItemKind::Coffee)
    {
        return Action::Use { slot, dir: None };
    }
    let bug_next_to_me = Dir::ALL.iter().any(|d| {
        let at = me.step(*d);
        game.entities().any(|(_, e)| e.pos == at && fightable(e))
    });
    // Roll back out of trouble, or arm Retry before a blow.
    if game.skill_cooldown() == 0 {
        match game.role() {
            Some(Role::Sre)
                if game.player_hp().0 <= 6
                    && game
                        .rollback_to()
                        .is_some_and(|(_, hp)| hp > game.player_hp().0) =>
            {
                return Action::Skill { at: None };
            }
            Some(Role::Backend) if bug_next_to_me && !game.retry_armed() => {
                return Action::Skill { at: None };
            }
            _ => {}
        }
    }
    // Run sudo just before a fight.
    if bug_next_to_me
        && game.sudo_turns() == 0
        && let Some(slot) = slot_of(ItemKind::Sudo)
    {
        return Action::Use { slot, dir: None };
    }
    // Reap a defunct Zombie Process before it gets up.
    if game
        .entities()
        .any(|(_, e)| e.is_defunct() && e.pos.chebyshev(me) <= 1)
    {
        return Action::Reap;
    }
    // Pick up whatever lies underfoot.
    if game.items().any(|(p, _)| p == me) && game.inventory().len() < 10 {
        return Action::PickUp;
    }
    // Fight the Root Cause's symptoms away from it: it hits whoever stands
    // next to it while they live.
    if let Some((id, state)) = game.boss()
        && !matches!(state, BossState::Exposed(_))
        && let Some(boss) = game.entity(id).map(|e| e.pos)
        && boss.chebyshev(me) <= 1
        && let Some(dir) = Dir::ALL.into_iter().find(|d| {
            let p = me.step(*d);
            p.chebyshev(boss) > 1
                && game.map().tile(p).is_walkable()
                && game.entities().all(|(_, e)| e.pos != p)
        })
    {
        return Action::Move(dir);
    }
    // Hit a bug standing next to us; leaked blocks only when they are in the way.
    // A Flaky Test that isn't there can't be hit: walking "into" it steps
    // onto its tile.
    if let Some(dir) = Dir::ALL.iter().copied().find(|d| {
        let at = me.step(*d);
        game.entities().any(|(_, e)| e.pos == at && fightable(e))
    }) {
        return Action::Move(dir);
    }
    if let Some(action) = at_the_root(game) {
        return action;
    }
    // Legacy Code next to us can't be beaten: take the stairs if we stand
    // on them, else step to the first free tile away from it.
    let near_legacy = |p: Pos| Dir::ALL.iter().any(|d| legacy_at(game, p.step(*d)));
    if near_legacy(me) && game.map().tile(me) == Tile::StairsDown {
        return Action::Descend;
    }
    if near_legacy(me) {
        let away = Dir::ALL.iter().copied().find(|d| {
            let p = me.step(*d);
            game.map().tile(p).is_walkable()
                && !near_legacy(p)
                && game.entities().all(|(_, e)| e.pos != p)
        });
        if let Some(dir) = away {
            return Action::Move(dir);
        }
    }
    // Close in on an Off-by-one two steps away, so it backs into a corner
    // instead of lunging at our back.
    if let Some((_, e)) = game
        .entities()
        .find(|(_, e)| e.kind == Kind::OffByOne && e.pos.chebyshev(me) == 2)
    {
        let dir = Dir::ALL.iter().copied().find(|d| {
            me.step(*d).chebyshev(e.pos) == 1 && game.map().tile(me.step(*d)).is_walkable()
        });
        if let Some(dir) = dir {
            return Action::Move(dir);
        }
    }
    if game.map().tile(me) == Tile::StairsDown {
        return Action::Descend;
    }
    if !explore {
        return first_step_to_stairs(game)
            .or_else(|| step_to_bug(game))
            .map_or(Action::Wait, Action::Move);
    }
    // Like a player: walk to the stairs once seen (`>`), explore until
    // then (`x`). Seen stairs with no way there (a Memory Leak's block on
    // them or across the way) mean breaking through, not exploring on: the
    // two pull opposite ways and the bot would pace forever.
    let stairs_known = game
        .explored()
        .iter()
        .any(|p| game.map().tile(p) == Tile::StairsDown);
    let step = match game.stairs_step() {
        Some(dir) => Some(dir),
        None if stairs_known => None,
        None => game.explore_step(),
    };
    if let Some(dir) = step {
        return Action::Move(dir);
    }
    // Both stuck, most likely behind a Memory Leak's blocks: break through
    // one next to us, else take the whole-map route, which walks into
    // whatever is in the way.
    if let Some(dir) = Dir::ALL.iter().copied().find(|d| {
        let at = me.step(*d);
        game.entities()
            .any(|(_, e)| e.pos == at && e.kind == Kind::LeakedBlock)
    }) {
        return Action::Move(dir);
    }
    first_step_to_stairs(game)
        .or_else(|| step_to_bug(game))
        .map_or(Action::Wait, Action::Move)
}

/// With no way to the stairs (a transaction room locked around us), the
/// first step towards the nearest bug that is there, to finish it.
fn step_to_bug(game: &Game) -> Option<Dir> {
    step_to(game, fightable)
}

/// The first step towards the nearest entity that `wanted` picks.
fn step_to(game: &Game, wanted: impl Fn(&root_cause_core::Entity) -> bool) -> Option<Dir> {
    step_avoiding(game, wanted, |_| false)
}

/// Like [`step_to`], never through a tile `avoid` picks.
fn step_avoiding(
    game: &Game,
    wanted: impl Fn(&root_cause_core::Entity) -> bool,
    avoid: impl Fn(Pos) -> bool,
) -> Option<Dir> {
    let map = game.map();
    let (w, h) = (map.width(), map.height());
    let index = |p: Pos| usize::try_from(p.y * w + p.x).ok();
    let size = usize::try_from(w * h).ok()?;
    let mut first: Vec<Option<Dir>> = vec![None; size];
    let mut seen = vec![false; size];
    let start = game.player_pos();
    seen[index(start)?] = true;
    let bug_at = |p: Pos| game.entities().any(|(_, e)| e.pos == p && wanted(e));
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        if p != start && bug_at(p) {
            return first[index(p)?];
        }
        for dir in Dir::ALL {
            let q = p.step(dir);
            let Some(i) = index(q).filter(|_| map.contains(q)) else {
                continue;
            };
            // Legacy Code can't be beaten, so no way leads through it.
            if seen[i] || !map.tile(q).is_walkable() || avoid(q) || legacy_at(game, q) {
                continue;
            }
            seen[i] = true;
            first[i] = first[index(p)?].or(Some(dir));
            queue.push_back(q);
        }
    }
    None
}

/// Breadth-first search to the stairs. Bugs and leaked blocks do not block
/// the way: walking into one attacks it. Fire, Kernel space and conveyors
/// (a walk against one never gets anywhere) do, unless there is no other
/// way.
fn first_step_to_stairs(game: &Game) -> Option<Dir> {
    step_to_stairs(game, true).or_else(|| step_to_stairs(game, false))
}

fn step_to_stairs(game: &Game, avoid_hazards: bool) -> Option<Dir> {
    let map = game.map();
    let (w, h) = (map.width(), map.height());
    let index = |p: Pos| usize::try_from(p.y * w + p.x).ok();
    let size = usize::try_from(w * h).ok()?;
    let mut first: Vec<Option<Dir>> = vec![None; size];
    let mut seen = vec![false; size];
    let start = game.player_pos();
    seen[index(start)?] = true;
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        if map.tile(p) == Tile::StairsDown {
            return first[index(p)?];
        }
        for dir in Dir::ALL {
            let q = p.step(dir);
            let Some(i) = index(q).filter(|_| map.contains(q)) else {
                continue;
            };
            let hazard = game.fields().is_burning(q)
                || (map.tile(q) == Tile::Privileged && game.sudo_turns() == 0)
                || map.tile(q).conveys().is_some();
            // Even with no other way, a step against a conveyor's flow is
            // carried straight back.
            let upstream = map
                .tile(q)
                .conveys()
                .is_some_and(|flow| flow.delta().0 * dir.delta().0 < 0);
            if seen[i]
                || !map.tile(q).is_walkable()
                || upstream
                // Slow as it is, Legacy Code steps in front of a way that
                // passes right by it: keep a tile clear of it.
                || Dir::ALL.iter().any(|d| legacy_at(game, q.step(*d)))
                || legacy_at(game, q)
                || (avoid_hazards && hazard)
            {
                continue;
            }
            seen[i] = true;
            first[i] = first[index(p)?].or(Some(dir));
            queue.push_back(q);
        }
    }
    None
}

/// Actions looked back on to tell that the bot is pacing.
const PACING_WINDOW: usize = 60;
/// At most this many tiles in the window counts as pacing.
const PACING_TILES: usize = 6;
/// Actions with nothing new seen, on one depth, that count as stuck.
const STALL_ACTIONS: u32 = 150;
/// Actions the bot pushes through on the whole-map route once it paces.
const PUSH_THROUGH: u32 = 30;

#[cfg(test)]
fn play(seed: u64, max_turns: u32, explore: bool, role: Option<Role>) -> Report {
    play_at(seed, max_turns, explore, role, Severity::Sev4)
}

fn play_at(
    seed: u64,
    max_turns: u32,
    explore: bool,
    role: Option<Role>,
    severity: Severity,
) -> Report {
    let mut game = role.map_or_else(
        || Game::new_run_at(seed, severity),
        |r| Game::new_run_as_at(seed, r, severity),
    );
    let mut actions = 0u32;
    // Where the bot stood lately. Pacing over a few tiles (a Merge
    // Conflict mirroring every step, say) means exploring has stalled: take
    // the whole-map route for a while, as a player would just push through.
    let mut recent: VecDeque<Pos> = VecDeque::new();
    let mut push_through = 0u32;
    // The last time the bot saw something new or went down, and what it
    // had seen then: a long stretch with nothing new is stuck too, however
    // many tiles it walks.
    let mut progress = (0u32, 0u32, 0usize);
    while !game.is_over() && game.turn() < max_turns && actions < max_turns * 4 {
        let mut tiles: Vec<Pos> = recent.iter().copied().collect();
        tiles.sort_unstable();
        tiles.dedup();
        let seen = (game.depth(), game.explored().iter().count());
        if (progress.0, progress.2) != (seen.0, seen.1) {
            progress = (seen.0, actions, seen.1);
        }
        let stalled = actions.saturating_sub(progress.1) > STALL_ACTIONS;
        if (recent.len() == PACING_WINDOW && tiles.len() <= PACING_TILES) || stalled {
            push_through = PUSH_THROUGH;
            recent.clear();
            progress.1 = actions;
        }
        game.apply(choose(&game, explore && push_through == 0));
        push_through = push_through.saturating_sub(1);
        recent.push_back(game.player_pos());
        if recent.len() > PACING_WINDOW {
            recent.pop_front();
        }
        actions += 1;
    }
    let end = match game.outcome() {
        Some(Outcome::Won) => End::Won,
        Some(Outcome::Died { killer }) => End::Died(killer),
        None => End::TimedOut,
    };
    Report {
        seed,
        end,
        depth: game.depth(),
        turns: game.turn(),
        replay: game
            .replay()
            .expect("a bot run is its seed and its actions"),
    }
}

struct Options {
    runs: u64,
    first_seed: u64,
    max_turns: u32,
    verbose: bool,
    explore: bool,
    /// The roles to play, one summary each; `None` plays without one.
    roles: Vec<Option<Role>>,
    /// A folder to save every run's replay in.
    record: Option<std::path::PathBuf>,
    /// The severity level to play at.
    severity: Severity,
    /// Players' history or summary files to report on, instead of playing.
    report: Vec<std::path::PathBuf>,
    /// A replay to record as a cast, instead of playing.
    cast: Option<std::path::PathBuf>,
    /// The cast's columns and rows.
    size: (u16, u16),
    /// The cast's milliseconds per action.
    speed_ms: u64,
}

/// What `--help` prints.
const HELP: &str = "\
The Root Cause bot: plays many runs and reports how they went.

usage: root-cause-sim [--runs N] [--first-seed S] [--max-turns T] [--explore]
                      [--role frontend|backend|sre|data|all]
                      [--severity SEV4|SEV3|SEV2|SEV1] [--record DIR] [-v]
       root-cause-sim --report FILE...
       root-cause-sim --cast FILE.rcr [--size WxH] [--speed MS] > FILE.cast

  --runs N          how many runs, on seeds S, S+1, ... (default 100)
  --first-seed S    the first seed (default 0)
  --max-turns T     stop a run after T turns (default 5000)
  --explore         see only what a player would, and auto-explore;
                    without it the bot sees the whole map
  --role ROLE       play one role, or all four in turn
  --severity LEVEL  play at this severity
  --record DIR      save each run's replay in DIR
  -v, --verbose     a line for every run
  --cast FILE.rcr   play nothing: write the replay as an asciinema
                    recording (asciicast v2) to stdout
  --size WxH        the recording's columns and rows (default 80x24)
  --speed MS        milliseconds per action: 400, 200, 100, 50 or 25
                    (default 100)
  --report FILE...  play nothing: report on players' runs in history.jsonl
                    and telemetry.jsonl files, in the bot's format
  -h, --help        print this and stop
  -V, --version     print the version and stop";

fn parse(mut args: impl Iterator<Item = String>) -> Result<Parsed<Options>, String> {
    let mut o = Options {
        runs: 100,
        first_seed: 0,
        max_turns: 5_000,
        verbose: false,
        explore: false,
        roles: vec![None],
        record: None,
        severity: Severity::Sev4,
        report: Vec::new(),
        cast: None,
        size: (80, 24),
        speed_ms: 100,
    };
    while let Some(arg) = args.next() {
        let mut number = |name: &str| -> Result<u64, String> {
            let v = args.next().ok_or(format!("{name} needs a number"))?;
            v.parse().map_err(|_| format!("{name}: not a number: {v}"))
        };
        match arg.as_str() {
            "--runs" => o.runs = number("--runs")?,
            "--first-seed" => o.first_seed = number("--first-seed")?,
            "--max-turns" => {
                o.max_turns =
                    u32::try_from(number("--max-turns")?).map_err(|_| "--max-turns: too big")?;
            }
            "-v" | "--verbose" => o.verbose = true,
            "--severity" => {
                let name = args.next().ok_or("--severity needs a level")?;
                o.severity =
                    Severity::parse(&name).ok_or(format!("--severity: no such level: {name}"))?;
            }
            "--record" => {
                o.record = Some(args.next().ok_or("--record needs a folder")?.into());
            }
            "--explore" => o.explore = true,
            "--cast" => o.cast = Some(args.next().ok_or("--cast needs a replay file")?.into()),
            "--speed" => o.speed_ms = number("--speed")?,
            "--size" => {
                let v = args.next().ok_or("--size needs WxH")?;
                o.size = v
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                    .ok_or(format!("--size: not WxH: {v}"))?;
            }
            "--report" => {
                o.report = args.by_ref().map(Into::into).collect();
                if o.report.is_empty() {
                    return Err("--report needs at least one file".into());
                }
            }
            "--role" => {
                let name = args.next().ok_or("--role needs a role")?.to_lowercase();
                o.roles = if name == "all" {
                    Role::ALL.into_iter().map(Some).collect()
                } else {
                    let role = Role::ALL
                        .into_iter()
                        .find(|r| r.name().to_lowercase() == name)
                        .ok_or(format!("--role: no such role: {name}"))?;
                    vec![Some(role)]
                };
            }
            "-h" | "--help" => return Ok(Parsed::Print(HELP.into())),
            "-V" | "--version" => return Ok(Parsed::Print(version_line("root-cause-sim"))),
            other => return Err(format!("unknown argument: {other} (try --help)")),
        }
    }
    Ok(Parsed::Run(o))
}

fn main() -> ExitCode {
    let options = match parse(std::env::args().skip(1)) {
        Ok(Parsed::Run(o)) => o,
        Ok(Parsed::Print(text)) => {
            println!("{text}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    if let Some(path) = &options.cast {
        return cast_file(path, &options);
    }
    if !options.report.is_empty() {
        return report_files(&options.report);
    }
    let mut saved = true;
    for role in options.roles.clone() {
        saved &= summarize(&options, role);
    }
    if saved {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Writes the recording of the replay at `path` to stdout.
fn cast_file(path: &std::path::Path, options: &Options) -> ExitCode {
    let recorded = std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|text| root_cause_core::Replay::parse(&text).map_err(|e| e.to_string()))
        .and_then(|replay| {
            let title = format!(
                "Root Cause: {}",
                path.file_stem()
                    .map_or_else(String::new, |s| s.to_string_lossy().into())
            );
            cast::record(
                replay,
                &title,
                cast::CastOptions {
                    width: options.size.0,
                    height: options.size.1,
                    speed_ms: options.speed_ms,
                },
            )
        });
    match recorded {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("--cast: {}: {e}", path.display());
            ExitCode::FAILURE
        }
    }
}

/// Prints the report on the players' runs in `files`.
fn report_files(files: &[std::path::PathBuf]) -> ExitCode {
    let mut all = Vec::new();
    for path in files {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) => {
                eprintln!("--report: {}: {e}", path.display());
                return ExitCode::FAILURE;
            }
        };
        let (runs, skipped) = report::read(&text);
        if skipped > 0 {
            eprintln!(
                "--report: {}: {skipped} lines are not runs, skipped",
                path.display()
            );
        }
        all.push(runs);
    }
    print!("{}", report::render_players(&report::merge(all)));
    ExitCode::SUCCESS
}

/// Saves each run's replay in `dir`, named by its seed code and role;
/// false if any could not be saved.
fn record(dir: &std::path::Path, role: Option<Role>, reports: &[Report]) -> bool {
    if let Err(e) = std::fs::create_dir_all(dir) {
        eprintln!("--record: {}: {e}", dir.display());
        return false;
    }
    let mut saved = true;
    let role = role.map_or("none", |r| r.name()).to_lowercase();
    for r in reports {
        let name = format!("{}-{role}.rcr", root_cause_core::seed::label(r.seed));
        let path = dir.join(name);
        if let Err(e) = std::fs::write(&path, r.replay.to_text()) {
            eprintln!("--record: {}: {e}", path.display());
            saved = false;
        }
    }
    saved
}

/// Plays the runs as `role` and prints what came of them; false if
/// replays asked for could not all be saved.
fn summarize(options: &Options, role: Option<Role>) -> bool {
    let reports: Vec<Report> = (0..options.runs)
        .map(|i| {
            play_at(
                options.first_seed.wrapping_add(i),
                options.max_turns,
                options.explore,
                role,
                options.severity,
            )
        })
        .collect();
    let saved = options
        .record
        .as_ref()
        .is_none_or(|dir| record(dir, role, &reports));
    if options.verbose {
        for r in &reports {
            println!(
                "seed {:>6}  {:<22}  depth {}  turn {}",
                r.seed,
                format!("{:?}", r.end),
                r.depth,
                r.turns
            );
        }
    }
    let runs: Vec<report::Run> = reports
        .iter()
        .map(|r| report::Run {
            severity: options.severity.name().into(),
            role: role.map(|r| r.name().to_string()),
            end: match r.end {
                End::Won => report::RunEnd::Won,
                End::Died(cause) => report::RunEnd::Died(cause.name().to_string()),
                End::TimedOut => report::RunEnd::TimedOut,
            },
            depth: r.depth,
            turns: r.turns,
            seed: Some(root_cause_core::seed::label(r.seed)),
        })
        .collect();
    let title = format!(
        "Root Cause sim (rules v{}, {}{}{}), from seed {}",
        root_cause_core::RULES_VERSION,
        options.severity.name(),
        if options.explore { ", exploring" } else { "" },
        role.map_or_else(String::new, |r| format!(", {}", r.name())),
        options.first_seed,
    );
    print!("{}", report::render(&title, &runs));
    saved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_and_version_print_and_stop() {
        let parse_list = |list: &[&str]| parse(list.iter().map(|s| (*s).to_string()));
        for flag in ["-h", "--help"] {
            assert!(matches!(
                parse_list(&["--runs", "5", flag]),
                Ok(Parsed::Print(text)) if text == HELP
            ));
        }
        for flag in ["-V", "--version"] {
            assert!(matches!(
                parse_list(&[flag]),
                Ok(Parsed::Print(text))
                    if text == format!("root-cause-sim {}", env!("CARGO_PKG_VERSION"))
            ));
        }
        assert!(matches!(
            parse_list(&["--runs", "5"]),
            Ok(Parsed::Run(o)) if o.runs == 5
        ));
        insta::assert_snapshot!("help", HELP);
    }

    /// Feature p6-balance: `--report` takes the files after it.
    #[test]
    fn report_takes_files() {
        let parse_list = |list: &[&str]| parse(list.iter().map(|s| (*s).to_string()));
        let Ok(Parsed::Run(o)) = parse_list(&["--report", "a.jsonl", "b.jsonl"]) else {
            panic!("--report with files is a run");
        };
        assert_eq!(
            o.report,
            [std::path::PathBuf::from("a.jsonl"), "b.jsonl".into()]
        );
        assert!(parse_list(&["--report"]).is_err());
        let Ok(Parsed::Run(o)) =
            parse_list(&["--cast", "a.rcr", "--size", "100x30", "--speed", "50"])
        else {
            panic!("--cast with a file is a run");
        };
        assert_eq!((o.size, o.speed_ms), ((100, 30), 50));
        assert!(parse_list(&["--size", "100"]).is_err());
    }

    #[test]
    fn the_bot_clears_staging_on_every_role() {
        for role in Role::ALL {
            for explore in [false, true] {
                let mut game = Game::staging(role);
                let mut left = false;
                for _ in 0..1_000 {
                    if game.is_over() {
                        break;
                    }
                    let events = game.apply(choose(&game, explore));
                    if events.contains(&root_cause_core::Event::LeftStaging) {
                        left = true;
                        break;
                    }
                }
                assert!(
                    left,
                    "{} (explore {explore}) did not clear staging: {:?} at {:?}, turn {}",
                    role.name(),
                    game.outcome(),
                    game.player_pos(),
                    game.turn()
                );
            }
        }
    }

    #[test]
    fn runs_are_reproducible() {
        let a = play(3, 2_000, false, None);
        let b = play(3, 2_000, false, None);
        assert_eq!((a.end, a.depth, a.turns), (b.end, b.depth, b.turns));
    }

    #[test]
    fn the_bot_gets_somewhere() {
        let deepest = (0..20)
            .map(|s| play(s, 5_000, false, None).depth)
            .max()
            .unwrap();
        assert!(deepest >= 3, "the bot should clear a few depths");
    }

    #[test]
    fn exploring_never_gets_the_bot_stuck() {
        // Seeds that once walked back and forth forever: round a Memory
        // Leak's blocks, between exploring and the stairs, against a
        // conveyor at a Flaky Test that wasn't there, in front of a Merge
        // Conflict mirroring every step, behind timeout doors that shut the
        // only way on, and along a queue lane blocked by a sleeping Deadlock.
        let stuck = [0, 1, 4, 9, 17, 22, 24, 31, 75, 80, 473, 494, 780]
            .into_iter()
            .map(|s| play(s, 5_000, true, None))
            .filter(|r| r.end == End::TimedOut)
            .count();
        assert_eq!(stuck, 0);
    }

    /// Feature p5-replay: a run's replay, written out and read back,
    /// plays to the same end on the same turn.
    #[test]
    fn bot_runs_replay_to_the_same_end() {
        for role in [None, Some(Role::Frontend), Some(Role::Data)] {
            for seed in 0..4 {
                let run = play(seed, 3_000, seed % 2 == 0, role);
                let text = run.replay.to_text();
                let again = root_cause_core::Replay::parse(&text)
                    .unwrap()
                    .play_out()
                    .unwrap();
                assert_eq!(
                    (again.outcome(), again.depth(), again.turn()),
                    (
                        match run.end {
                            End::Won => Some(Outcome::Won),
                            End::Died(killer) => Some(Outcome::Died { killer }),
                            End::TimedOut => None,
                        },
                        run.depth,
                        run.turns
                    ),
                    "seed {seed} as {role:?}"
                );
            }
        }
    }

    /// Feature p5-replay: recorded bot runs, kept in `golden/`, still play
    /// to the end they had. A rules change refuses them all: record them
    /// again with `root-cause-sim --record` (see `golden/README.md`).
    #[test]
    fn golden_replays_play_to_their_end() {
        use root_cause_core::{Cause, Kind};
        let cases: [(&str, &str, Outcome, u32, u32); 4] = [
            (
                "0000-0019-frontend",
                include_str!("../golden/0000-0019-frontend.rcr"),
                Outcome::Won,
                8,
                1544,
            ),
            (
                "0000-0018-backend",
                include_str!("../golden/0000-0018-backend.rcr"),
                Outcome::Won,
                8,
                1073,
            ),
            (
                "0000-0003-sre",
                include_str!("../golden/0000-0003-sre.rcr"),
                Outcome::Died {
                    killer: Cause::Bug(Kind::Heisenbug),
                },
                8,
                568,
            ),
            (
                "0000-0007-none",
                include_str!("../golden/0000-0007-none.rcr"),
                Outcome::Died {
                    killer: Cause::Bug(Kind::Spinlock),
                },
                8,
                507,
            ),
        ];
        for (name, text, outcome, depth, turn) in cases {
            let replay = root_cause_core::Replay::parse(text).expect(name);
            let game = replay.play_out().unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(
                (game.outcome(), game.depth(), game.turn()),
                (Some(outcome), depth, turn),
                "{name}"
            );
        }
    }

    #[test]
    fn the_bot_plays_every_role() {
        for role in Role::ALL {
            let deepest = (0..10)
                .map(|s| play(s, 5_000, false, Some(role)).depth)
                .max()
                .unwrap();
            assert!(deepest >= 3, "{} should clear a few depths", role.name());
        }
    }
}
