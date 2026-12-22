//! A score for comparing runs (feature p5-score); the formula is written
//! down in `docs/product/scoring.md`.
//!
//! Runs rank wins first and points second, so a slow win beats any loss.
//! Points: 1,000 per depth reached, 100 per bug killed, 2,000 per fix on
//! the Root Cause, and on a win 10,000 more, less one per turn taken.

use std::cmp::Ordering;

use crate::{Game, Outcome};

/// Points per depth reached.
pub const PER_DEPTH: u64 = 1_000;
/// Points per bug the player killed.
pub const PER_KILL: u64 = 100;
/// Points per fix on the Root Cause.
pub const PER_FIX: u64 = 2_000;
/// Points for a win, before the turns it took come off.
pub const WIN_BONUS: u64 = 10_000;

/// How a run scored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Score {
    /// Whether the run was won.
    pub won: bool,
    /// The points.
    pub points: u64,
}

impl Score {
    /// The score of `game` as it stands.
    pub fn of(game: &Game) -> Self {
        let won = game.outcome() == Some(Outcome::Won);
        let mut points = u64::from(game.depth()) * PER_DEPTH
            + u64::from(game.kills()) * PER_KILL
            + u64::from(game.fixes()) * PER_FIX;
        if won {
            points += WIN_BONUS.saturating_sub(u64::from(game.turn()));
        }
        Self { won, points }
    }
}

impl Ord for Score {
    /// Wins first, then more points.
    fn cmp(&self, other: &Self) -> Ordering {
        self.won
            .cmp(&other.won)
            .then(self.points.cmp(&other.points))
    }
}

impl PartialOrd for Score {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Replay;

    #[test]
    fn a_new_run_scores_its_first_depth() {
        let game = Game::new_run(3);
        assert_eq!(
            Score::of(&game),
            Score {
                won: false,
                points: PER_DEPTH
            }
        );
    }

    #[test]
    fn wins_rank_above_any_loss() {
        let slow_win = Score {
            won: true,
            points: 0,
        };
        let big_loss = Score {
            won: false,
            points: 1_000_000,
        };
        assert!(slow_win > big_loss);
        let fast = Score {
            won: true,
            points: 20_000,
        };
        assert!(fast > slow_win);
        let mut list = vec![big_loss, fast, slow_win];
        list.sort_unstable_by(|a, b| b.cmp(a));
        assert_eq!(list, [fast, slow_win, big_loss]);
    }

    /// Scripted outcomes: the golden bot runs, whose ends are known.
    #[test]
    fn scored_outcomes() {
        let run = |text: &str| Replay::parse(text).unwrap().play_out().unwrap();
        let won = run(include_str!("../../sim/golden/0000-0018-backend.rcr"));
        let score = Score::of(&won);
        assert!(score.won);
        assert_eq!(won.fixes(), 3, "the Root Cause takes three fixes");
        assert_eq!(
            score.points,
            8 * PER_DEPTH + u64::from(won.kills()) * PER_KILL + 3 * PER_FIX + WIN_BONUS - 1073
        );
        let died = run(include_str!("../../sim/golden/0000-0007-none.rcr"));
        let lost = Score::of(&died);
        assert!(!lost.won);
        assert_eq!(
            lost.points,
            u64::from(died.depth()) * PER_DEPTH
                + u64::from(died.kills()) * PER_KILL
                + u64::from(died.fixes()) * PER_FIX
        );
        assert!(died.kills() > 0, "the bot fights on its way");
        assert!(score > lost);
    }
}
