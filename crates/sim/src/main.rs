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

use std::collections::VecDeque;
use std::process::ExitCode;

use root_cause_core::{Action, Cause, Dir, Game, ItemKind, Kind, Outcome, Pos, Tile};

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
        game.entities().any(|(_, e)| {
            e.pos == at && e.is_present() && !matches!(e.kind, Kind::Player | Kind::LeakedBlock)
        })
    });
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
    // Hit a bug standing next to us; leaked blocks only when they are in the way.
    // A Flaky Test that isn't there can't be hit: walking "into" it steps
    // onto its tile.
    if let Some(dir) = Dir::ALL.iter().copied().find(|d| {
        let at = me.step(*d);
        game.entities().any(|(_, e)| {
            e.pos == at && e.is_present() && !matches!(e.kind, Kind::Player | Kind::LeakedBlock)
        })
    }) {
        return Action::Move(dir);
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
    let map = game.map();
    let (w, h) = (map.width(), map.height());
    let index = |p: Pos| usize::try_from(p.y * w + p.x).ok();
    let size = usize::try_from(w * h).ok()?;
    let mut first: Vec<Option<Dir>> = vec![None; size];
    let mut seen = vec![false; size];
    let start = game.player_pos();
    seen[index(start)?] = true;
    let bug_at = |p: Pos| {
        game.entities().any(|(_, e)| {
            e.pos == p && e.is_present() && !matches!(e.kind, Kind::Player | Kind::LeakedBlock)
        })
    };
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
            if seen[i] || !map.tile(q).is_walkable() {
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
            if seen[i] || !map.tile(q).is_walkable() || upstream || (avoid_hazards && hazard) {
                continue;
            }
            seen[i] = true;
            first[i] = first[index(p)?].or(Some(dir));
            queue.push_back(q);
        }
    }
    None
}

fn play(seed: u64, max_turns: u32, explore: bool) -> Report {
    let mut game = Game::new_run(seed);
    let mut actions = 0u32;
    while !game.is_over() && game.turn() < max_turns && actions < max_turns * 4 {
        game.apply(choose(&game, explore));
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
    }
}

struct Options {
    runs: u64,
    first_seed: u64,
    max_turns: u32,
    verbose: bool,
    explore: bool,
}

fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut o = Options {
        runs: 100,
        first_seed: 0,
        max_turns: 5_000,
        verbose: false,
        explore: false,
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
            "--explore" => o.explore = true,
            "-h" | "--help" => {
                return Err(
                    "usage: root-cause-sim [--runs N] [--first-seed S] [--max-turns T] [--explore] [-v]"
                        .into(),
                );
            }
            other => return Err(format!("unknown argument: {other} (try --help)")),
        }
    }
    Ok(o)
}

fn main() -> ExitCode {
    let options = match parse(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let reports: Vec<Report> = (0..options.runs)
        .map(|i| {
            play(
                options.first_seed.wrapping_add(i),
                options.max_turns,
                options.explore,
            )
        })
        .collect();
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
    let count = |f: &dyn Fn(&Report) -> bool| reports.iter().filter(|r| f(r)).count();
    let total_turns: u64 = reports.iter().map(|r| u64::from(r.turns)).sum();
    let total_depth: u64 = reports.iter().map(|r| u64::from(r.depth)).sum();
    let n = reports.len().max(1) as u64;
    println!(
        "Root Cause sim (rules v{}{}): {} runs from seed {}: {} won, {} died, {} timed out; mean depth {}.{}, mean turns {}",
        root_cause_core::RULES_VERSION,
        if options.explore { ", exploring" } else { "" },
        reports.len(),
        options.first_seed,
        count(&|r| r.end == End::Won),
        count(&|r| matches!(r.end, End::Died(_))),
        count(&|r| r.end == End::TimedOut),
        total_depth / n,
        (total_depth * 10 / n) % 10,
        total_turns / n,
    );
    let mut causes: std::collections::BTreeMap<Cause, usize> = std::collections::BTreeMap::new();
    for r in &reports {
        if let End::Died(cause) = r.end {
            *causes.entry(cause).or_default() += 1;
        }
    }
    for (cause, deaths) in causes {
        println!("  killed by {}: {deaths}", cause.name());
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_are_reproducible() {
        let a = play(3, 2_000, false);
        let b = play(3, 2_000, false);
        assert_eq!((a.end, a.depth, a.turns), (b.end, b.depth, b.turns));
    }

    #[test]
    fn the_bot_gets_somewhere() {
        let deepest = (0..20).map(|s| play(s, 5_000, false).depth).max().unwrap();
        assert!(deepest >= 3, "the bot should clear a few depths");
    }

    #[test]
    fn exploring_never_gets_the_bot_stuck() {
        // Seeds that once walked back and forth forever: round a Memory
        // Leak's blocks, between exploring and the stairs, and against a
        // conveyor at a Flaky Test that wasn't there.
        let stuck = [0, 1, 4, 9, 17, 22, 24, 31, 80]
            .into_iter()
            .map(|s| play(s, 5_000, true))
            .filter(|r| r.end == End::TimedOut)
            .count();
        assert_eq!(stuck, 0);
    }
}
