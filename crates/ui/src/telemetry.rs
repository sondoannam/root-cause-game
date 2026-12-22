//! Opt-in run summaries, for balancing the game on real runs as well as the
//! bot's. A summary holds the rules and game versions, the seed code, the
//! role, the severity, how the run ended, the depth, the killer, the turns
//! and the score: no name, key, path or address. Front ends keep every
//! summary in a local file; one leaves the machine only when the player has
//! said yes and the build has a collector address, which is empty in every
//! build until the owner chooses where summaries go.

use root_cause_core::{Game, Outcome, RULES_VERSION, Score, seed};
use serde::{Deserialize, Serialize};

use crate::Options;

/// Where shared summaries go. Empty: this build sends nothing.
pub const COLLECTOR: &str = "";

/// What the game asks, once, after the first finished run.
pub const QUESTION: &str = "Share a summary of each run (no name, no key, nothing else) to help \
                            balance the game? You can change this in Options.";

/// One finished run, as shared.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Summary {
    /// The rules version the run was played under.
    pub rules: u32,
    /// The game's version.
    pub version: String,
    /// The seed's code.
    pub seed: String,
    /// The role's name, if one was picked.
    pub role: Option<String>,
    /// The severity level.
    pub severity: String,
    /// `won` or `died`.
    pub outcome: String,
    /// The depth reached.
    pub depth: u32,
    /// What killed the player, on a loss.
    pub killer: Option<String>,
    /// Turns taken.
    pub turns: u32,
    /// The score's points.
    pub score: u64,
}

impl Summary {
    /// The summary of `game`, once it is over.
    pub fn of(game: &Game) -> Option<Self> {
        let outcome = game.outcome()?;
        Some(Self {
            rules: RULES_VERSION,
            version: env!("CARGO_PKG_VERSION").into(),
            seed: seed::label(game.seed()),
            role: game.role().map(|r| r.name().to_string()),
            severity: game.severity().name().into(),
            outcome: match outcome {
                Outcome::Won => "won",
                Outcome::Died { .. } => "died",
            }
            .into(),
            depth: game.depth(),
            killer: match outcome {
                Outcome::Died { killer } => Some(killer.name().to_string()),
                Outcome::Won => None,
            },
            turns: game.turn(),
            score: Score::of(game).points,
        })
    }

    /// One line of a summaries file.
    pub fn to_line(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The summaries in a file of lines, and how many lines did not read.
    pub fn parse_lines(text: &str) -> (Vec<Self>, usize) {
        let mut skipped = 0;
        let summaries = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| serde_json::from_str(l).inspect_err(|_| skipped += 1).ok())
            .collect();
        (summaries, skipped)
    }
}

/// Summaries a front end keeps; older ones are dropped.
pub const KEEP_SUMMARIES: usize = 1000;

/// A summaries file with `summary` added at the end, keeping only the
/// newest [`KEEP_SUMMARIES`] lines.
pub fn append(file: &str, summary: &Summary) -> String {
    let mut lines: Vec<&str> = file.lines().filter(|l| !l.trim().is_empty()).collect();
    let line = summary.to_line();
    lines.push(&line);
    let start = lines.len().saturating_sub(KEEP_SUMMARIES);
    let mut text = lines[start..].join("\n");
    text.push('\n');
    text
}

/// Where a summary may go under `options`: nowhere unless the player said
/// yes and this build has a collector address.
pub fn destination(options: &Options) -> Option<&'static str> {
    (options.share && !COLLECTOR.is_empty()).then_some(COLLECTOR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use root_cause_core::Action;

    fn finished() -> Game {
        let mut game = Game::new_run(5);
        while !game.is_over() {
            game.apply(Action::Wait);
            assert!(game.turn() < 100_000);
        }
        game
    }

    /// Feature p6-telemetry: a summary has exactly the agreed fields.
    #[test]
    fn a_summary_has_exactly_the_agreed_fields() {
        assert_eq!(Summary::of(&Game::new_run(1)), None, "not before the end");
        let summary = Summary::of(&finished()).unwrap();
        let value: serde_json::Value = serde_json::from_str(&summary.to_line()).unwrap();
        let mut fields: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        fields.sort_unstable();
        assert_eq!(
            fields,
            [
                "depth", "killer", "outcome", "role", "rules", "score", "seed", "severity",
                "turns", "version"
            ]
        );
        assert_eq!(summary.outcome, "died");
        assert_eq!(summary.role, None);
        assert_eq!(summary.seed, "0000-0005");
        assert_eq!(summary.rules, RULES_VERSION);
        let (back, skipped) = Summary::parse_lines(&format!("{}\nnot json\n", summary.to_line()));
        assert_eq!((back, skipped), (vec![summary.clone()], 1));
        // A line with anything more is not a summary.
        let extra = summary.to_line().replace('}', ",\"name\":\"bob\"}");
        assert_eq!(Summary::parse_lines(&extra).0, vec![]);
        // The file keeps the newest summaries.
        let mut file = String::new();
        for _ in 0..KEEP_SUMMARIES + 3 {
            file = append(&file, &summary);
        }
        assert_eq!(file.lines().count(), KEEP_SUMMARIES);
    }

    /// Feature p6-telemetry: nothing goes anywhere while sharing is off or
    /// the build has no address, and this build has none.
    #[test]
    fn nothing_is_sent_while_off_or_with_no_address() {
        let mut options = Options::default();
        assert!(!options.share, "off by default");
        assert_eq!(destination(&options), None);
        options.share = true;
        assert_eq!(destination(&options), None, "no address in this build");
        assert!(COLLECTOR.is_empty());
    }
}
