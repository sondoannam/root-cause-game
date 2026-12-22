//! A run as its seed and its actions (decision 0004), written as text.
//!
//! ```text
//! root-cause replay 1
//! rules 11
//! seed KQ3M-7XTA
//! role Backend
//! actions
//! mE mE w > g u0 u1:N t2@12,5 i0>3 r s s@4,7 d1
//! ```
//!
//! The actions are words split by spaces or lines: `m` and a direction is a
//! step, `w` a wait, `>` the stairs, `g` a pick up, `u` a use (`:` and a
//! direction when aimed), `d` a drop, `t` a throw at `@x,y`, `i` a duck
//! explaining one slot to another, `r` a reap and `s` the skill (`@x,y`
//! when it needs a tile). A replay plays back only under the rules version
//! that made it.

use std::fmt;

use crate::{Action, Dir, Game, Pos, RULES_VERSION, Role, Severity, seed};

/// The first line of every replay; the number is the format's version.
const MAGIC: &str = "root-cause replay 1";

/// Actions written on one line of the file.
const PER_LINE: usize = 20;

/// A run that can be played again: where it started and what was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replay {
    /// The rules version that made it.
    pub rules: u32,
    /// The run's seed.
    pub seed: u64,
    /// The role picked, if any.
    pub role: Option<Role>,
    /// The severity level; a file without one is SEV4.
    pub severity: Severity,
    /// Every action handed to the game, in order.
    pub actions: Vec<Action>,
}

/// Why a replay could not be read or played.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayError {
    /// The text is not a replay, or a part of it does not read; the line
    /// number from 1, and what is wrong there.
    Format(usize, String),
    /// Made under another rules version: it would play a different game.
    Rules {
        /// The version that made the replay.
        made: u32,
        /// The version of this build.
        this: u32,
    },
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(line, why) => write!(f, "not a replay (line {line}: {why})"),
            Self::Rules { made, this } => write!(
                f,
                "this replay was made under rules version {made}, and this build \
                 plays version {this}; only the build that made it can play it"
            ),
        }
    }
}

impl std::error::Error for ReplayError {}

impl Replay {
    /// The run's first state: the dungeon its seed makes, as its role.
    /// Refused under another rules version.
    pub fn start(&self) -> Result<Game, ReplayError> {
        if self.rules != RULES_VERSION {
            return Err(ReplayError::Rules {
                made: self.rules,
                this: RULES_VERSION,
            });
        }
        Ok(match self.role {
            Some(role) => Game::new_run_as_at(self.seed, role, self.severity),
            None => Game::new_run_at(self.seed, self.severity),
        })
    }

    /// The run played to its last action.
    pub fn play_out(&self) -> Result<Game, ReplayError> {
        let mut game = self.start()?;
        for action in &self.actions {
            game.apply(*action);
        }
        Ok(game)
    }

    /// The replay as text, for a file.
    pub fn to_text(&self) -> String {
        let mut out = format!(
            "{MAGIC}\nrules {}\nseed {}\n",
            self.rules,
            seed::label(self.seed)
        );
        if let Some(role) = self.role {
            out.push_str(&format!("role {}\n", role.name()));
        }
        if self.severity != Severity::Sev4 {
            out.push_str(&format!("severity {}\n", self.severity.name()));
        }
        out.push_str("actions\n");
        for line in self.actions.chunks(PER_LINE) {
            let words: Vec<String> = line.iter().map(|a| word(*a)).collect();
            out.push_str(&words.join(" "));
            out.push('\n');
        }
        out
    }

    /// Reads a replay written by [`Replay::to_text`].
    pub fn parse(text: &str) -> Result<Self, ReplayError> {
        let mut lines = text.lines().enumerate().map(|(i, l)| (i + 1, l.trim()));
        let bad = |line: usize, why: &str| ReplayError::Format(line, why.into());
        match lines.next() {
            Some((_, MAGIC)) => {}
            Some((n, _)) => return Err(bad(n, "does not start with the replay header")),
            None => return Err(bad(1, "empty")),
        }
        let (mut rules, mut run_seed, mut role) = (None, None, None);
        let mut severity = Severity::Sev4;
        let mut actions = Vec::new();
        let mut in_actions = false;
        for (n, line) in lines {
            if in_actions {
                for w in line.split_whitespace() {
                    actions
                        .push(action(w).ok_or_else(|| bad(n, &format!("'{w}' is not an action")))?);
                }
                continue;
            }
            if line.is_empty() {
                continue;
            }
            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            match key {
                "rules" => {
                    rules = Some(value.parse().map_err(|_| bad(n, "rules version"))?);
                }
                "seed" => {
                    run_seed = Some(seed::parse(value).map_err(|e| bad(n, &e.to_string()))?);
                }
                "role" => {
                    role = Some(
                        Role::ALL
                            .into_iter()
                            .find(|r| r.name().eq_ignore_ascii_case(value))
                            .ok_or_else(|| bad(n, &format!("no role called '{value}'")))?,
                    );
                }
                "severity" => {
                    severity = Severity::parse(value)
                        .ok_or_else(|| bad(n, &format!("no severity called '{value}'")))?;
                }
                "actions" if value.is_empty() => in_actions = true,
                "actions" => return Err(bad(n, "nothing may follow 'actions' on its line")),
                // Unknown lines would change the game in a way this build
                // cannot know, so they are refused rather than skipped.
                _ => return Err(bad(n, &format!("unknown line '{key}'"))),
            }
        }
        if !in_actions {
            return Err(bad(text.lines().count().max(1), "no actions"));
        }
        Ok(Self {
            rules: rules.ok_or_else(|| bad(2, "no rules version"))?,
            seed: run_seed.ok_or_else(|| bad(3, "no seed"))?,
            role,
            severity,
            actions,
        })
    }
}

/// The short name of a direction in a replay.
const fn dir_word(dir: Dir) -> &'static str {
    match dir {
        Dir::N => "N",
        Dir::NE => "NE",
        Dir::E => "E",
        Dir::SE => "SE",
        Dir::S => "S",
        Dir::SW => "SW",
        Dir::W => "W",
        Dir::NW => "NW",
    }
}

fn dir_of(word: &str) -> Option<Dir> {
    Dir::ALL.into_iter().find(|d| dir_word(*d) == word)
}

fn pos_word(at: Pos) -> String {
    format!("@{},{}", at.x, at.y)
}

fn pos_of(word: &str) -> Option<Pos> {
    let (x, y) = word.strip_prefix('@')?.split_once(',')?;
    Some(Pos::new(x.parse().ok()?, y.parse().ok()?))
}

/// One action as a word.
fn word(action: Action) -> String {
    match action {
        Action::Move(dir) => format!("m{}", dir_word(dir)),
        Action::Wait => "w".into(),
        Action::Descend => ">".into(),
        Action::PickUp => "g".into(),
        Action::Use { slot, dir: None } => format!("u{slot}"),
        Action::Use {
            slot,
            dir: Some(dir),
        } => format!("u{slot}:{}", dir_word(dir)),
        Action::Drop { slot } => format!("d{slot}"),
        Action::Throw { slot, at } => format!("t{slot}{}", pos_word(at)),
        Action::Identify { duck, target } => format!("i{duck}>{target}"),
        Action::Reap => "r".into(),
        Action::Skill { at: None } => "s".into(),
        Action::Skill { at: Some(at) } => format!("s{}", pos_word(at)),
    }
}

/// The action a word stands for.
fn action(word: &str) -> Option<Action> {
    let mut chars = word.chars();
    let head = chars.next()?;
    let rest = chars.as_str();
    let slot = |s: &str| s.parse::<usize>().ok();
    Some(match head {
        'm' => Action::Move(dir_of(rest)?),
        'w' if rest.is_empty() => Action::Wait,
        '>' if rest.is_empty() => Action::Descend,
        'g' if rest.is_empty() => Action::PickUp,
        'r' if rest.is_empty() => Action::Reap,
        'u' => match rest.split_once(':') {
            Some((s, d)) => Action::Use {
                slot: slot(s)?,
                dir: Some(dir_of(d)?),
            },
            None => Action::Use {
                slot: slot(rest)?,
                dir: None,
            },
        },
        'd' => Action::Drop { slot: slot(rest)? },
        't' => {
            let (s, at) = rest.split_once('@')?;
            Action::Throw {
                slot: slot(s)?,
                at: pos_of(&format!("@{at}"))?,
            }
        }
        'i' => {
            let (duck, target) = rest.split_once('>')?;
            Action::Identify {
                duck: slot(duck)?,
                target: slot(target)?,
            }
        }
        's' if rest.is_empty() => Action::Skill { at: None },
        's' => Action::Skill {
            at: Some(pos_of(rest)?),
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_kind() -> Vec<Action> {
        let mut all: Vec<Action> = Dir::ALL.into_iter().map(Action::Move).collect();
        all.extend([
            Action::Wait,
            Action::Descend,
            Action::PickUp,
            Action::Reap,
            Action::Use { slot: 0, dir: None },
            Action::Use {
                slot: 11,
                dir: Some(Dir::SW),
            },
            Action::Drop { slot: 3 },
            Action::Throw {
                slot: 2,
                at: Pos::new(12, 5),
            },
            Action::Throw {
                slot: 2,
                at: Pos::new(-1, -40),
            },
            Action::Identify { duck: 0, target: 4 },
            Action::Skill { at: None },
            Action::Skill {
                at: Some(Pos::new(7, 70)),
            },
        ]);
        all
    }

    #[test]
    fn every_action_reads_back() {
        for a in every_kind() {
            assert_eq!(action(&word(a)), Some(a), "{}", word(a));
        }
        for bad in [
            "", "x", "m", "mQ", "w2", "u", "u1:", "tx@1,2", "t1@1", "i1", "s@", "s@1,",
        ] {
            assert_eq!(action(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn text_round_trip() {
        let replay = Replay {
            rules: RULES_VERSION,
            seed: seed::parse("KQ3M-7XTA").unwrap(),
            role: Some(Role::Sre),
            severity: Severity::Sev4,
            actions: every_kind().repeat(3),
        };
        let text = replay.to_text();
        assert!(text.starts_with("root-cause replay 1\nrules "));
        assert!(
            text.contains("seed KQ3M-7XTA\nrole SRE\nactions\n"),
            "{text}"
        );
        assert_eq!(Replay::parse(&text), Ok(replay.clone()));
        // No role, no actions, Windows line ends.
        let bare = Replay {
            role: None,
            actions: Vec::new(),
            ..replay.clone()
        };
        assert_eq!(
            Replay::parse(&bare.to_text().replace('\n', "\r\n")),
            Ok(bare)
        );
        // A harder level is written down; SEV4 is left out.
        let hard = Replay {
            severity: Severity::Sev2,
            ..replay
        };
        let text = hard.to_text();
        assert!(text.contains("role SRE\nseverity SEV2\nactions"), "{text}");
        assert_eq!(Replay::parse(&text), Ok(hard));
    }

    #[test]
    fn bad_files_say_where() {
        let err = |t: &str| Replay::parse(t).unwrap_err();
        assert_eq!(err(""), ReplayError::Format(1, "empty".into()));
        assert!(matches!(err("hello"), ReplayError::Format(1, _)));
        let head = "root-cause replay 1\nrules 11\nseed 0000-0007\n";
        assert!(matches!(err(head), ReplayError::Format(_, w) if w == "no actions"));
        assert!(
            matches!(err(&format!("{head}cheat on\nactions\n")), ReplayError::Format(4, w) if w.contains("cheat"))
        );
        assert!(
            matches!(err(&format!("{head}actions\nw w zz\n")), ReplayError::Format(5, w) if w.contains("'zz'"))
        );
        assert!(matches!(
            err("root-cause replay 1\nrules 11\nseed nope\nactions\n"),
            ReplayError::Format(3, _)
        )); // Nothing may ride on the actions line: it would be dropped.
        assert!(
            matches!(err(&format!("{head}actions w\nw\n")), ReplayError::Format(4, w) if w.contains("follow"))
        );
    }

    /// A throw at a cell far off any map, as a hand-made file can ask for,
    /// is played without a panic.
    #[test]
    fn a_throw_far_off_the_map_is_harmless() {
        let replay = Replay::parse(
            "root-cause replay 1\nrules 11\nseed 0000-0007\nrole Frontend\nactions\nt0@-2147483648,0\nt0@2147483647,-2147483648\n",
        )
        .unwrap();
        let game = replay.play_out().unwrap();
        assert!(game.turn() <= 2);
    }

    #[test]
    fn another_rules_version_is_refused() {
        let replay = Replay {
            rules: RULES_VERSION - 1,
            seed: 7,
            role: None,
            severity: Severity::Sev4,
            actions: vec![Action::Wait],
        };
        let refused = replay.start().unwrap_err();
        assert_eq!(
            refused,
            ReplayError::Rules {
                made: RULES_VERSION - 1,
                this: RULES_VERSION
            }
        );
        assert!(refused.to_string().contains("only the build that made it"));
        assert!(replay.play_out().is_err());
    }
}
