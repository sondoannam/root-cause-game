//! Watching a replay: the run's actions handed to the game again, one at a
//! time, with pause, step and speed (feature p5-replay).

use root_cause_core::{Replay, ReplayError};

use super::{Flow, Mode, Play};
use crate::input::Key;

/// Milliseconds between actions at each speed, slowest first.
pub const SPEEDS_MS: [u64; 5] = [400, 200, 100, 50, 25];

/// Most actions one frame plays to catch up.
const MAX_CATCH_UP: u64 = 8;

/// The speed a replay starts at, an index into [`SPEEDS_MS`].
const START_SPEED: usize = 2;

/// A replay being watched.
#[derive(Clone, Debug)]
pub(super) struct Playback {
    replay: Replay,
    /// The next action to play, an index into the replay's actions.
    next: usize,
    paused: bool,
    /// An index into [`SPEEDS_MS`].
    speed: usize,
    /// When the next action is due, once the clock has ticked.
    next_at: Option<u64>,
    /// Whether the session is only this replay (`--replay`), so leaving it
    /// quits; otherwise leaving starts a new run.
    alone: bool,
}

/// Where a replay being watched stands, for the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackState {
    /// Actions played so far.
    pub played: usize,
    /// Actions in the replay.
    pub total: usize,
    /// Whether it is paused.
    pub paused: bool,
    /// How many times faster than the slowest speed.
    pub speed: u64,
}

impl Play {
    /// A session that only watches `replay`; leaving it quits.
    pub fn watching(replay: Replay) -> Result<Self, ReplayError> {
        let mut play = Self::new(replay.seed);
        play.start_playback(replay, true)?;
        Ok(play)
    }

    /// Starts watching `replay` from its first action.
    pub(super) fn start_playback(
        &mut self,
        replay: Replay,
        alone: bool,
    ) -> Result<(), ReplayError> {
        let game = replay.start()?;
        let seed = replay.seed;
        self.restart(seed);
        self.game = game;
        self.mode = Mode::Play;
        self.log.push(
            "Replay: space pauses, . steps, + and - change the speed, q leaves.".into(),
            false,
        );
        self.playback = Some(Playback {
            replay,
            next: 0,
            paused: false,
            speed: START_SPEED,
            next_at: None,
            alone,
        });
        Ok(())
    }

    /// Watches the run that just ended, from its start.
    pub(super) fn watch_this_run(&mut self) {
        let Some(replay) = self.game.replay() else {
            self.note("This run can't be replayed.".into());
            return;
        };
        // A replay of this very run is under this build's rules.
        if let Err(e) = self.start_playback(replay, false) {
            self.note(format!("Can't replay this run: {e}."));
        }
    }

    /// The replay of the run just finished, once, after adding it to the
    /// history as ended at `date` (seconds since 1970, UTC): for the front
    /// end to keep. Never for a replay being watched.
    pub fn take_finished_run(&mut self, date: u64) -> Option<Replay> {
        if self.playback.is_some() || self.run_kept || !self.game.is_over() {
            return None;
        }
        self.run_kept = true;
        if let Some(mut run) = crate::RunRecord::of(&self.game, date) {
            if let Some(daily) = self.daily {
                run.daily = true;
                run.practice = daily.practice;
            }
            self.history.push(run);
            self.history_changed = true;
        }
        self.game.replay()
    }

    /// Where the replay being watched stands, if one is.
    pub fn playback(&self) -> Option<PlaybackState> {
        self.playback.as_ref().map(|p| PlaybackState {
            played: p.next,
            total: p.replay.actions.len(),
            paused: p.paused,
            speed: SPEEDS_MS[0] / SPEEDS_MS[p.speed],
        })
    }

    /// Whether a replay is playing on its own, so the front end keeps
    /// drawing frames.
    pub(super) fn playback_running(&self) -> bool {
        self.playback
            .as_ref()
            .is_some_and(|p| !p.paused && p.next < p.replay.actions.len())
    }

    /// A key while watching: nothing in it reaches the game.
    pub(super) fn playback_key(&mut self, key: Key, fresh_seed: impl FnOnce() -> u64) -> Flow {
        let Some(p) = &mut self.playback else {
            return Flow::Continue;
        };
        match key {
            Key::Char(' ') => {
                p.paused = !p.paused;
                p.next_at = None;
            }
            Key::Char('.') | Key::Right => {
                p.paused = true;
                self.play_next();
            }
            Key::Char('+' | '=') => p.speed = (p.speed + 1).min(SPEEDS_MS.len() - 1),
            Key::Char('-') => p.speed = p.speed.saturating_sub(1),
            Key::Char('q') | Key::Esc | Key::CtrlC => {
                let alone = p.alone;
                self.playback = None;
                if alone {
                    return Flow::Quit;
                }
                self.restart(fresh_seed());
            }
            _ => {}
        }
        Flow::Continue
    }

    /// Plays the replay's next action, if it has one left.
    fn play_next(&mut self) {
        let Some(p) = &mut self.playback else { return };
        let Some(action) = p.replay.actions.get(p.next).copied() else {
            return;
        };
        p.next += 1;
        self.act(action);
    }

    /// Moves a running replay on to `now_ms`.
    pub(super) fn playback_tick(&mut self, now_ms: u64) {
        let Some(p) = &mut self.playback else { return };
        if p.paused {
            return;
        }
        let interval = SPEEDS_MS[p.speed];
        match p.next_at {
            None => p.next_at = Some(now_ms.saturating_add(interval)),
            Some(at) if now_ms >= at => {
                // Late frames catch up, a few actions at most, so a slow
                // client sees the run move at the speed it asked for. The
                // next deadline keeps the time left over, so frames that do
                // not line up with the speed do not slow it down; a backlog
                // past the catch-up is dropped rather than rushed.
                let due = (now_ms - at) / interval + 1;
                p.next_at = Some(if due > MAX_CATCH_UP {
                    now_ms.saturating_add(interval)
                } else {
                    at.saturating_add(due * interval)
                });
                for _ in 0..due.min(MAX_CATCH_UP) {
                    self.play_next();
                }
            }
            Some(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use root_cause_core::{Action, Dir, Outcome, Replay};

    use super::*;

    fn no_seed() -> u64 {
        unreachable!("no new run in this test")
    }

    /// A short run by hand: some steps and waits.
    fn some_run() -> Play {
        let mut play = Play::new(11);
        for dir in [Dir::E, Dir::E, Dir::S, Dir::W, Dir::N, Dir::NE] {
            play.act(Action::Move(dir));
        }
        for _ in 0..5 {
            play.act(Action::Wait);
        }
        play
    }

    /// Frames that do not line up with the speed keep its pace: at 25 ms
    /// an action, four actions are due by 100 ms with 34 ms frames.
    #[test]
    fn playback_keeps_its_pace_between_frames() {
        let replay = Replay::parse(include_str!("../../../sim/golden/0000-0007-none.rcr")).unwrap();
        let mut play = Play::watching(replay).unwrap();
        play.key(Key::Char('+'), no_seed);
        play.key(Key::Char('+'), no_seed);
        for now in [0, 34, 68, 102] {
            play.tick(now);
        }
        assert_eq!(play.playback().unwrap().played, 4);
        // A long stall catches up a few actions, not all of them.
        play.tick(10_000);
        assert_eq!(play.playback().unwrap().played, 4 + 8);
    }

    /// Feature p5-replay: watching steps through the same run, by key or
    /// by the clock, and nothing typed reaches the game.
    #[test]
    fn watching_plays_the_run_again() {
        let original = some_run();
        let replay = original.game.replay().unwrap();
        assert_eq!(replay.actions.len(), 11);
        let mut play = Play::watching(replay.clone()).unwrap();
        assert_eq!(play.game.turn(), 0);
        let state = play.playback().unwrap();
        assert_eq!((state.played, state.total, state.paused), (0, 11, false));
        assert!(play.is_animating(), "a running replay asks for frames");
        // Stepping pauses it and plays one action at a time.
        play.key(Key::Char('.'), no_seed);
        play.key(Key::Right, no_seed);
        assert_eq!(play.playback().unwrap().played, 2);
        assert!(play.playback().unwrap().paused);
        assert!(!play.is_animating());
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 12)).unwrap();
        let palette = crate::Palette::new(crate::ColorMode::TrueColor);
        terminal
            .draw(|f| f.render_widget(crate::GameView::of(&play, palette), f.area()))
            .unwrap();
        let buf = terminal.backend().buffer();
        let status: String = (0..100).map(|x| buf[(x, 11)].symbol()).collect();
        assert!(status.contains("replay 2/11 paused"), "{status:?}");
        // Game keys do nothing to it.
        play.key(Key::Char('l'), no_seed);
        play.key(Key::Char('>'), no_seed);
        assert_eq!(play.playback().unwrap().played, 2);
        // Space plays on; the clock brings the rest.
        play.key(Key::Char(' '), no_seed);
        play.key(Key::Char('+'), no_seed);
        assert_eq!(play.playback().unwrap().speed, 8);
        let mut now = 0;
        while play.playback().unwrap().played < 11 {
            now += 50;
            play.tick(now);
            assert!(now < 10_000, "the clock moves it");
        }
        assert_eq!(play.game.player_pos(), original.game.player_pos());
        assert_eq!(play.game.turn(), original.game.turn());
        assert!(!play.is_animating(), "nothing left to play");
        // Leaving a session that is only the replay quits.
        assert_eq!(play.key(Key::Char('q'), no_seed), Flow::Quit);
    }

    /// Feature p5-replay: at the end of a run, r watches it from the
    /// start; leaving starts a new run. The replay is handed to the front
    /// end once, and never for a replay being watched.
    #[test]
    fn r_watches_the_run_that_just_ended() {
        let replay = Replay::parse(include_str!("../../../sim/golden/0000-0007-none.rcr")).unwrap();
        let mut play = Play::new(replay.seed);
        play.game = replay.play_out().unwrap();
        assert!(matches!(play.game.outcome(), Some(Outcome::Died { .. })));
        assert_eq!(play.take_finished_run(0), Some(replay.clone()));
        assert_eq!(play.take_finished_run(0), None, "once");
        play.key(Key::Char('r'), no_seed);
        assert_eq!(play.game.turn(), 0, "from the start");
        assert_eq!(play.playback().unwrap().total, replay.actions.len());
        assert_eq!(play.take_finished_run(0), None);
        // Fast to the end: the same death on the same turn.
        for _ in 0..4 {
            play.key(Key::Char('+'), no_seed);
        }
        let mut now = 0;
        while !play.game.is_over() {
            now += 25;
            play.tick(now);
            assert!(now < 1_000_000);
        }
        assert_eq!(play.game.turn(), 507);
        assert_eq!(
            play.take_finished_run(0),
            None,
            "a watched run is not kept again"
        );
        assert_eq!(play.key(Key::Char('q'), || 99), Flow::Continue);
        assert!(play.playback().is_none());
        assert_eq!(play.game.seed(), 99, "a new run");
    }

    /// A replay from another rules version is refused, with why.
    #[test]
    fn another_version_is_refused() {
        let mut replay = some_run().game.replay().unwrap();
        replay.rules -= 1;
        let refused = Play::watching(replay).map(|_| ()).unwrap_err();
        assert!(refused.to_string().contains("rules version"));
    }
}
