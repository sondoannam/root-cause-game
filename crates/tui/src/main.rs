//! Local terminal front end: `root-cause [--seed CODE] [--keys FILE]
//! [--replay FILE]`.
//!
//! Keys changed on the help screen (`?`) are saved to a keys file and read
//! back at the next start: `--keys FILE`, else `keys.conf` in
//! `$XDG_CONFIG_HOME/root-cause`, `~/.config/root-cause` or, on Windows,
//! `%APPDATA%\root-cause`. Options set on the options screen (`o`) go to
//! `options.conf` in the same folder as the keys file. Finished runs go to
//! `history.jsonl` there (the last 200, replays inside), and each run's
//! replay to `replays/` (the newest 200 files). `--replay FILE` watches one.
//! Codex pages opened go to `codex.txt` there, and a summary of each finished
//! run to `telemetry.jsonl` (the newest 1000), which never leaves the
//! machine unless the player says yes and the build has a collector.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyModifiers,
    MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Position, Rect};
use root_cause_core::cli::{Parsed, version_line};
use root_cause_ui::{
    ColorMode, Flow, GameView, Key, Keymap, Mouse, MouseKind, Options, Palette, Play,
};

fn main() -> io::Result<()> {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(Parsed::Run(args)) => args,
        Ok(Parsed::Print(text)) => {
            println!("{text}");
            return Ok(());
        }
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };
    let mode = ColorMode::detect(
        std::env::var("COLORTERM").ok().as_deref(),
        std::env::var("TERM").ok().as_deref(),
    );
    let mut play = match &args.replay {
        Some(path) => watch(path).unwrap_or_else(|message| {
            eprintln!("{message}");
            std::process::exit(2);
        }),
        None => Play::titled(args.seed),
    };
    let keys = args.keys.or_else(default_keys_file);
    let replays = keys
        .as_deref()
        .and_then(Path::parent)
        .map(|dir| dir.join("replays"));
    let options = keys.as_deref().map(options_file);
    // A file that could not be read is left as it is: saving over it would
    // lose whatever in it was still good.
    let keys = keys.filter(|path| load_keys(&mut play, path));
    let options = options.filter(|path| load_options(&mut play, path));
    let history = keys.as_deref().map(|k| k.with_file_name("history.jsonl"));
    let history = history.filter(|path| load_history(&mut play, path));
    let codex = keys.as_deref().map(|k| k.with_file_name("codex.txt"));
    let codex = codex.filter(|path| {
        load(
            &mut play,
            path,
            "codex",
            |text| Ok::<_, String>(root_cause_ui::Codex::parse(text)),
            Play::set_codex,
        )
    });
    let telemetry = keys.as_deref().map(|k| k.with_file_name("telemetry.jsonl"));
    play.set_keeps_summaries(telemetry.is_some());
    let files = Files {
        keys: keys.as_deref(),
        options: options.as_deref(),
        replays: replays.as_deref(),
        history: history.as_deref(),
        codex: codex.as_deref(),
        telemetry: telemetry.as_deref(),
    };
    ratatui::run(|terminal| {
        execute!(io::stdout(), EnableMouseCapture)?;
        let result = run(terminal, play, Palette::new(mode), files);
        execute!(io::stdout(), DisableMouseCapture)?;
        result
    })
}

/// The keys file used when `--keys` is not given.
fn default_keys_file() -> Option<PathBuf> {
    let var = |name| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let dir = var("XDG_CONFIG_HOME")
        .or_else(|| var("HOME").map(|h| h.join(".config")))
        .or_else(|| var("APPDATA"))?;
    Some(dir.join("root-cause").join("keys.conf"))
}

/// The options file that goes with the keys file at `keys`: `options.conf`
/// beside it, or `root-cause-options.conf` when the keys file already has
/// that name.
fn options_file(keys: &Path) -> PathBuf {
    let options = keys.with_file_name("options.conf");
    if options == keys {
        keys.with_file_name("root-cause-options.conf")
    } else {
        options
    }
}

/// Where the player's settings and replays are saved, when there is
/// anywhere.
#[derive(Clone, Copy)]
struct Files<'a> {
    keys: Option<&'a Path>,
    options: Option<&'a Path>,
    replays: Option<&'a Path>,
    history: Option<&'a Path>,
    codex: Option<&'a Path>,
    telemetry: Option<&'a Path>,
}

/// Uses the history in `path`. Lines that do not read are skipped and the
/// log says how many; then the file is not saved over, so they are not
/// lost. Whether it may be saved over.
fn load_history(play: &mut Play, path: &Path) -> bool {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return true,
        Err(e) => {
            play.note(format!(
                "{}: {e}; runs are not kept this time.",
                path.display()
            ));
            return false;
        }
    };
    let (history, skipped) = root_cause_ui::History::parse(&text);
    play.set_history(history);
    if skipped > 0 {
        play.note(format!(
            "{}: {skipped} runs did not read; the file is left as it is.",
            path.display()
        ));
    }
    skipped == 0
}

/// The wall clock, in seconds since 1970.
fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A session watching the replay in the file at `path`.
fn watch(path: &Path) -> Result<Play, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    root_cause_core::Replay::parse(&text)
        .and_then(Play::watching)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Replay files kept in the replays folder.
const KEEP_REPLAYS: usize = 200;

/// Deletes the oldest replay files in `dir` beyond `keep`. Only files this
/// game wrote: names that start with a number and end in `.rcr`.
fn prune_replays(dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut ours: Vec<(u64, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?;
            let stem = name.strip_suffix(".rcr")?;
            let secs = stem.split('-').next()?.parse().ok()?;
            Some((secs, path))
        })
        .collect();
    if ours.len() <= keep {
        return;
    }
    ours.sort();
    for (_, path) in &ours[..ours.len() - keep] {
        let _ = std::fs::remove_file(path);
    }
}

/// Saves a finished run's replay in `dir`, named by when it ended, its
/// seed and its role, and says in the log where.
fn keep_replay(play: &mut Play, dir: Option<&Path>, replay: &root_cause_core::Replay) {
    let Some(dir) = dir else {
        play.note("This run's replay is not saved: there is no settings folder.".into());
        return;
    };
    let secs = now_secs();
    let role = replay.role.map_or("none", |r| r.name()).to_lowercase();
    let name = format!(
        "{secs}-{}-{role}.rcr",
        root_cause_core::seed::label(replay.seed)
    );
    // Two sessions can finish the same seed and role in the same second:
    // the second takes the next free name rather than replace the first.
    let path = (1..)
        .map(|n| match n {
            1 => dir.join(&name),
            n => dir.join(name.replace(".rcr", &format!("-{n}.rcr"))),
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(&name));
    prune_replays(dir, KEEP_REPLAYS - 1);
    match save(&path, &replay.to_text()) {
        Ok(()) => play.note(format!(
            "Replay saved: {} (root-cause --replay FILE)",
            path.display()
        )),
        Err(e) => play.note(format!(
            "Could not save the replay to {}: {e}",
            path.display()
        )),
    }
}

/// Uses the options in `path`, the way [`load_keys`] does.
fn load_options(play: &mut Play, path: &Path) -> bool {
    load(play, path, "options", Options::parse, Play::set_options)
}

/// Uses the keys in `path`, if it exists. A file that cannot be read or
/// says something wrong leaves the default keys, the log says why, and the
/// answer is false: the file must not be saved over.
fn load_keys(play: &mut Play, path: &Path) -> bool {
    load(play, path, "keys", Keymap::parse, Play::set_keymap)
}

/// Reads the settings file at `path` with `parse` and hands the result to
/// `apply`. Whether the file may be saved over: true when it was read or
/// does not exist yet.
fn load<T>(
    play: &mut Play,
    path: &Path,
    what: &str,
    parse: impl Fn(&str) -> Result<T, String>,
    apply: impl Fn(&mut Play, T),
) -> bool {
    let why = match std::fs::read_to_string(path) {
        Ok(text) => match parse(&text) {
            Ok(settings) => {
                apply(play, settings);
                return true;
            }
            Err(why) => why,
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => return true,
        Err(e) => e.to_string(),
    };
    play.note(format!(
        "{}: {why}; using the default {what}, and leaving the file as it is.",
        path.display()
    ));
    false
}

/// Writes `text` to a settings file at `path`, making its folder if needed.
/// The text goes to a file beside it first, then takes its place, so an
/// interrupted save leaves the old file whole.
fn save(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    // A part file of this process's own, so two sessions saving at once
    // do not write into each other's.
    let mut part = path.as_os_str().to_owned();
    part.push(format!(".{}.part", std::process::id()));
    std::fs::write(&part, text)?;
    std::fs::rename(&part, path)
}

fn run(
    terminal: &mut DefaultTerminal,
    mut play: Play,
    palette: Palette,
    files: Files,
) -> io::Result<()> {
    let start = Instant::now();
    let now_ms = || u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    loop {
        play.set_now(now_secs());
        play.tick(now_ms());
        if let Some(replay) = play.take_finished_run(now_secs()) {
            keep_replay(&mut play, files.replays, &replay);
        }
        if let Some(text) = play.take_history_change() {
            keep(&mut play, files.history, &text, "runs");
        }
        if let Some(text) = play.take_codex_change() {
            keep(&mut play, files.codex, &text, "codex pages");
        }
        if let (Some(summary), Some(path)) = (play.take_run_summary(), files.telemetry) {
            keep_summary(&mut play, path, &summary);
        }
        terminal.draw(|frame| {
            let view = GameView::of(&play, palette);
            frame.render_widget(view, frame.area());
        })?;
        // While an effect plays, wake for its next frame; otherwise sleep
        // until there is input.
        let interval = Duration::from_millis(play.effects().rate().interval_ms());
        if play.is_animating() && !event::poll(interval)? {
            continue;
        }
        let input = event::read()?;
        // The date may have changed while waiting: a Daily picked just
        // after midnight is the new day's.
        play.set_now(now_secs());
        let key = match input {
            Event::Key(key) => key,
            Event::Mouse(mouse) => {
                if let Some(mouse) = decode_mouse(mouse) {
                    let area = terminal.size()?;
                    play.mouse(mouse, Rect::from((Position::ORIGIN, area)));
                }
                continue;
            }
            // Resize events need no handling beyond the redraw at the top of
            // the loop.
            _ => continue,
        };
        if !key.is_press() {
            continue;
        }
        // Any key press skips effects, even one that means nothing.
        play.effects_mut().skip();
        let Some(key) = decode(key) else { continue };
        // The clock lets the end of a run tell a fresh key from a held one.
        play.set_clock_ms(now_ms());
        // A restart after death gets a new seed, even under --seed.
        if play.key(key, fresh_seed) == Flow::Quit {
            return Ok(());
        }
        if let Some(text) = play.take_keymap_change() {
            keep(&mut play, files.keys, &text, "keys");
        }
        if let Some(text) = play.take_options_change() {
            keep(&mut play, files.options, &text, "options");
        }
    }
}

/// Saves the settings file `text` to `path`, or says in the log why not.
/// Adds a finished run's summary to the summaries file at `path`. Nothing
/// is sent: this build has no collector address.
fn keep_summary(play: &mut Play, path: &Path, summary: &root_cause_ui::Summary) {
    let old = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            play.note(format!(
                "{}: {e}; this run's summary is not kept.",
                path.display()
            ));
            return;
        }
    };
    keep(
        play,
        Some(path),
        &root_cause_ui::append_summary(&old, summary),
        "run summaries",
    );
}

fn keep(play: &mut Play, path: Option<&Path>, text: &str, what: &str) {
    match path {
        Some(path) => {
            if let Err(e) = save(path, text) {
                play.note(format!("Could not save {what} to {}: {e}", path.display()));
            }
        }
        None => play.note(format!(
            "Your {what} are not saved; they last until you quit."
        )),
    }
}

/// crossterm's key event, as the shared [`Key`].
fn decode(key: KeyEvent) -> Option<Key> {
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return (key.code == KeyCode::Char('c')).then_some(Key::CtrlC);
    }
    Some(match key.code {
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::Esc => Key::Esc,
        KeyCode::Enter => Key::Enter,
        KeyCode::Backspace => Key::Backspace,
        _ => return None,
    })
}

/// crossterm's mouse event, as the shared [`Mouse`]: movement, and the left
/// button going down.
fn decode_mouse(mouse: MouseEvent) -> Option<Mouse> {
    let kind = match mouse.kind {
        MouseEventKind::Moved | MouseEventKind::Drag(_) => MouseKind::Moved,
        MouseEventKind::Down(MouseButton::Left) => MouseKind::Clicked,
        _ => return None,
    };
    Some(Mouse {
        col: mouse.column,
        row: mouse.row,
        kind,
    })
}

/// What the command line asked for.
#[derive(Debug, PartialEq, Eq)]
struct Args {
    seed: u64,
    keys: Option<PathBuf>,
    replay: Option<PathBuf>,
}

/// What `--help` prints.
const HELP: &str = "\
Root Cause: a roguelike about finding the bug before it finds you.

usage: root-cause [--seed CODE] [--keys FILE] [--replay FILE]

  --seed CODE     play the dungeon with this seed code, like KQ3M-7XTA
  --keys FILE     read and save keys here (options and runs go beside it)
  --replay FILE   watch a saved run
  -h, --help      print this and stop
  -V, --version   print the version and stop

In the game, Enter starts a run and ? lists every key. Move with hjkl,
yubn or the arrows; > takes the stairs, x explores, ; looks, q quits.
While watching a replay: space pauses, . steps, + and - change the speed,
q leaves.";

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Parsed<Args>, String> {
    parse_args_or(args.by_ref(), fresh_seed)
}

/// A seed for a new run, with a code. Front ends may use the clock; the
/// core never does.
fn fresh_seed() -> u64 {
    root_cause_core::seed::from_entropy(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| {
                u64::try_from(d.as_nanos() & u128::from(u64::MAX)).unwrap_or(0)
            }),
    )
}

fn parse_args_or(
    mut args: impl Iterator<Item = String>,
    default: impl FnOnce() -> u64,
) -> Result<Parsed<Args>, String> {
    let mut seed = None;
    let mut keys = None;
    let mut replay = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--seed" => {
                let value = args.next().ok_or("--seed needs a code, like KQ3M-7XTA")?;
                seed =
                    Some(root_cause_core::seed::parse(&value).map_err(|e| format!("--seed: {e}"))?);
            }
            "--keys" => keys = Some(PathBuf::from(args.next().ok_or("--keys needs a file")?)),
            "--replay" => {
                replay = Some(PathBuf::from(args.next().ok_or("--replay needs a file")?));
            }
            "-h" | "--help" => return Ok(Parsed::Print(HELP.into())),
            "-V" | "--version" => return Ok(Parsed::Print(version_line("root-cause"))),
            other => return Err(format!("unknown argument: {other} (try --help)")),
        }
    }
    Ok(Parsed::Run(Args {
        seed: seed.unwrap_or_else(default),
        keys,
        replay,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> impl Iterator<Item = String> {
        list.iter()
            .map(|s| (*s).to_string())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn arguments() {
        let seed = |list: &[&str]| parse_args(args(list)).map(|p| p.run().map(|a| a.seed));
        let seed = |list: &[&str]| seed(list).map(|s| s.expect("a run"));
        assert_eq!(
            parse_args_or(args(&[]), || 42).map(|p| p.run().map(|a| a.seed)),
            Ok(Some(42))
        );
        assert_eq!(seed(&["--seed", "7"]), Ok(7));
        assert_eq!(
            seed(&["--seed", "KQ3M-7XTA"]),
            Ok(root_cause_core::seed::parse("kq3m7xta").unwrap())
        );
        assert!(seed(&["--seed", "KQ3M"]).is_err(), "too short for a code");
        assert!(
            (0..100).all(|_| fresh_seed() < root_cause_core::seed::CODE_LIMIT),
            "a fresh seed always has a code"
        );
        assert!(seed(&["--seed"]).is_err());
        assert!(seed(&["--seed", "x"]).is_err());
        assert!(seed(&["--nope"]).is_err());
        assert_eq!(
            parse_args_or(args(&["--keys", "k.conf"]), || 1),
            Ok(Parsed::Run(Args {
                seed: 1,
                keys: Some(PathBuf::from("k.conf")),
                replay: None,
            }))
        );
        assert!(seed(&["--keys"]).is_err());
    }

    #[test]
    fn help_and_version_print_and_stop() {
        for flag in ["-h", "--help"] {
            assert_eq!(
                parse_args(args(&["--seed", "7", flag])),
                Ok(Parsed::Print(HELP.into()))
            );
        }
        for flag in ["-V", "--version"] {
            assert_eq!(
                parse_args(args(&[flag])),
                Ok(Parsed::Print(format!(
                    "root-cause {}",
                    env!("CARGO_PKG_VERSION")
                )))
            );
        }
        insta::assert_snapshot!("help", HELP);
    }

    #[test]
    fn keys_are_saved_and_read_back() {
        let dir = std::env::temp_dir().join(format!("rc-keys-{}", std::process::id()));
        let path = dir.join("nested").join("keys.conf");
        let _ = std::fs::remove_dir_all(&dir);
        let mut play = Play::new(1);
        load_keys(&mut play, &path);
        assert_eq!(play.keymap(), &Keymap::default(), "no file, default keys");
        let mut keys = Keymap::default();
        keys.bind(root_cause_ui::Binding::Explore, Key::Char('v'))
            .unwrap();
        save(&path, &keys.to_text()).unwrap();
        load_keys(&mut play, &path);
        assert_eq!(play.keymap(), &keys);
        // A broken file leaves the keys alone and says why.
        std::fs::write(&path, "explore = x\nwait = x\n").unwrap();
        let mut fresh = Play::new(1);
        assert!(
            !load_keys(&mut fresh, &path),
            "a broken file is not saved over"
        );
        assert_eq!(fresh.keymap(), &Keymap::default());
        let last = fresh.log().recent(1)[0].text.clone();
        assert!(last.contains("x is bound to both"), "{last}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn options_are_saved_beside_the_keys_and_read_back() {
        let dir = std::env::temp_dir().join(format!("rc-options-{}", std::process::id()));
        let path = options_file(&dir.join("keys.conf"));
        assert_eq!(path, dir.join("options.conf"));
        // A keys file named options.conf keeps the options out of it.
        assert_eq!(
            options_file(&dir.join("options.conf")),
            dir.join("root-cause-options.conf")
        );
        let mut play = Play::new(1);
        assert!(load_options(&mut play, &path), "no file yet: save freely");
        assert_eq!(
            play.options(),
            Options::default(),
            "no file, default options"
        );
        let mut options = Options::default();
        options.cycle(root_cause_ui::Setting::Colors, false);
        options.cycle(root_cause_ui::Setting::Motion, false);
        save(&path, &options.to_text()).unwrap();
        load_options(&mut play, &path);
        assert_eq!(play.options(), options);
        // A broken file leaves the options alone and says why.
        std::fs::write(&path, "colors = plaid\n").unwrap();
        let mut fresh = Play::new(1);
        assert!(
            !load_options(&mut fresh, &path),
            "a broken file is not saved over"
        );
        assert_eq!(fresh.options(), Options::default());
        assert!(
            fresh
                .log()
                .recent(5)
                .iter()
                .any(|m| m.text.contains("default options"))
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn decodes_keys() {
        let k = |code, mods| KeyEvent::new(code, mods);
        assert_eq!(
            decode(k(KeyCode::Char('h'), KeyModifiers::NONE)),
            Some(Key::Char('h'))
        );
        assert_eq!(
            decode(k(KeyCode::Left, KeyModifiers::NONE)),
            Some(Key::Left)
        );
        assert_eq!(
            decode(k(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Some(Key::CtrlC)
        );
        assert_eq!(decode(k(KeyCode::Char('x'), KeyModifiers::CONTROL)), None);
        assert_eq!(decode(k(KeyCode::F(1), KeyModifiers::NONE)), None);
    }

    #[test]
    fn decodes_the_mouse() {
        let m = |kind| MouseEvent {
            kind,
            column: 7,
            row: 3,
            modifiers: KeyModifiers::NONE,
        };
        let at = |kind| {
            Some(Mouse {
                col: 7,
                row: 3,
                kind,
            })
        };
        assert_eq!(decode_mouse(m(MouseEventKind::Moved)), at(MouseKind::Moved));
        assert_eq!(
            decode_mouse(m(MouseEventKind::Drag(MouseButton::Left))),
            at(MouseKind::Moved)
        );
        assert_eq!(
            decode_mouse(m(MouseEventKind::Down(MouseButton::Left))),
            at(MouseKind::Clicked)
        );
        assert_eq!(
            decode_mouse(m(MouseEventKind::Down(MouseButton::Right))),
            None
        );
        assert_eq!(decode_mouse(m(MouseEventKind::Up(MouseButton::Left))), None);
        assert_eq!(decode_mouse(m(MouseEventKind::ScrollUp)), None);
    }
}
