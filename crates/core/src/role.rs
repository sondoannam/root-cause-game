//! Who the player is: a role chosen at the start of a run, with its own kit
//! and one skill on a cooldown. No power carries over between runs
//! (decision 0003), so a role is a choice, never an unlock.

/// Turns a skill takes to come back after it is used.
pub const SKILL_COOLDOWN: u32 = 30;
/// Maximum hit points a Backend starts with on top of everyone's.
pub const BACKEND_HP: i32 = 5;
/// How many turns back an SRE's Rollback goes.
pub const ROLLBACK_TURNS: usize = 3;
/// Turns a Data's Query shows every bug on the depth, counting the turn
/// it is used in.
pub const QUERY_TURNS: u32 = 2;

/// A starting role.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    /// A log file and a rubber duck; Hot Reload swaps places with a bug in
    /// sight.
    Frontend,
    /// The most hit points and a mechanical keyboard; Retry makes the next
    /// blow land twice.
    Backend,
    /// A fire extinguisher and a runbook; Rollback goes back to where the
    /// player stood three turns ago, with the hit points they had then.
    Sre,
    /// Two packages, already identified; Query shows every bug on the depth
    /// for a turn.
    Data,
}

impl Role {
    /// Every role, in the order the picker lists them.
    pub const ALL: [Role; 4] = [Role::Frontend, Role::Backend, Role::Sre, Role::Data];

    /// The role's name.
    pub const fn name(self) -> &'static str {
        match self {
            Role::Frontend => "Frontend",
            Role::Backend => "Backend",
            Role::Sre => "SRE",
            Role::Data => "Data",
        }
    }

    /// What the role starts with.
    pub const fn kit(self) -> &'static str {
        match self {
            Role::Frontend => "a log file and a rubber duck",
            Role::Backend => "25 HP and a mechanical keyboard",
            Role::Sre => "a fire extinguisher and a runbook",
            Role::Data => "two packages, already identified",
        }
    }

    /// The skill's name.
    pub const fn skill(self) -> &'static str {
        match self {
            Role::Frontend => "Hot Reload",
            Role::Backend => "Retry",
            Role::Sre => "Rollback",
            Role::Data => "Query",
        }
    }

    /// What the skill does, in one line.
    pub const fn skill_description(self) -> &'static str {
        match self {
            Role::Frontend => "swap places with a bug in sight",
            Role::Backend => "your next blow lands twice",
            Role::Sre => "back to where you stood 3 turns ago, with the HP you had",
            Role::Data => "see every bug on the depth for a turn",
        }
    }

    /// Whether the skill needs a tile picked in sight.
    pub const fn skill_needs_target(self) -> bool {
        matches!(self, Role::Frontend)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_roles_with_distinct_skills() {
        let mut skills: Vec<_> = Role::ALL.iter().map(|r| r.skill()).collect();
        skills.sort_unstable();
        skills.dedup();
        assert_eq!(skills.len(), 4);
        assert_eq!(
            Role::ALL.iter().filter(|r| r.skill_needs_target()).count(),
            1
        );
    }
}
