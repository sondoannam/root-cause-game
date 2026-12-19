//! A session: the run, its log, and what keys do when the run is over.

use root_cause_core::Game;

use crate::input::Command;
use crate::log::MessageLog;

/// What the front end should do after a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Keep drawing and reading keys.
    Continue,
    /// Close the session.
    Quit,
}

/// One player's session. Every front end drives the game through this, so
/// they all log and restart the same way.
#[derive(Clone, Debug)]
pub struct Play {
    game: Game,
    log: MessageLog,
}

impl Play {
    /// A session starting a run from `seed`.
    pub fn new(seed: u64) -> Self {
        let mut log = MessageLog::new();
        log.push(
            "You boot into the codebase. Find the stairs (>).".into(),
            false,
        );
        Self {
            game: Game::new_run(seed),
            log,
        }
    }

    /// The current run.
    pub const fn game(&self) -> &Game {
        &self.game
    }

    /// What has happened so far.
    pub const fn log(&self) -> &MessageLog {
        &self.log
    }

    /// Carries out `command`. Once the run is over, any game key starts a new
    /// run from `fresh_seed`.
    pub fn handle(&mut self, command: Command, fresh_seed: impl FnOnce() -> u64) -> Flow {
        match command {
            Command::Quit => Flow::Quit,
            Command::Act(_) if self.game.is_over() => {
                *self = Self::new(fresh_seed());
                Flow::Continue
            }
            Command::Act(action) => {
                let events = self.game.apply(action);
                self.log.record(&self.game, &events);
                Flow::Continue
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use root_cause_core::{Action, Dir, Pos};

    fn screen(play: &Play, w: u16, h: u16) -> ratatui::Terminal<ratatui::backend::TestBackend> {
        let palette = crate::Palette::new(crate::ColorMode::TrueColor);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        terminal
            .draw(|f| {
                let view = crate::GameView::new(play.game(), palette).with_log(play.log());
                f.render_widget(view, f.area());
            })
            .unwrap();
        terminal
    }

    fn last_row(play: &Play) -> String {
        let terminal = screen(play, 80, 12);
        let buf = terminal.backend().buffer();
        (0..80).map(|x| buf[(x, 11)].symbol()).collect()
    }

    /// The first step on a shortest walk from `from` to `to`, walking
    /// through bugs (stepping into one attacks it).
    fn step_towards(game: &root_cause_core::Game, from: Pos, to: Pos) -> Option<Dir> {
        let map = game.map();
        let mut first: Vec<Option<Dir>> = vec![None; (map.width() * map.height()) as usize];
        let index = |p: Pos| (p.y * map.width() + p.x) as usize;
        let mut queue = std::collections::VecDeque::from([from]);
        let mut seen = vec![false; first.len()];
        seen[index(from)] = true;
        while let Some(p) = queue.pop_front() {
            if p == to {
                return first[index(p)];
            }
            for dir in Dir::ALL {
                let q = p.step(dir);
                if map.contains(q) && map.tile(q).is_walkable() && !seen[index(q)] {
                    seen[index(q)] = true;
                    first[index(q)] = first[index(p)].or(Some(dir));
                    queue.push_back(q);
                }
            }
        }
        None
    }

    #[test]
    fn a_dead_run_restarts_on_the_next_key() {
        let mut play = Play::new(1);
        // Stand on a tile some loop walks over and wait for it to come round.
        let mut target: Option<(root_cause_core::EntityId, Pos)> = None;
        for _ in 0..5_000 {
            if play.game().is_over() {
                break;
            }
            let game = play.game();
            if target.is_none_or(|(id, _)| game.entity(id).is_none()) {
                target = game
                    .entities()
                    .find(|(id, _)| *id != game.player())
                    .map(|(id, e)| (id, e.pos));
            }
            let (_, spot) = target.expect("depth 1 has bugs");
            let action = match step_towards(game, game.player_pos(), spot) {
                Some(dir) => Action::Move(dir),
                None => Action::Wait,
            };
            play.handle(Command::Act(action), || unreachable!());
        }
        assert!(play.game().is_over(), "waiting in a loop's path is fatal");
        assert!(play.log().recent(1)[0].text.starts_with("You crash."));
        insta::assert_snapshot!("death_screen", screen(&play, 80, 24).backend());
        let status = last_row(&play);
        assert!(
            status.contains("HP 0/20") && status.contains("any key: new run"),
            "{status:?}"
        );
        let flow = play.handle(Command::Act(Action::Wait), || 99);
        assert_eq!(flow, Flow::Continue);
        assert_eq!(play.game().seed(), 99);
        assert!(!play.game().is_over());
        assert_eq!(play.game().turn(), 0);
    }

    #[test]
    fn a_won_run_shows_exit_code_zero() {
        let mut play = Play::new(2);
        for _ in 0..5_000 {
            if play.game().is_over() {
                break;
            }
            let game = play.game();
            let map = game.map();
            let stairs = (0..map.height())
                .flat_map(|y| (0..map.width()).map(move |x| Pos::new(x, y)))
                .find(|p| map.tile(*p) == root_cause_core::Tile::StairsDown)
                .unwrap();
            let action = if game.player_pos() == stairs {
                Action::Descend
            } else {
                step_towards(game, game.player_pos(), stairs).map_or(Action::Wait, Action::Move)
            };
            play.handle(Command::Act(action), || unreachable!());
        }
        assert_eq!(
            play.game().outcome(),
            Some(root_cause_core::Outcome::Won),
            "seed 2 is a win for a player who knows the way"
        );
        let text: String = {
            let terminal = screen(&play, 80, 24);
            let buf = terminal.backend().buffer();
            buf.content
                .iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect()
        };
        assert!(text.contains("process exited with code 0"), "{text}");
        assert!(text.contains("root cause found at depth 5"), "{text}");
    }

    #[test]
    fn quit_quits() {
        let mut play = Play::new(1);
        assert_eq!(play.handle(Command::Quit, || 0), Flow::Quit);
    }
}
