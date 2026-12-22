//! The one question about sharing run summaries, and the summaries
//! themselves (feature p6-telemetry).

use super::{Flow, Mode, Play};
use crate::Summary;
use crate::input::Key;

impl Play {
    /// Lets this session keep run summaries and ask about sharing them: only
    /// a front end that writes summaries somewhere asks.
    pub fn set_keeps_summaries(&mut self, keeps: bool) {
        self.keeps_summaries = keeps;
    }

    /// Starts the next run from `seed`, asking first about sharing if this
    /// is the end of the player's first real run.
    pub(super) fn next_run(&mut self, seed: u64) {
        if self.should_ask_share() {
            self.mode = Mode::AskShare { next_seed: seed };
        } else {
            self.restart(seed);
        }
    }

    fn should_ask_share(&self) -> bool {
        self.keeps_summaries
            && !self.options.asked
            && self.game.is_over()
            && self.playback.is_none()
            && self.staging.is_none()
    }

    /// A key while the question is up: `y` shares, `n` or Esc does not;
    /// either way it is never asked again and the next run starts.
    pub(super) fn share_key(&mut self, key: Key, next_seed: u64) -> Flow {
        let share = match key {
            Key::Char('y' | 'Y') => true,
            Key::Char('n' | 'N') | Key::Esc => false,
            Key::CtrlC => return Flow::Quit,
            _ => return Flow::Continue,
        };
        self.options.share = share;
        self.options.asked = true;
        self.options_changed = true;
        self.restart(next_seed);
        self.log.push(
            if share {
                "Thanks: run summaries will be shared. o turns it off."
            } else {
                "Nothing will be shared. o turns sharing on if you change your mind."
            }
            .into(),
            false,
        );
        Flow::Continue
    }

    /// The summary of the run just finished, once, for the front end to
    /// keep: never for a replay being watched or for staging, and only where
    /// the front end keeps summaries.
    pub fn take_run_summary(&mut self) -> Option<Summary> {
        if !self.keeps_summaries
            || self.summary_kept
            || self.playback.is_some()
            || self.staging.is_some()
        {
            return None;
        }
        let summary = Summary::of(&self.game)?;
        self.summary_kept = true;
        Some(summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;
    use root_cause_core::Action;

    fn died(play: &mut Play) {
        while !play.game().is_over() {
            play.handle(Command::Act(Action::Wait), || 1);
            assert!(play.game().turn() < 100_000);
        }
    }

    fn keeping(seed: u64) -> Play {
        let mut play = Play::new(seed);
        play.set_keeps_summaries(true);
        play
    }

    /// Feature p6-telemetry: the question comes once, after the first
    /// finished run, and the answer sticks.
    #[test]
    fn the_question_is_asked_once_after_the_first_run() {
        let mut play = keeping(5);
        died(&mut play);
        assert!(play.take_run_summary().is_some());
        assert_eq!(play.take_run_summary(), None, "once per run");
        play.handle(Command::Act(Action::Wait), || 8);
        assert_eq!(play.mode(), Mode::AskShare { next_seed: 8 });
        let palette = crate::Palette::new(crate::ColorMode::TrueColor);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|f| f.render_widget(crate::GameView::of(&play, palette), f.area()))
            .unwrap();
        insta::assert_snapshot!("ask_share", terminal.backend());
        let click = crate::Mouse {
            col: 5,
            row: 5,
            kind: crate::MouseKind::Clicked,
        };
        play.mouse(click, ratatui::layout::Rect::new(0, 0, 80, 24));
        assert_eq!(
            play.mode(),
            Mode::AskShare { next_seed: 8 },
            "a click waits"
        );
        play.key(Key::Char('q'), || 9);
        assert_eq!(play.mode(), Mode::AskShare { next_seed: 8 }, "only y or n");
        play.key(Key::Char('n'), || 9);
        assert_eq!(play.game().seed(), 8);
        assert!(!play.options().share && play.options().asked);
        assert!(play.take_options_change().unwrap().contains("asked = yes"));
        // The next run's end goes straight on.
        play.game = root_cause_core::Game::new_run(5);
        died(&mut play);
        play.handle(Command::Act(Action::Wait), || 11);
        assert_eq!(play.game().seed(), 11);
    }

    /// Feature p6-telemetry: a yes turns sharing on; the options screen
    /// turns it off again, and then nothing has anywhere to go.
    #[test]
    fn a_yes_shares_until_turned_off() {
        let mut play = keeping(5);
        died(&mut play);
        play.handle(Command::Act(Action::Wait), || 8);
        play.key(Key::Char('y'), || 9);
        assert!(play.options().share);
        let mut options = play.options();
        options.share = false;
        play.set_options(options);
        assert_eq!(crate::destination(&play.options()), None);
    }

    /// A front end that keeps no summaries never asks, and gets none.
    #[test]
    fn no_question_where_nothing_is_kept() {
        let mut play = keeping(5);
        play.set_keeps_summaries(false);
        died(&mut play);
        assert_eq!(play.take_run_summary(), None);
        play.handle(Command::Act(Action::Wait), || 8);
        assert_eq!(play.game().seed(), 8);
        assert_eq!(play.mode(), Mode::Play);
    }
}
