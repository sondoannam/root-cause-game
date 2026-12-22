//! The daily board in a session (feature p5-leaderboard): picking a name,
//! looking through each day's ranking, and watching its runs. Only a front
//! end that keeps a board (the SSH server with `--data`) turns this on.

use root_cause_core::{Action, Dir};

use super::{Mode, Play};
use crate::input::{Command, Key};

/// Who is playing, as the board sees them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seat {
    /// Connected without a key: dailies count for nothing.
    Guest,
    /// Known by their key, with no name yet.
    Unnamed,
    /// Known by their key, on the board as this name.
    Named(String),
}

impl Play {
    /// Turns the board on, for a player who sits as `seat`.
    pub fn set_seat(&mut self, seat: Seat) {
        self.seat = Some(seat);
    }

    /// How the board knows the player, when there is a board.
    pub const fn seat(&self) -> Option<&Seat> {
        self.seat.as_ref()
    }

    /// The boards to show, newest day first, as the front end last gave
    /// them.
    pub fn set_boards(&mut self, boards: Vec<crate::DayBoard>) {
        self.boards = boards;
        if let Mode::Board { day, selected } = self.mode {
            self.mode = self.board_mode(day, selected);
        }
    }

    /// The boards, newest day first.
    pub fn boards(&self) -> &[crate::DayBoard] {
        &self.boards
    }

    /// The name being typed.
    pub fn name_entry(&self) -> &str {
        &self.name_entry
    }

    /// Why the name typed was refused, if it was.
    pub fn name_note(&self) -> Option<&str> {
        self.name_note.as_deref()
    }

    /// A name the player has typed and that reads, once, for the front end
    /// to check is free and to keep; it answers with
    /// [`answer_name`](Self::answer_name).
    pub fn take_name_wanted(&mut self) -> Option<String> {
        self.name_wanted.take()
    }

    /// The front end's answer to a name: kept, and on to the daily; or why
    /// not, and the player types another.
    pub fn answer_name(&mut self, answer: Result<String, String>) {
        match answer {
            Ok(name) => {
                self.seat = Some(Seat::Named(name));
                self.name_note = None;
                self.choose_daily();
            }
            Err(why) => self.name_note = Some(why),
        }
    }

    /// The board screen at `day` and `selected`, kept within the boards.
    fn board_mode(&self, day: usize, selected: usize) -> Mode {
        let day = day.min(self.boards.len().saturating_sub(1));
        let len = self.boards.get(day).map_or(0, crate::DayBoard::len);
        Mode::Board {
            day,
            selected: selected.min(len.saturating_sub(1)),
        }
    }

    /// Opens the board on today's ranking, coming back to `back`.
    pub(super) fn open_board(&mut self, back: Mode) {
        self.back = back;
        self.mode = self.board_mode(0, 0);
    }

    /// A key while typing a name: characters go in, Backspace takes one
    /// out, Enter asks the front end for it, Esc goes back.
    pub(super) fn name_key(&mut self, key: Key) {
        match key {
            Key::Esc => {
                self.name_note = None;
                self.close_screen();
            }
            Key::Backspace => {
                self.name_entry.pop();
                self.name_note = None;
            }
            Key::Enter => match crate::check_name(&self.name_entry) {
                Ok(name) => self.name_wanted = Some(name),
                Err(why) => self.name_note = Some(format!("{why}.")),
            },
            Key::Char(c)
                if !c.is_control() && self.name_entry.chars().count() < crate::NAME_MAX =>
            {
                self.name_entry.push(c);
                self.name_note = None;
            }
            _ => {}
        }
    }

    /// A key on the board: up and down pick a run, left and right go to
    /// older and newer days, Enter or w watches the run, Esc goes back.
    pub(super) fn board_key(&mut self, key: Key, day: usize, selected: usize) {
        let command = self.keymap.command(key);
        let mode = match (key, command) {
            (Key::Esc | Key::Char('q' | 'b'), _) => {
                self.close_screen();
                return;
            }
            (Key::Up, _) | (_, Some(Command::Act(Action::Move(Dir::N)))) => {
                self.board_mode(day, selected.saturating_sub(1))
            }
            (Key::Down, _) | (_, Some(Command::Act(Action::Move(Dir::S)))) => {
                self.board_mode(day, selected + 1)
            }
            (Key::Left, _) | (_, Some(Command::Act(Action::Move(Dir::W)))) => {
                self.board_mode(day + 1, 0)
            }
            (Key::Right, _) | (_, Some(Command::Act(Action::Move(Dir::E)))) => {
                self.board_mode(day.saturating_sub(1), 0)
            }
            (Key::Enter | Key::Char('w'), _) => {
                let replay = self
                    .boards
                    .get(day)
                    .and_then(|b| b.ranked().get(selected))
                    .and_then(|e| e.run.replay());
                if let Some(replay) = replay
                    && let Err(e) = self.start_playback(replay, false)
                {
                    self.note(format!("Can't watch that run: {e}."));
                    self.board_mode(day, selected)
                } else {
                    return;
                }
            }
            _ => return,
        };
        self.mode = mode;
    }
}

#[cfg(test)]
mod tests {
    use root_cause_core::{Outcome, Replay};

    use super::*;
    use crate::{DayBoard, Entry, RunRecord, TitleItem};

    fn no_seed() -> u64 {
        unreachable!("no new run in this test")
    }

    const SRE: &str = include_str!("../../../sim/golden/0000-0003-sre.rcr");
    const BACKEND: &str = include_str!("../../../sim/golden/0000-0018-backend.rcr");

    /// A board for `day` with the two golden runs on it, each checked
    /// against its own seed as if it were the daily's.
    fn board(day: u64) -> DayBoard {
        let mut board = DayBoard::new(day);
        for (text, player, name) in [(SRE, "a", "ana"), (BACKEND, "b", "bo")] {
            let replay = Replay::parse(text).unwrap();
            let mut run = RunRecord::of(&replay.play_out().unwrap(), day * 86_400).unwrap();
            run.daily = true;
            let entry = Entry::verified(replay.seed, player.into(), name.into(), run).unwrap();
            board.add(entry).unwrap();
        }
        board
    }

    fn titled_with_board(seat: Seat) -> Play {
        let mut play = Play::titled(5);
        play.set_now(20_000 * 86_400 + 3_600);
        play.set_seat(seat);
        play.set_boards(vec![DayBoard::new(20_000), board(19_999)]);
        play
    }

    #[test]
    fn the_title_offers_the_board_only_with_one() {
        assert!(!TitleItem::menu(true, false).contains(&TitleItem::Board));
        assert!(TitleItem::menu(false, true).contains(&TitleItem::Board));
        let mut play = Play::titled(5);
        play.key(Key::Char('b'), no_seed);
        assert!(matches!(play.mode(), Mode::Title { .. }), "no board here");
        let mut play = titled_with_board(Seat::Guest);
        play.key(Key::Char('b'), no_seed);
        assert_eq!(
            play.mode(),
            Mode::Board {
                day: 0,
                selected: 0
            }
        );
    }

    /// Feature p5-leaderboard: today, then older days; a run on the board
    /// can be watched.
    #[test]
    fn the_board_goes_through_days_and_watches_runs() {
        let mut play = titled_with_board(Seat::Named("ana".into()));
        play.key(Key::Char('b'), no_seed);
        play.key(Key::Down, no_seed);
        assert_eq!(
            play.mode(),
            Mode::Board {
                day: 0,
                selected: 0
            },
            "today is empty"
        );
        play.key(Key::Left, no_seed);
        assert_eq!(
            play.mode(),
            Mode::Board {
                day: 1,
                selected: 0
            }
        );
        play.key(Key::Left, no_seed);
        assert_eq!(
            play.mode(),
            Mode::Board {
                day: 1,
                selected: 0
            },
            "no older day"
        );
        play.key(Key::Down, no_seed);
        assert_eq!(
            play.mode(),
            Mode::Board {
                day: 1,
                selected: 1
            }
        );
        // The second is the SRE's death; watching it plays the same run.
        play.key(Key::Enter, no_seed);
        let total = play.playback().unwrap().total;
        assert_eq!(total, Replay::parse(SRE).unwrap().actions.len());
        for _ in 0..4 {
            play.key(Key::Char('+'), no_seed);
        }
        let mut now = 0;
        while !play.game().is_over() {
            now += 25;
            play.tick(now);
        }
        assert!(matches!(play.game().outcome(), Some(Outcome::Died { .. })));
        assert_eq!(play.take_finished_run(0), None, "not kept as the player's");
        // Leaving keeps the board for next time.
        play.key(Key::Char('q'), || 9);
        assert_eq!(play.boards().len(), 2);
        assert!(play.seat().is_some());
    }

    #[test]
    fn a_daily_asks_for_a_name_the_first_time() {
        let mut play = titled_with_board(Seat::Unnamed);
        play.key(Key::Char('d'), no_seed);
        assert_eq!(play.mode(), Mode::EnterName);
        for c in "a b".chars() {
            play.key(Key::Char(c), no_seed);
        }
        play.key(Key::Enter, no_seed);
        assert!(play.name_note().unwrap().contains("letters and digits"));
        assert_eq!(play.take_name_wanted(), None);
        play.key(Key::Backspace, no_seed);
        play.key(Key::Backspace, no_seed);
        for c in "na42".chars() {
            play.key(Key::Char(c), no_seed);
        }
        play.key(Key::Enter, no_seed);
        assert_eq!(play.take_name_wanted().as_deref(), Some("ana42"));
        // The server says it is someone else's.
        play.answer_name(Err("That name is taken.".into()));
        assert_eq!(play.mode(), Mode::EnterName);
        assert_eq!(play.name_note(), Some("That name is taken."));
        play.key(Key::Char('x'), no_seed);
        play.key(Key::Enter, no_seed);
        let name = play.take_name_wanted().unwrap();
        play.answer_name(Ok(name));
        assert_eq!(play.seat(), Some(&Seat::Named("ana42x".into())));
        assert!(matches!(play.mode(), Mode::PickRole { .. }));
        assert!(play.daily().is_some());
        assert!(play.seed_note().unwrap().contains("ana42x"));
    }

    #[test]
    fn a_guest_is_told_the_daily_will_not_count() {
        let mut play = titled_with_board(Seat::Guest);
        play.key(Key::Char('d'), no_seed);
        assert!(play.daily().is_some());
        assert!(play.seed_note().unwrap().contains("SSH key"));
    }

    fn draw(play: &Play) -> ratatui::Terminal<ratatui::backend::TestBackend> {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 14)).unwrap();
        let palette = crate::Palette::new(crate::ColorMode::TrueColor);
        terminal
            .draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
            .unwrap();
        terminal
    }

    #[test]
    fn the_board_screens() {
        let mut play = titled_with_board(Seat::Named("bo".into()));
        insta::assert_snapshot!("title_with_board", draw(&play).backend());
        play.key(Key::Char('b'), no_seed);
        insta::assert_snapshot!("board_today_empty", draw(&play).backend());
        play.key(Key::Left, no_seed);
        play.key(Key::Down, no_seed);
        insta::assert_snapshot!("board_yesterday", draw(&play).backend());
        let mut play = titled_with_board(Seat::Unnamed);
        play.key(Key::Char('d'), no_seed);
        for c in "an-a".chars() {
            play.key(Key::Char(c), no_seed);
        }
        play.key(Key::Enter, no_seed);
        insta::assert_snapshot!("board_name", draw(&play).backend());
    }
}
