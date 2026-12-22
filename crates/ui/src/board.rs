//! The daily leaderboard (feature p5-leaderboard): each day's counted
//! dailies, ranked, as the SSH server keeps them.
//!
//! The server never takes a run's word for its result. Every entry is
//! played again from its replay, on adding and on reading the file back,
//! and is kept only if the replay is that day's daily at SEV4 and ends
//! exactly as the entry says.

use std::fmt;

use root_cause_core::{Replay, Score, Severity, seed};
use serde::{Deserialize, Serialize};

use crate::RunRecord;

/// The fewest characters a board name may have.
pub const NAME_MIN: usize = 3;
/// The most characters a board name may have.
pub const NAME_MAX: usize = 16;

/// Checks a name typed for the board: letters and digits only, so it is
/// safe on any terminal, from [`NAME_MIN`] to [`NAME_MAX`] long.
pub fn check_name(text: &str) -> Result<String, String> {
    let name = text.trim();
    if let Some(c) = name.chars().find(|c| !c.is_ascii_alphanumeric()) {
        return Err(format!("'{c}' can't be in a name: letters and digits only"));
    }
    let len = name.chars().count();
    if !(NAME_MIN..=NAME_MAX).contains(&len) {
        return Err(format!(
            "a name has {NAME_MIN} to {NAME_MAX} letters and digits"
        ));
    }
    Ok(name.to_string())
}

/// Why a run is not on the board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not the day's daily, or its replay is of another seed or level.
    NotTheDaily,
    /// A daily played again after the day's first attempt.
    Practice,
    /// The replay does not read or cannot be played in this build.
    Unreadable(String),
    /// The replay stops before the run ends.
    Unfinished,
    /// The replay plays to another result than the one given.
    Mismatch,
    /// The player is on this day's board already.
    Already,
    /// The player has not picked a name.
    Unnamed,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotTheDaily => write!(f, "it is not that day's daily at SEV4"),
            Self::Practice => write!(f, "only the day's first try counts"),
            Self::Unreadable(why) => write!(f, "its replay can't be played: {why}"),
            Self::Unfinished => write!(f, "its replay stops before the run ends"),
            Self::Mismatch => write!(f, "its replay does not end as it says"),
            Self::Already => write!(f, "this player is on that day's board already"),
            Self::Unnamed => write!(f, "a run needs a name to go on the board"),
        }
    }
}

impl std::error::Error for Refused {}

/// One run on a day's board.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Who played it: the server's id for their SSH key. Never shown.
    pub player: String,
    /// The name they picked, as shown.
    pub name: String,
    /// The run itself.
    #[serde(flatten)]
    pub run: RunRecord,
}

impl Entry {
    /// The entry for `run` by `player`, if its replay is the daily of
    /// `day`'s seed (`daily_seed`, the server's [`seed::daily`] of the day),
    /// at SEV4, and plays to exactly the result `run` gives.
    pub fn verified(
        daily_seed: u64,
        player: String,
        name: String,
        run: RunRecord,
    ) -> Result<Self, Refused> {
        if !run.daily {
            return Err(Refused::NotTheDaily);
        }
        if run.practice {
            return Err(Refused::Practice);
        }
        let replay = Replay::parse(&run.replay).map_err(|e| Refused::Unreadable(e.to_string()))?;
        if replay.seed != daily_seed || replay.severity != Severity::Sev4 {
            return Err(Refused::NotTheDaily);
        }
        let game = replay
            .play_out()
            .map_err(|e| Refused::Unreadable(e.to_string()))?;
        if !game.is_over() {
            return Err(Refused::Unfinished);
        }
        let mut replayed = RunRecord::of(&game, run.date).ok_or(Refused::Unfinished)?;
        replayed.daily = true;
        if replayed != run {
            return Err(Refused::Mismatch);
        }
        Ok(Self { player, name, run })
    }

    /// The run's score.
    pub const fn score(&self) -> Score {
        Score {
            won: self.run.won,
            points: self.run.score,
        }
    }
}

/// One day's board, best run first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DayBoard {
    /// The UTC day, in days since 1970.
    pub day: u64,
    entries: Vec<Entry>,
}

impl DayBoard {
    /// An empty board for `day`.
    pub const fn new(day: u64) -> Self {
        Self {
            day,
            entries: Vec::new(),
        }
    }

    /// Reads `day`'s board from its file text, one JSON entry a line,
    /// playing every entry again against `daily_seed`. Lines that do not
    /// read or do not check out are left off; the answer says how many.
    pub fn parse(day: u64, daily_seed: u64, text: &str) -> (Self, usize) {
        let mut board = Self::new(day);
        let mut skipped = 0;
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let kept = serde_json::from_str::<Entry>(line)
                .ok()
                .and_then(|e| Entry::verified(daily_seed, e.player, e.name, e.run).ok())
                .is_some_and(|e| board.add(e).is_ok());
            if !kept {
                skipped += 1;
            }
        }
        (board, skipped)
    }

    /// The board as file text: one JSON line an entry.
    pub fn to_text(&self) -> String {
        self.entries
            .iter()
            .filter_map(|e| serde_json::to_string(e).ok())
            .map(|line| line + "\n")
            .collect()
    }

    /// Puts a checked entry in its place; returns its rank from 0. A player
    /// has one entry a day.
    pub fn add(&mut self, entry: Entry) -> Result<usize, Refused> {
        if self.entries.iter().any(|e| e.player == entry.player) {
            return Err(Refused::Already);
        }
        // Better scores first; on a tie, whoever finished first.
        let at = self
            .entries
            .iter()
            .position(|e| {
                (entry.score(), std::cmp::Reverse(entry.run.date))
                    > (e.score(), std::cmp::Reverse(e.run.date))
            })
            .unwrap_or(self.entries.len());
        self.entries.insert(at, entry);
        Ok(at)
    }

    /// The entries, best first.
    pub fn ranked(&self) -> &[Entry] {
        &self.entries
    }

    /// How many runs are on it.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether nobody is on it yet.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Where `player` stands, from 0, if they are on it.
    pub fn rank_of(&self, player: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.player == player)
    }

    /// The day as `YYYY-MM-DD`.
    pub fn date(&self) -> String {
        let (y, m, d) = crate::history::civil_date(self.day);
        format!("{y:04}-{m:02}-{d:02}")
    }
}

/// The seed of `day`'s daily: what a board for that day checks against.
pub const fn daily_seed(day: u64) -> u64 {
    seed::daily(day)
}

#[cfg(test)]
mod tests {
    use root_cause_core::Replay;

    use super::*;

    const SRE: &str = include_str!("../../sim/golden/0000-0003-sre.rcr");
    const BACKEND: &str = include_str!("../../sim/golden/0000-0018-backend.rcr");

    /// A counted daily run from a golden replay, as if `seed` were the
    /// day's: the golden seeds stand in for a daily's.
    fn daily_run(text: &str, date: u64) -> (u64, RunRecord) {
        let replay = Replay::parse(text).unwrap();
        let game = replay.play_out().unwrap();
        let mut run = RunRecord::of(&game, date).unwrap();
        run.daily = true;
        (replay.seed, run)
    }

    #[test]
    fn names_are_letters_and_digits() {
        assert_eq!(check_name(" ana42 "), Ok("ana42".into()));
        assert!(check_name("ab").is_err());
        assert!(check_name("abcdefghijklmnopq").is_err());
        assert!(check_name("a b c").unwrap_err().contains("' '"));
        assert!(check_name("x\u{1b}[2J").is_err(), "no terminal codes");
        assert!(check_name("tên").is_err());
    }

    /// Feature p5-leaderboard: a run checks out only if its replay plays to
    /// the result it gives.
    #[test]
    fn a_forged_result_fails_the_replay_check() {
        let (seed, run) = daily_run(SRE, 100);
        assert!(Entry::verified(seed, "a".into(), "ana".into(), run.clone()).is_ok());
        let mut forged = run.clone();
        forged.score += 5_000;
        assert_eq!(
            Entry::verified(seed, "a".into(), "ana".into(), forged),
            Err(Refused::Mismatch)
        );
        let mut forged = run.clone();
        forged.won = true;
        forged.killer = None;
        assert_eq!(
            Entry::verified(seed, "a".into(), "ana".into(), forged),
            Err(Refused::Mismatch)
        );
        // A replay cut short, claiming the same death.
        let mut cut = run.clone();
        let mut replay = Replay::parse(&cut.replay).unwrap();
        replay.actions.truncate(10);
        cut.replay = replay.to_text();
        assert_eq!(
            Entry::verified(seed, "a".into(), "ana".into(), cut),
            Err(Refused::Unfinished)
        );
        // Another day's seed, practice, or not a daily at all.
        assert_eq!(
            Entry::verified(seed + 1, "a".into(), "ana".into(), run.clone()),
            Err(Refused::NotTheDaily)
        );
        let mut practice = run.clone();
        practice.practice = true;
        assert_eq!(
            Entry::verified(seed, "a".into(), "ana".into(), practice),
            Err(Refused::Practice)
        );
        let mut plain = run;
        plain.daily = false;
        assert_eq!(
            Entry::verified(seed, "a".into(), "ana".into(), plain),
            Err(Refused::NotTheDaily)
        );
    }

    #[test]
    fn a_harder_level_is_not_the_daily() {
        let mut replay = Replay::parse(SRE).unwrap();
        replay.severity = Severity::Sev3;
        let game = replay.play_out().unwrap();
        // Whatever this plays to, it is not the day's game.
        if let Some(mut run) = RunRecord::of(&game, 1) {
            run.daily = true;
            assert_eq!(
                Entry::verified(replay.seed, "a".into(), "ana".into(), run),
                Err(Refused::NotTheDaily)
            );
        }
    }

    #[test]
    fn the_board_ranks_wins_first_and_one_run_a_player() {
        // Both golden runs stand in for one day, the SRE's seed.
        let (seed, sre) = daily_run(SRE, 200);
        let mut board = DayBoard::new(7);
        let a = Entry::verified(seed, "a".into(), "ana".into(), sre.clone()).unwrap();
        assert_eq!(board.add(a.clone()), Ok(0));
        assert_eq!(board.add(a), Err(Refused::Already), "first try only");
        // The same death, finished earlier, ranks above it.
        let mut early = sre;
        early.date = 100;
        let b = Entry::verified(seed, "b".into(), "bo".into(), early).unwrap();
        assert_eq!(board.add(b), Ok(0));
        assert_eq!(board.rank_of("a"), Some(1));
        // A win beats both, from another seed, checked against its own.
        let (won_seed, won) = daily_run(BACKEND, 300);
        assert!(won.won);
        let c = Entry::verified(won_seed, "c".into(), "cy".into(), won).unwrap();
        assert_eq!(board.add(c), Ok(0));
        let names: Vec<&str> = board.ranked().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["cy", "bo", "ana"]);
    }

    #[test]
    fn the_file_is_checked_again_when_read() {
        let (seed, run) = daily_run(SRE, 200);
        let mut board = DayBoard::new(7);
        board
            .add(Entry::verified(seed, "a".into(), "ana".into(), run.clone()).unwrap())
            .unwrap();
        let mut text = board.to_text();
        let (back, skipped) = DayBoard::parse(7, seed, &text);
        assert_eq!((back.clone(), skipped), (board, 0));
        // An entry edited in the file, a broken line, a second entry for
        // the same player: all left off, the rest kept.
        let mut forged = Entry {
            player: "b".into(),
            name: "bo".into(),
            run: run.clone(),
        };
        forged.run.score = 99_999;
        text.push_str(&serde_json::to_string(&forged).unwrap());
        text.push_str("\nnot json\n");
        text.push_str(&back.to_text());
        let (again, skipped) = DayBoard::parse(7, seed, &text);
        assert_eq!(skipped, 3);
        assert_eq!(again.len(), 1);
        assert_eq!(again.date(), "1970-01-08");
    }
}
