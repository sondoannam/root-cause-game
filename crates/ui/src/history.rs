//! The runs a player has finished, newest last, kept between sessions
//! (feature p5-history): one JSON line per run, the replay inside it.
//!
//! Reading is lenient: a line that does not read is skipped and counted,
//! never a reason to lose the rest or to stop the game.

use std::collections::VecDeque;

use root_cause_core::{Game, Outcome, Replay, Score, Severity, seed};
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
    /// Whether it was the daily dungeon.
    #[serde(default)]
    pub daily: bool,
    /// Whether it was a daily played again after the day's first attempt,
    /// which does not count.
    #[serde(default)]
    pub practice: bool,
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
            severity: game.severity().name().into(),
            won: score.won,
            depth: game.depth(),
            killer: match outcome {
                Outcome::Died { killer } => Some(killer.name().to_string()),
                Outcome::Won => None,
            },
            turns: game.turn(),
            score: score.points,
            replay: replay.to_text(),
            daily: false,
            practice: false,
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

/// Days whose daily was started, kept so the next attempt that day is
/// practice; older days are forgotten.
const DAILY_DAYS_KEPT: usize = 60;

/// A line saying the daily of `daily_started` (days since 1970) was begun.
#[derive(Serialize, Deserialize)]
struct DailyMark {
    daily_started: u64,
}

/// A line naming the hardest severity level won, kept apart from the runs
/// so it outlives them.
#[derive(Serialize, Deserialize)]
struct SeverityMark {
    severity_won: String,
}

/// The last [`HISTORY_LEN`] finished runs, oldest first, and the days whose
/// daily dungeon has been started.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    runs: VecDeque<RunRecord>,
    dailies: std::collections::BTreeSet<u64>,
    /// The hardest level won, if any.
    won: Option<Severity>,
}

impl History {
    /// Reads history text: one JSON object a line. Lines that do not read
    /// are skipped; the answer says how many.
    pub fn parse(text: &str) -> (Self, usize) {
        let mut history = Self::default();
        let mut skipped = 0;
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Ok(run) = serde_json::from_str::<RunRecord>(line) {
                history.push(run);
            } else if let Ok(mark) = serde_json::from_str::<DailyMark>(line) {
                history.mark_daily(mark.daily_started);
            } else if let Some(level) = serde_json::from_str::<SeverityMark>(line)
                .ok()
                .and_then(|m| Severity::parse(&m.severity_won))
            {
                history.mark_won(level);
            } else {
                skipped += 1;
            }
        }
        (history, skipped)
    }

    /// The history as text, one JSON line per run.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        if let Some(level) = self.won
            && let Ok(line) = serde_json::to_string(&SeverityMark {
                severity_won: level.name().into(),
            })
        {
            out.push_str(&line);
            out.push('\n');
        }
        for day in &self.dailies {
            if let Ok(line) = serde_json::to_string(&DailyMark {
                daily_started: *day,
            }) {
                out.push_str(&line);
                out.push('\n');
            }
        }
        for run in &self.runs {
            // A record of strings and numbers always serializes.
            if let Ok(line) = serde_json::to_string(run) {
                out.push_str(&line);
                out.push('\n');
            }
        }
        out
    }

    /// Notes a win at `level`.
    pub fn mark_won(&mut self, level: Severity) {
        self.won = self.won.max(Some(level));
    }

    /// The hardest level open to play: the one after the hardest won.
    pub fn unlocked(&self) -> Severity {
        self.won.map_or(Severity::Sev4, |w| w.next().unwrap_or(w))
    }

    /// Adds a finished run, dropping the oldest past [`HISTORY_LEN`].
    pub fn push(&mut self, run: RunRecord) {
        if run.won
            && let Some(level) = Severity::parse(&run.severity)
        {
            self.mark_won(level);
        }
        if self.runs.len() == HISTORY_LEN {
            self.runs.pop_front();
        }
        self.runs.push_back(run);
    }

    /// Notes that the daily of `day` has been started.
    pub fn mark_daily(&mut self, day: u64) {
        self.dailies.insert(day);
        while self.dailies.len() > DAILY_DAYS_KEPT {
            self.dailies.pop_first();
        }
    }

    /// Whether the daily of `day` has been started before.
    pub fn daily_started(&self, day: u64) -> bool {
        self.dailies.contains(&day)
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
            daily: n == 3,
            practice: false,
        }
    }

    #[test]
    fn text_round_trip() {
        let mut history = History::default();
        for n in 0..5 {
            history.push(record(n));
        }
        let text = history.to_text();
        assert_eq!(text.lines().count(), 6, "five runs and the level won");
        assert_eq!(History::parse(&text), (history, 0));
    }

    /// Feature p5-daily: the days whose daily was started are kept with
    /// the runs, and lines from before dailies still read.
    #[test]
    fn daily_days_round_trip() {
        let mut history = History::default();
        history.push(record(3));
        history.mark_daily(20_809);
        assert!(history.daily_started(20_809));
        assert!(!history.daily_started(20_810));
        let (back, skipped) = History::parse(&history.to_text());
        assert_eq!((back, skipped), (history.clone(), 0));
        let mut old = serde_json::to_value(record(1)).unwrap();
        old.as_object_mut().unwrap().remove("daily");
        old.as_object_mut().unwrap().remove("practice");
        let (read, skipped) = History::parse(&old.to_string());
        assert_eq!((read.len(), skipped), (1, 0));
        for day in 0..100 {
            history.mark_daily(day);
        }
        assert!(
            history.daily_started(20_809) && !history.daily_started(0),
            "old days go"
        );
    }

    /// Feature p5-severity: a win opens the next level, and the record of
    /// it outlives the runs.
    #[test]
    fn wins_open_the_next_level() {
        let mut history = History::default();
        assert_eq!(history.unlocked(), Severity::Sev4);
        history.push(record(1)); // a loss
        assert_eq!(history.unlocked(), Severity::Sev4);
        history.push(record(2)); // a win at SEV4
        assert_eq!(history.unlocked(), Severity::Sev3);
        let mut hard = record(4);
        hard.severity = "SEV1".into();
        history.push(hard);
        assert_eq!(history.unlocked(), Severity::Sev1);
        for n in 0..HISTORY_LEN as u64 {
            history.push(record(2 * n + 1));
        }
        let (back, skipped) = History::parse(&history.to_text());
        assert_eq!(skipped, 0);
        assert_eq!(
            back.unlocked(),
            Severity::Sev1,
            "kept after the run is gone"
        );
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
