//! Severity levels, SEV4 (the game as designed) to SEV1 (feature
//! p5-severity). Winning a level opens the next; each adds one rule on top
//! of the ones below. A run's level is part of its replay.

use std::fmt;

/// How hard a run is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// The game as it is.
    #[default]
    Sev4,
    /// The threat budget is a quarter larger.
    Sev3,
    /// A new depth heals nothing, and out-of-depth bugs come twice as often.
    Sev2,
    /// The Root Cause needs four fixes, and its symptoms come three at a
    /// time.
    Sev1,
}

impl Severity {
    /// Every level, easiest first.
    pub const ALL: [Severity; 4] = [Self::Sev4, Self::Sev3, Self::Sev2, Self::Sev1];

    /// How players write it: `SEV4` to `SEV1`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sev4 => "SEV4",
            Self::Sev3 => "SEV3",
            Self::Sev2 => "SEV2",
            Self::Sev1 => "SEV1",
        }
    }

    /// The rule this level adds to the ones below it, in a line.
    pub const fn rule(self) -> &'static str {
        match self {
            Self::Sev4 => "the game as designed",
            Self::Sev3 => "a quarter more bugs on every depth",
            Self::Sev2 => "a new depth heals nothing; bugs from deeper come twice as often",
            Self::Sev1 => "the Root Cause needs four fixes; its symptoms come three at a time",
        }
    }

    /// The level named `text` (`SEV3`, `sev3`).
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|s| s.name().eq_ignore_ascii_case(text.trim()))
    }

    /// The level a win here opens.
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Sev4 => Some(Self::Sev3),
            Self::Sev3 => Some(Self::Sev2),
            Self::Sev2 => Some(Self::Sev1),
            Self::Sev1 => None,
        }
    }

    /// A depth's threat budget at this level.
    pub const fn budget(self, base: u32) -> u32 {
        if matches!(self, Self::Sev4) {
            base
        } else {
            base + base / 4
        }
    }

    /// Whether reaching a new depth heals.
    pub const fn heals_on_descend(self) -> bool {
        matches!(self, Self::Sev4 | Self::Sev3)
    }

    /// Chance, out of 4, of a bug from deeper on a depth.
    pub const fn out_of_depth_chance(self, base: u32) -> u32 {
        if matches!(self, Self::Sev2 | Self::Sev1) {
            base * 2
        } else {
            base
        }
    }

    /// Fixes the Root Cause needs.
    pub const fn boss_fixes(self, base: i32) -> i32 {
        if matches!(self, Self::Sev1) {
            base + 1
        } else {
            base
        }
    }

    /// Symptoms the Root Cause calls up at a time.
    pub const fn symptoms(self, base: usize) -> usize {
        if matches!(self, Self::Sev1) {
            base + 1
        } else {
            base
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each level keeps the rules of the ones below and adds its own.
    #[test]
    fn a_rule_per_level() {
        use Severity::{Sev1, Sev2, Sev3, Sev4};
        assert_eq!(
            Severity::ALL.map(|s| s.budget(16)),
            [16, 20, 20, 20],
            "SEV3 and up: a quarter more"
        );
        assert_eq!(
            Severity::ALL.map(Severity::heals_on_descend),
            [true, true, false, false]
        );
        assert_eq!(
            Severity::ALL.map(|s| s.out_of_depth_chance(1)),
            [1, 1, 2, 2]
        );
        assert_eq!(Severity::ALL.map(|s| s.boss_fixes(3)), [3, 3, 3, 4]);
        assert_eq!(Severity::ALL.map(|s| s.symptoms(2)), [2, 2, 2, 3]);
        assert_eq!(Sev4.next(), Some(Sev3));
        assert_eq!(Sev1.next(), None);
        assert!(Sev1 > Sev2 && Sev2 > Sev3 && Sev3 > Sev4);
        for s in Severity::ALL {
            assert_eq!(Severity::parse(&s.name().to_lowercase()), Some(s));
        }
        assert_eq!(Severity::parse("SEV5"), None);
    }
}
