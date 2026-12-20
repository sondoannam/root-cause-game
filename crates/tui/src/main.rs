//! Local terminal front end: `root-cause [--seed N] [--keys FILE]`.
//!
//! Keys changed on the help screen (`?`) are saved to a keys file and read
//! back at the next start: `--keys FILE`, else `keys.conf` in
//! `$XDG_CONFIG_HOME/root-cause`, `~/.config/root-cause` or, on Windows,
//! `%APPDATA%\root-cause`. Options set on the options screen (`o`) go to
//! `options.conf` in the same folder as the keys file.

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
use root_cause_ui::{
    ColorMode, Flow, GameView, Key, Keymap, Mouse, MouseKind, Options, Palette, Play,
};

fn main() -> io::Result<()> {
    let args = parse_args(std::env::args().skip(1)).unwrap_or_else(|message| {
        eprintln!("{message}");
        std::process::exit(2);
    });
    let mode = ColorMode::detect(
        std::env::var("COLORTERM").ok().as_deref(),
        std::env::var("TERM").ok().as_deref(),
    );
    let mut play = Play::new(args.seed);
    let keys = args.keys.or_else(default_keys_file);
    let options = keys.as_deref().map(options_file);
    if let Some(path) = &keys {
        load_keys(&mut play, path);
    }
    if let Some(path) = &options {
        load_options(&mut play, path);
    }
    let files = Files {
        keys: keys.as_deref(),
        options: options.as_deref(),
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

/// The options file that goes with the keys file at `keys`.
fn options_file(keys: &Path) -> PathBuf {
    keys.with_file_name("options.conf")
}

/// Where the player's settings are saved, when there is anywhere.
#[derive(Clone, Copy)]
struct Files<'a> {
    keys: Option<&'a Path>,
    options: Option<&'a Path>,
}

/// Uses the options in `path`, if it exists, the way [`load_keys`] does.
fn load_options(play: &mut Play, path: &Path) {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return,
        Err(e) => {
            play.note(format!(
                "{}: {e}; using the default options.",
                path.display()
            ));
            return;
        }
    };
    match Options::parse(&text) {
        Ok(options) => play.set_options(options),
        Err(why) => play.note(format!(
            "{}: {why}; using the default options.",
            path.display()
        )),
    }
}

/// Uses the keys in `path`, if it exists. A file that cannot be read or
/// says something wrong leaves the default keys, and the log says why.
fn load_keys(play: &mut Play, path: &Path) {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return,
        Err(e) => {
            play.note(format!("{}: {e}; using the default keys.", path.display()));
            return;
        }
    };
    match Keymap::parse(&text) {
        Ok(keymap) => play.set_keymap(keymap),
        Err(why) => play.note(format!(
            "{}: {why}; using the default keys.",
            path.display()
        )),
    }
}

/// Writes `text` to a settings file at `path`, making its folder if needed.
fn save(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, text)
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
        play.tick(now_ms());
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
        let key = match event::read()? {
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
fn keep(play: &mut Play, path: Option<&Path>, text: &str, what: &str) {
    match path {
        Some(path) => {
            if let Err(e) = save(path, text) {
                play.note(format!("Could not save {what} to {}: {e}", path.display()));
            }
        }
        None => play.note(format!(
            "No place to save {what}; they last until you quit."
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

/// `--seed N`; without it, a fresh seed from the clock.
/// What the command line asked for.
#[derive(Debug, PartialEq, Eq)]
struct Args {
    seed: u64,
    keys: Option<PathBuf>,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    parse_args_or(args.by_ref(), fresh_seed)
}

/// A seed for a new run. Front ends may use the clock; the core never does.
fn fresh_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| {
            u64::try_from(d.as_nanos() & u128::from(u64::MAX)).unwrap_or(0)
        })
}

fn parse_args_or(
    mut args: impl Iterator<Item = String>,
    default: impl FnOnce() -> u64,
) -> Result<Args, String> {
    let mut seed = None;
    let mut keys = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--seed" => {
                let value = args.next().ok_or("--seed needs a number")?;
                seed = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--seed: not a number: {value}"))?,
                );
            }
            "--keys" => keys = Some(PathBuf::from(args.next().ok_or("--keys needs a file")?)),
            "-h" | "--help" => {
                return Err("usage: root-cause [--seed N] [--keys FILE]\nkeys: ? lists them all and changes them, o sets motion, speed and colors; hjkl/yubn or arrows move, > descends, x explores, ; looks, . waits, q quits; the mouse shows what is under it and a click walks there".into());
            }
            other => return Err(format!("unknown argument: {other} (try --help)")),
        }
    }
    Ok(Args {
        seed: seed.unwrap_or_else(default),
        keys,
    })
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
        let seed = |list: &[&str]| parse_args(args(list)).map(|a| a.seed);
        assert_eq!(parse_args_or(args(&[]), || 42).map(|a| a.seed), Ok(42));
        assert_eq!(seed(&["--seed", "7"]), Ok(7));
        assert!(seed(&["--seed"]).is_err());
        assert!(seed(&["--seed", "x"]).is_err());
        assert!(seed(&["--nope"]).is_err());
        assert_eq!(
            parse_args_or(args(&["--keys", "k.conf"]), || 1),
            Ok(Args {
                seed: 1,
                keys: Some(PathBuf::from("k.conf"))
            })
        );
        assert!(seed(&["--keys"]).is_err());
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
        keys.bind(root_cause_ui::Binding::Explore, Key::Char('z'))
            .unwrap();
        save(&path, &keys.to_text()).unwrap();
        load_keys(&mut play, &path);
        assert_eq!(play.keymap(), &keys);
        // A broken file leaves the keys alone and says why.
        std::fs::write(&path, "explore = x\nwait = x\n").unwrap();
        let mut fresh = Play::new(1);
        load_keys(&mut fresh, &path);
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
        let mut play = Play::new(1);
        load_options(&mut play, &path);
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
        load_options(&mut fresh, &path);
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
