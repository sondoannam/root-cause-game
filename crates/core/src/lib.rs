//! Root Cause game rules.
//!
//! The core is pure logic: no I/O, no clock, no UI types, and every random
//! draw comes from an explicitly seeded stream (decision 0004). Front ends in
//! the other crates send actions in and read events out.

/// Version of the rules, bumped whenever the same seed and commands would
/// produce a different game. Replays record it.
pub const RULES_VERSION: u32 = 11;

pub mod actor;
pub mod cli;
pub mod dijkstra;
pub mod door;
pub mod field;
pub mod fov;
pub mod game;
pub mod geom;
pub mod items;
pub mod layer;
pub mod map;
pub mod mapgen;
pub mod replay;
pub mod rng;
pub mod role;
pub mod score;
pub mod seed;
pub mod severity;
pub mod staging;
pub mod travel;

pub use door::{Door, DoorKind};
pub use field::Fields;
pub use game::{
    Action, BossState, Cause, Entity, EntityId, Event, Frame, FrameKind, Game, Intent, IntentKind,
    Kind, MAX_DEPTH, Outcome, Refusal,
};
pub use geom::{Dir, Pos};
pub use items::{ItemKind, PackageKind, Slot};
pub use layer::Layer;
pub use map::{Map, Tile};
pub use replay::{Replay, ReplayError};
pub use role::Role;
pub use score::Score;
pub use severity::Severity;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_version_counts_rule_changes() {
        assert_eq!(RULES_VERSION, 11, "balance (phase 4)");
    }
}
