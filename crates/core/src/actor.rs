//! Who is on the map: kinds, their numbers, and how bugs decide what to do.

use crate::game::EntityId;
use crate::geom::Pos;
use crate::mapgen::Rect;
use crate::rng::GameRng;

/// Actions a NullPointer charges before it blinks.
pub const BLINK_CHARGE: u8 = 3;
/// Most blocks one Memory Leak can hold at once.
pub const MAX_LEAK_BLOCKS: usize = 8;
/// How far a NullPointer that cannot see the player blinks.
pub const BLINK_RADIUS: i32 = 5;

/// Actions a Fork Bomb waits before it copies itself.
pub const FORK_FUSE: u8 = 5;
/// Most Fork Bombs one depth can hold; past it they stop copying.
pub const MAX_FORK_BOMBS: usize = 6;
/// Actions a dead Zombie Process lies defunct before it rises again.
pub const ZOMBIE_RISE: u8 = 5;

/// Energy an actor spends on one action. An actor with speed 100 acts once
/// per player turn; speed 50 acts every other turn (Nystrom's energy system).
pub const ACTION_COST: i32 = 100;

/// What an entity is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// The one the keyboard controls.
    Player,
    /// Walks a fixed cycle around a room and hits whatever stands on its next
    /// tile, other bugs included (bestiary).
    InfiniteLoop,
    /// Charges, then blinks next to the player if it sees them, or somewhere
    /// near if it does not; hits when adjacent.
    NullPointer,
    /// Slow. Each action it leaks one block of memory towards the player;
    /// blocks wall off corridors until the leak is killed.
    MemoryLeak,
    /// A block a Memory Leak left behind. Does nothing but take up a tile.
    LeakedBlock,
    /// Moves towards the player only while the player can't see it; freezes
    /// when watched. Hits when adjacent.
    Heisenbug,
    /// Strikes one tile too far: it hits the tile two steps away in a
    /// straight line, never the one next to it, and backs off to get there.
    OffByOne,
    /// Each action it is there or not, at random; while it isn't, nothing
    /// can hit it and it can't hit anything.
    FlakyTest,
    /// Comes as twins that chase together; when one dies, the other runs
    /// twice as fast from then on.
    RaceCondition,
    /// Comes in pairs; while the two stand next to each other both are stuck.
    Deadlock,
    /// Sits still and copies itself every few actions unless killed first.
    ForkBomb,
    /// Chases the player. Killed, it lies defunct and rises again unless the
    /// player reaps it.
    ZombieProcess,
    /// Chases and hits. Every blow it takes in melee stacks a frame; the
    /// [`OVERFLOW_FRAMES`]th overflows and hits everything next to it.
    StackOverflow,
    /// Chases with a countdown over its head; at zero it hits everything
    /// within two tiles, then starts again. Hitting it resets nothing.
    Timeout,
    /// Doesn't chase: it copies each step the player takes, the other way
    /// round. Hits when next to the player.
    MergeConflict,
    /// Acts only on turns the player hits something else.
    PriorityInversion,
    /// Chases; next to the player it holds them in place until they hit
    /// something or wait a turn.
    Spinlock,
    /// Chases; its blows carry on to the tile behind the target.
    BufferOverflow,
    /// Eats items on the floor, leaked blocks and defunct zombies; keeps
    /// away from the player and fights only when cornered.
    GarbageCollector,
    /// Chases; walls next to where it walks rot into legacy floor.
    BitRot,
    /// Chases and hits; the first time it drops below half health it
    /// panics a turn later and hits everything it can see.
    KernelPanic,
    /// Unseen until it is next to the player; walks towards the last noise
    /// it heard and hits when adjacent.
    Daemon,
    /// Comes in a sleeping group; when one wakes, they all do.
    ThunderingHerd,
    /// Chases; damage it takes is shared with the bugs near it.
    LoadBalancer,
    /// Chases; when it dies, the last bug the player killed on this depth
    /// comes back.
    Regression,
    /// Chases, leaving tangled floor that takes two turns to step onto.
    SpaghettiCode,
    /// Turns items on the floor back into unknown packages, some of them
    /// malicious; fights when next to the player.
    CachePoisoning,
    /// Slow, and can't be killed: walk around it.
    LegacyCode,
    /// The boss at the bottom of the stack. It never moves and nothing
    /// hurts it while its symptoms live; clear them and it is exposed for a
    /// few turns, and a hit then fixes it a step. Three fixes win the run.
    RootCause,
}

/// Fixes it takes to beat the Root Cause.
pub const BOSS_FIXES: i32 = 3;
/// Turns the Root Cause stays exposed once its symptoms are gone.
pub const BOSS_OPEN_TURNS: u8 = 6;
/// How far from the Root Cause its symptoms appear.
pub const SUMMON_REACH: i32 = 4;
/// Symptoms the Root Cause calls up at a time.
pub const SYMPTOMS: usize = 2;
/// The deepest layer the Root Cause's symptoms come from, by fixes made so
/// far: they climb the stack as it gets closer to fixed.
pub const SYMPTOM_DEPTHS: [u32; BOSS_FIXES as usize] = [3, 5, 7];

/// Where the Root Cause is in its cycle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BossState {
    /// About to pick where its symptoms appear.
    Planning,
    /// Its symptoms appear on these tiles on its next action.
    Summoning(Vec<Pos>),
    /// Shielded while these symptoms live.
    Shielded(Vec<EntityId>),
    /// Open to a fix for this many more actions.
    Exposed(u8),
}

/// Melee blows a Stack Overflow takes before it overflows.
pub const OVERFLOW_FRAMES: u8 = 4;
/// What an overflow deals to everything next to it.
pub const OVERFLOW_DAMAGE: i32 = 3;
/// Actions a Timeout counts down before it goes off.
pub const TIMEOUT_FUSE: u8 = 6;
/// What a Timeout deals to everything within two tiles when it goes off.
pub const TIMEOUT_DAMAGE: i32 = 5;
/// How far a Timeout's blast reaches.
pub const TIMEOUT_REACH: i32 = 2;
/// Chance, out of 3, that a wall next to a Bit Rot's new tile rots.
pub const ROT_CHANCE: u32 = 1;
/// Actions between a Kernel Panic dropping below half health and panicking.
pub const PANIC_FUSE: u8 = 2;
/// What a Kernel Panic deals to everything it sees when it panics.
pub const PANIC_DAMAGE: i32 = 4;
/// How many come in a Thundering Herd.
pub const HERD_SIZE: usize = 3;
/// How far a Load Balancer shares the damage it takes.
pub const BALANCE_REACH: i32 = 2;

/// When and how a kind spawns: the first depth it can appear on, what it
/// costs the depth's threat budget, and how often it is picked among the
/// kinds the budget can afford.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spawn {
    /// The first depth it appears on without being out of depth.
    pub first_depth: u32,
    /// What it costs; a pair costs this for both.
    pub cost: u32,
    /// Relative chance of being picked.
    pub weight: u32,
}

impl Kind {
    /// Every kind that spawns, in a fixed order.
    pub const SPAWNED: [Kind; 26] = [
        Kind::InfiniteLoop,
        Kind::NullPointer,
        Kind::MemoryLeak,
        Kind::Heisenbug,
        Kind::OffByOne,
        Kind::FlakyTest,
        Kind::RaceCondition,
        Kind::Deadlock,
        Kind::ForkBomb,
        Kind::ZombieProcess,
        Kind::StackOverflow,
        Kind::Timeout,
        Kind::MergeConflict,
        Kind::PriorityInversion,
        Kind::Spinlock,
        Kind::BufferOverflow,
        Kind::GarbageCollector,
        Kind::BitRot,
        Kind::KernelPanic,
        Kind::Daemon,
        Kind::ThunderingHerd,
        Kind::LoadBalancer,
        Kind::Regression,
        Kind::SpaghettiCode,
        Kind::CachePoisoning,
        Kind::LegacyCode,
    ];

    /// How it spawns; `None` for the player and leaked blocks.
    pub const fn spawn(self) -> Option<Spawn> {
        let (first_depth, cost, weight) = match self {
            Kind::Player | Kind::LeakedBlock | Kind::RootCause => return None,
            Kind::InfiniteLoop | Kind::NullPointer => (1, 2, 2),
            Kind::MemoryLeak => (2, 3, 1),
            Kind::Heisenbug | Kind::OffByOne => (3, 3, 1),
            Kind::FlakyTest => (3, 2, 1),
            Kind::RaceCondition | Kind::Deadlock => (4, 5, 1),
            Kind::ForkBomb => (4, 4, 1),
            Kind::ZombieProcess => (4, 3, 1),
            Kind::StackOverflow | Kind::Timeout => (3, 3, 1),
            Kind::MergeConflict => (4, 2, 1),
            Kind::PriorityInversion => (4, 3, 1),
            Kind::Spinlock | Kind::BufferOverflow => (5, 3, 1),
            Kind::GarbageCollector => (6, 1, 1),
            Kind::BitRot => (7, 2, 2),
            Kind::KernelPanic => (5, 4, 1),
            Kind::Daemon => (5, 3, 1),
            Kind::CachePoisoning => (5, 2, 1),
            Kind::ThunderingHerd => (6, 4, 1),
            Kind::LoadBalancer | Kind::Regression => (6, 3, 1),
            Kind::SpaghettiCode => (6, 2, 1),
            Kind::LegacyCode => (7, 4, 1),
        };
        Some(Spawn {
            first_depth,
            cost,
            weight,
        })
    }
}

/// The numbers behind a kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stats {
    /// Hit points at full health.
    pub max_hp: i32,
    /// Smallest damage one hit deals.
    pub attack_min: i32,
    /// Largest damage one hit deals.
    pub attack_max: i32,
    /// Energy gained per tick; see [`ACTION_COST`].
    pub speed: i32,
}

impl Kind {
    /// The kind's numbers. Phase 1 design defaults: the player has 20 HP and
    /// hits for 3 to 5; bugs are weak and differ by behaviour, not stats.
    pub const fn stats(self) -> Stats {
        match self {
            Kind::Player => Stats {
                max_hp: 20,
                attack_min: 3,
                attack_max: 5,
                speed: 100,
            },
            Kind::InfiniteLoop => Stats {
                max_hp: 6,
                attack_min: 2,
                attack_max: 3,
                speed: 100,
            },
            Kind::NullPointer => Stats {
                max_hp: 4,
                attack_min: 3,
                attack_max: 4,
                speed: 100,
            },
            Kind::MemoryLeak => Stats {
                max_hp: 8,
                attack_min: 1,
                attack_max: 2,
                speed: 50,
            },
            Kind::LeakedBlock => Stats {
                max_hp: 3,
                attack_min: 0,
                attack_max: 0,
                speed: 0,
            },
            Kind::Heisenbug => Stats {
                max_hp: 5,
                attack_min: 1,
                attack_max: 3,
                speed: 100,
            },
            Kind::OffByOne => Stats {
                max_hp: 6,
                attack_min: 2,
                attack_max: 4,
                speed: 100,
            },
            Kind::FlakyTest => Stats {
                max_hp: 5,
                attack_min: 2,
                attack_max: 3,
                speed: 100,
            },
            Kind::RaceCondition => Stats {
                max_hp: 4,
                attack_min: 1,
                attack_max: 2,
                speed: 100,
            },
            Kind::ForkBomb => Stats {
                max_hp: 3,
                attack_min: 1,
                attack_max: 2,
                speed: 100,
            },
            Kind::ZombieProcess => Stats {
                max_hp: 5,
                attack_min: 2,
                attack_max: 3,
                speed: 100,
            },
            Kind::Deadlock => Stats {
                max_hp: 6,
                attack_min: 2,
                attack_max: 3,
                speed: 100,
            },
            Kind::StackOverflow => Stats {
                max_hp: 12,
                attack_min: 1,
                attack_max: 2,
                speed: 100,
            },
            Kind::Timeout => Stats {
                max_hp: 6,
                attack_min: 0,
                attack_max: 0,
                speed: 100,
            },
            Kind::MergeConflict => Stats {
                max_hp: 7,
                attack_min: 2,
                attack_max: 3,
                speed: 100,
            },
            Kind::PriorityInversion => Stats {
                max_hp: 6,
                attack_min: 3,
                attack_max: 5,
                speed: 100,
            },
            Kind::Spinlock | Kind::BufferOverflow => Stats {
                max_hp: 6,
                attack_min: if matches!(self, Kind::Spinlock) { 1 } else { 2 },
                attack_max: if matches!(self, Kind::Spinlock) { 2 } else { 3 },
                speed: 100,
            },
            Kind::GarbageCollector => Stats {
                max_hp: 8,
                attack_min: 2,
                attack_max: 4,
                speed: 100,
            },
            Kind::BitRot => Stats {
                max_hp: 5,
                attack_min: 1,
                attack_max: 3,
                speed: 100,
            },
            Kind::KernelPanic => Stats {
                max_hp: 10,
                attack_min: 2,
                attack_max: 3,
                speed: 100,
            },
            Kind::Daemon => Stats {
                max_hp: 6,
                attack_min: 3,
                attack_max: 4,
                speed: 100,
            },
            Kind::ThunderingHerd => Stats {
                max_hp: 3,
                attack_min: 1,
                attack_max: 2,
                speed: 100,
            },
            Kind::LoadBalancer => Stats {
                max_hp: 8,
                attack_min: 1,
                attack_max: 2,
                speed: 100,
            },
            Kind::Regression => Stats {
                max_hp: 5,
                attack_min: 2,
                attack_max: 3,
                speed: 100,
            },
            Kind::SpaghettiCode => Stats {
                max_hp: 6,
                attack_min: 1,
                attack_max: 3,
                speed: 100,
            },
            Kind::CachePoisoning => Stats {
                max_hp: 5,
                attack_min: 1,
                attack_max: 2,
                speed: 100,
            },
            Kind::LegacyCode => Stats {
                max_hp: 10,
                attack_min: 2,
                attack_max: 3,
                speed: 50,
            },
            Kind::RootCause => Stats {
                max_hp: BOSS_FIXES,
                attack_min: 3,
                attack_max: 5,
                speed: 100,
            },
        }
    }

    /// The name players read.
    pub const fn name(self) -> &'static str {
        match self {
            Kind::Player => "you",
            Kind::InfiniteLoop => "Infinite Loop",
            Kind::NullPointer => "NullPointer",
            Kind::MemoryLeak => "Memory Leak",
            Kind::LeakedBlock => "leaked block",
            Kind::Heisenbug => "Heisenbug",
            Kind::OffByOne => "Off-by-one",
            Kind::FlakyTest => "Flaky Test",
            Kind::RaceCondition => "Race Condition",
            Kind::Deadlock => "Deadlock",
            Kind::ForkBomb => "Fork Bomb",
            Kind::ZombieProcess => "Zombie Process",
            Kind::StackOverflow => "Stack Overflow",
            Kind::Timeout => "Timeout",
            Kind::MergeConflict => "Merge Conflict",
            Kind::PriorityInversion => "Priority Inversion",
            Kind::Spinlock => "Spinlock",
            Kind::BufferOverflow => "Buffer Overflow",
            Kind::GarbageCollector => "Garbage Collector",
            Kind::BitRot => "Bit Rot",
            Kind::KernelPanic => "Kernel Panic",
            Kind::Daemon => "Daemon",
            Kind::ThunderingHerd => "Thundering Herd",
            Kind::LoadBalancer => "Load Balancer",
            Kind::Regression => "Regression",
            Kind::SpaghettiCode => "Spaghetti Code",
            Kind::CachePoisoning => "Cache Poisoning",
            Kind::LegacyCode => "Legacy Code",
            Kind::RootCause => "Root Cause",
        }
    }

    /// Whether nothing can kill it.
    pub const fn is_unkillable(self) -> bool {
        matches!(self, Kind::LegacyCode | Kind::RootCause)
    }
}

/// How an entity picks its next action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ai {
    /// Waits for input.
    Player,
    /// Steps along `cycle`, one tile per action; `at` is where it stands.
    Loop {
        /// The tiles of the cycle, in walking order; never empty.
        cycle: Vec<Pos>,
        /// Index of the current tile.
        at: usize,
    },
    /// Charges up, then blinks to `target`, announced one action ahead.
    Blink {
        /// Actions charged so far; it picks a target at [`BLINK_CHARGE`].
        charge: u8,
        /// Where it lands on its next action.
        target: Option<Pos>,
    },
    /// Grows a block onto `next` on its next action.
    Leak {
        /// The tile it fills next, chosen one action ahead.
        next: Option<Pos>,
    },
    /// Part of the Memory Leak `owner`; freed when the owner dies.
    Block {
        /// The leak that made it.
        owner: EntityId,
    },
    /// Walks towards the player while unseen; hits when adjacent.
    Heisen,
    /// Keeps two tiles from the player in a straight line and lunges.
    Lunge,
    /// Chases and hits while `here`; rolls whether it's there after each
    /// action.
    Flaky {
        /// Whether it exists right now.
        here: bool,
    },
    /// Chases the player; one of a pair. What the pair does differs by
    /// kind: Race Conditions speed up when the other dies, Deadlocks stick
    /// while next to each other.
    Pair {
        /// The other one.
        partner: EntityId,
    },
    /// Copies itself when `fuse` runs out, then starts again.
    Fork {
        /// Actions left before it copies itself.
        fuse: u8,
        /// Where the copy goes, chosen and shown one action ahead.
        spot: Option<Pos>,
    },
    /// Chases and hits when adjacent; what else it does is its kind's.
    Chase,
    /// A Stack Overflow: chases, with `frames` blows stacked so far.
    Stack {
        /// Melee blows taken since it last overflowed.
        frames: u8,
    },
    /// A Timeout: chases, going off when `left` runs out.
    Countdown {
        /// Actions left before it goes off.
        left: u8,
    },
    /// A Merge Conflict: copies the player's steps the other way round.
    Mirror,
    /// A Priority Inversion: acts only when the player hits something else.
    Inversion,
    /// A Garbage Collector: eats what lies around, keeps away from the
    /// player.
    Collect,
    /// A Kernel Panic: chases until it drops below half health, then
    /// counts `left` down to its panic, once.
    Panic {
        /// Actions left before it panics; `None` while calm.
        left: Option<u8>,
        /// Whether it has panicked already.
        spent: bool,
    },
    /// A Daemon: walks towards the last noise it heard.
    Lurk,
    /// A Cache Poisoning: poisons known items on the floor, else chases.
    Poison,
    /// The Root Cause.
    Boss {
        /// Where it is in its cycle.
        state: BossState,
    },
    /// Chases the player while alive; once killed, `defunct` counts the
    /// actions until it rises.
    Zombie {
        /// Actions left lying defunct; `None` while it walks.
        defunct: Option<u8>,
    },
}

/// What a bug will do on its next action, so front ends can show it before it
/// happens (pillar 4: never by color alone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Intent {
    /// The tile it acts on.
    pub target: Pos,
    /// What it does there.
    pub kind: IntentKind,
}

/// See [`Intent`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntentKind {
    /// Steps onto the tile.
    Step,
    /// Hits whoever stands there.
    Attack,
    /// Teleports there.
    Blink,
    /// Fills it with a leaked block.
    Grow,
    /// Builds up to a blink; `target` is its own tile.
    Charge {
        /// Actions left before it picks where to blink.
        actions_left: u8,
    },
    /// Asleep; `target` is its own tile. It does nothing until woken.
    Sleep,
    /// A Heisenbug being watched; `target` is its own tile.
    Frozen,
    /// A Flaky Test that isn't there; `target` is its own tile.
    Absent,
    /// A Deadlock stuck next to its partner; `target` is its own tile.
    Deadlocked,
    /// A Fork Bomb counting down; `target` is where the copy appears.
    Fork {
        /// Actions left before it copies itself.
        actions_left: u8,
    },
    /// A defunct Zombie Process; `target` is its own tile.
    Rise {
        /// Actions left before it gets up.
        actions_left: u8,
    },
    /// A Timeout going off on this action: hits everything within two
    /// tiles of `target`, its own tile.
    Burst,
    /// Waits for something; `target` is its own tile. A Merge Conflict
    /// waits for the player to step, a Priority Inversion for the player to
    /// hit something else.
    Idle,
    /// A Garbage Collector eating what lies on the tile.
    Collect,
    /// A Kernel Panic about to panic; `target` is its own tile. At one
    /// action left it hits everything it sees.
    Panic {
        /// Actions left before it panics.
        actions_left: u8,
    },
    /// A Cache Poisoning poisoning the item on the tile.
    Poison,
    /// The Root Cause calling up its symptoms; `target` is the first of
    /// the tiles, [`crate::Game::summon_spots`] has them all.
    Summon,
    /// The Root Cause, open to a fix; `target` is its own tile.
    Exposed {
        /// Actions left before it calls up symptoms again.
        actions_left: u8,
    },
}

impl Ai {
    /// A loop around the edge of `room`'s floor, starting at a random tile in
    /// a random direction. `None` for rooms too thin to walk around.
    pub fn loop_around(room: Rect, rng: &mut GameRng) -> Option<Self> {
        if room.w < 2 || room.h < 2 {
            return None;
        }
        let (x0, y0, x1, y1) = (room.x, room.y, room.x + room.w - 1, room.y + room.h - 1);
        let mut cycle = Vec::new();
        cycle.extend((x0..=x1).map(|x| Pos::new(x, y0)));
        cycle.extend((y0 + 1..=y1).map(|y| Pos::new(x1, y)));
        cycle.extend((x0..x1).rev().map(|x| Pos::new(x, y1)));
        cycle.extend((y0 + 1..y1).rev().map(|y| Pos::new(x0, y)));
        if rng.chance(1, 2) {
            cycle.reverse();
        }
        let len = u32::try_from(cycle.len()).ok()?;
        let at = rng.below(len) as usize;
        Some(Ai::Loop { cycle, at })
    }

    /// The next tile of a loop's cycle.
    pub fn loop_next(&self) -> Option<Pos> {
        match self {
            Ai::Loop { cycle, at } => cycle.get((at + 1) % cycle.len()).copied(),
            _ => None,
        }
    }

    /// The tile a loop stands on, according to its cycle.
    pub fn loop_current(&self) -> Option<Pos> {
        match self {
            Ai::Loop { cycle, at } => cycle.get(*at).copied(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Stream;

    #[test]
    fn loop_walks_every_edge_tile_once_and_steps_one_tile_at_a_time() {
        for seed in 0..50 {
            let mut rng = GameRng::new(seed, Stream::Mapgen);
            let room = Rect {
                x: 3,
                y: 4,
                w: 5,
                h: 3,
            };
            let Some(Ai::Loop { cycle, at }) = Ai::loop_around(room, &mut rng) else {
                panic!("room is big enough");
            };
            assert_eq!(cycle.len(), 2 * (5 + 3) - 4);
            assert!(at < cycle.len());
            let mut sorted = cycle.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(sorted.len(), cycle.len(), "no tile twice");
            for (i, p) in cycle.iter().enumerate() {
                let q = cycle[(i + 1) % cycle.len()];
                assert_eq!((p.x - q.x).abs() + (p.y - q.y).abs(), 1, "{p:?} -> {q:?}");
                assert!(room.contains(*p));
            }
        }
    }

    #[test]
    fn thin_rooms_have_no_loop() {
        let mut rng = GameRng::new(1, Stream::Mapgen);
        let room = Rect {
            x: 0,
            y: 0,
            w: 1,
            h: 5,
        };
        assert_eq!(Ai::loop_around(room, &mut rng), None);
    }
}
