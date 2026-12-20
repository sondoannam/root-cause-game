//! Local terminal front end: `root-cause [--seed N]`.

use std::io;
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use root_cause_ui::{ColorMode, Flow, GameView, Key, Palette, Play};

fn main() -> io::Result<()> {
    let seed = parse_seed(std::env::args().skip(1)).unwrap_or_else(|message| {
        eprintln!("{message}");
        std::process::exit(2);
    });
    let mode = ColorMode::detect(
        std::env::var("COLORTERM").ok().as_deref(),
        std::env::var("TERM").ok().as_deref(),
    );
    let play = Play::new(seed);
    ratatui::run(|terminal| run(terminal, play, Palette::new(mode)))
}

fn run(terminal: &mut DefaultTerminal, mut play: Play, palette: Palette) -> io::Result<()> {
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
        // Resize events need no handling beyond the redraw at the top of the loop.
        let Event::Key(key) = event::read()? else {
            continue;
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

/// `--seed N`; without it, a fresh seed from the clock.
fn parse_seed(mut args: impl Iterator<Item = String>) -> Result<u64, String> {
    parse_seed_or(args.by_ref(), fresh_seed)
}

/// A seed for a new run. Front ends may use the clock; the core never does.
fn fresh_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| {
            u64::try_from(d.as_nanos() & u128::from(u64::MAX)).unwrap_or(0)
        })
}

fn parse_seed_or(
    mut args: impl Iterator<Item = String>,
    default: impl FnOnce() -> u64,
) -> Result<u64, String> {
    let mut seed = None;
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
            "-h" | "--help" => {
                return Err("usage: root-cause [--seed N]\nkeys: hjkl/yubn or arrows move, > descends, . waits, q quits".into());
            }
            other => return Err(format!("unknown argument: {other} (try --help)")),
        }
    }
    Ok(seed.unwrap_or_else(default))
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
    fn seed_argument() {
        assert_eq!(parse_seed_or(args(&[]), || 42), Ok(42));
        assert_eq!(parse_seed(args(&["--seed", "7"])), Ok(7));
        assert!(parse_seed(args(&["--seed"])).is_err());
        assert!(parse_seed(args(&["--seed", "x"])).is_err());
        assert!(parse_seed(args(&["--nope"])).is_err());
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
}
