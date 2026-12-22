//! The runs a player has finished, newest last, kept between sessions
//! (feature p5-history): one JSON line per run, the replay inside it.
//!
//! Reading is lenient: a line that does not read is skipped and counted,
//! never a reason to lose the rest or to stop the game.

use std::collections::VecDeque;

use root_cause_core::{Game, Outcome, Replay, Score, seed};
use serde::{Deserialize, Serialize};

/// Runs kept; the oldest goes when one more is added.
pub const HISTORY_LEN: usize = 200;

/// One finished run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRecord {
    /// When it ended, in seconds since 1970 (UTC).
    pub date: u64,
    /// The seed's code, as the status line shows it.
    pub seed: String,
    /// The role's name, if one was picked.
    pub role: Option<String>,
    /// The severity level it was played at.
    pub severity: String,
    /// Whether the run was won.
    pub won: bool,
    /// The depth reached.
    pub depth: u32,
    /// What killed the player, on a loss.
    pub killer: Option<String>,
    /// Turns taken.
    pub turns: u32,
    /// Its score's points (wins rank first; see `won`).
    pub score: u64,
    /// The run as a replay, in its text form.
    pub replay: String,
}

impl RunRecord {
    /// The record of `game`, a finished run, ended at `date`; `None` for a
    /// run that is not over or cannot be replayed.
    pub fn of(game: &Game, date: u64) -> Option<Self> {
        let outcome = game.outcome()?;
        let replay = game.replay()?;
        let score = Score::of(game);
        Some(Self {
            date,
            seed: seed::label(game.seed()),
            role: game.role().map(|r| r.name().to_string()),
            severity: "SEV4".into(),
            won: score.won,
            depth: game.depth(),
            killer: match outcome {
                Outcome::Died { killer } => Some(killer.name().to_string()),
                Outcome::Won => None,
            },
            turns: game.turn(),
            score: score.points,
            replay: replay.to_text(),
        })
    }

    /// The run's replay, if its text still reads.
    pub fn replay(&self) -> Option<Replay> {
        Replay::parse(&self.replay).ok()
    }

    /// The seed, if its code still reads.
    pub fn seed_value(&self) -> Option<u64> {
        seed::parse(&self.seed).ok()
    }

    /// The day it ended, as `YYYY-MM-DD` (UTC).
    pub fn day(&self) -> String {
        let (y, m, d) = civil_date(self.date / 86_400);
        format!("{y:04}-{m:02}-{d:02}")
    }
}

/// The calendar date `days` after 1970-01-01 (Howard Hinnant's
/// `civil_from_days`).
pub fn civil_date(days: u64) -> (i64, u32, u32) {
    let z = i64::try_from(days).unwrap_or(i64::MAX / 2) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        y,
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
    )
}

/// The last [`HISTORY_LEN`] finished runs, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    runs: VecDeque<RunRecord>,
}

impl History {
    /// Reads history text: one JSON object a line. Lines that do not read
    /// are skipped; the answer says how many.
    pub fn parse(text: &str) -> (Self, usize) {
        let mut history = Self::default();
        let mut skipped = 0;
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            match serde_json::from_str::<RunRecord>(line) {
                Ok(run) => history.push(run),
                Err(_) => skipped += 1,
            }
        }
        (history, skipped)
    }

    /// The history as text, one JSON line per run.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for run in &self.runs {
            // A record of strings and numbers always serializes.
            if let Ok(line) = serde_json::to_string(run) {
                out.push_str(&line);
                out.push('\n');
            }
        }
        out
    }

    /// Adds a finished run, dropping the oldest past [`HISTORY_LEN`].
    pub fn push(&mut self, run: RunRecord) {
        if self.runs.len() == HISTORY_LEN {
            self.runs.pop_front();
        }
        self.runs.push_back(run);
    }

    /// How many runs it holds.
    pub fn len(&self) -> usize {
        self.runs.len()
    }

    /// Whether it holds none.
    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    /// The runs, newest first.
    pub fn newest_first(&self) -> impl Iterator<Item = &RunRecord> {
        self.runs.iter().rev()
    }

    /// The `i`th run counting from the newest, 0 being the newest.
    pub fn nth_newest(&self, i: usize) -> Option<&RunRecord> {
        self.runs
            .len()
            .checked_sub(i + 1)
            .and_then(|at| self.runs.get(at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use root_cause_core::Action;

    fn record(n: u64) -> RunRecord {
        RunRecord {
            date: 1_766_400_000 + n,
            seed: seed::label(n),
            role: Some("SRE".into()),
            severity: "SEV4".into(),
            won: n.is_multiple_of(2),
            depth: 3,
            killer: (n % 2 == 1).then(|| "a Race Condition".into()),
            turns: 400,
            score: 3_500,
            replay: format!(
                "root-cause replay 1\nrules 11\nseed {}\nactions\nw\n",
                seed::label(n)
            ),
        }
    }

    #[test]
    fn text_round_trip() {
        let mut history = History::default();
        for n in 0..5 {
            history.push(record(n));
        }
        let text = history.to_text();
        assert_eq!(text.lines().count(), 5);
        assert_eq!(History::parse(&text), (history, 0));
    }

    #[test]
    fn keeps_the_last_two_hundred() {
        let mut history = History::default();
        for n in 0..250 {
            history.push(record(n));
        }
        assert_eq!(history.len(), HISTORY_LEN);
        assert_eq!(history.nth_newest(0).unwrap().date, record(249).date);
        assert_eq!(history.nth_newest(199).unwrap().date, record(50).date);
        assert!(history.nth_newest(200).is_none());
    }

    #[test]
    fn broken_lines_are_skipped_and_counted() {
        let good = serde_json::to_string(&record(1)).unwrap();
        let text = format!("{good}\nnot json\n\n{{\"date\":1}}\n{good}\n");
        let (history, skipped) = History::parse(&text);
        assert_eq!((history.len(), skipped), (2, 2));
    }

    #[test]
    fn a_finished_run_is_recorded() {
        let mut game = Game::new_run(5);
        assert!(RunRecord::of(&game, 0).is_none(), "not over");
        while !game.is_over() {
            game.apply(Action::Wait);
            assert!(game.turn() < 100_000);
        }
        let run = RunRecord::of(&game, 86_400 * 365).unwrap();
        assert_eq!(run.day(), "1971-01-01");
        assert_eq!(run.seed, "0000-0005");
        assert!(!run.won && run.killer.is_some());
        assert_eq!(
            run.replay().unwrap().play_out().unwrap().turn(),
            game.turn()
        );
        assert_eq!(run.seed_value(), Some(5));
    }

    #[test]
    fn dates() {
        assert_eq!(civil_date(0), (1970, 1, 1));
        assert_eq!(civil_date(59), (1970, 3, 1));
        assert_eq!(civil_date(10_957), (2000, 1, 1));
        assert_eq!(civil_date(11_016), (2000, 2, 29));
        assert_eq!(civil_date(20_809), (2026, 12, 22));
    }
}
