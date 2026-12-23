//! A replay as an asciinema recording (feature p6-trailer): the replay
//! watched in the game's own view, frame by frame, written as asciicast v2.
//!
//! Frames are drawn at 30 a second, the rate effects run at (decision
//! 0007), with the playback at one of the replay speeds. Each frame is
//! only what changed on screen, as ANSI, so a recording of a whole run stays
//! small.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::rc::Rc;

use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;
use ratatui::{Terminal, TerminalOptions, Viewport};
use root_cause_core::Replay;
use root_cause_ui::{ColorMode, GameView, Key, Palette, Play, SPEEDS_MS};

/// Milliseconds between frames: 30 a second.
const FRAME_MS: u64 = 33;

/// How long the end screen stays, in milliseconds.
const HOLD_MS: u64 = 3_000;

/// The longest recording made, in milliseconds: a stuck playback stops here.
const MAX_MS: u64 = 60 * 60 * 1000;

/// What to record.
#[derive(Clone, Copy, Debug)]
pub struct CastOptions {
    /// Columns.
    pub width: u16,
    /// Rows.
    pub height: u16,
    /// Milliseconds per action, one of [`SPEEDS_MS`].
    pub speed_ms: u64,
}

/// A writer the terminal draws into, shared so each frame's bytes can be
/// taken out after the draw.
#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Vec<u8>>>);

impl Write for Shared {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The recording of `replay`, as the text of an asciicast v2 file.
pub fn record(replay: Replay, title: &str, o: CastOptions) -> Result<String, String> {
    let speed = SPEEDS_MS
        .iter()
        .position(|ms| *ms == o.speed_ms)
        .ok_or_else(|| {
            let speeds: Vec<String> = SPEEDS_MS.iter().map(u64::to_string).collect();
            format!("--speed is one of {} (ms per action)", speeds.join(", "))
        })?;
    if o.width < 40 || o.height < 10 {
        return Err("--size is at least 40x10".into());
    }
    let mut play = Play::watching(replay).map_err(|e| format!("this replay won't play: {e}"))?;
    // The playback starts at the middle speed; keys move it, as a player would.
    let start = SPEEDS_MS.iter().position(|ms| *ms == 100).unwrap_or(0);
    let key = if speed > start { '+' } else { '-' };
    for _ in 0..speed.abs_diff(start) {
        play.key(Key::Char(key), || 0);
    }
    let out = Shared::default();
    let options = TerminalOptions {
        viewport: Viewport::Fixed(Rect::new(0, 0, o.width, o.height)),
    };
    let mut terminal = Terminal::with_options(CrosstermBackend::new(out.clone()), options)
        .map_err(|e| e.to_string())?;
    let palette = Palette::new(ColorMode::TrueColor);
    let mut cast = format!(
        "{}\n",
        serde_json::json!({
            "version": 2,
            "width": o.width,
            "height": o.height,
            "title": title,
            "env": {"TERM": "xterm-256color"},
        })
    );
    // Clear the screen and hide the cursor before the first frame.
    let mut pending = String::from("\u{1b}[2J\u{1b}[H\u{1b}[?25l");
    let mut ended_at = None;
    let mut now = 0;
    while now <= MAX_MS {
        play.tick(now);
        terminal
            .draw(|f| f.render_widget(GameView::of(&play, palette), f.area()))
            .map_err(|e| e.to_string())?;
        pending.push_str(&String::from_utf8_lossy(&out.0.take()));
        if !pending.is_empty() {
            let _ = writeln!(
                cast,
                "{}",
                serde_json::json!([now as f64 / 1000.0, "o", pending])
            );
            pending.clear();
        }
        // Done once every action has played and the last effects have run
        // out; not waiting on what moves for ever (a Root Cause in sight,
        // fire), which a replay that stops mid-run would never see end.
        let done = play.playback().is_none_or(|p| p.played == p.total) && !play.effects().is_busy();
        match ended_at {
            None if done => ended_at = Some(now),
            Some(at) if now >= at + HOLD_MS => {
                // The last event shows the cursor again.
                let _ = writeln!(
                    cast,
                    "{}",
                    serde_json::json!([now as f64 / 1000.0, "o", "\u{1b}[?25h"])
                );
                return Ok(cast);
            }
            _ => {}
        }
        now += FRAME_MS;
    }
    Err("the replay did not end within an hour of recording".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A replay that stops mid-run, with the Root Cause in sight and
    /// glitching for ever, still records: it ends when its actions do.
    #[test]
    fn a_replay_that_stops_mid_run_still_ends() {
        let text = include_str!("../golden/0000-0003-sre.rcr");
        let mut replay = Replay::parse(text).unwrap();
        replay.actions.truncate(561);
        let options = CastOptions {
            width: 80,
            height: 24,
            speed_ms: 25,
        };
        let cast = record(replay, "test", options).expect("a cast, not a timeout");
        let last: serde_json::Value = serde_json::from_str(cast.lines().last().unwrap()).unwrap();
        assert!(
            last[0].as_f64().unwrap() < 60.0,
            "ends soon after the actions"
        );
    }

    /// Feature p6-trailer: a golden replay records as valid asciicast v2,
    /// time only moving forward, and plays to the run's end.
    #[test]
    fn a_golden_replay_records_to_its_end() {
        let text = include_str!("../golden/0000-0003-sre.rcr");
        let replay = Replay::parse(text).unwrap();
        let options = CastOptions {
            width: 80,
            height: 24,
            speed_ms: 25,
        };
        let cast = record(replay.clone(), "test", options).unwrap();
        let mut lines = cast.lines();
        let header: serde_json::Value = serde_json::from_str(lines.next().unwrap()).unwrap();
        assert_eq!(header["version"], 2);
        assert_eq!(
            (header["width"].as_u64(), header["height"].as_u64()),
            (Some(80), Some(24))
        );
        let mut last = 0.0;
        let mut screen = String::new();
        let mut events = 0;
        for line in lines {
            let event: (f64, String, String) = serde_json::from_str(line).unwrap();
            assert!(event.0 >= last, "time goes forward");
            assert_eq!(event.1, "o");
            last = event.0;
            screen.push_str(&event.2);
            events += 1;
        }
        assert!(events > 100);
        // The run ends as it did: the death screen names the killer.
        assert!(screen.contains("Heisenbug"));
        // At 25 ms an action, the run takes at least its actions' time.
        assert!(last >= replay.actions.len() as f64 * 0.025);
        // The same replay records the same, byte for byte.
        assert_eq!(record(replay, "test", options).unwrap(), cast);
    }

    #[test]
    fn bad_options_are_refused() {
        let replay = Replay::parse(include_str!("../golden/0000-0003-sre.rcr")).unwrap();
        let options = CastOptions {
            width: 80,
            height: 24,
            speed_ms: 30,
        };
        assert!(
            record(replay.clone(), "t", options)
                .unwrap_err()
                .contains("25")
        );
        let small = CastOptions {
            width: 20,
            speed_ms: 25,
            ..options
        };
        assert!(record(replay, "t", small).is_err());
    }
}
