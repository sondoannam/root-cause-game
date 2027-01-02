//! The game state and the only way to change it: `Game::apply`.
//!
//! Front ends turn input into an [`Action`], call [`Game::apply`], and read the
//! returned [`Event`]s. They never write to the state directly (decision 0004).

use std::collections::BTreeMap;

use slotmap::{SlotMap, new_key_type};

pub use crate::actor::{ACTION_COST, Ai, BossState, Intent, IntentKind, Kind, Stats};
use crate::actor::{
    BALANCE_REACH, BLINK_CHARGE, BLINK_RADIUS, BOSS_FIXES, BOSS_OPEN_TURNS, FORK_FUSE, HERD_SIZE,
    MAX_FORK_BOMBS, MAX_LEAK_BLOCKS, OVERFLOW_DAMAGE, OVERFLOW_FRAMES, PANIC_DAMAGE, PANIC_FUSE,
    ROT_CHANCE, SUMMON_REACH, SYMPTOM_DEPTHS, SYMPTOMS, Spawn, TIMEOUT_DAMAGE, TIMEOUT_FUSE,
    TIMEOUT_REACH, ZOMBIE_RISE,
};
use crate::dijkstra::DijkstraMap;
use crate::door::{Door, DoorKind, RATE_COOLDOWN, RATE_LIMIT, TIMEOUT_TURNS, TIMEOUT_WARNING};
use crate::field::{FIRE_DAMAGE, FIRE_MAX_TURNS, FIRE_MIN_TURNS, FLOOD_TURNS, FOG_MAX, Fields};
use crate::fov::{self, Visibility};
use crate::geom::{Dir, Pos};
use crate::items::{
    BREAKPOINT_TURNS, COFFEE_HEAL, FIREWALL_TURNS, INVENTORY_SLOTS, ItemKind, LOG_SIGHT_BONUS,
    LOG_TURNS, PATCH_HP, PIZZA_HEAL, PackageKind, RUNBOOK_HEAL, RUNBOOK_TURNS, SPEED_TURNS,
    SUDO_TURNS, Slot, TELEMETRY_TURNS, THROW_RANGE,
};
use crate::layer::Layer;
use crate::map::{Map, MapParseError, Tile};
use crate::mapgen::{self, Level, Rect};
use crate::rng::{GameRng, RunRng, Stream};
use crate::role::{BACKEND_HP, QUERY_TURNS, ROLLBACK_TURNS, Role, SKILL_COOLDOWN};
use crate::severity::Severity;

new_key_type! {
    /// Stable id of an entity. Hold this, never a reference.
    pub struct EntityId;
}

/// Anything on the map that acts: the player and the bugs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entity {
    /// What it is.
    pub kind: Kind,
    /// Where it stands.
    pub pos: Pos,
    /// Hit points left; it dies at zero.
    pub hp: i32,
    /// Turns left acting twice as fast.
    pub haste: u32,
    /// Turns left acting half as fast.
    pub slow: u32,
    /// Asleep until a noise or a hit wakes it.
    pub asleep: bool,
    /// From deeper down than this depth: announced on arrival and marked.
    pub out_of_depth: bool,
    /// Turns left frozen by a breakpoint.
    pub frozen: u32,
    energy: i32,
    ai: Ai,
    /// Where it last heard a noise it couldn't see the cause of.
    heard: Option<Pos>,
}

impl Entity {
    /// Whether it is on the map right now: a Flaky Test sometimes isn't.
    pub const fn is_present(&self) -> bool {
        !matches!(
            self.ai,
            Ai::Flaky { here: false } | Ai::Zombie { defunct: Some(_) }
        )
    }

    /// A Stack Overflow's stacked frames.
    pub const fn frames(&self) -> Option<u8> {
        match self.ai {
            Ai::Stack { frames } => Some(frames),
            _ => None,
        }
    }

    /// Actions before a Timeout goes off.
    pub const fn countdown(&self) -> Option<u8> {
        match self.ai {
            Ai::Countdown { left } => Some(left),
            _ => None,
        }
    }

    /// Whether it is a Zombie Process lying dead, waiting to rise.
    pub const fn is_defunct(&self) -> bool {
        matches!(self.ai, Ai::Zombie { defunct: Some(_) })
    }

    fn new(kind: Kind, pos: Pos, ai: Ai) -> Self {
        Self {
            kind,
            pos,
            hp: kind.stats().max_hp,
            haste: 0,
            slow: 0,
            asleep: false,
            out_of_depth: false,
            frozen: 0,
            energy: 0,
            ai,
            heard: None,
        }
    }
}

/// Something the player asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Step one tile; stepping into a bug attacks it.
    Move(Dir),
    /// Let one turn pass.
    Wait,
    /// Take the stairs down, if standing on them.
    Descend,
    /// Pick up the item underfoot.
    PickUp,
    /// Use the item in an inventory slot, aimed at a direction if it needs one.
    Use {
        /// Inventory slot, from 0.
        slot: usize,
        /// Where to aim, for items that need it.
        dir: Option<Dir>,
    },
    /// Put the item in an inventory slot on the floor.
    Drop {
        /// Inventory slot, from 0.
        slot: usize,
    },
    /// Throw the item in a slot at a tile in sight.
    Throw {
        /// Inventory slot, from 0.
        slot: usize,
        /// The tile aimed at.
        at: Pos,
    },
    /// Explain the package in `target` to the rubber duck in `duck`.
    Identify {
        /// Slot of the rubber duck.
        duck: usize,
        /// Slot of the package.
        target: usize,
    },
    /// Reap every defunct Zombie Process underfoot or next to the player.
    Reap,
    /// Use the role's skill, at a tile in sight if it needs one.
    Skill {
        /// The tile, for a skill that needs one.
        at: Option<Pos>,
    },
}

/// Something that happened, for front ends to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// An entity stepped from one tile to the next.
    Moved {
        /// Who moved.
        entity: EntityId,
        /// Where from.
        from: Pos,
        /// Where to.
        to: Pos,
    },
    /// The player walked into a wall. Costs no turn.
    Bumped {
        /// Who bumped.
        entity: EntityId,
        /// The blocked tile.
        at: Pos,
    },
    /// One entity hit another.
    Attacked {
        /// Who hit.
        attacker: EntityId,
        /// The attacker's kind.
        attacker_kind: Kind,
        /// Who was hit.
        target: EntityId,
        /// The target's kind.
        target_kind: Kind,
        /// Hit points taken.
        damage: i32,
        /// Where the target stood, so a front end can show the hit even
        /// when it killed.
        at: Pos,
    },
    /// An entity ran out of hit points. For the player, the run is over.
    Died {
        /// Who died. A dead bug's id no longer resolves.
        entity: EntityId,
        /// What it was.
        kind: Kind,
        /// What killed it.
        killer: Cause,
        /// Where it died.
        at: Pos,
    },
    /// A Fork Bomb copied itself.
    Forked {
        /// The original.
        entity: EntityId,
        /// Where the copy appeared.
        at: Pos,
    },
    /// A Zombie Process died, but lies defunct until it rises or is reaped.
    Defunct {
        /// The zombie.
        entity: EntityId,
    },
    /// A defunct Zombie Process got up again.
    Rose {
        /// The zombie.
        entity: EntityId,
    },
    /// The player reaped this many defunct Zombie Processes for good.
    Reaped {
        /// How many.
        count: u32,
    },
    /// A Race Condition's twin died, and it now runs twice as fast.
    Sped {
        /// The survivor.
        entity: EntityId,
        /// Its kind.
        kind: Kind,
    },
    /// A noise or a hit woke a sleeping bug.
    Woke {
        /// Who woke.
        entity: EntityId,
        /// What it is.
        kind: Kind,
    },
    /// Fire burnt someone standing in it.
    Burned {
        /// Who burnt.
        entity: EntityId,
        /// What it is.
        kind: Kind,
        /// Hit points taken.
        damage: i32,
    },
    /// A Message Queue conveyor carried someone a tile.
    Conveyed {
        /// Who was carried.
        entity: EntityId,
        /// Where from.
        from: Pos,
        /// Where to.
        to: Pos,
    },
    /// Kernel space hurt someone standing in it without root.
    Denied {
        /// Who was hurt.
        entity: EntityId,
        /// Where it stood.
        at: Pos,
        /// What it is.
        kind: Kind,
        /// Hit points taken.
        damage: i32,
    },
    /// A door shut: a rate limit was hit, the depth timed out, or a
    /// transaction began.
    DoorShut {
        /// Where.
        at: Pos,
        /// Which kind of door.
        kind: DoorKind,
    },
    /// A rate-limited door opened again, or a transaction committed.
    DoorOpened {
        /// Where.
        at: Pos,
        /// Which kind of door.
        kind: DoorKind,
    },
    /// This depth's timeout doors shut in `turns` turns.
    TimeoutSoon {
        /// Turns left.
        turns: u32,
    },
    /// A bug from deeper down is on this depth: announced on arrival,
    /// wherever it is.
    OutOfDepth {
        /// What it is.
        kind: Kind,
        /// Where it waits.
        at: Pos,
    },
    /// A Stack Overflow overflowed onto everything next to it.
    Overflowed {
        /// Which one.
        entity: EntityId,
        /// Where it stood.
        at: Pos,
    },
    /// A Timeout went off.
    Burst {
        /// Which one.
        entity: EntityId,
        /// Where it stood.
        at: Pos,
    },
    /// A Spinlock held the player in place for a turn.
    Spun {
        /// The Spinlock.
        entity: EntityId,
    },
    /// A Garbage Collector ate what lay on a tile.
    Collected {
        /// Which one.
        entity: EntityId,
        /// Where.
        at: Pos,
    },
    /// A wall rotted into legacy floor.
    Rotted {
        /// Where.
        at: Pos,
    },
    /// A Kernel Panic panicked and hit everything it saw.
    Panicked {
        /// Which one.
        entity: EntityId,
        /// Where it stood.
        at: Pos,
    },
    /// A Load Balancer passed part of a blow on to a bug near it.
    Shared {
        /// The Load Balancer.
        entity: EntityId,
        /// Who took the share.
        to: EntityId,
        /// Hit points it took.
        damage: i32,
    },
    /// A Regression died and the last bug the player killed came back.
    Regressed {
        /// The bug that came back.
        entity: EntityId,
        /// What it is.
        kind: Kind,
        /// Where.
        at: Pos,
    },
    /// A Spaghetti Code tangled the floor it left.
    Tangled {
        /// Where.
        at: Pos,
    },
    /// A Cache Poisoning turned an item back into an unknown package.
    Poisoned {
        /// The Cache Poisoning.
        entity: EntityId,
        /// Where the item lies.
        at: Pos,
    },
    /// A NullPointer jumped across the map.
    Blinked {
        /// Who blinked.
        entity: EntityId,
        /// Where from.
        from: Pos,
        /// Where to.
        to: Pos,
    },
    /// A Memory Leak filled a tile with a block.
    Leaked {
        /// The leak.
        entity: EntityId,
        /// The new block's tile.
        at: Pos,
    },
    /// A Memory Leak died and its blocks went with it.
    Freed {
        /// How many blocks vanished.
        blocks: u32,
    },
    /// The player put on a piece of equipment, swapping out what was
    /// there.
    Equipped {
        /// What.
        item: ItemKind,
    },
    /// A left-pad dropped one of the player's items.
    Lost {
        /// What.
        item: ItemKind,
    },
    /// A breakpoint froze this many bugs.
    Froze {
        /// How many.
        count: u32,
    },
    /// A refactor removed Legacy Code or cleaned up the floor.
    Refactored {
        /// Where.
        at: Pos,
    },
    /// A firewall came down.
    FirewallDown {
        /// Where.
        at: Pos,
    },
    /// The player used their role's skill.
    Skilled {
        /// Whose skill.
        role: Role,
    },
    /// The Root Cause called up a symptom.
    Summoned {
        /// The symptom.
        entity: EntityId,
        /// What it is.
        kind: Kind,
        /// Where.
        at: Pos,
    },
    /// The Root Cause's symptoms are gone: it is open to a fix.
    Exposed {
        /// Turns it stays open.
        turns: u8,
    },
    /// The player fixed the Root Cause a step.
    Fixed {
        /// Fixes still needed; 0 wins the run.
        left: i32,
    },
    /// The player took the last stairs, or fixed the Root Cause; the run is
    /// won.
    Won,
    /// The player picked something up.
    PickedUp {
        /// What.
        item: ItemKind,
    },
    /// The player threw something that did not break.
    Thrown {
        /// What.
        item: ItemKind,
        /// Where it came to rest.
        to: Pos,
    },
    /// A thrown package broke and took effect around a tile.
    Shattered {
        /// The package.
        package: PackageKind,
        /// Where it broke.
        at: Pos,
    },
    /// The player put something down.
    Dropped {
        /// What.
        item: ItemKind,
    },
    /// The player used an item.
    Used {
        /// What.
        item: ItemKind,
    },
    /// The player learned what a package does.
    Identified {
        /// The package.
        package: PackageKind,
    },
    /// An action on items could not happen. Costs no turn.
    ItemRefused {
        /// Why.
        reason: Refusal,
    },
    /// The player went down to a new depth.
    Descended {
        /// The new depth, from 1.
        depth: u32,
    },
    /// The player tried to descend away from the stairs. Costs no turn.
    NoStairsHere,
    /// The player took staging's stairs: staging is done, and the front end
    /// starts the run at depth 1.
    LeftStaging,
    /// A player turn finished.
    TurnEnded {
        /// Turns completed so far.
        turn: u32,
    },
}

/// How far, in steps around walls, a footstep carries.
pub const NOISE_STEP: i32 = 2;
/// How far a fight carries.
pub const NOISE_FIGHT: i32 = 6;
/// How far a thrown item landing carries.
pub const NOISE_LANDING: i32 = 6;
/// How far `rm -rf` deleting a wall carries.
pub const NOISE_RM_RF: i32 = 8;
/// Chance, out of 2, that a bug starts its depth asleep.
const SLEEP_CHANCE: u32 = 1;

/// Hit points Kernel space takes each turn from whoever stands in it
/// without root.
pub const PRIVILEGED_DAMAGE: i32 = 1;

/// The deepest level. Taking its stairs wins the run.
pub const MAX_DEPTH: u32 = 8;
/// Frames kept in the run's history; older ones are dropped.
pub const HISTORY_LEN: usize = 64;

/// How a run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The player ran out of hit points.
    Died {
        /// What landed the last hit.
        killer: Cause,
    },
    /// The player took the stairs on the last depth.
    Won,
}

/// What hurt or killed someone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cause {
    /// A creature's attack.
    Bug(Kind),
    /// Production fire.
    Fire,
    /// Kernel space, without root.
    Privileged,
}

impl Cause {
    /// Name for messages.
    pub const fn name(self) -> &'static str {
        match self {
            Cause::Bug(kind) => kind.name(),
            Cause::Fire => "production fire",
            Cause::Privileged => "permission denied",
        }
    }
}

/// One entry in the run's history, the raw material of the death screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Turn it happened on.
    pub turn: u32,
    /// Depth it happened on.
    pub depth: u32,
    /// What happened.
    pub what: FrameKind,
}

/// See [`Frame`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameKind {
    /// The run began.
    Boot,
    /// Something hurt the player.
    Hurt {
        /// What did.
        by: Cause,
        /// Hit points lost.
        damage: i32,
    },
    /// The player killed a bug.
    Killed {
        /// The bug.
        kind: Kind,
    },
    /// The player went down.
    Descended,
}

/// Why an item action did nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Nothing to pick up here.
    NothingHere,
    /// Every inventory slot is taken.
    InventoryFull,
    /// That slot is empty.
    NoSuchItem,
    /// Something already lies on this tile.
    NoRoomToDrop,
    /// The item needs a direction and got none.
    NeedsDirection,
    /// `rm -rf` was aimed at something that is not a deletable wall.
    NothingToDelete,
    /// The rubber duck only explains packages.
    NotAPackage,
    /// That package is already known.
    AlreadyKnown,
    /// The throw target is out of sight, too far, or the player's own tile.
    OutOfRange,
    /// The item needs another item as its target; use `Identify`.
    NeedsTarget,
    /// No defunct Zombie Process within reach.
    NothingToReap,
    /// No bug there that kill -9 can kill.
    NothingToKill,
    /// No free tile there for a firewall.
    NoRoomForWall,
    /// Nothing there to refactor.
    NothingToRefactor,
    /// No unknown package in sight or carried.
    NothingToIdentify,
    /// The run has no role, so no skill.
    NoSkill,
    /// The skill is still cooling down.
    SkillCooling,
    /// Hot Reload needs a bug in sight to swap with.
    NothingToSwap,
    /// Rollback has nowhere to go back to: no turns yet on this depth, or
    /// someone is standing there.
    NoWayBack,
}

/// Distinct hex codes per run, one per package kind, drawn from their
/// own stream copy so they never shift the map or the fights.
fn package_codes(seed: u64) -> [u16; PackageKind::COUNT] {
    let mut rng = RunRng::new(seed);
    let names = rng.stream(Stream::Cosmetic);
    let mut codes = [0u16; PackageKind::COUNT];
    let mut i = 0;
    while i < codes.len() {
        let code = u16::try_from(names.next_u32() & 0xffff).unwrap_or(0);
        if !codes[..i].contains(&code) {
            codes[i] = code;
            i += 1;
        }
    }
    codes
}

/// The sandbox map from phase 0: rooms and doors, no stairs, no bugs.
pub const SANDBOX_MAP: &str = "\
################################################
#..............#...............#...............#
#..............#...............#...............#
#..............#...............#...............#
#..............................................#
#..............#...............#...............#
#..............#...............#...............#
#######.########.......@.......#######.#########
#..............#...............#...............#
#..............#...............#...............#
#..............#...............#...............#
#..............#######.#########...............#
#..............................................#
#..............#...............#...............#
#..............#...............#...............#
################################################
";

#[cfg(feature = "testing")]
impl Game {
    /// Test support: puts a sleeping `kind` at `at` that freezes while
    /// watched, out of depth if asked.
    pub fn put_bug(&mut self, kind: Kind, at: Pos, out_of_depth: bool) -> EntityId {
        self.replayable = false;
        let mut bug = Entity::new(kind, at, Ai::Heisen);
        bug.asleep = true;
        bug.out_of_depth = out_of_depth;
        self.entities.insert(bug)
    }

    /// Test support: the fields, to set fire, fog or water by hand.
    pub const fn fields_mut(&mut self) -> &mut Fields {
        self.replayable = false;
        &mut self.fields
    }

    /// Test support: wakes the bug `id`, as a noise would.
    pub fn wake(&mut self, id: EntityId) {
        self.replayable = false;
        if let Some(e) = self.entities.get_mut(id) {
            e.asleep = false;
        }
    }
}

/// Picks of a kind that fail to place, in a row, before a depth stops
/// spawning.
const SPAWN_MISSES: u32 = 8;
/// Chance, out of 4, that a depth from 2 down gets one bug from deeper.
const OUT_OF_DEPTH_CHANCE: u32 = 1;
/// How many depths deeper an out-of-depth bug may come from.
const OUT_OF_DEPTH_REACH: u32 = 2;

/// What a depth can spend on bugs.
/// HP the player gets back on reaching a new depth.
pub const DESCEND_HEAL: i32 = 3;

pub const fn threat_budget(depth: u32) -> u32 {
    1 + 3 * depth
}

/// A kind picked by weight among those `fits` allows; `None` if none does.
fn pick_kind(rng: &mut GameRng, fits: impl Fn(Kind, Spawn) -> bool) -> Option<Kind> {
    let fitting: Vec<(Kind, u32)> = Kind::SPAWNED
        .iter()
        .filter_map(|k| k.spawn().filter(|s| fits(*k, *s)).map(|s| (*k, s.weight)))
        .collect();
    let total: u32 = fitting.iter().map(|(_, w)| w).sum();
    if total == 0 {
        return None;
    }
    let mut roll = rng.below(total);
    for (kind, weight) in fitting {
        if roll < weight {
            return Some(kind);
        }
        roll -= weight;
    }
    None
}

/// A new bug's mind, for every kind that needs no room to place it: not
/// an Infinite Loop, which walks round its room, nor the kinds that come in
/// pairs.
fn fresh_ai(kind: Kind, rng: &mut GameRng) -> Option<Ai> {
    Some(match kind {
        Kind::NullPointer => Ai::Blink {
            charge: u8::try_from(rng.below(u32::from(BLINK_CHARGE))).unwrap_or(0),
            target: None,
        },
        Kind::MemoryLeak => Ai::Leak { next: None },
        Kind::Heisenbug => Ai::Heisen,
        Kind::OffByOne => Ai::Lunge,
        Kind::FlakyTest => Ai::Flaky { here: true },
        Kind::ForkBomb => Ai::Fork {
            fuse: FORK_FUSE,
            spot: None,
        },
        Kind::ZombieProcess => Ai::Zombie { defunct: None },
        Kind::StackOverflow => Ai::Stack { frames: 0 },
        Kind::Timeout => Ai::Countdown { left: TIMEOUT_FUSE },
        Kind::MergeConflict => Ai::Mirror,
        Kind::PriorityInversion => Ai::Inversion,
        Kind::Spinlock
        | Kind::BufferOverflow
        | Kind::BitRot
        | Kind::ThunderingHerd
        | Kind::LoadBalancer
        | Kind::Regression
        | Kind::SpaghettiCode
        | Kind::LegacyCode => Ai::Chase,
        Kind::GarbageCollector => Ai::Collect,
        Kind::KernelPanic => Ai::Panic {
            left: None,
            spent: false,
        },
        Kind::Daemon => Ai::Lurk,
        Kind::CachePoisoning => Ai::Poison,
        Kind::Player
        | Kind::LeakedBlock
        | Kind::InfiniteLoop
        | Kind::RaceCondition
        | Kind::Deadlock
        | Kind::RootCause => return None,
    })
}

/// Whether a Regression can bring `kind` back: anything [`fresh_ai`]
/// places, but a Zombie Process, which is never quite gone, and another
/// Regression.
const fn regresses(kind: Kind) -> bool {
    !matches!(
        kind,
        Kind::Player
            | Kind::LeakedBlock
            | Kind::InfiniteLoop
            | Kind::RaceCondition
            | Kind::Deadlock
            | Kind::ZombieProcess
            | Kind::Regression
    )
}

/// One run.
#[derive(Clone, Debug)]
pub struct Game {
    seed: u64,
    // Never handed out, so random state only changes inside `apply`
    // (decision 0004).
    rng: RunRng,
    map: Map,
    entities: SlotMap<EntityId, Entity>,
    player: EntityId,
    turn: u32,
    depth: u32,
    visible: Visibility,
    explored: Visibility,
    outcome: Option<Outcome>,
    history: Vec<Frame>,
    items: BTreeMap<Pos, ItemKind>,
    inventory: Vec<ItemKind>,
    sudo_turns: u32,
    log_turns: u32,
    package_codes: [u16; PackageKind::COUNT],
    identified: [bool; PackageKind::COUNT],
    fields: Fields,
    /// Fire started this turn; it catches at the end of the turn, so it
    /// burns nobody before they can step out.
    kindling: Vec<(Pos, u8)>,
    /// Doors that answer back on this depth.
    doors: BTreeMap<Pos, Door>,
    /// The turn the player arrived on this depth.
    arrived: u32,
    /// Database transaction rooms on this depth.
    locks: Vec<Rect>,
    /// The step the player took this turn, for Merge Conflicts to mirror.
    mirrored: Option<Dir>,
    /// Bugs that already did their once-a-turn thing this turn: a Merge
    /// Conflict's copy of the player's step, a Timeout's tick. A bug that
    /// gets two actions in one turn (haste, or a player wading) does it
    /// once, so a step is copied once and a blast is always shown first.
    once: Vec<EntityId>,
    /// What the player hit this turn, for Priority Inversions.
    struck: Option<EntityId>,
    /// Whether a Spinlock lets the player go: after a wait or a blow, until
    /// the next step.
    unspun: bool,
    /// The last bug the player killed on this depth, and where, for a
    /// Regression to bring back.
    last_killed: Option<(Kind, Pos)>,
    /// The tool in hand.
    tool: Option<ItemKind>,
    /// What the player wears.
    wear: Option<ItemKind>,
    /// Whether the rubber ducky shirt can still identify a package on this
    /// depth.
    shirt_ready: bool,
    /// Maximum hit points patches added.
    bonus_hp: i32,
    /// Turns a runbook keeps healing.
    regen_turns: u32,
    /// Turns telemetry keeps showing every bug.
    telemetry_turns: u32,
    /// Firewalls standing: the tile they stand on, and turns left.
    firewalls: BTreeMap<Pos, (Tile, u32)>,
    /// The role chosen for this run, if any.
    role: Option<Role>,
    /// Turns until the skill can be used again.
    skill_cooldown: u32,
    /// Whether Retry has armed the player's next blow.
    retry: bool,
    /// Where the player stood and their hit points at the end of the last
    /// few turns on this depth, oldest first, for Rollback.
    trail: std::collections::VecDeque<(Pos, i32)>,
    /// Every action handed to [`Game::apply`] while the run was not over,
    /// for its replay.
    actions: Vec<Action>,
    /// Whether the run is its seed and its actions alone: true from
    /// [`Game::new_run`], false for hand-made maps and after test support
    /// or a tool changed it from outside.
    replayable: bool,
    /// Bugs killed by the player, for the score; the history keeps only
    /// the latest.
    kills: u32,
    /// Fixes made on the Root Cause.
    fixes: u32,
    /// How hard the run is.
    severity: Severity,
}

impl Game {
    /// A run on `map`, with the player at `start` and nobody else.
    pub fn new(seed: u64, map: Map, start: Pos) -> Self {
        let mut entities = SlotMap::with_key();
        let mut hero = Entity::new(Kind::Player, start, Ai::Player);
        hero.energy = ACTION_COST;
        let player = entities.insert(hero);
        let (w, h) = (map.width(), map.height());
        let mut game = Self {
            seed,
            rng: RunRng::new(seed),
            map,
            entities,
            player,
            turn: 0,
            depth: 1,
            visible: Visibility::empty(w, h),
            explored: Visibility::empty(w, h),
            outcome: None,
            history: Vec::new(),
            items: BTreeMap::new(),
            inventory: Vec::new(),
            sudo_turns: 0,
            log_turns: 0,
            package_codes: package_codes(seed),
            identified: [false; PackageKind::COUNT],
            fields: Fields::new(w, h),
            kindling: Vec::new(),
            doors: BTreeMap::new(),
            arrived: 0,
            locks: Vec::new(),
            mirrored: None,
            once: Vec::new(),
            struck: None,
            unspun: true,
            last_killed: None,
            tool: None,
            wear: None,
            shirt_ready: true,
            bonus_hp: 0,
            regen_turns: 0,
            telemetry_turns: 0,
            firewalls: BTreeMap::new(),
            role: None,
            skill_cooldown: 0,
            retry: false,
            trail: std::collections::VecDeque::new(),
            actions: Vec::new(),
            replayable: false,
            kills: 0,
            fixes: 0,
            severity: Severity::Sev4,
        };
        game.record(FrameKind::Boot);
        game.update_sight();
        game
    }

    /// A new run: depth 1 generated from `seed`, with its bugs.
    pub fn new_run(seed: u64) -> Self {
        Self::new_run_at(seed, Severity::Sev4)
    }

    /// A new run at `severity`: depth 1 generated from `seed`.
    pub fn new_run_at(seed: u64, severity: Severity) -> Self {
        let mut rng = RunRng::new(seed);
        let level = mapgen::generate(rng.stream(Stream::Mapgen));
        let mut game = Self::new(seed, level.map.clone(), level.start);
        game.rng = rng;
        game.severity = severity;
        game.spawn_bugs(&level);
        game.spawn_items(&level);
        game.put_some_to_sleep();
        game.replayable = true;
        game
    }

    /// A new run as `role`, with its kit.
    pub fn new_run_as(seed: u64, role: Role) -> Self {
        Self::new_run_as_at(seed, role, Severity::Sev4)
    }

    /// A new run as `role` at `severity`.
    pub fn new_run_as_at(seed: u64, role: Role, severity: Severity) -> Self {
        let mut game = Self::new_run_at(seed, severity);
        game.give_kit(role);
        game
    }

    /// Staging as `role`: depth 0, the hand-built floor of
    /// [`crate::staging`], with the role's kit. Its stairs do not descend:
    /// they end staging with [`Event::LeftStaging`], and the front end
    /// starts the run. Never replayable.
    pub fn staging(role: Role) -> Self {
        let (map, start) = Map::parse(crate::staging::MAP).unwrap_or_else(|_| {
            // The map is a constant that a test parses; this cannot happen.
            (Map::filled(3, 3, Tile::Floor), Pos::new(1, 1))
        });
        let mut game = Self::new(0, map, start);
        game.depth = 0;
        game.give_kit(role);
        game.entities.insert(Entity::new(
            Kind::NullPointer,
            crate::staging::POINTER,
            Ai::Blink {
                charge: 0,
                target: None,
            },
        ));
        let mut sleeper = Entity::new(
            Kind::NullPointer,
            crate::staging::SLEEPER,
            Ai::Blink {
                charge: 0,
                target: None,
            },
        );
        sleeper.asleep = true;
        game.entities.insert(sleeper);
        for (at, package) in [
            (crate::staging::HOTFIX, PackageKind::Hotfix),
            (crate::staging::MALWARE, PackageKind::Malware),
        ] {
            game.items.insert(at, ItemKind::Package(package));
            game.identified[package.index()] = true;
        }
        game.update_sight();
        game
    }

    /// Whether this is staging, depth 0.
    pub const fn is_staging(&self) -> bool {
        self.depth == 0
    }

    /// Gives the player `role` and its kit.
    fn give_kit(&mut self, role: Role) {
        let game = self;
        game.role = Some(role);
        match role {
            Role::Frontend => {
                game.inventory
                    .extend([ItemKind::LogFile, ItemKind::RubberDuck]);
            }
            Role::Backend => {
                game.bonus_hp = BACKEND_HP;
                game.tool = Some(ItemKind::MechanicalKeyboard);
                let max = game.player_max_hp();
                game.entities[game.player].hp = max;
            }
            Role::Sre => {
                game.tool = Some(ItemKind::FireExtinguisher);
                game.inventory.push(ItemKind::Runbook);
            }
            Role::Data => {
                let good: Vec<PackageKind> = PackageKind::ALL
                    .iter()
                    .copied()
                    .filter(|p| !p.is_malicious())
                    .collect();
                let rng = game.rng.stream(Stream::Mapgen);
                let n = u32::try_from(good.len()).unwrap_or(1);
                let first = rng.below(n) as usize;
                let second = (first + 1 + rng.below(n - 1) as usize) % good.len();
                for package in [good[first], good[second]] {
                    game.identified[package.index()] = true;
                    game.inventory.push(ItemKind::Package(package));
                }
            }
        }
    }

    /// The run's role, if it has one.
    pub const fn role(&self) -> Option<Role> {
        self.role
    }

    /// Turns until the skill comes back; 0 when it is ready.
    pub const fn skill_cooldown(&self) -> u32 {
        self.skill_cooldown
    }

    /// Where Rollback would take the player now, and the hit points they
    /// would have there; `None` if it can't.
    pub fn rollback_to(&self) -> Option<(Pos, i32)> {
        // Not until the trail reaches back that far: its front is where the
        // player stands now until then.
        if self.trail.len() < ROLLBACK_TURNS {
            return None;
        }
        let &(back, hp) = self.trail.front()?;
        let me = self.player_pos();
        (back == me || self.is_free(back)).then_some((back, hp.min(self.player_max_hp())))
    }

    /// Whether Retry has armed the next blow.
    pub const fn retry_armed(&self) -> bool {
        self.retry
    }

    /// The role's skill, at `at` for Hot Reload.
    fn skill(&mut self, at: Option<Pos>, events: &mut Vec<Event>) -> bool {
        let Some(role) = self.role else {
            return Self::refuse(events, Refusal::NoSkill);
        };
        if self.skill_cooldown > 0 {
            return Self::refuse(events, Refusal::SkillCooling);
        }
        match role {
            Role::Frontend => {
                // In sight: telemetry shows bugs anywhere, but Hot Reload
                // reaches only what the player can see.
                let bug = at.and_then(|p| self.entity_at(p)).filter(|id| {
                    *id != self.player
                        && self.entities[*id].kind != Kind::LeakedBlock
                        // An Infinite Loop never leaves its loop, nor the
                        // Root Cause its root.
                        && !matches!(self.entities[*id].ai, Ai::Loop { .. } | Ai::Boss { .. })
                        && self.shows(*id)
                        && self.visible.is_visible(self.entities[*id].pos)
                });
                let Some(bug) = bug else {
                    return Self::refuse(events, Refusal::NothingToSwap);
                };
                let me = self.player_pos();
                let there = self.entities[bug].pos;
                self.entities[bug].pos = me;
                self.entities[self.player].pos = there;
                events.push(Event::Moved {
                    entity: self.player,
                    from: me,
                    to: there,
                });
                events.push(Event::Moved {
                    entity: bug,
                    from: there,
                    to: me,
                });
                // What it planned to grow or copy into was next to where it
                // stood; plan again from where it lands, as on a conveyor.
                match self.entities[bug].ai {
                    Ai::Leak { next: Some(_) } => self.plan_leak(bug),
                    Ai::Fork {
                        fuse,
                        spot: Some(_),
                    } => {
                        let spot = self.fork_spot(me);
                        self.entities[bug].ai = Ai::Fork { fuse, spot };
                    }
                    _ => {}
                }
            }
            Role::Backend => self.retry = true,
            Role::Sre => {
                let Some((back, hp)) = self.rollback_to() else {
                    return Self::refuse(events, Refusal::NoWayBack);
                };
                let me = self.player_pos();
                let p = &mut self.entities[self.player];
                p.pos = back;
                p.hp = hp;
                self.trail.clear();
                events.push(Event::Moved {
                    entity: self.player,
                    from: me,
                    to: back,
                });
            }
            Role::Data => self.telemetry_turns = self.telemetry_turns.max(QUERY_TURNS),
        }
        self.skill_cooldown = SKILL_COOLDOWN;
        events.push(Event::Skilled { role });
        true
    }

    /// The phase 0 sandbox.
    pub fn sandbox(seed: u64) -> Result<Self, MapParseError> {
        let (map, start) = Map::parse(SANDBOX_MAP)?;
        Ok(Self::new(seed, map, start))
    }

    /// Puts bugs in the rooms of `level`, never in the first room, where the
    /// player starts. Deeper levels get more, and Memory Leaks from depth 2.
    fn spawn_bugs(&mut self, level: &Level) {
        // At the bottom of the stack the Root Cause calls up its own bugs.
        if self.layer() == Layer::RootCause {
            self.spawn_boss(level);
            return;
        }
        let rooms: Vec<Rect> = level.rooms.iter().skip(1).copied().collect();
        if rooms.is_empty() {
            return;
        }
        let pick_room =
            |rng: &mut GameRng| rooms[rng.below(u32::try_from(rooms.len()).unwrap_or(1)) as usize];
        let mut left = self.severity.budget(threat_budget(self.depth));
        // Every pick spends budget or fails to place; a few failures in a
        // row mean the rooms are full.
        let mut misses = 0;
        while misses < SPAWN_MISSES {
            let rng = self.rng.stream(Stream::Mapgen);
            let Some(kind) = pick_kind(rng, |_, s| s.first_depth <= self.depth && s.cost <= left)
            else {
                break;
            };
            let room = pick_room(rng);
            if self.place_bug(kind, room, level.stairs).is_empty() {
                misses += 1;
                continue;
            }
            misses = 0;
            left -= kind.spawn().map_or(0, |s| s.cost);
        }
        // Now and then, one from deeper down, on top of the budget: one bug,
        // so never a kind that comes in pairs or a herd.
        let depth = self.depth;
        let chance = self.severity.out_of_depth_chance(OUT_OF_DEPTH_CHANCE);
        let rng = self.rng.stream(Stream::Mapgen);
        if depth >= 2 && rng.chance(chance, 4) {
            let deeper = pick_kind(rng, |k, s| {
                !matches!(
                    k,
                    Kind::RaceCondition | Kind::Deadlock | Kind::ThunderingHerd
                ) && s.first_depth > depth
                    && s.first_depth <= depth + OUT_OF_DEPTH_REACH
            });
            if let Some(kind) = deeper {
                let room = pick_room(self.rng.stream(Stream::Mapgen));
                for id in self.place_bug(kind, room, level.stairs) {
                    self.entities[id].out_of_depth = true;
                }
            }
        }
    }

    /// Places `kind` in `room`, a pair for the kinds that come in pairs.
    /// Returns the new bugs; none if there was no room for them.
    fn place_bug(&mut self, kind: Kind, room: Rect, stairs: Pos) -> Vec<EntityId> {
        if matches!(kind, Kind::RaceCondition | Kind::Deadlock) {
            return self.spawn_pair(kind, room, stairs);
        }
        // Nothing could ever let the player out of a transaction room with
        // Legacy Code in it.
        if kind.is_unkillable() && self.locks.iter().any(|l| l.overlaps(room)) {
            return Vec::new();
        }
        let rng = self.rng.stream(Stream::Mapgen);
        let ai = match kind {
            Kind::InfiniteLoop => match Ai::loop_around(room, rng) {
                Some(ai) => ai,
                None => return Vec::new(),
            },
            kind => match fresh_ai(kind, rng) {
                Some(ai) => ai,
                None => return Vec::new(),
            },
        };
        // An Infinite Loop starts on its loop; anything else in the middle,
        // or anywhere free in the room if that is taken. Never on the
        // stairs: a Memory Leak there would never move.
        let free = |g: &Self, p: Pos| {
            g.map.tile(p).is_walkable() && p != stairs && g.entity_at(p).is_none()
        };
        let pos = match ai.loop_current() {
            Some(p) => Some(p).filter(|p| free(self, *p)),
            None if free(self, room.center()) => Some(room.center()),
            None => {
                let spots: Vec<Pos> = (room.y..room.y + room.h)
                    .flat_map(|y| (room.x..room.x + room.w).map(move |x| Pos::new(x, y)))
                    .filter(|p| free(self, *p))
                    .collect();
                let rng = self.rng.stream(Stream::Mapgen);
                let n = u32::try_from(spots.len()).unwrap_or(0);
                (n > 0).then(|| spots[rng.below(n) as usize])
            }
        };
        let Some(pos) = pos else {
            return Vec::new();
        };
        let id = self.entities.insert(Entity::new(kind, pos, ai));
        self.plan_leak(id);
        let mut placed = vec![id];
        // The rest of a herd lies round the first.
        if kind == Kind::ThunderingHerd {
            for dir in Dir::ALL {
                let p = pos.step(dir);
                if placed.len() == HERD_SIZE {
                    break;
                }
                if free(self, p) {
                    placed.push(self.entities.insert(Entity::new(kind, p, Ai::Chase)));
                }
            }
        }
        placed
    }

    /// Bugs from deeper down on this depth, for the arrival warning.
    pub fn out_of_depth(&self) -> impl Iterator<Item = (EntityId, &Entity)> {
        self.entities.iter().filter(|(_, e)| e.out_of_depth)
    }

    /// Two bugs of `kind` that know each other. Race Conditions start side by
    /// side; Deadlocks in opposite corners of the room, so they don't start
    /// stuck.
    fn spawn_pair(&mut self, kind: Kind, room: Rect, stairs: Pos) -> Vec<EntityId> {
        let center = room.center();
        let (a, b) = if kind == Kind::Deadlock {
            (
                Pos::new(room.x, room.y),
                Pos::new(room.x + room.w - 1, room.y + room.h - 1),
            )
        } else {
            (center, Pos::new(center.x + 1, center.y))
        };
        let ok =
            |p: Pos| self.map.tile(p).is_walkable() && p != stairs && self.entity_at(p).is_none();
        if !ok(a) || !ok(b) || a == b {
            return Vec::new();
        }
        let placeholder = self.player;
        let first = self.entities.insert(Entity::new(
            kind,
            a,
            Ai::Pair {
                partner: placeholder,
            },
        ));
        let second = self
            .entities
            .insert(Entity::new(kind, b, Ai::Pair { partner: first }));
        self.entities[first].ai = Ai::Pair { partner: second };
        vec![first, second]
    }

    /// Recomputes what the player sees and adds it to what they remember.
    fn update_sight(&mut self) {
        let radius = fov::FOV_RADIUS
            + if self.log_turns > 0 {
                LOG_SIGHT_BONUS
            } else {
                0
            };
        let fields = &self.fields;
        let origin = self.player_pos();
        let mut visible = fov::compute_with(&self.map, origin, radius, |p| fields.blocks_sight(p));
        // Thick fog hides what's in it, not only what's behind it.
        for p in self.fields.foggy() {
            if p != origin {
                visible.hide(p);
            }
        }
        self.visible = visible;
        self.explored.merge(&self.visible);
    }

    /// Cells the player sees now.
    pub const fn visible(&self) -> &Visibility {
        &self.visible
    }

    /// Cells the player has seen on this depth.
    pub const fn explored(&self) -> &Visibility {
        &self.explored
    }

    /// The run's seed.
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// The run so far as a replay, or `None` when it is more than its seed
    /// and its actions (a hand-made map, or changed by a tool or a test).
    pub fn replay(&self) -> Option<crate::replay::Replay> {
        self.replayable.then(|| crate::replay::Replay {
            rules: crate::RULES_VERSION,
            seed: self.seed,
            role: self.role,
            severity: self.severity,
            actions: self.actions.clone(),
        })
    }

    /// How hard the run is.
    pub const fn severity(&self) -> Severity {
        self.severity
    }

    /// The most health a bug of `kind` has in this run: the Root Cause
    /// takes more fixes at SEV1.
    pub fn max_hp_of(&self, kind: Kind) -> i32 {
        if kind == Kind::RootCause {
            self.severity.boss_fixes(BOSS_FIXES)
        } else {
            kind.stats().max_hp
        }
    }

    /// Whether [`Game::replay`] has a replay to give.
    pub const fn is_replayable(&self) -> bool {
        self.replayable
    }

    /// Bugs the player has killed this run (the Root Cause is fixed, not
    /// killed, and not counted).
    pub const fn kills(&self) -> u32 {
        self.kills
    }

    /// Fixes made on the Root Cause this run.
    pub const fn fixes(&self) -> u32 {
        self.fixes
    }

    /// How many actions the run has had.
    pub fn actions_taken(&self) -> usize {
        self.actions.len()
    }

    /// Turns completed.
    pub const fn turn(&self) -> u32 {
        self.turn
    }

    /// Turns completed since the player arrived on this depth.
    pub const fn turns_on_depth(&self) -> u32 {
        self.turn.saturating_sub(self.arrived.saturating_sub(1))
    }

    /// Current depth, from 1.
    pub const fn depth(&self) -> u32 {
        self.depth
    }

    /// The layer of the call stack the player is on.
    pub fn layer(&self) -> Layer {
        Layer::at_depth(self.depth)
    }

    /// The current map.
    pub const fn map(&self) -> &Map {
        &self.map
    }

    /// The player's id.
    pub const fn player(&self) -> EntityId {
        self.player
    }

    /// Whether the run has ended, won or lost. A finished game ignores
    /// actions.
    pub const fn is_over(&self) -> bool {
        self.outcome.is_some()
    }

    /// How the run ended, once it has.
    pub const fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    /// What killed the player, if that is how the run ended.
    pub const fn killer(&self) -> Option<Cause> {
        match self.outcome {
            Some(Outcome::Died { killer }) => Some(killer),
            _ => None,
        }
    }

    /// Notable moments of the run, oldest first; at most [`HISTORY_LEN`],
    /// though the first frame is always the boot.
    pub fn history(&self) -> &[Frame] {
        &self.history
    }

    fn record(&mut self, what: FrameKind) {
        if matches!(what, FrameKind::Killed { kind } if kind != Kind::RootCause) {
            self.kills += 1;
        }
        if self.history.len() == HISTORY_LEN {
            // Keep the boot frame; drop the oldest after it.
            self.history.remove(1);
        }
        // Anything after the boot happens during the turn in progress.
        let turn = if what == FrameKind::Boot {
            0
        } else {
            self.turn + 1
        };
        self.history.push(Frame {
            turn,
            depth: self.depth,
            what,
        });
    }

    /// The player's hit points: (left, maximum).
    pub fn player_hp(&self) -> (i32, i32) {
        (self.entities[self.player].hp, self.player_max_hp())
    }

    fn player_max_hp(&self) -> i32 {
        Kind::Player.stats().max_hp + self.bonus_hp
    }

    /// Heals the player by `amount`, up to their maximum.
    fn heal(&mut self, amount: i32) {
        let max = self.player_max_hp();
        let p = &mut self.entities[self.player];
        p.hp = (p.hp + amount).min(max);
    }

    /// The tool in hand, if any.
    pub const fn tool(&self) -> Option<ItemKind> {
        self.tool
    }

    /// What the player wears, if anything.
    pub const fn wear(&self) -> Option<ItemKind> {
        self.wear
    }

    /// Turns a runbook keeps healing.
    pub const fn regen_turns(&self) -> u32 {
        self.regen_turns
    }

    /// Turns telemetry keeps showing every bug.
    pub const fn telemetry_turns(&self) -> u32 {
        self.telemetry_turns
    }

    /// Once per depth, a rubber ducky shirt identifies the first unknown
    /// package the player carries.
    fn wear_shirt(&mut self, events: &mut Vec<Event>) {
        if self.wear != Some(ItemKind::DuckyShirt) || !self.shirt_ready {
            return;
        }
        let unknown = self.inventory.iter().find_map(|i| match i {
            ItemKind::Package(p) if !self.identified[p.index()] => Some(*p),
            _ => None,
        });
        if let Some(package) = unknown {
            self.identified[package.index()] = true;
            self.shirt_ready = false;
            events.push(Event::Identified { package });
        }
    }

    /// What the bug `id` will do on its next action, if it has a plan.
    pub fn intent(&self, id: EntityId) -> Option<Intent> {
        let e = self.entities.get(id)?;
        if e.asleep {
            return Some(Intent {
                target: e.pos,
                kind: IntentKind::Sleep,
            });
        }
        if e.frozen > 0 {
            return Some(Intent {
                target: e.pos,
                kind: IntentKind::Frozen,
            });
        }
        let player = self.player_pos();
        let hits_player = e.pos.chebyshev(player) == 1;
        let attack = |target| Intent {
            target,
            kind: IntentKind::Attack,
        };
        match &e.ai {
            Ai::Player | Ai::Block { .. } => None,
            Ai::Loop { .. } => {
                let target = e.ai.loop_next()?;
                Some(if self.entity_at(target).is_some() {
                    attack(target)
                } else {
                    Intent {
                        target,
                        kind: IntentKind::Step,
                    }
                })
            }
            Ai::Blink { charge, target } => Some(match target {
                Some(t) => Intent {
                    target: *t,
                    kind: IntentKind::Blink,
                },
                None if hits_player => attack(player),
                None => Intent {
                    target: e.pos,
                    kind: IntentKind::Charge {
                        actions_left: BLINK_CHARGE.saturating_sub(*charge),
                    },
                },
            }),
            Ai::Leak { next } => {
                if hits_player {
                    Some(attack(player))
                } else {
                    next.map(|target| Intent {
                        target,
                        kind: IntentKind::Grow,
                    })
                }
            }
            Ai::Heisen if hits_player => Some(attack(player)),
            // Sight is symmetric: if the player sees it, it is being watched.
            Ai::Heisen if self.visible.is_visible(e.pos) => Some(Intent {
                target: e.pos,
                kind: IntentKind::Frozen,
            }),
            Ai::Flaky { here: false } => Some(Intent {
                target: e.pos,
                kind: IntentKind::Absent,
            }),
            Ai::Heisen | Ai::Flaky { .. } if hits_player => Some(attack(player)),
            Ai::Heisen | Ai::Flaky { .. } => self.chase_step(id).map(|target| Intent {
                target,
                kind: IntentKind::Step,
            }),
            Ai::Lunge => self.lunge_intent(id),
            Ai::Zombie {
                defunct: Some(left),
            } => Some(Intent {
                target: e.pos,
                kind: IntentKind::Rise {
                    actions_left: *left,
                },
            }),
            // At the cap it only defends itself: no countdown to show.
            Ai::Fork { .. } if self.fork_bombs() >= MAX_FORK_BOMBS => {
                hits_player.then(|| attack(player))
            }
            // Copying wins over hitting, so standing next to it doesn't stop it.
            Ai::Fork { fuse: 1, spot } => Some(Intent {
                target: spot.unwrap_or(e.pos),
                kind: IntentKind::Fork { actions_left: 1 },
            }),
            Ai::Fork { .. } | Ai::Zombie { .. } if hits_player => Some(attack(player)),
            Ai::Fork { fuse, .. } => Some(Intent {
                target: e.pos,
                kind: IntentKind::Fork {
                    actions_left: *fuse,
                },
            }),
            Ai::Zombie { defunct: None } => self.chase_step(id).map(|target| Intent {
                target,
                kind: IntentKind::Step,
            }),
            Ai::Pair { partner }
                if e.kind == Kind::Deadlock
                    && self
                        .entities
                        .get(*partner)
                        .is_some_and(|p| p.pos.chebyshev(e.pos) == 1) =>
            {
                Some(Intent {
                    target: e.pos,
                    kind: IntentKind::Deadlocked,
                })
            }
            Ai::Pair { .. } if hits_player => Some(attack(player)),
            Ai::Pair { .. } => self.chase_step(id).map(|target| Intent {
                target,
                kind: IntentKind::Step,
            }),
            Ai::Countdown { left: 0 | 1 } if !self.once.contains(&id) => Some(Intent {
                target: e.pos,
                kind: IntentKind::Burst,
            }),
            // Ticked down to its last action this turn: it waits so the
            // player sees the blast coming.
            Ai::Countdown { left: 0 | 1 } => Some(Intent {
                target: e.pos,
                kind: IntentKind::Idle,
            }),
            Ai::Countdown { .. } if hits_player => Some(Intent {
                target: e.pos,
                kind: IntentKind::Idle,
            }),
            Ai::Chase | Ai::Stack { .. } if hits_player => Some(attack(player)),
            Ai::Chase | Ai::Stack { .. } => self.chase_step(id).map(|target| Intent {
                target,
                kind: IntentKind::Step,
            }),
            // Blocked or not, its countdown keeps running.
            Ai::Countdown { .. } => Some(self.chase_step(id).map_or(
                Intent {
                    target: e.pos,
                    kind: IntentKind::Idle,
                },
                |target| Intent {
                    target,
                    kind: IntentKind::Step,
                },
            )),
            Ai::Mirror if hits_player => Some(attack(player)),
            Ai::Mirror => Some(match self.mirrored.filter(|_| !self.once.contains(&id)) {
                Some(dir) => Intent {
                    target: e.pos.step(dir.opposite()),
                    kind: IntentKind::Step,
                },
                None => Intent {
                    target: e.pos,
                    kind: IntentKind::Idle,
                },
            }),
            Ai::Inversion if self.struck.is_some_and(|s| s != id) => {
                if hits_player {
                    Some(attack(player))
                } else {
                    self.chase_step(id).map(|target| Intent {
                        target,
                        kind: IntentKind::Step,
                    })
                }
            }
            Ai::Inversion => Some(Intent {
                target: e.pos,
                kind: IntentKind::Idle,
            }),
            Ai::Collect => self.collect_intent(id),
            Ai::Panic {
                left: Some(left),
                spent: false,
            } => Some(Intent {
                target: e.pos,
                kind: IntentKind::Panic {
                    actions_left: *left,
                },
            }),
            Ai::Panic { .. } | Ai::Lurk | Ai::Poison if hits_player => Some(attack(player)),
            Ai::Panic { .. } => self.chase_step(id).map(|target| Intent {
                target,
                kind: IntentKind::Step,
            }),
            Ai::Lurk => Some(
                e.heard
                    .filter(|n| *n != e.pos)
                    .and_then(|n| self.bug_step_towards(id, &[n]))
                    .map_or(
                        Intent {
                            target: e.pos,
                            kind: IntentKind::Idle,
                        },
                        |target| Intent {
                            target,
                            kind: IntentKind::Step,
                        },
                    ),
            ),
            Ai::Poison => self.poison_intent(id),
            Ai::Boss { state } => Some(match state {
                BossState::Summoning(spots) => Intent {
                    target: spots.first().copied().unwrap_or(e.pos),
                    kind: IntentKind::Summon,
                },
                BossState::Exposed(left) => Intent {
                    target: e.pos,
                    kind: IntentKind::Exposed {
                        actions_left: *left,
                    },
                },
                BossState::Shielded(_) if hits_player => attack(player),
                BossState::Shielded(_) | BossState::Planning => Intent {
                    target: e.pos,
                    kind: IntentKind::Idle,
                },
            }),
        }
    }

    /// Where the Root Cause's next symptoms appear, while it shows them.
    pub fn summon_spots(&self) -> Vec<Pos> {
        self.entities
            .values()
            .find_map(|e| match &e.ai {
                Ai::Boss {
                    state: BossState::Summoning(spots),
                } => Some(spots.clone()),
                _ => None,
            })
            .unwrap_or_default()
    }

    /// The Root Cause and where it is in its cycle, on the last depth.
    pub fn boss(&self) -> Option<(EntityId, &BossState)> {
        self.entities.iter().find_map(|(id, e)| match &e.ai {
            Ai::Boss { state } => Some((id, state)),
            _ => None,
        })
    }

    /// The Root Cause's action: pick where its symptoms go, call them up,
    /// wait behind them, then stand exposed for a while.
    fn boss_acts(&mut self, id: EntityId, intent: Intent, events: &mut Vec<Event>) {
        let Ai::Boss { state } = &self.entities[id].ai else {
            return;
        };
        let next = match state.clone() {
            BossState::Planning => BossState::Summoning(self.pick_summon_spots(id)),
            BossState::Summoning(spots) => {
                let symptoms = self.summon(id, &spots, events);
                if symptoms.is_empty() {
                    BossState::Planning
                } else {
                    BossState::Shielded(symptoms)
                }
            }
            BossState::Shielded(symptoms) => {
                let alive: Vec<EntityId> = symptoms
                    .into_iter()
                    // A Flaky Test away for a turn still shields it; a
                    // Zombie Process lying dead doesn't.
                    .filter(|s| self.entities.get(*s).is_some_and(|e| !e.is_defunct()))
                    .collect();
                if alive.is_empty() {
                    events.push(Event::Exposed {
                        turns: BOSS_OPEN_TURNS,
                    });
                    BossState::Exposed(BOSS_OPEN_TURNS)
                } else {
                    if intent.kind == IntentKind::Attack
                        && let Some(victim) = self.entity_at(intent.target)
                    {
                        self.attack(id, victim, events);
                    }
                    BossState::Shielded(alive)
                }
            }
            BossState::Exposed(left) if left > 1 => BossState::Exposed(left - 1),
            BossState::Exposed(_) => BossState::Planning,
        };
        if let Some(e) = self.entities.get_mut(id) {
            e.ai = Ai::Boss { state: next };
        }
    }

    /// Up to [`SYMPTOMS`] free tiles a short way from the Root Cause.
    fn pick_summon_spots(&mut self, id: EntityId) -> Vec<Pos> {
        let from = self.entities[id].pos;
        let me = self.player_pos();
        let mut free: Vec<Pos> = (from.y - SUMMON_REACH..=from.y + SUMMON_REACH)
            .flat_map(|y| {
                (from.x - SUMMON_REACH..=from.x + SUMMON_REACH).map(move |x| Pos::new(x, y))
            })
            .filter(|p| p.chebyshev(from) >= 2 && *p != me && self.is_free(*p))
            .collect();
        let mut spots = Vec::new();
        while spots.len() < self.severity.symptoms(SYMPTOMS) && !free.is_empty() {
            let n = u32::try_from(free.len()).unwrap_or(1);
            let i = self.rng.stream(Stream::Ai).below(n) as usize;
            spots.push(free.swap_remove(i));
        }
        spots
    }

    /// Calls up a symptom on each of `spots` that is still free: a bug from
    /// the layers above, awake, a turn behind. The more fixes the Root Cause
    /// has taken, the deeper the layers they come from.
    fn summon(&mut self, boss: EntityId, spots: &[Pos], events: &mut Vec<Event>) -> Vec<EntityId> {
        let fixes = usize::try_from(self.severity.boss_fixes(BOSS_FIXES) - self.entities[boss].hp)
            .unwrap_or(0);
        let deepest = SYMPTOM_DEPTHS[fixes.min(SYMPTOM_DEPTHS.len() - 1)];
        let mut symptoms = Vec::new();
        for &at in spots {
            if !self.is_free(at) {
                continue;
            }
            let kind = pick_kind(self.rng.stream(Stream::Ai), |k, s| {
                s.first_depth <= deepest
                    && regresses(k)
                    // A Merge Conflict would mirror the player round the
                    // Root Cause, where neither can reach the other.
                    && !matches!(
                        k,
                        Kind::LegacyCode | Kind::Daemon | Kind::Regression | Kind::MergeConflict
                    )
            });
            let Some(kind) = kind else { continue };
            let Some(ai) = fresh_ai(kind, self.rng.stream(Stream::Ai)) else {
                continue;
            };
            let mut bug = Entity::new(kind, at, ai);
            bug.energy = -ACTION_COST;
            let id = self.entities.insert(bug);
            self.plan_leak(id);
            events.push(Event::Summoned {
                entity: id,
                kind,
                at,
            });
            symptoms.push(id);
        }
        symptoms
    }

    /// A blow on the exposed Root Cause fixes it a step; the last fix wins
    /// the run. Returns whether the blow was a fix.
    fn fix(&mut self, boss: EntityId, events: &mut Vec<Event>) -> bool {
        let Some(Entity {
            ai: Ai::Boss {
                state: state @ BossState::Exposed(_),
            },
            hp,
            ..
        }) = self.entities.get_mut(boss)
        else {
            return false;
        };
        *hp -= 1;
        *state = BossState::Planning;
        let left = *hp;
        self.fixes += 1;
        events.push(Event::Fixed { left });
        if left <= 0 {
            let at = self.entities[boss].pos;
            events.push(Event::Died {
                entity: boss,
                kind: Kind::RootCause,
                killer: Cause::Bug(Kind::Player),
                at,
            });
            self.record(FrameKind::Killed {
                kind: Kind::RootCause,
            });
            self.entities.remove(boss);
            self.outcome = Some(Outcome::Won);
            events.push(Event::Won);
        }
        true
    }

    /// Puts the Root Cause where the last depth's stairs would be; there
    /// are no stairs down from the bottom of the stack.
    fn spawn_boss(&mut self, level: &Level) {
        self.map.set(level.stairs, Tile::Floor);
        // A clean build before the last fight: the player arrives whole.
        let max = self.player_max_hp();
        self.entities[self.player].hp = max;
        let mut boss = Entity::new(
            Kind::RootCause,
            level.stairs,
            Ai::Boss {
                state: BossState::Planning,
            },
        );
        boss.energy = -ACTION_COST;
        boss.hp = self.severity.boss_fixes(BOSS_FIXES);
        self.entities.insert(boss);
    }

    /// The step that brings `id` closest, on foot, to one of `goals`, onto a
    /// free tile.
    fn bug_step_towards(&self, id: EntityId, goals: &[Pos]) -> Option<Pos> {
        let from = self.entities[id].pos;
        let goals: Vec<(Pos, i32)> = goals.iter().map(|p| (*p, 0)).collect();
        let field = DijkstraMap::compute(&self.map, &goals, |p| {
            self.map.tile(p).is_walkable() && self.entity_at(p).is_none_or(|o| o == id)
        });
        field
            .downhill(from, |p| self.is_free(p))
            .map(|d| from.step(d))
    }

    /// Whether a Cache Poisoning would poison the item on `at`: anything
    /// the player knows, short of a package already known to be malicious.
    fn poisonable(&self, at: Pos) -> bool {
        match self.items.get(&at) {
            Some(ItemKind::Package(p)) => self.is_identified(*p) && !p.is_malicious(),
            Some(_) => true,
            None => false,
        }
    }

    /// The Cache Poisoning's plan: hit a player next to it; else poison an
    /// item next to it or walk to the nearest; with none left, chase.
    fn poison_intent(&self, id: EntityId) -> Option<Intent> {
        let from = self.entities[id].pos;
        let near = std::iter::once(from)
            .chain(Dir::ALL.iter().map(|d| from.step(*d)))
            .find(|p| self.poisonable(*p));
        if let Some(target) = near {
            return Some(Intent {
                target,
                kind: IntentKind::Poison,
            });
        }
        let known: Vec<Pos> = self
            .items
            .keys()
            .copied()
            .filter(|p| self.poisonable(*p))
            .collect();
        self.bug_step_towards(id, &known)
            .or_else(|| self.chase_step(id))
            .map(|target| Intent {
                target,
                kind: IntentKind::Step,
            })
    }

    /// Whether the player can see the entity `id` right now: in sight, and
    /// for a Daemon, next to them.
    pub fn shows(&self, id: EntityId) -> bool {
        self.entities.get(id).is_some_and(|e| {
            self.telemetry_turns > 0
                || (self.visible.is_visible(e.pos)
                    && (e.kind != Kind::Daemon || e.pos.chebyshev(self.player_pos()) <= 1))
        })
    }

    /// The Spinlock next to `at` that holds the player there, if any.
    fn spinlock_next_to(&self, at: Pos) -> Option<EntityId> {
        self.entities
            .iter()
            .find(|(_, e)| {
                e.kind == Kind::Spinlock && !e.asleep && e.is_present() && e.pos.chebyshev(at) == 1
            })
            .map(|(id, _)| id)
    }

    /// Whatever a Garbage Collector would eat on `at`: an item, a leaked
    /// block or a defunct zombie.
    fn garbage_at(&self, at: Pos) -> bool {
        self.items.contains_key(&at)
            || self
                .entities
                .values()
                .any(|e| e.pos == at && (e.kind == Kind::LeakedBlock || e.is_defunct()))
    }

    /// The Garbage Collector's plan: cornered by the player, it fights;
    /// next to them, it backs away; otherwise it eats what is next to it or
    /// walks to the nearest garbage, or waits.
    fn collect_intent(&self, id: EntityId) -> Option<Intent> {
        let from = self.entities[id].pos;
        let player = self.player_pos();
        if from.chebyshev(player) == 1 {
            let away = Dir::ALL
                .iter()
                .map(|d| from.step(*d))
                .filter(|p| self.is_free(*p) && p.chebyshev(player) > 1)
                .min_by_key(|p| (p.y, p.x));
            return Some(match away {
                Some(target) => Intent {
                    target,
                    kind: IntentKind::Step,
                },
                None => Intent {
                    target: player,
                    kind: IntentKind::Attack,
                },
            });
        }
        let near = std::iter::once(from)
            .chain(Dir::ALL.iter().map(|d| from.step(*d)))
            .find(|p| self.garbage_at(*p));
        if let Some(target) = near {
            return Some(Intent {
                target,
                kind: IntentKind::Collect,
            });
        }
        let garbage: Vec<(Pos, i32)> = self
            .items
            .keys()
            .copied()
            .chain(
                self.entities
                    .values()
                    .filter(|e| e.kind == Kind::LeakedBlock || e.is_defunct())
                    .map(|e| e.pos),
            )
            .map(|p| (p, 0))
            .collect();
        let field = DijkstraMap::compute(&self.map, &garbage, |p| {
            self.map.tile(p).is_walkable() && self.entity_at(p).is_none_or(|o| o == id)
        });
        Some(match field.downhill(from, |p| self.is_free(p)) {
            Some(d) => Intent {
                target: from.step(d),
                kind: IntentKind::Step,
            },
            None => Intent {
                target: from,
                kind: IntentKind::Idle,
            },
        })
    }

    /// The entity with `id`, if it still exists.
    pub fn entity(&self, id: EntityId) -> Option<&Entity> {
        self.entities.get(id)
    }

    /// Every entity, in a stable order.
    pub fn entities(&self) -> impl Iterator<Item = (EntityId, &Entity)> {
        self.entities.iter()
    }

    /// The player's position.
    pub fn player_pos(&self) -> Pos {
        self.entities[self.player].pos
    }

    /// Performs the player's `action`, lets every bug that has the energy act,
    /// and returns what happened.
    pub fn apply(&mut self, action: Action) -> Vec<Event> {
        let mut events = Vec::new();
        if self.is_over() {
            return events;
        }
        self.actions.push(action);
        if !self.player_acts(action, &mut events) {
            return events;
        }
        self.entities[self.player].energy -= ACTION_COST;
        // Bugs act on what the player sees after their move (a Heisenbug
        // freezes the moment it comes into view).
        self.update_sight();
        self.run_bugs(&mut events);
        if !self.is_over() {
            self.environment_turn(&mut events);
        }
        self.mirrored = None;
        self.once.clear();
        self.struck = None;
        self.sudo_turns = self.sudo_turns.saturating_sub(1);
        self.log_turns = self.log_turns.saturating_sub(1);
        for e in self.entities.values_mut() {
            e.haste = e.haste.saturating_sub(1);
            e.slow = e.slow.saturating_sub(1);
            e.frozen = e.frozen.saturating_sub(1);
        }
        if self.regen_turns > 0 && !self.is_over() {
            self.regen_turns -= 1;
            self.heal(RUNBOOK_HEAL);
        }
        self.telemetry_turns = self.telemetry_turns.saturating_sub(1);
        self.skill_cooldown = self.skill_cooldown.saturating_sub(1);
        if !self.is_over() {
            let me = (self.player_pos(), self.entities[self.player].hp);
            self.trail.push_back(me);
            if self.trail.len() > ROLLBACK_TURNS {
                self.trail.pop_front();
            }
        }
        self.update_sight();
        // The turn counts even when it ends the run, so the death screen and
        // the status line agree.
        self.turn += 1;
        if !self.is_over() {
            events.push(Event::TurnEnded { turn: self.turn });
        }
        events
    }

    /// The player's half of a turn. Returns whether it took the turn.
    fn player_acts(&mut self, action: Action, events: &mut Vec<Event>) -> bool {
        let player = self.player;
        match action {
            Action::Move(dir) => {
                let from = self.entities[player].pos;
                let to = from.step(dir);
                if self.tool == Some(ItemKind::FireExtinguisher) {
                    self.fields.put_out(to);
                    self.fields.put_out(to.step(dir));
                }
                if let Some(target) = self.entity_at(to) {
                    self.struck = Some(target);
                    self.unspun = true;
                    self.attack(player, target, events);
                } else if self.map.tile(to).is_walkable()
                    && !self.unspun
                    && let Some(lock) = self.spinlock_next_to(from)
                {
                    // Held in place: the turn passes, and the next step is free.
                    self.unspun = true;
                    events.push(Event::Spun { entity: lock });
                } else if self.map.tile(to).is_walkable() {
                    self.unspun = false;
                    self.mirrored = Some(dir);
                    self.entities[player].pos = to;
                    if self.fields.is_flooded(to) || self.map.tile(to) == Tile::Tangle {
                        // Wading or untangling costs a second turn's energy.
                        self.entities[player].energy -= ACTION_COST;
                    }
                    if self.wear != Some(ItemKind::Headphones) {
                        self.make_noise(to, NOISE_STEP, events);
                    }
                    events.push(Event::Moved {
                        entity: player,
                        from,
                        to,
                    });
                } else {
                    events.push(Event::Bumped {
                        entity: player,
                        at: to,
                    });
                    return false;
                }
            }
            Action::Wait => self.unspun = true,
            Action::Descend => {
                if self.map.tile(self.entities[player].pos) != Tile::StairsDown {
                    events.push(Event::NoStairsHere);
                    return false;
                }
                self.descend(events);
            }
            Action::PickUp => return self.pick_up(events),
            Action::Reap => return self.reap(events),
            Action::Drop { slot } => return self.drop_item(slot, events),
            Action::Use { slot, dir } => return self.use_item(slot, dir, events),
            Action::Identify { duck, target } => return self.identify(duck, target, events),
            Action::Throw { slot, at } => return self.throw(slot, at, events),
            Action::Skill { at } => return self.skill(at, events),
        }
        true
    }

    fn refuse(events: &mut Vec<Event>, reason: Refusal) -> bool {
        events.push(Event::ItemRefused { reason });
        false
    }

    fn pick_up(&mut self, events: &mut Vec<Event>) -> bool {
        let here = self.player_pos();
        let Some(&item) = self.items.get(&here) else {
            return Self::refuse(events, Refusal::NothingHere);
        };
        if self.inventory.len() >= INVENTORY_SLOTS {
            return Self::refuse(events, Refusal::InventoryFull);
        }
        self.items.remove(&here);
        self.inventory.push(item);
        events.push(Event::PickedUp { item });
        self.wear_shirt(events);
        true
    }

    fn drop_item(&mut self, slot: usize, events: &mut Vec<Event>) -> bool {
        let here = self.player_pos();
        if slot >= self.inventory.len() {
            return Self::refuse(events, Refusal::NoSuchItem);
        }
        if self.items.contains_key(&here) {
            return Self::refuse(events, Refusal::NoRoomToDrop);
        }
        let item = self.inventory.remove(slot);
        self.items.insert(here, item);
        events.push(Event::Dropped { item });
        true
    }

    fn use_item(&mut self, slot: usize, dir: Option<Dir>, events: &mut Vec<Event>) -> bool {
        let Some(&item) = self.inventory.get(slot) else {
            return Self::refuse(events, Refusal::NoSuchItem);
        };
        if let Some(slot_kind) = item.slot() {
            return self.equip(slot, item, slot_kind, events);
        }
        match item {
            ItemKind::Coffee => self.heal(COFFEE_HEAL),
            ItemKind::Pizza => {
                self.heal(PIZZA_HEAL);
                // A whole action's energy: the player goes again before any
                // bug does.
                self.entities[self.player].energy += ACTION_COST;
            }
            ItemKind::Runbook => self.regen_turns = RUNBOOK_TURNS,
            ItemKind::Profiler => {
                self.explored = Visibility::full(self.map.width(), self.map.height());
            }
            ItemKind::Breakpoint => {
                let player = self.player;
                let mut count = 0;
                for (id, e) in &mut self.entities {
                    if id != player
                        && e.kind != Kind::LeakedBlock
                        && e.is_present()
                        && self.visible.is_visible(e.pos)
                    {
                        // This turn counts as the first.
                        e.frozen = BREAKPOINT_TURNS;
                        count += 1;
                    }
                }
                events.push(Event::Froze { count });
            }
            ItemKind::Linter => {
                let in_sight = self
                    .items
                    .iter()
                    .filter(|(p, _)| self.visible.is_visible(**p))
                    .map(|(_, i)| *i);
                let unknown: Vec<PackageKind> = self
                    .inventory
                    .iter()
                    .copied()
                    .chain(in_sight)
                    .filter_map(|i| match i {
                        ItemKind::Package(p) if !self.identified[p.index()] => Some(p),
                        _ => None,
                    })
                    .collect();
                if unknown.is_empty() {
                    return Self::refuse(events, Refusal::NothingToIdentify);
                }
                for package in unknown {
                    if !self.identified[package.index()] {
                        self.identified[package.index()] = true;
                        events.push(Event::Identified { package });
                    }
                }
            }
            ItemKind::Refactor | ItemKind::Kill9 | ItemKind::Firewall => {
                let Some(dir) = dir else {
                    return Self::refuse(events, Refusal::NeedsDirection);
                };
                let at = self.player_pos().step(dir);
                if !self.aimed(item, at, events) {
                    return false;
                }
            }
            ItemKind::Sudo => self.sudo_turns = SUDO_TURNS,
            ItemKind::LogFile => {
                self.log_turns = LOG_TURNS;
            }
            ItemKind::RubberDuck => return Self::refuse(events, Refusal::NeedsTarget),
            ItemKind::MechanicalKeyboard
            | ItemKind::Laptop
            | ItemKind::FireExtinguisher
            | ItemKind::Hoodie
            | ItemKind::Headphones
            | ItemKind::DuckyShirt => {}
            ItemKind::Package(package) => {
                self.inventory.remove(slot);
                events.push(Event::Used { item });
                let me = self.player_pos();
                self.install(package, &[self.player], me, events);
                if !self.identified[package.index()] {
                    self.identified[package.index()] = true;
                    events.push(Event::Identified { package });
                }
                return true;
            }
            ItemKind::RmRf => {
                let Some(dir) = dir else {
                    return Self::refuse(events, Refusal::NeedsDirection);
                };
                let target = self.player_pos().step(dir);
                let on_edge = target.x <= 0
                    || target.y <= 0
                    || target.x >= self.map.width() - 1
                    || target.y >= self.map.height() - 1;
                if self.map.tile(target) != Tile::Wall || on_edge {
                    return Self::refuse(events, Refusal::NothingToDelete);
                }
                self.map.set(target, Tile::Floor);
                self.make_noise(target, NOISE_RM_RF, events);
            }
        }
        self.inventory.remove(slot);
        events.push(Event::Used { item });
        true
    }

    /// Puts on the equipment in inventory `slot`; whatever was worn there
    /// goes back into the inventory in its place.
    fn equip(&mut self, slot: usize, item: ItemKind, on: Slot, events: &mut Vec<Event>) -> bool {
        let worn = match on {
            Slot::Tool => &mut self.tool,
            Slot::Wear => &mut self.wear,
        };
        match worn.replace(item) {
            Some(old) => self.inventory[slot] = old,
            None => {
                self.inventory.remove(slot);
            }
        }
        events.push(Event::Equipped { item });
        self.wear_shirt(events);
        true
    }

    /// A refactor, kill -9 or firewall aimed at `at`, next to the player.
    /// Returns whether it took effect; if not, the refusal is in `events`.
    fn aimed(&mut self, item: ItemKind, at: Pos, events: &mut Vec<Event>) -> bool {
        let bug = self.entity_at(at);
        match item {
            ItemKind::Refactor => {
                // Legacy Code only: the Root Cause can't be refactored away.
                if let Some(id) = bug.filter(|id| self.entities[*id].kind == Kind::LegacyCode) {
                    self.entities.remove(id);
                } else if matches!(self.map.tile(at), Tile::Legacy | Tile::Tangle) {
                    self.map.set(at, Tile::Floor);
                } else {
                    return Self::refuse(events, Refusal::NothingToRefactor);
                }
                events.push(Event::Refactored { at });
            }
            ItemKind::Kill9 => {
                let Some(id) = bug.filter(|id| {
                    let e = &self.entities[*id];
                    !e.kind.is_unkillable() && e.kind != Kind::LeakedBlock
                }) else {
                    return Self::refuse(events, Refusal::NothingToKill);
                };
                let hp = self.entities[id].hp.max(1);
                self.hurt(id, hp, Cause::Bug(Kind::Player), true, events);
            }
            ItemKind::Firewall => {
                let tile = self.map.tile(at);
                let stands = self.is_free(at)
                    && !self.items.contains_key(&at)
                    && !matches!(tile, Tile::StairsDown | Tile::Door);
                if !stands {
                    return Self::refuse(events, Refusal::NoRoomForWall);
                }
                self.firewalls.insert(at, (tile, FIREWALL_TURNS));
                self.map.set(at, Tile::Firewall);
            }
            _ => {}
        }
        true
    }

    fn identify(&mut self, duck: usize, target: usize, events: &mut Vec<Event>) -> bool {
        if self.inventory.get(duck) != Some(&ItemKind::RubberDuck) {
            return Self::refuse(events, Refusal::NoSuchItem);
        }
        let Some(&item) = self.inventory.get(target) else {
            return Self::refuse(events, Refusal::NoSuchItem);
        };
        let ItemKind::Package(package) = item else {
            return Self::refuse(events, Refusal::NotAPackage);
        };
        if self.identified[package.index()] {
            return Self::refuse(events, Refusal::AlreadyKnown);
        }
        self.inventory.remove(duck);
        self.identified[package.index()] = true;
        events.push(Event::Used {
            item: ItemKind::RubberDuck,
        });
        events.push(Event::Identified { package });
        true
    }

    /// Applies `package` to `targets`; a summoned bug, fire, fog or flood
    /// appears around `origin`.
    fn install(
        &mut self,
        package: PackageKind,
        targets: &[EntityId],
        origin: Pos,
        events: &mut Vec<Event>,
    ) {
        for &id in targets {
            if !self.entities.contains_key(id) {
                continue;
            }
            match package {
                PackageKind::Hotfix => {
                    let max = if id == self.player {
                        self.player_max_hp()
                    } else {
                        self.max_hp_of(self.entities[id].kind)
                    };
                    self.entities[id].hp = max;
                }
                PackageKind::Patch => {
                    if id == self.player {
                        self.bonus_hp += PATCH_HP;
                    }
                    self.entities[id].hp += PATCH_HP;
                }
                PackageKind::Telemetry if id == self.player => {
                    self.telemetry_turns = TELEMETRY_TURNS;
                }
                PackageKind::LeftPad if id == self.player => self.left_pad(events),
                PackageKind::Telemetry | PackageKind::LeftPad => {}
                PackageKind::Rollback => {
                    let free: Vec<Pos> = (0..self.map.height())
                        .flat_map(|y| (0..self.map.width()).map(move |x| Pos::new(x, y)))
                        .filter(|p| self.is_free(*p))
                        .collect();
                    let n = u32::try_from(free.len()).unwrap_or(0);
                    if n > 0 {
                        let to = free[self.rng.stream(Stream::Combat).below(n) as usize];
                        let from = self.entities[id].pos;
                        self.entities[id].pos = to;
                        events.push(Event::Moved {
                            entity: id,
                            from,
                            to,
                        });
                    }
                }
                PackageKind::CronJob => self.entities[id].haste = SPEED_TURNS,
                PackageKind::Cryptominer => self.entities[id].slow = SPEED_TURNS,
                PackageKind::Malware
                | PackageKind::MemoryDump
                | PackageKind::DataMigration
                | PackageKind::DependencyConfusion => {}
            }
        }
        self.spill(package, origin);
        if package == PackageKind::DependencyConfusion {
            let spot = Dir::ALL
                .iter()
                .map(|d| origin.step(*d))
                .find(|p| self.is_free(*p));
            if let Some(pos) = spot {
                let mut bug = Entity::new(
                    Kind::NullPointer,
                    pos,
                    Ai::Blink {
                        charge: 0,
                        target: None,
                    },
                );
                // It skips its first turn, so its hit is shown before it
                // lands (pillar 2).
                bug.energy = -ACTION_COST;
                self.entities.insert(bug);
            }
        }
    }

    /// A left-pad drops one of the player's items, at random, on a free
    /// tile next to them; with no room it is gone.
    fn left_pad(&mut self, events: &mut Vec<Event>) {
        let n = u32::try_from(self.inventory.len()).unwrap_or(0);
        if n == 0 {
            return;
        }
        let i = self.rng.stream(Stream::Combat).below(n) as usize;
        let item = self.inventory.remove(i);
        let me = self.player_pos();
        let spot = std::iter::once(me)
            .chain(Dir::ALL.iter().map(|d| me.step(*d)))
            .find(|p| self.map.tile(*p).is_walkable() && !self.items.contains_key(p));
        if let Some(spot) = spot {
            self.items.insert(spot, item);
        }
        events.push(Event::Lost { item });
    }

    /// Throws the item in `slot` towards `at`. It flies along a straight
    /// line, stops at a wall or at the first creature, and lands; a package
    /// shatters and works on everyone within one tile.
    fn throw(&mut self, slot: usize, at: Pos, events: &mut Vec<Event>) -> bool {
        let Some(&item) = self.inventory.get(slot) else {
            return Self::refuse(events, Refusal::NoSuchItem);
        };
        let from = self.player_pos();
        if at == from || from.chebyshev(at) > THROW_RANGE || !self.visible.is_visible(at) {
            return Self::refuse(events, Refusal::OutOfRange);
        }
        let mut landing = from;
        let mut hit = None;
        for cell in from.line_to(at) {
            if !self.map.tile(cell).is_walkable() {
                break;
            }
            if let Some(id) = self.entity_at(cell) {
                hit = Some((id, cell));
                break;
            }
            landing = cell;
        }
        self.inventory.remove(slot);
        let player = self.player;
        match item {
            ItemKind::Package(package) => {
                let center = hit.map_or(landing, |(_, cell)| cell);
                events.push(Event::Shattered {
                    package,
                    at: center,
                });
                let targets: Vec<EntityId> = self
                    .entities
                    .iter()
                    .filter(|(_, e)| e.pos.chebyshev(center) <= 1 && e.is_present())
                    .map(|(id, _)| id)
                    .collect();
                // Seen breaking, before any fog it lets out.
                let seen = self.visible.is_visible(center);
                self.install(package, &targets, center, events);
                if seen && !self.identified[package.index()] {
                    self.identified[package.index()] = true;
                    events.push(Event::Identified { package });
                }
            }
            _ => {
                if let Some((id, _)) = hit {
                    // A thrown hit counts as hitting something, for a
                    // Priority Inversion.
                    self.struck = Some(id);
                    self.deal_damage(player, id, 1, events);
                }
                let spot = std::iter::once(landing)
                    .chain(Dir::ALL.iter().map(|d| landing.step(*d)))
                    .find(|p| self.map.tile(*p).is_walkable() && !self.items.contains_key(p));
                if let Some(spot) = spot {
                    self.items.insert(spot, item);
                }
                events.push(Event::Thrown {
                    item,
                    to: spot.unwrap_or(landing),
                });
            }
        }
        let thud = hit.map_or(landing, |(_, cell)| cell);
        self.make_noise(thud, NOISE_LANDING, events);
        true
    }

    /// Energy per tick: doubled by haste (a cron job), halved by slow (a
    /// cryptominer); both at once cancel out.
    fn speed_of(&self, id: EntityId) -> i32 {
        let e = &self.entities[id];
        if e.frozen > 0 {
            return 0;
        }
        let base = e.kind.stats().speed;
        match (e.haste > 0, e.slow > 0) {
            (true, false) => base * 2,
            (false, true) => base / 2,
            _ => base,
        }
    }

    /// The name players read for `item`: packages go by this run's hash,
    /// with what they do once identified.
    pub fn item_name(&self, item: ItemKind) -> String {
        match item {
            ItemKind::Package(p) => {
                let code = self.package_code(p);
                if self.identified[p.index()] {
                    format!("{code} ({})", p.name())
                } else {
                    code
                }
            }
            other => other.name().into(),
        }
    }

    /// This run's hash name for `package`, such as `pkg-7f3a`.
    pub fn package_code(&self, package: PackageKind) -> String {
        format!("pkg-{:04x}", self.package_codes[package.index()])
    }

    /// What `item` does, as far as the player knows.
    pub fn item_description(&self, item: ItemKind) -> &'static str {
        match item {
            ItemKind::Package(p) if self.identified[p.index()] => p.description(),
            other => other.description(),
        }
    }

    /// Whether the player knows what `package` does.
    pub fn is_identified(&self, package: PackageKind) -> bool {
        self.identified[package.index()]
    }

    /// Turns left on a cron job, 0 when off.
    pub fn haste_turns(&self) -> u32 {
        self.entities[self.player].haste
    }

    /// Turns left on a cryptominer, 0 when off.
    pub fn slow_turns(&self) -> u32 {
        self.entities[self.player].slow
    }

    /// Scatters a few items over the rooms of `level`, never on the start or
    /// the stairs, at most one per tile.
    fn spawn_items(&mut self, level: &Level) {
        let rng = self.rng.stream(Stream::Mapgen);
        let count = 3 + rng.below(3);
        let total: u32 = ItemKind::ALL.iter().map(|k| k.weight()).sum();
        for _ in 0..count {
            let room =
                level.rooms[rng.below(u32::try_from(level.rooms.len()).unwrap_or(1)) as usize];
            let x = room.x + rng.below(u32::try_from(room.w).unwrap_or(1)) as i32;
            let y = room.y + rng.below(u32::try_from(room.h).unwrap_or(1)) as i32;
            let pos = Pos::new(x, y);
            let mut roll = rng.below(total);
            let mut kind = ItemKind::Coffee;
            for k in ItemKind::ALL {
                if roll < k.weight() {
                    kind = k;
                    break;
                }
                roll -= k.weight();
            }
            if pos == level.start
                || pos == level.stairs
                || !level.map.tile(pos).is_walkable()
                || self.items.contains_key(&pos)
            {
                continue;
            }
            self.items.insert(pos, kind);
        }
        // A vault always holds something; never coffee, which is everywhere.
        for &spot in &level.vaults {
            let rng = self.rng.stream(Stream::Mapgen);
            let pick = 1 + rng.below(u32::try_from(ItemKind::ALL.len() - 1).unwrap_or(1));
            self.items.insert(spot, ItemKind::ALL[pick as usize]);
        }
    }

    /// Items lying on the map, by tile.
    pub fn items(&self) -> impl Iterator<Item = (Pos, ItemKind)> + '_ {
        self.items.iter().map(|(p, k)| (*p, *k))
    }

    /// What the player carries, slot 0 first.
    pub fn inventory(&self) -> &[ItemKind] {
        &self.inventory
    }

    /// Turns left on `sudo`, 0 when off.
    pub const fn sudo_turns(&self) -> u32 {
        self.sudo_turns
    }

    /// Turns left on an open log file, 0 when off.
    pub const fn log_turns(&self) -> u32 {
        self.log_turns
    }

    /// Takes the stairs down until `depth` (at most the last), as if the
    /// player had walked to each staircase. For tests and tools; a run never
    /// calls it.
    pub fn skip_to(&mut self, depth: u32) -> Vec<Event> {
        self.replayable = false;
        let mut events = Vec::new();
        while self.depth < depth.min(MAX_DEPTH) && !self.is_over() {
            let before = self.depth;
            self.descend(&mut events);
            // Staging's stairs lead out of the game, not down.
            if self.depth == before {
                break;
            }
        }
        events
    }

    fn descend(&mut self, events: &mut Vec<Event>) {
        // Staging's stairs end staging; the front end starts the run.
        if self.is_staging() {
            events.push(Event::LeftStaging);
            return;
        }
        // The last depth has no stairs, only the Root Cause; this is for
        // hand-made maps.
        if self.depth >= MAX_DEPTH {
            self.outcome = Some(Outcome::Won);
            events.push(Event::Won);
            return;
        }
        let layer = Layer::at_depth(self.depth + 1);
        let level = mapgen::generate_layer(self.rng.stream(Stream::Mapgen), layer);
        let player = self.player;
        self.entities.retain(|id, _| id == player);
        self.explored = Visibility::empty(level.map.width(), level.map.height());
        self.map = level.map.clone();
        self.fields = Fields::new(self.map.width(), self.map.height());
        self.kindling.clear();
        self.doors = level
            .doors
            .iter()
            .map(|&(p, kind)| (p, Door::new(kind)))
            .collect();
        self.arrived = self.turn + 1;
        self.locks.clone_from(&level.locks);
        self.last_killed = None;
        self.firewalls.clear();
        self.shirt_ready = true;
        self.trail.clear();
        self.entities[player].pos = level.start;
        self.depth += 1;
        self.items.clear();
        self.spawn_bugs(&level);
        self.spawn_items(&level);
        self.put_some_to_sleep();
        self.update_sight();
        self.record(FrameKind::Descended);
        if self.severity.heals_on_descend() {
            self.heal(DESCEND_HEAL);
        }
        events.push(Event::Descended { depth: self.depth });
        self.wear_shirt(events);
        for (_, e) in self.out_of_depth() {
            events.push(Event::OutOfDepth {
                kind: e.kind,
                at: e.pos,
            });
        }
    }

    /// Gives every actor energy and lets the bugs spend theirs, until the
    /// player can act again or dies.
    fn run_bugs(&mut self, events: &mut Vec<Event>) {
        while !self.is_over() && self.entities[self.player].energy < ACTION_COST {
            // Slot order is stable for a given history, so this stays
            // deterministic without sorting.
            let ids: Vec<EntityId> = self.entities.keys().collect();
            for &id in &ids {
                let speed = self.speed_of(id);
                self.entities[id].energy += speed;
            }
            for id in ids {
                if id == self.player {
                    continue;
                }
                while !self.is_over()
                    && self
                        .entities
                        .get(id)
                        .is_some_and(|e| e.energy >= ACTION_COST)
                {
                    self.bug_acts(id, events);
                    self.reroll_flaky(id);
                    if let Some(e) = self.entities.get_mut(id) {
                        e.energy -= ACTION_COST;
                    }
                }
            }
        }
    }

    fn bug_acts(&mut self, id: EntityId, events: &mut Vec<Event>) {
        let Some(intent) = self.intent(id) else {
            return;
        };
        if matches!(self.entities[id].ai, Ai::Boss { .. }) {
            self.boss_acts(id, intent, events);
            return;
        }
        // A Timeout's countdown runs once a turn while it is awake.
        if intent.kind != IntentKind::Sleep
            && !self.once.contains(&id)
            && let Ai::Countdown { left } = &mut self.entities[id].ai
        {
            *left = left.saturating_sub(1);
            self.once.push(id);
        }
        // A Merge Conflict copies each step once.
        if intent.kind == IntentKind::Step && matches!(self.entities[id].ai, Ai::Mirror) {
            self.once.push(id);
        }
        let target = intent.target;
        match intent.kind {
            IntentKind::Attack => {
                if let Some(victim) = self.entity_at(target) {
                    self.attack(id, victim, events);
                }
                // A Fork Bomb's fuse burns while it fights, too.
                if let Some(&Entity {
                    ai: Ai::Fork { fuse, .. },
                    ..
                }) = self.entities.get(id)
                    && self.fork_bombs() < MAX_FORK_BOMBS
                {
                    self.fork(id, fuse, events);
                }
            }
            IntentKind::Step => {
                if self.entity_at(target).is_some() || !self.map.tile(target).is_walkable() {
                    return;
                }
                let kind = self.entities[id].kind;
                let wading = self.fields.is_flooded(target)
                    || (self.map.tile(target) == Tile::Tangle && kind != Kind::SpaghettiCode);
                let e = &mut self.entities[id];
                let from = e.pos;
                e.pos = target;
                if wading {
                    e.energy -= ACTION_COST;
                }
                if let Ai::Loop { cycle, at } = &mut e.ai {
                    *at = (*at + 1) % cycle.len();
                }
                // A Daemon that reached the noise has nothing left to follow.
                if e.heard == Some(target) && kind == Kind::Daemon {
                    e.heard = None;
                }
                events.push(Event::Moved {
                    entity: id,
                    from,
                    to: target,
                });
                if kind == Kind::BitRot {
                    self.rot_around(target, events);
                }
                if kind == Kind::SpaghettiCode && self.map.tile(from) == Tile::Floor {
                    self.map.set(from, Tile::Tangle);
                    events.push(Event::Tangled { at: from });
                }
            }
            IntentKind::Blink => {
                let free = self.is_free(target);
                let e = &mut self.entities[id];
                e.ai = Ai::Blink {
                    charge: 0,
                    target: None,
                };
                if free {
                    let from = e.pos;
                    e.pos = target;
                    events.push(Event::Blinked {
                        entity: id,
                        from,
                        to: target,
                    });
                }
            }
            IntentKind::Idle => {
                // A Daemon with nowhere to go forgets the noise.
                if let Some(e) = self.entities.get_mut(id)
                    && e.kind == Kind::Daemon
                {
                    e.heard = None;
                }
            }
            IntentKind::Sleep
            | IntentKind::Frozen
            | IntentKind::Absent
            | IntentKind::Deadlocked => {}
            IntentKind::Burst => self.burst(id, events),
            // Like a Timeout's, the fuse burns once a turn, and a fuse that
            // burned down this turn waits, so the panic always shows first.
            IntentKind::Panic { actions_left } => {
                if self.once.contains(&id) {
                } else if actions_left <= 1 {
                    self.panic(id, events);
                } else if let Some(Entity {
                    ai: Ai::Panic { left, .. },
                    ..
                }) = self.entities.get_mut(id)
                {
                    *left = Some(actions_left - 1);
                    self.once.push(id);
                }
            }
            IntentKind::Poison => self.poison(id, target, events),
            // Only the Root Cause has these, and it acts on its own.
            IntentKind::Summon | IntentKind::Exposed { .. } => {}
            IntentKind::Collect => self.collect(id, target, events),
            IntentKind::Fork { actions_left } => self.fork(id, actions_left, events),
            IntentKind::Rise { actions_left } => self.rise(id, actions_left, events),
            IntentKind::Charge { actions_left } => {
                let target = if actions_left <= 1 {
                    self.pick_blink(id)
                } else {
                    None
                };
                if let Ai::Blink { charge, target: t } = &mut self.entities[id].ai {
                    *charge = charge.saturating_add(1);
                    *t = target;
                }
            }
            IntentKind::Grow => {
                if self.entity_at(target).is_none() && self.map.tile(target).is_walkable() {
                    self.entities.insert(Entity::new(
                        Kind::LeakedBlock,
                        target,
                        Ai::Block { owner: id },
                    ));
                    events.push(Event::Leaked {
                        entity: id,
                        at: target,
                    });
                }
                self.plan_leak(id);
            }
        }
    }

    /// Where the NullPointer `id` blinks: next to the player if it sees them,
    /// else a free tile it sees within [`BLINK_RADIUS`]. `None` if no tile is
    /// free.
    /// A Timeout goes off: everything within reach takes the blast, and the
    /// countdown starts again.
    fn burst(&mut self, id: EntityId, events: &mut Vec<Event>) {
        let at = self.entities[id].pos;
        events.push(Event::Burst { entity: id, at });
        let hit: Vec<EntityId> = self
            .entities
            .iter()
            .filter(|(other, e)| {
                *other != id && e.is_present() && e.pos.chebyshev(at) <= TIMEOUT_REACH
            })
            .map(|(other, _)| other)
            .collect();
        // Shared damage (a Load Balancer in reach) can kill the Timeout
        // mid-blast; the blast goes on.
        let kind = self.entities[id].kind;
        for victim in hit {
            if self.is_over() {
                break;
            }
            if self.entities.contains_key(victim) {
                self.strike(id, kind, victim, TIMEOUT_DAMAGE, events);
            }
        }
        if let Some(Entity {
            ai: Ai::Countdown { left },
            ..
        }) = self.entities.get_mut(id)
        {
            *left = TIMEOUT_FUSE;
        }
    }

    /// A Kernel Panic panics: everything it sees takes a hit, once.
    fn panic(&mut self, id: EntityId, events: &mut Vec<Event>) {
        let at = self.entities[id].pos;
        if let Ai::Panic { left, spent } = &mut self.entities[id].ai {
            *left = None;
            *spent = true;
        }
        events.push(Event::Panicked { entity: id, at });
        // What it sees, as the player would see from there: fog blocks sight,
        // and thick fog hides what stands in it.
        let fields = &self.fields;
        let mut sight =
            fov::compute_with(&self.map, at, fov::FOV_RADIUS, |p| fields.blocks_sight(p));
        for p in self.fields.foggy() {
            if p != at {
                sight.hide(p);
            }
        }
        let kind = self.entities[id].kind;
        let hit: Vec<EntityId> = self
            .entities
            .iter()
            .filter(|(other, e)| *other != id && e.is_present() && sight.is_visible(e.pos))
            .map(|(other, _)| other)
            .collect();
        for victim in hit {
            if self.is_over() {
                break;
            }
            if self.entities.contains_key(victim) {
                self.strike(id, kind, victim, PANIC_DAMAGE, events);
            }
        }
    }

    /// A Cache Poisoning turns the item on `at` back into an unknown
    /// package: a kind the player hasn't identified, or, if they know them
    /// all, a malicious one.
    fn poison(&mut self, id: EntityId, at: Pos, events: &mut Vec<Event>) {
        if !self.poisonable(at) {
            return;
        }
        let unknown: Vec<PackageKind> = PackageKind::ALL
            .iter()
            .copied()
            .filter(|p| !self.is_identified(*p))
            .collect();
        let pool: Vec<PackageKind> = if unknown.is_empty() {
            PackageKind::ALL
                .iter()
                .copied()
                .filter(|p| p.is_malicious())
                .collect()
        } else {
            unknown
        };
        let n = u32::try_from(pool.len()).unwrap_or(1);
        let pick = pool[self.rng.stream(Stream::Ai).below(n) as usize];
        self.items.insert(at, ItemKind::Package(pick));
        events.push(Event::Poisoned { entity: id, at });
    }

    /// Brings back, near `at`, a `kind` the player killed, awake and a turn
    /// behind. Nothing comes back if there is no room.
    fn regress(&mut self, kind: Kind, at: Pos, events: &mut Vec<Event>) {
        let spot = if self.is_free(at) {
            Some(at)
        } else {
            self.fork_spot(at)
        };
        let Some(spot) = spot else {
            return;
        };
        let Some(ai) = fresh_ai(kind, self.rng.stream(Stream::Ai)) else {
            return;
        };
        if kind == Kind::ForkBomb && self.fork_bombs() >= MAX_FORK_BOMBS {
            return;
        }
        let mut back = Entity::new(kind, spot, ai);
        back.energy = -ACTION_COST;
        let id = self.entities.insert(back);
        self.plan_leak(id);
        events.push(Event::Regressed {
            entity: id,
            kind,
            at: spot,
        });
    }

    /// Wakes every sleeping Thundering Herd on this depth.
    fn stampede(&mut self, events: &mut Vec<Event>) {
        for (id, e) in &mut self.entities {
            if e.kind == Kind::ThunderingHerd && e.asleep {
                e.asleep = false;
                events.push(Event::Woke {
                    entity: id,
                    kind: e.kind,
                });
            }
        }
    }

    /// A Garbage Collector eats what lies on `at`.
    fn collect(&mut self, id: EntityId, at: Pos, events: &mut Vec<Event>) {
        if self.items.remove(&at).is_none() {
            let Some(eaten) = self
                .entities
                .iter()
                .find(|(_, e)| e.pos == at && (e.kind == Kind::LeakedBlock || e.is_defunct()))
                .map(|(other, _)| other)
            else {
                return;
            };
            self.entities.remove(eaten);
        }
        events.push(Event::Collected { entity: id, at });
    }

    /// Walls next to `at` may rot into legacy floor, never the map's edge.
    fn rot_around(&mut self, at: Pos, events: &mut Vec<Event>) {
        let (w, h) = (self.map.width(), self.map.height());
        for dir in [Dir::N, Dir::E, Dir::S, Dir::W] {
            let p = at.step(dir);
            let inside = p.x > 0 && p.y > 0 && p.x < w - 1 && p.y < h - 1;
            if inside
                && self.map.tile(p) == Tile::Wall
                && self.rng.stream(Stream::Ai).chance(ROT_CHANCE, 3)
            {
                self.map.set(p, Tile::Legacy);
                events.push(Event::Rotted { at: p });
            }
        }
    }

    /// Where a Fork Bomb at `at` would put its copy: the first free tile
    /// around it, clockwise from north.
    fn fork_spot(&self, at: Pos) -> Option<Pos> {
        Dir::ALL
            .iter()
            .map(|d| at.step(*d))
            .find(|p| self.is_free(*p))
    }

    /// How many Fork Bombs are on this depth.
    fn fork_bombs(&self) -> usize {
        self.entities
            .values()
            .filter(|e| e.kind == Kind::ForkBomb)
            .count()
    }

    /// One action of a Fork Bomb's fuse. With one action left it picks the
    /// tile for its copy, so the copy appears where it was shown; at the end
    /// it copies itself there if the tile is still free.
    fn fork(&mut self, id: EntityId, left: u8, events: &mut Vec<Event>) {
        let pos = self.entities[id].pos;
        let next = left.saturating_sub(1);
        if next > 0 {
            let spot = (next == 1).then(|| self.fork_spot(pos)).flatten();
            self.entities[id].ai = Ai::Fork { fuse: next, spot };
            return;
        }
        let spot = match self.entities[id].ai {
            Ai::Fork { spot, .. } => spot,
            _ => None,
        };
        self.entities[id].ai = Ai::Fork {
            fuse: FORK_FUSE,
            spot: None,
        };
        let Some(spot) = spot.filter(|p| self.is_free(*p)) else {
            return;
        };
        if self.fork_bombs() >= MAX_FORK_BOMBS {
            return;
        }
        let mut copy = Entity::new(
            Kind::ForkBomb,
            spot,
            Ai::Fork {
                fuse: FORK_FUSE,
                spot: None,
            },
        );
        // The copy waits a turn, so it never acts in the turn it appears.
        copy.energy = -ACTION_COST;
        self.entities.insert(copy);
        events.push(Event::Forked {
            entity: id,
            at: spot,
        });
    }

    /// One action of a defunct Zombie Process; at the end it gets up, unless
    /// someone is standing on it.
    fn rise(&mut self, id: EntityId, left: u8, events: &mut Vec<Event>) {
        let next = left.saturating_sub(1);
        let pos = self.entities[id].pos;
        if next > 0 || self.entity_at(pos).is_some() {
            self.entities[id].ai = Ai::Zombie {
                defunct: Some(next.max(1)),
            };
            return;
        }
        let e = &mut self.entities[id];
        e.ai = Ai::Zombie { defunct: None };
        e.hp = e.kind.stats().max_hp;
        events.push(Event::Rose { entity: id });
    }

    /// Reaps every defunct Zombie Process within one tile, for good.
    fn reap(&mut self, events: &mut Vec<Event>) -> bool {
        let me = self.player_pos();
        let before = self.entities.len();
        self.entities
            .retain(|_, e| !(e.is_defunct() && e.pos.chebyshev(me) <= 1));
        let count = u32::try_from(before - self.entities.len()).unwrap_or(u32::MAX);
        if count == 0 {
            return Self::refuse(events, Refusal::NothingToReap);
        }
        events.push(Event::Reaped { count });
        true
    }

    /// After each of its actions, a Flaky Test is there or not, at random.
    /// It can't come back onto a tile someone else is standing on.
    fn reroll_flaky(&mut self, id: EntityId) {
        let Some(e) = self.entities.get(id) else {
            return;
        };
        if e.asleep || !matches!(e.ai, Ai::Flaky { .. }) {
            return;
        }
        let pos = e.pos;
        let coin = self.rng.stream(Stream::Ai).chance(1, 2);
        let blocked = self.entity_at(pos).is_some_and(|other| other != id);
        self.entities[id].ai = Ai::Flaky {
            here: coin && !blocked,
        };
    }

    /// Some bugs start each depth asleep.
    fn put_some_to_sleep(&mut self) {
        let player = self.player;
        let ids: Vec<EntityId> = self
            .entities
            .iter()
            .filter(|(id, e)| *id != player && e.kind != Kind::LeakedBlock)
            .map(|(id, _)| id)
            .collect();
        for id in ids {
            let dozes = self.rng.stream(Stream::Mapgen).chance(SLEEP_CHANCE, 2);
            let e = &mut self.entities[id];
            // A herd always starts asleep, together.
            e.asleep = dozes || e.kind == Kind::ThunderingHerd;
        }
    }

    /// A noise at `at` carries `loudness` steps around walls. Sleeping bugs
    /// in earshot wake; awake NullPointers that can't see the player hunt it.
    fn make_noise(&mut self, at: Pos, loudness: i32, events: &mut Vec<Event>) {
        // Walking distance is never shorter than straight-line distance, so
        // skip the search when nobody is even that close.
        let player = self.player;
        if !self
            .entities
            .iter()
            .any(|(id, e)| id != player && e.pos.chebyshev(at) <= loudness)
        {
            return;
        }
        let map = &self.map;
        let reach = DijkstraMap::compute(map, &[(at, 0)], |p| map.tile(p).is_walkable());
        let heard: Vec<EntityId> = self
            .entities
            .iter()
            .filter(|(id, e)| {
                *id != player && e.kind != Kind::LeakedBlock && reach.get(e.pos) <= loudness
            })
            .map(|(id, _)| id)
            .collect();
        let mut herd = false;
        for id in heard {
            let sees_player = self.visible.is_visible(self.entities[id].pos);
            let e = &mut self.entities[id];
            // A Daemon follows every noise, even one it can see the cause of.
            if matches!(e.ai, Ai::Lurk) {
                e.heard = Some(at);
            }
            if e.asleep {
                e.asleep = false;
                herd |= e.kind == Kind::ThunderingHerd;
                events.push(Event::Woke {
                    entity: id,
                    kind: e.kind,
                });
            } else if !sees_player && matches!(e.ai, Ai::Blink { .. }) {
                e.heard = Some(at);
            }
        }
        if herd {
            self.stampede(events);
        }
    }

    fn pick_blink(&mut self, id: EntityId) -> Option<Pos> {
        let from = self.entities[id].pos;
        let player = self.player_pos();
        // Sight is symmetric, so the player seeing it means it sees the player.
        let candidates: Vec<Pos> = if self.visible.is_visible(from) {
            self.entities[id].heard = None;
            crate::geom::Dir::ALL
                .iter()
                .map(|d| player.step(*d))
                .filter(|p| self.is_free(*p))
                .collect()
        } else {
            let reach: Vec<Pos> = fov::compute(&self.map, from, BLINK_RADIUS)
                .iter()
                .filter(|p| *p != from && self.is_free(*p))
                .collect();
            match self.entities[id].heard {
                // Hunting a noise: only the tiles closest to it will do.
                Some(noise) => {
                    let best = reach.iter().map(|p| p.chebyshev(noise)).min();
                    if best.is_none_or(|d| d >= from.chebyshev(noise)) {
                        // Nowhere closer: it has lost the trail.
                        self.entities[id].heard = None;
                    }
                    reach
                        .into_iter()
                        .filter(|p| Some(p.chebyshev(noise)) == best)
                        .collect()
                }
                None => reach,
            }
        };
        let n = u32::try_from(candidates.len()).ok().filter(|n| *n > 0)?;
        let i = self.rng.stream(Stream::Ai).below(n) as usize;
        candidates.get(i).copied()
    }

    /// Chooses the tile the Memory Leak `id` fills next: a free tile beside
    /// it or one of its blocks, closest to the player. Does nothing for other
    /// kinds.
    fn plan_leak(&mut self, id: EntityId) {
        if !matches!(self.entities[id].ai, Ai::Leak { .. }) {
            return;
        }
        let body: Vec<Pos> = self
            .entities
            .iter()
            .filter(|(bid, e)| *bid == id || matches!(e.ai, Ai::Block { owner } if owner == id))
            .map(|(_, e)| e.pos)
            .collect();
        let next = if body.len() > MAX_LEAK_BLOCKS {
            None
        } else {
            let field = self.player_field();
            let mut best: Vec<Pos> = Vec::new();
            for cell in &body {
                for d in [Dir::N, Dir::E, Dir::S, Dir::W] {
                    let p = cell.step(d);
                    if !self.is_free(p) || best.contains(&p) {
                        continue;
                    }
                    // Closest on foot, so it grows along corridors rather
                    // than at a wall that happens to face the player.
                    let d = field.get(p);
                    match best.first().map(|b| field.get(*b)) {
                        Some(b) if d > b => {}
                        Some(b) if d < b => best = vec![p],
                        _ => best.push(p),
                    }
                }
            }
            let n = u32::try_from(best.len()).unwrap_or(0);
            (n > 0).then(|| best[self.rng.stream(Stream::Ai).below(n) as usize])
        };
        if let Ai::Leak { next: n } = &mut self.entities[id].ai {
            *n = next;
        }
    }

    /// Walking distance to the player from every cell, ignoring who stands
    /// where.
    fn player_field(&self) -> DijkstraMap {
        DijkstraMap::compute(&self.map, &[(self.player_pos(), 0)], |p| {
            self.map.tile(p).is_walkable()
        })
    }

    fn is_free(&self, pos: Pos) -> bool {
        self.map.tile(pos).is_walkable() && self.entity_at(pos).is_none()
    }

    /// `attacker` hits `target` for a roll of its damage range.
    fn attack(&mut self, attacker: EntityId, target: EntityId, events: &mut Vec<Event>) {
        let stats = self.entities[attacker].kind.stats();
        let mut damage = self
            .rng
            .stream(Stream::Combat)
            .range_inclusive(stats.attack_min, stats.attack_max);
        if attacker == self.player && self.tool == Some(ItemKind::MechanicalKeyboard) {
            damage += 1;
        }
        if attacker == self.player && self.sudo_turns > 0 {
            damage *= 2;
        }
        let at = self.entities[target].pos;
        let from = self.entities[attacker].pos;
        let attacker_kind = self.entities[attacker].kind;
        if attacker == self.player && self.fix(target, events) {
            self.make_noise(at, NOISE_FIGHT, events);
            return;
        }
        // Every melee blow on a Stack Overflow stacks a frame, the one that
        // kills it too; read them before the blow can remove it.
        let mut blows = vec![(self.stack_frame(target), 1)];
        self.deal_damage(attacker, target, damage, events);
        // Retry: the armed blow lands a second time, on a target still
        // standing, and stacks a second frame.
        if attacker == self.player
            && std::mem::take(&mut self.retry)
            && !self.is_over()
            && self
                .entities
                .get(target)
                .is_some_and(|e| e.is_present() && e.hp > 0)
        {
            self.deal_damage(attacker, target, damage, events);
            blows[0].1 = 2;
        }
        // A Buffer Overflow's blow, or the player's with a laptop, carries on
        // to the tile behind.
        let carries = attacker_kind == Kind::BufferOverflow
            || (attacker == self.player && self.tool == Some(ItemKind::Laptop));
        if carries && !self.is_over() {
            let behind = Pos::new(
                at.x + (at.x - from.x).signum(),
                at.y + (at.y - from.y).signum(),
            );
            if let Some(next) = self.entity_at(behind) {
                blows.push((self.stack_frame(next), 1));
                self.deal_damage(attacker, next, damage, events);
            }
        }
        for (blow, hits) in blows {
            let Some((id, pos, mut frames)) = blow else {
                continue;
            };
            for _ in 0..hits {
                frames += 1;
                let full = frames >= OVERFLOW_FRAMES;
                if full {
                    frames = 0;
                }
                if let Some(Entity {
                    ai: Ai::Stack { frames: now },
                    ..
                }) = self.entities.get_mut(id)
                {
                    *now = frames;
                }
                if full && !self.is_over() {
                    self.overflow(id, pos, events);
                }
            }
        }
        self.make_noise(at, NOISE_FIGHT, events);
    }

    /// A Stack Overflow's id, tile and frames, if `id` is one.
    fn stack_frame(&self, id: EntityId) -> Option<(EntityId, Pos, u8)> {
        match self.entities.get(id) {
            Some(Entity {
                ai: Ai::Stack { frames },
                pos,
                ..
            }) => Some((id, *pos, *frames)),
            _ => None,
        }
    }

    /// A Stack Overflow at `at` overflows: everything next to it takes a
    /// hit, even when the blow that overflowed it also killed it.
    fn overflow(&mut self, id: EntityId, at: Pos, events: &mut Vec<Event>) {
        events.push(Event::Overflowed { entity: id, at });
        let hit: Vec<EntityId> = self
            .entities
            .iter()
            .filter(|(other, e)| *other != id && e.is_present() && e.pos.chebyshev(at) == 1)
            .map(|(other, _)| other)
            .collect();
        for victim in hit {
            if self.is_over() {
                break;
            }
            if self.entities.contains_key(victim) {
                self.strike(id, Kind::StackOverflow, victim, OVERFLOW_DAMAGE, events);
            }
        }
    }

    /// `target` loses `damage` hit points, credited to `attacker`.
    fn deal_damage(
        &mut self,
        attacker: EntityId,
        target: EntityId,
        damage: i32,
        events: &mut Vec<Event>,
    ) {
        let attacker_kind = self.entities[attacker].kind;
        self.strike(attacker, attacker_kind, target, damage, events);
    }

    /// Like [`Self::deal_damage`], with the attacker's kind given, so a
    /// blast goes on after shared damage has killed its source. What the
    /// event reports is what the target takes: nothing, for Legacy Code.
    fn strike(
        &mut self,
        attacker: EntityId,
        attacker_kind: Kind,
        target: EntityId,
        damage: i32,
        events: &mut Vec<Event>,
    ) {
        let target_kind = self.entities[target].kind;
        let damage = if target_kind.is_unkillable() {
            0
        } else if target == self.player && self.wear == Some(ItemKind::Hoodie) {
            (damage - 1).max(0)
        } else {
            damage
        };
        events.push(Event::Attacked {
            attacker,
            attacker_kind,
            target,
            target_kind,
            damage,
            at: self.entities[target].pos,
        });
        self.harm(
            target,
            damage,
            Cause::Bug(attacker_kind),
            attacker == self.player,
            events,
        );
    }

    /// Takes `damage` from `target`, and handles its death. A Load
    /// Balancer passes an even share on to each bug near it first.
    fn harm(
        &mut self,
        target: EntityId,
        damage: i32,
        cause: Cause,
        by_player: bool,
        events: &mut Vec<Event>,
    ) {
        let t = &self.entities[target];
        if t.kind != Kind::LoadBalancer || damage <= 0 {
            self.hurt(target, damage, cause, by_player, events);
            return;
        }
        let at = t.pos;
        let player = self.player;
        let near: Vec<EntityId> = self
            .entities
            .iter()
            .filter(|(id, e)| {
                *id != target
                    && *id != player
                    && e.is_present()
                    && e.kind != Kind::LeakedBlock
                    && !e.kind.is_unkillable()
                    && e.pos.chebyshev(at) <= BALANCE_REACH
            })
            .map(|(id, _)| id)
            .collect();
        let others = i32::try_from(near.len()).unwrap_or(i32::MAX);
        let share = damage / (others + 1);
        let mut kept = damage;
        if share > 0 {
            for to in near {
                if self.is_over() || !self.entities.contains_key(to) {
                    continue;
                }
                kept -= share;
                events.push(Event::Shared {
                    entity: target,
                    to,
                    damage: share,
                });
                self.hurt(to, share, cause, by_player, events);
            }
        }
        if self.entities.contains_key(target) {
            self.hurt(target, kept, cause, by_player, events);
        }
    }

    /// Takes `damage` from `target` as it is, and handles its death.
    fn hurt(
        &mut self,
        target: EntityId,
        damage: i32,
        cause: Cause,
        by_player: bool,
        events: &mut Vec<Event>,
    ) {
        let target_kind = self.entities[target].kind;
        let damage = if target_kind.is_unkillable() {
            0
        } else {
            damage
        };
        let t = &mut self.entities[target];
        t.hp -= damage;
        let dead = t.hp <= 0;
        if !dead && t.asleep {
            t.asleep = false;
            events.push(Event::Woke {
                entity: target,
                kind: target_kind,
            });
        }
        // The first time it drops below half, a Kernel Panic starts to panic.
        if let Ai::Panic {
            left: left @ None,
            spent: false,
        } = &mut t.ai
            && !dead
            && t.hp * 2 < target_kind.stats().max_hp
        {
            *left = Some(PANIC_FUSE);
        }
        if target_kind == Kind::ThunderingHerd {
            self.stampede(events);
        }
        if target == self.player {
            self.record(FrameKind::Hurt { by: cause, damage });
        }
        if !dead {
            return;
        }
        let at = self.entities[target].pos;
        events.push(Event::Died {
            entity: target,
            kind: target_kind,
            killer: cause,
            at,
        });
        if target == self.player {
            self.outcome = Some(Outcome::Died { killer: cause });
            return;
        }
        if by_player && target_kind != Kind::LeakedBlock {
            self.record(FrameKind::Killed { kind: target_kind });
        }
        if target_kind == Kind::Regression
            && let Some((kind, was)) = self.last_killed.take()
        {
            self.entities.remove(target);
            self.regress(kind, was, events);
            return;
        }
        // What a Regression can bring back: anything that needs no room or
        // partner to be placed, and isn't itself a Regression.
        if by_player && regresses(target_kind) {
            self.last_killed = Some((target_kind, at));
        }
        if target_kind == Kind::ZombieProcess {
            // Not gone: defunct, until it rises or the player reaps it.
            let e = &mut self.entities[target];
            e.hp = 0;
            e.asleep = false;
            e.ai = Ai::Zombie {
                defunct: Some(ZOMBIE_RISE),
            };
            events.push(Event::Defunct { entity: target });
            return;
        }
        let pair = match self.entities[target].ai {
            Ai::Pair { partner } => Some(partner),
            _ => None,
        };
        self.entities.remove(target);
        if target_kind == Kind::RaceCondition
            && let Some(survivor) = pair.and_then(|p| self.entities.get_mut(p))
        {
            // The race is lost: the twin runs twice as fast for good.
            survivor.haste = u32::MAX;
            survivor.asleep = false;
            events.push(Event::Sped {
                entity: pair.unwrap_or(target),
                kind: target_kind,
            });
        }
        if target_kind == Kind::MemoryLeak {
            let before = self.entities.len();
            self.entities
                .retain(|_, e| !matches!(e.ai, Ai::Block { owner } if owner == target));
            let blocks = u32::try_from(before - self.entities.len()).unwrap_or(u32::MAX);
            events.push(Event::Freed { blocks });
        }
    }

    /// The end of a turn for the environment: conveyors carry whoever stands
    /// on them, Kernel space hurts whoever lacks root, fire burns whoever
    /// stands in it, the fields spread and fade, then this turn's fire
    /// catches.
    fn environment_turn(&mut self, events: &mut Vec<Event>) {
        self.convey(events);
        self.deny(events);
        if self.is_over() {
            return;
        }
        self.answer_doors(events);
        let burning: Vec<EntityId> = self
            .entities
            .iter()
            .filter(|(_, e)| self.fields.is_burning(e.pos) && e.is_present())
            .map(|(id, _)| id)
            .collect();
        for id in burning {
            if self.is_over() {
                break;
            }
            // A Memory Leak burning to death takes its blocks with it.
            let Some(kind) = self.entities.get(id).map(|e| e.kind) else {
                continue;
            };
            events.push(Event::Burned {
                entity: id,
                kind,
                damage: if kind.is_unkillable() { 0 } else { FIRE_DAMAGE },
            });
            self.harm(id, FIRE_DAMAGE, Cause::Fire, false, events);
        }
        if !self.is_over() {
            // After the fire, so a transaction whose last bug just burned
            // commits this turn.
            self.answer_locks(events);
        }
        self.fields
            .tick(&self.map, self.rng.stream(Stream::Environment));
        for (p, (under, left)) in std::mem::take(&mut self.firewalls) {
            if left <= 1 {
                self.map.set(p, under);
                events.push(Event::FirewallDown { at: p });
            } else {
                self.firewalls.insert(p, (under, left - 1));
            }
        }
        for (p, turns) in std::mem::take(&mut self.kindling) {
            self.fields.ignite(p, turns);
        }
    }

    /// Moves everyone on a conveyor one tile along it, if that tile is free.
    /// The one in front moves first, so a queue moves together. Leaked
    /// blocks stay put, and so does an Infinite Loop, which never leaves its
    /// loop. A Memory Leak or Fork Bomb that rides picks its next tile again
    /// from where it lands, so what it shows stays next to it.
    fn convey(&mut self, events: &mut Vec<Event>) {
        let mut riders: Vec<(i32, EntityId, Pos, Dir)> = self
            .entities
            .iter()
            .filter(|(_, e)| e.is_present() && !matches!(e.ai, Ai::Block { .. } | Ai::Loop { .. }))
            .filter_map(|(id, e)| {
                let dir = self.map.tile(e.pos).conveys()?;
                let ahead = e.pos.x * dir.delta().0;
                Some((-ahead, id, e.pos, dir))
            })
            .collect();
        riders.sort_by_key(|r| (r.0, r.2.y, r.2.x));
        for (_, id, from, dir) in riders {
            let to = from.step(dir);
            if self.map.tile(to).is_walkable() && self.entity_at(to).is_none() {
                self.entities[id].pos = to;
                events.push(Event::Conveyed {
                    entity: id,
                    from,
                    to,
                });
                match self.entities[id].ai {
                    Ai::Leak { next: Some(_) } => self.plan_leak(id),
                    Ai::Fork {
                        fuse,
                        spot: Some(_),
                    } => {
                        let spot = self.fork_spot(to);
                        self.entities[id].ai = Ai::Fork { fuse, spot };
                    }
                    _ => {}
                }
            }
        }
    }

    /// Rate-limited doors count the turns someone stands in them and shut
    /// for a while once the doorway is clear; timeout doors shut for good
    /// once the depth's time is up. Nobody is ever shut in a doorway.
    /// Transaction locks are answered after the fire, in `answer_locks`.
    fn answer_doors(&mut self, events: &mut Vec<Event>) {
        // Turns on this depth, counting the one ending now.
        let elapsed = (self.turn + 1).saturating_sub(self.arrived);
        let timing_out = self
            .doors
            .values()
            .any(|d| d.kind == DoorKind::Timeout && !d.is_shut());
        if timing_out && TIMEOUT_TURNS.checked_sub(elapsed) == Some(TIMEOUT_WARNING) {
            events.push(Event::TimeoutSoon {
                turns: TIMEOUT_WARNING,
            });
        }
        let at: Vec<Pos> = self.doors.keys().copied().collect();
        for p in at {
            let occupied = self.entity_at(p).is_some();
            // A timeout door that would cut the player off from the stairs
            // stays open: the depth's time is up, but never a dead end.
            let strands = elapsed >= TIMEOUT_TURNS
                && self
                    .doors
                    .get(&p)
                    .is_some_and(|d| d.kind == DoorKind::Timeout && !d.is_shut())
                && self.strands_player(p);
            let Some(door) = self.doors.get_mut(&p) else {
                continue;
            };
            match door.kind {
                DoorKind::RateLimit if door.is_shut() => {
                    door.shut_for -= 1;
                    if door.shut_for == 0 {
                        self.map.set(p, Tile::Door);
                        events.push(Event::DoorOpened {
                            at: p,
                            kind: DoorKind::RateLimit,
                        });
                    }
                }
                DoorKind::RateLimit if occupied => {
                    door.requests = door.requests.saturating_add(1);
                }
                DoorKind::RateLimit if door.requests >= RATE_LIMIT => {
                    door.requests = 0;
                    door.shut_for = RATE_COOLDOWN;
                    self.map.set(p, Tile::ShutDoor);
                    events.push(Event::DoorShut {
                        at: p,
                        kind: DoorKind::RateLimit,
                    });
                }
                DoorKind::Timeout
                    if !door.is_shut() && !occupied && !strands && elapsed >= TIMEOUT_TURNS =>
                {
                    door.shut_for = u8::MAX;
                    self.map.set(p, Tile::ShutDoor);
                    events.push(Event::DoorShut {
                        at: p,
                        kind: DoorKind::Timeout,
                    });
                }
                _ => {}
            }
        }
    }

    /// Locks a transaction room's doors while the player is inside with
    /// bugs, and opens them once none is left. Nobody is shut in a doorway.
    fn answer_locks(&mut self, events: &mut Vec<Event>) {
        // A transaction holds while the player is in its room with bugs.
        let me = self.player_pos();
        let player = self.player;
        let holding: Vec<Rect> = self
            .locks
            .iter()
            .copied()
            .filter(|r| r.contains(me))
            .filter(|r| {
                self.entities.iter().any(|(id, e)| {
                    id != player
                        && e.is_present()
                        && e.kind != Kind::LeakedBlock
                        && !e.kind.is_unkillable()
                        && r.contains(e.pos)
                })
            })
            .collect();
        let at: Vec<Pos> = self.doors.keys().copied().collect();
        for p in at {
            let held = holding.iter().any(|r| r.grown().contains(p));
            let occupied = self.entity_at(p).is_some();
            let Some(door) = self.doors.get_mut(&p) else {
                continue;
            };
            match door.kind {
                DoorKind::Lock if held && !door.is_shut() && !occupied => {
                    door.shut_for = u8::MAX;
                    self.map.set(p, Tile::ShutDoor);
                    events.push(Event::DoorShut {
                        at: p,
                        kind: DoorKind::Lock,
                    });
                }
                DoorKind::Lock if !held && door.is_shut() => {
                    door.shut_for = 0;
                    self.map.set(p, Tile::Door);
                    events.push(Event::DoorOpened {
                        at: p,
                        kind: DoorKind::Lock,
                    });
                }
                _ => {}
            }
        }
    }

    /// Whether shutting `door` would leave the player no way to the stairs.
    fn strands_player(&self, door: Pos) -> bool {
        let map = &self.map;
        let reach = DijkstraMap::compute(map, &[(self.player_pos(), 0)], |q| {
            q != door && map.tile(q).is_walkable()
        });
        let (w, h) = (map.width(), map.height());
        let stairs = (0..h)
            .flat_map(|y| (0..w).map(move |x| Pos::new(x, y)))
            .find(|q| map.tile(*q) == Tile::StairsDown);
        stairs.is_some_and(|q| reach.get(q) == crate::dijkstra::UNREACHED)
    }

    /// The door at `at` that answers back, if there is one.
    pub fn door(&self, at: Pos) -> Option<Door> {
        self.doors.get(&at).copied()
    }

    /// Turns until this depth's timeout doors shut, while any is open.
    pub fn timeout_in(&self) -> Option<u32> {
        self.doors
            .values()
            .any(|d| d.kind == DoorKind::Timeout && !d.is_shut())
            .then(|| TIMEOUT_TURNS.saturating_sub(self.turn.saturating_sub(self.arrived)))
    }

    /// Hurts everyone in Kernel space but the player with sudo running.
    fn deny(&mut self, events: &mut Vec<Event>) {
        let hurt: Vec<EntityId> = self
            .entities
            .iter()
            .filter(|(_, e)| e.is_present() && e.kind != Kind::LeakedBlock)
            .filter(|(_, e)| self.map.tile(e.pos) == Tile::Privileged)
            .filter(|(id, _)| *id != self.player || self.sudo_turns == 0)
            .map(|(id, _)| id)
            .collect();
        for id in hurt {
            if self.is_over() {
                break;
            }
            let Some((kind, at)) = self.entities.get(id).map(|e| (e.kind, e.pos)) else {
                continue;
            };
            events.push(Event::Denied {
                entity: id,
                at,
                kind,
                damage: if kind.is_unkillable() {
                    0
                } else {
                    PRIVILEGED_DAMAGE
                },
            });
            self.harm(id, PRIVILEGED_DAMAGE, Cause::Privileged, false, events);
        }
    }

    /// The walkable cells around `center`, itself included.
    fn blast_area(&self, center: Pos) -> Vec<Pos> {
        std::iter::once(center)
            .chain(Dir::ALL.iter().map(|d| center.step(*d)))
            .filter(|p| self.map.tile(*p).is_walkable())
            .collect()
    }

    /// Fire, fog or flood from a package installed at `origin`.
    fn spill(&mut self, package: PackageKind, origin: Pos) {
        let area = self.blast_area(origin);
        match package {
            PackageKind::Malware => {
                let turns = self
                    .rng
                    .stream(Stream::Environment)
                    .range_inclusive(i32::from(FIRE_MIN_TURNS), i32::from(FIRE_MAX_TURNS));
                let turns = u8::try_from(turns).unwrap_or(FIRE_MIN_TURNS);
                // Never under the player: an unknown package can trap you,
                // but it doesn't burn you before you can move.
                let player = self.player_pos();
                self.kindling.extend(
                    area.into_iter()
                        .filter(|p| *p != player)
                        .map(|p| (p, turns)),
                );
            }
            PackageKind::MemoryDump => {
                for p in area {
                    self.fields.add_fog(p, FOG_MAX);
                }
                self.update_sight();
            }
            PackageKind::DataMigration => {
                for p in area {
                    self.fields.add_flood(p, FLOOD_TURNS);
                }
            }
            _ => {}
        }
    }

    /// The environment fields of this depth.
    pub const fn fields(&self) -> &Fields {
        &self.fields
    }

    fn entity_at(&self, pos: Pos) -> Option<EntityId> {
        self.entities
            .iter()
            .find(|(_, e)| e.pos == pos && e.is_present())
            .map(|(id, _)| id)
    }

    /// The step that brings `id` closest to the player by walking distance,
    /// onto a free tile.
    fn chase_step(&self, id: EntityId) -> Option<Pos> {
        let from = self.entities[id].pos;
        let player = self.player;
        // Distances that count other bugs as walls, so it walks around a
        // crowd instead of waiting behind it.
        let field = DijkstraMap::compute(&self.map, &[(self.player_pos(), 0)], |p| {
            self.map.tile(p).is_walkable()
                && self
                    .entity_at(p)
                    .is_none_or(|other| other == player || other == id)
        });
        field
            .downhill(from, |p| self.is_free(p))
            // No way round (a corridor): close up behind whoever is in front.
            .or_else(|| self.player_field().downhill(from, |p| self.is_free(p)))
            .map(|d| from.step(d))
    }

    /// The Off-by-one's plan: lunge at the tile two steps off in a straight
    /// line, step back from an adjacent player, or close in.
    fn lunge_intent(&self, id: EntityId) -> Option<Intent> {
        let from = self.entities[id].pos;
        let player = self.player_pos();
        let (dx, dy) = (player.x - from.x, player.y - from.y);
        let in_line = from.chebyshev(player) == 2 && dx % 2 == 0 && dy % 2 == 0;
        let middle = Pos::new(from.x + dx / 2, from.y + dy / 2);
        if in_line && self.map.tile(middle).is_walkable() {
            return Some(Intent {
                target: player,
                kind: IntentKind::Attack,
            });
        }
        let step = if from.chebyshev(player) == 1 {
            // Too close: back off to a free tile two away in a line, if any.
            Dir::ALL.iter().map(|d| from.step(*d)).find(|p| {
                let (dx, dy) = (player.x - p.x, player.y - p.y);
                self.is_free(*p) && p.chebyshev(player) == 2 && dx % 2 == 0 && dy % 2 == 0
            })
        } else {
            self.chase_step(id)
        };
        step.map(|target| Intent {
            target,
            kind: IntentKind::Step,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> Game {
        let (map, start) = Map::parse("####\n#@.#\n####").unwrap();
        Game::new(1, map, start)
    }

    #[test]
    fn moving_onto_floor_moves_and_ends_the_turn() {
        let mut game = tiny();
        let p = game.player();
        let events = game.apply(Action::Move(Dir::E));
        assert_eq!(
            events,
            vec![
                Event::Moved {
                    entity: p,
                    from: Pos::new(1, 1),
                    to: Pos::new(2, 1)
                },
                Event::TurnEnded { turn: 1 }
            ]
        );
        assert_eq!(game.player_pos(), Pos::new(2, 1));
    }

    #[test]
    fn walking_into_a_wall_bumps_and_costs_no_turn() {
        let mut game = tiny();
        let events = game.apply(Action::Move(Dir::N));
        assert_eq!(
            events,
            vec![Event::Bumped {
                entity: game.player(),
                at: Pos::new(1, 0)
            }]
        );
        assert_eq!((game.player_pos(), game.turn()), (Pos::new(1, 1), 0));
    }

    #[test]
    fn waiting_ends_the_turn() {
        let mut game = tiny();
        assert_eq!(game.apply(Action::Wait), vec![Event::TurnEnded { turn: 1 }]);
    }

    #[test]
    fn descending_needs_stairs_and_generates_the_next_depth() {
        let mut game = Game::new_run(42);
        let first = game.map().clone();
        assert_eq!(game.apply(Action::Descend), vec![Event::NoStairsHere]);
        // Walk the shortest path to the stairs.
        let stairs = (0..first.height())
            .flat_map(|y| (0..first.width()).map(move |x| Pos::new(x, y)))
            .find(|p| first.tile(*p) == Tile::StairsDown)
            .unwrap();
        teleport_player(&mut game, stairs);
        let events = game.apply(Action::Descend);
        assert!(events.contains(&Event::Descended { depth: 2 }));
        assert_eq!(game.depth(), 2);
        assert_ne!(game.map(), &first);
        assert!(game.map().tile(game.player_pos()).is_walkable());
    }

    /// Feature p4-balance: a new depth gives back a few HP, never past the
    /// top.
    #[test]
    fn a_new_depth_heals_a_little() {
        let mut game = Game::new_run(42);
        game.entities[game.player].hp = 10;
        game.skip_to(2);
        assert_eq!(game.player_hp().0, 10 + DESCEND_HEAL);
        game.entities[game.player].hp = game.player_hp().1 - 1;
        game.skip_to(3);
        assert_eq!(game.player_hp().0, game.player_hp().1);
    }

    /// Feature p5-severity: SEV4 plays exactly the game as it was, and each
    /// level adds its rule.
    #[test]
    fn severity_levels_add_their_rules() {
        // SEV4 is the game itself.
        for seed in 0..5 {
            let mut a = Game::new_run(seed);
            let mut b = Game::new_run_at(seed, Severity::Sev4);
            a.skip_to(3);
            b.skip_to(3);
            assert_eq!(a.entities().count(), b.entities().count());
            assert_eq!(a.map(), b.map());
        }
        // SEV3: a quarter more to spend on bugs, so more bugs over many
        // depths.
        let bugs = |severity| -> usize {
            (0..20)
                .map(|seed| {
                    let mut g = Game::new_run_at(seed, severity);
                    g.skip_to(4);
                    g.entities().count()
                })
                .sum()
        };
        assert!(bugs(Severity::Sev3) > bugs(Severity::Sev4));
        // SEV2: a new depth heals nothing; bugs from deeper come more often.
        let mut game = Game::new_run_at(42, Severity::Sev2);
        game.entities[game.player].hp = 10;
        game.skip_to(2);
        assert_eq!(game.player_hp().0, 10);
        let deeper = |severity| -> usize {
            (0..60)
                .map(|seed| {
                    let mut g = Game::new_run_at(seed, severity);
                    g.skip_to(3);
                    g.entities().filter(|(_, e)| e.out_of_depth).count()
                })
                .sum()
        };
        assert!(deeper(Severity::Sev2) > deeper(Severity::Sev4));
        // SEV1: the Root Cause takes four fixes and calls three symptoms.
        let mut game = Game::new_run_at(11, Severity::Sev1);
        to_the_bottom(&mut game);
        let (id, _) = game.boss().expect("a boss");
        assert_eq!(game.entities[id].hp, BOSS_FIXES + 1);
        // A Hotfix thrown on it restores all four, not three.
        game.entities[id].hp = 1;
        let at = game.entities[id].pos;
        game.install(PackageKind::Hotfix, &[id], at, &mut Vec::new());
        assert_eq!(game.entities[id].hp, BOSS_FIXES + 1);
        assert_eq!(game.max_hp_of(Kind::RootCause), BOSS_FIXES + 1);
        assert_eq!(Game::new_run(1).max_hp_of(Kind::RootCause), BOSS_FIXES);
        wait_for_boss(&mut game, |s| matches!(s, BossState::Summoning(_)));
        assert_eq!(game.summon_spots().len(), SYMPTOMS + 1);
    }

    #[test]
    fn runs_are_reproducible_across_depths() {
        let descend = |seed| {
            let mut g = Game::new_run(seed);
            let stairs = find(g.map(), Tile::StairsDown);
            teleport_player(&mut g, stairs);
            g.apply(Action::Descend);
            g.map().clone()
        };
        assert_eq!(descend(7), descend(7));
    }

    fn find(map: &Map, tile: Tile) -> Pos {
        (0..map.height())
            .flat_map(|y| (0..map.width()).map(move |x| Pos::new(x, y)))
            .find(|p| map.tile(*p) == tile)
            .unwrap()
    }

    fn teleport_player(game: &mut Game, to: Pos) {
        let id = game.player;
        game.entities[id].pos = to;
        game.update_sight();
    }

    /// Seed `seed` walked straight down to `depth`, with each descent's
    /// events.
    fn at_depth(seed: u64, depth: u32) -> (Game, Vec<Event>) {
        let mut game = Game::new_run(seed);
        let mut events = Vec::new();
        while game.depth() < depth {
            let stairs = find(game.map(), Tile::StairsDown);
            teleport_player(&mut game, stairs);
            events = game.apply(Action::Descend);
        }
        (game, events)
    }

    /// Feature p4-threat-budget: each depth spends at most its budget on
    /// bugs that belong there, and most of it; anything from deeper is out
    /// of depth, from at most two depths down, announced on arrival.
    #[test]
    fn bugs_spawn_from_the_threat_budget() {
        let mut out_of_depth = 0;
        // The last depth holds the Root Cause alone; it has its own tests.
        for depth in 1..MAX_DEPTH {
            for seed in 0..60 {
                let (game, events) = at_depth(seed, depth);
                let mut spent = 0;
                let mut herd: usize = 0;
                for (_, e) in game.entities().filter(|(id, _)| *id != game.player) {
                    let s = e.kind.spawn().unwrap();
                    if e.out_of_depth {
                        assert!(s.first_depth > depth && s.first_depth <= depth + 2);
                        // Announced on arrival (it may have moved since).
                        assert!(
                            events.iter().any(|ev| matches!(
                                ev,
                                Event::OutOfDepth { kind, .. } if *kind == e.kind
                            )),
                            "unannounced at depth {depth}, seed {seed}"
                        );
                        out_of_depth += 1;
                    } else {
                        assert!(s.first_depth <= depth, "{:?} at depth {depth}", e.kind);
                        // A pair costs once, and so does a whole herd.
                        let pair = matches!(e.kind, Kind::RaceCondition | Kind::Deadlock);
                        if e.kind == Kind::ThunderingHerd {
                            herd += 1;
                        } else {
                            spent += if pair { s.cost } else { 2 * s.cost };
                        }
                    }
                }
                let herd_cost = Kind::ThunderingHerd.spawn().map_or(0, |s| s.cost);
                spent += u32::try_from(herd.div_ceil(HERD_SIZE)).unwrap_or(0) * 2 * herd_cost;
                // At most one from deeper down, announced once.
                let deep = game.out_of_depth().count();
                let announced = events
                    .iter()
                    .filter(|ev| matches!(ev, Event::OutOfDepth { .. }))
                    .count();
                assert!(deep <= 1, "depth {depth} seed {seed}: {deep} from deeper");
                assert_eq!(announced, deep, "depth {depth} seed {seed}");
                let budget = threat_budget(depth) * 2;
                assert!(
                    spent <= budget,
                    "depth {depth} seed {seed}: {spent} > {budget}"
                );
            }
        }
        assert!(out_of_depth > 0, "some depths get a bug from deeper down");
    }

    #[test]
    fn deeper_depths_get_more_threat() {
        let threat = |depth: u32| -> u32 {
            (0..40)
                .map(|seed| {
                    let (game, _) = at_depth(seed, depth);
                    // A pair or a herd is charged once, as the spawner
                    // charges it.
                    let herd = game
                        .entities()
                        .filter(|(_, e)| e.kind == Kind::ThunderingHerd && !e.out_of_depth)
                        .count();
                    let herd_cost = Kind::ThunderingHerd.spawn().map_or(0, |s| s.cost);
                    game.entities()
                        .filter(|(id, e)| {
                            *id != game.player && !e.out_of_depth && e.kind != Kind::ThunderingHerd
                        })
                        .map(|(_, e)| {
                            let s = e.kind.spawn().unwrap();
                            let pair = matches!(e.kind, Kind::RaceCondition | Kind::Deadlock);
                            if pair { s.cost } else { 2 * s.cost }
                        })
                        .sum::<u32>()
                        / 2
                        + u32::try_from(herd.div_ceil(HERD_SIZE)).unwrap_or(0) * herd_cost
                })
                .sum()
        };
        let (shallow, deep) = (threat(2), threat(6));
        assert!(deep > shallow * 2, "{shallow} then {deep}");
    }

    #[test]
    fn walking_moves_sight_with_the_player() {
        let (map, start) =
            Map::parse("#######################\n#@....................#\n#######################")
                .unwrap();
        let mut game = Game::new(1, map, start);
        let far = Pos::new(21, 1);
        assert!(!game.visible().is_visible(far), "beyond radius 10");
        for _ in 0..11 {
            game.apply(Action::Move(Dir::E));
        }
        assert!(game.visible().is_visible(far));
        assert!(game.explored().is_visible(far));
    }

    #[test]
    fn sight_follows_the_player_and_memory_stays() {
        let mut game = Game::new_run(42);
        let start = game.player_pos();
        assert!(game.visible().is_visible(start));
        let far = (0..game.map().height())
            .flat_map(|y| (0..game.map().width()).map(move |x| Pos::new(x, y)))
            .find(|p| game.map().tile(*p).is_walkable() && !game.visible().is_visible(*p))
            .unwrap();
        teleport_player(&mut game, far);
        assert!(!game.visible().is_visible(start));
        assert!(game.explored().is_visible(start), "remembered");
    }

    /// The tiny map with one Infinite Loop walking `cycle` from its first tile.
    fn with_loop(map: &str, cycle: &[(i32, i32)]) -> (Game, EntityId) {
        let (map, start) = Map::parse(map).unwrap();
        let mut game = Game::new(3, map, start);
        let cycle: Vec<Pos> = cycle.iter().map(|&(x, y)| Pos::new(x, y)).collect();
        let bug = game.entities.insert(Entity::new(
            Kind::InfiniteLoop,
            cycle[0],
            Ai::Loop { cycle, at: 0 },
        ));
        (game, bug)
    }

    const ARENA: &str = "\
#######
#@....#
#.....#
#######";

    #[test]
    fn a_loop_walks_its_cycle_one_tile_per_turn() {
        let (mut game, bug) = with_loop(ARENA, &[(4, 1), (5, 1), (5, 2), (4, 2)]);
        assert_eq!(
            game.intent(bug),
            Some(Intent {
                target: Pos::new(5, 1),
                kind: IntentKind::Step
            })
        );
        let events = game.apply(Action::Wait);
        assert_eq!(
            events,
            vec![
                Event::Moved {
                    entity: bug,
                    from: Pos::new(4, 1),
                    to: Pos::new(5, 1)
                },
                Event::TurnEnded { turn: 1 }
            ]
        );
        for _ in 0..3 {
            game.apply(Action::Wait);
        }
        assert_eq!(
            game.entity(bug).unwrap().pos,
            Pos::new(4, 1),
            "back after 4"
        );
    }

    #[test]
    fn a_loop_hits_whoever_stands_on_its_next_tile_and_does_not_advance() {
        let (mut game, bug) = with_loop(ARENA, &[(3, 1), (2, 1), (2, 2), (3, 2)]);
        teleport_player(&mut game, Pos::new(2, 1));
        let events = game.apply(Action::Wait);
        let hit = events.iter().find_map(|e| match e {
            Event::Attacked {
                attacker, damage, ..
            } if *attacker == bug => Some(*damage),
            _ => None,
        });
        let damage = hit.expect("the loop attacks");
        assert!((2..=3).contains(&damage));
        assert_eq!(game.player_hp(), (20 - damage, 20));
        assert_eq!(game.entity(bug).unwrap().pos, Pos::new(3, 1));
    }

    #[test]
    fn bumping_a_bug_attacks_it_and_kills_it_in_two_or_fewer_hits() {
        // A two-tile cycle that steps away from the player and back.
        let (mut game, bug) = with_loop(ARENA, &[(2, 1), (3, 1)]);
        let mut hits = 0;
        while game.entity(bug).is_some() {
            if game.entity(bug).unwrap().pos == Pos::new(2, 1) {
                game.apply(Action::Move(Dir::E));
                hits += 1;
            } else {
                game.apply(Action::Wait);
            }
            assert!(hits <= 2, "6 HP falls to two hits of 3 to 5");
        }
        assert!(!game.is_over());
    }

    #[test]
    fn loops_hit_other_bugs_too() {
        let (mut game, a) = with_loop(ARENA, &[(4, 1), (5, 1)]);
        let b = game.entities.insert(Entity::new(
            Kind::InfiniteLoop,
            Pos::new(5, 1),
            Ai::Loop {
                cycle: vec![Pos::new(5, 1), Pos::new(5, 2)],
                at: 0,
            },
        ));
        let events = game.apply(Action::Wait);
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Attacked { attacker, target, .. } if *attacker == a && *target == b
        )));
    }

    #[test]
    fn dying_ends_the_run_and_later_actions_do_nothing() {
        let (mut game, _) = with_loop(ARENA, &[(3, 1), (2, 1), (2, 2), (3, 2)]);
        teleport_player(&mut game, Pos::new(2, 1));
        let id = game.player;
        game.entities[id].hp = 1;
        let events = game.apply(Action::Wait);
        assert!(events.contains(&Event::Died {
            entity: id,
            kind: Kind::Player,
            killer: Cause::Bug(Kind::InfiniteLoop),
            at: Pos::new(2, 1),
        }));
        assert!(!events.iter().any(|e| matches!(e, Event::TurnEnded { .. })));
        assert!(game.is_over());
        assert_eq!(game.killer(), Some(Cause::Bug(Kind::InfiniteLoop)));
        assert_eq!(game.apply(Action::Wait), vec![]);
    }

    #[test]
    fn slow_actors_act_every_other_turn() {
        let (mut game, bug) = with_loop(ARENA, &[(4, 1), (5, 1)]);
        game.entities[bug].energy = -ACTION_COST;
        game.apply(Action::Wait);
        assert_eq!(
            game.entity(bug).unwrap().pos,
            Pos::new(4, 1),
            "no energy yet"
        );
        game.apply(Action::Wait);
        assert_eq!(game.entity(bug).unwrap().pos, Pos::new(5, 1));
    }

    #[test]
    fn generated_levels_have_bugs_outside_the_start_room() {
        for seed in 0..100 {
            let game = Game::new_run(seed);
            let bugs: Vec<_> = game
                .entities()
                .filter(|(id, _)| *id != game.player())
                .collect();
            assert!(!bugs.is_empty(), "seed {seed}");
            for (id, bug) in bugs {
                assert!(game.map().tile(bug.pos).is_walkable(), "seed {seed}");
                assert_ne!(bug.pos, game.player_pos(), "seed {seed}");
                assert_ne!(game.map().tile(bug.pos), Tile::StairsDown, "seed {seed}");
                if let Some(intent) = game.intent(id) {
                    assert!(game.map().tile(intent.target).is_walkable(), "seed {seed}");
                }
            }
        }
    }

    #[test]
    fn random_play_is_reproducible_and_never_panics() {
        let play = |seed: u64| {
            let mut game = Game::new_run(seed);
            let mut log = Vec::new();
            for i in 0..400u32 {
                let action = match i % 11 {
                    0 => Action::Descend,
                    n => Action::Move(Dir::ALL[(n as usize + seed as usize) % 8]),
                };
                log.extend(game.apply(action));
            }
            (log, game.player_hp(), game.depth())
        };
        for seed in 0..20 {
            assert_eq!(play(seed), play(seed));
        }
    }

    const HALL: &str = "\
##########
#@.......#
#........#
#........#
##########";

    fn add(game: &mut Game, kind: Kind, pos: Pos, ai: Ai) -> EntityId {
        game.entities.insert(Entity::new(kind, pos, ai))
    }

    #[test]
    fn staging_is_a_fixed_floor_whose_stairs_end_it() {
        for role in Role::ALL {
            let game = Game::staging(role);
            assert!(game.is_staging());
            assert_eq!(game.depth(), 0);
            assert_eq!(game.role(), Some(role));
            assert!(!game.is_replayable(), "staging is never replayed");
            assert_eq!(game.player_pos(), Pos::new(1, 4));
            assert_eq!(
                game.map().tile(Pos::new(43, 4)),
                Tile::StairsDown,
                "the stairs at the far end"
            );
            // The same floor every time, and the same as itself.
            assert_eq!(
                Game::staging(role).items().collect::<Vec<_>>(),
                game.items().collect::<Vec<_>>()
            );
            let items: Vec<_> = game.items().collect();
            assert!(items.contains(&(
                crate::staging::HOTFIX,
                ItemKind::Package(PackageKind::Hotfix)
            )));
            assert!(
                game.item_name(ItemKind::Package(PackageKind::Hotfix))
                    .contains("(hotfix)")
            );
            assert!(
                game.item_name(ItemKind::Package(PackageKind::Malware))
                    .contains("(malware)")
            );
            let bugs: Vec<_> = game
                .entities
                .values()
                .filter(|e| e.kind == Kind::NullPointer)
                .map(|e| (e.pos, e.asleep))
                .collect();
            assert_eq!(
                bugs,
                vec![
                    (crate::staging::POINTER, false),
                    (crate::staging::SLEEPER, true)
                ]
            );
        }
        // Walk the corridor and the rooms to the stairs with nobody about.
        let mut game = Game::staging(Role::Backend);
        let player = game.player;
        game.entities.retain(|id, _| id == player);
        for _ in 0..42 {
            game.apply(Action::Move(Dir::E));
        }
        assert_eq!(game.player_pos(), Pos::new(43, 4));
        let events = game.apply(Action::Descend);
        assert!(events.contains(&Event::LeftStaging));
        assert_eq!(game.depth(), 0, "the front end starts the run");
        assert!(!game.is_over());
        // Skipping ahead from staging stops at its stairs.
        let mut skipping = Game::staging(Role::Sre);
        assert!(skipping.skip_to(3).contains(&Event::LeftStaging));
        assert_eq!(skipping.depth(), 0);
    }

    #[test]
    fn a_null_pointer_charges_announces_then_blinks_next_to_a_player_it_sees() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(9, map, start);
        let np = add(
            &mut game,
            Kind::NullPointer,
            Pos::new(7, 3),
            Ai::Blink {
                charge: 0,
                target: None,
            },
        );
        let charging = |g: &Game| match g.intent(np).map(|i| i.kind) {
            Some(IntentKind::Charge { actions_left }) => actions_left,
            other => panic!("{other:?}"),
        };
        assert_eq!(charging(&game), 3);
        game.apply(Action::Wait);
        assert_eq!(charging(&game), 2);
        game.apply(Action::Wait);
        game.apply(Action::Wait);
        let intent = game.intent(np).unwrap();
        assert_eq!(intent.kind, IntentKind::Blink, "announced a turn ahead");
        assert_eq!(intent.target.chebyshev(game.player_pos()), 1);
        assert_eq!(game.entity(np).unwrap().pos, Pos::new(7, 3), "not yet");
        let events = game.apply(Action::Wait);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::Blinked { to, .. } if *to == intent.target))
        );
        assert_eq!(
            game.intent(np).map(|i| i.kind),
            Some(IntentKind::Attack),
            "next to the player, it hits"
        );
    }

    #[test]
    fn a_memory_leak_grows_towards_the_player_and_its_blocks_go_when_it_dies() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(9, map, start);
        let leak = add(
            &mut game,
            Kind::MemoryLeak,
            Pos::new(7, 2),
            Ai::Leak { next: None },
        );
        game.plan_leak(leak);
        let first = game.intent(leak).unwrap();
        assert_eq!(first.kind, IntentKind::Grow);
        assert_eq!(first.target, Pos::new(6, 2), "the tile nearest the player");
        // Speed 50: one growth every two turns.
        for _ in 0..4 {
            game.apply(Action::Wait);
        }
        let blocks = game
            .entities()
            .filter(|(_, e)| e.kind == Kind::LeakedBlock)
            .count();
        assert_eq!(blocks, 2);
        let id = game.player;
        game.entities[id].pos = Pos::new(8, 2);
        game.entities[leak].hp = 1;
        let events = game.apply(Action::Move(Dir::W));
        assert!(events.contains(&Event::Freed { blocks: 2 }));
        assert_eq!(game.entities().count(), 1, "only the player is left");
    }

    #[test]
    fn leaked_blocks_stop_the_player_until_broken() {
        let (map, start) = Map::parse("#####\n#@..#\n#####").unwrap();
        let mut game = Game::new(9, map, start);
        let leak = add(
            &mut game,
            Kind::MemoryLeak,
            Pos::new(3, 1),
            Ai::Leak { next: None },
        );
        add(
            &mut game,
            Kind::LeakedBlock,
            Pos::new(2, 1),
            Ai::Block { owner: leak },
        );
        let events = game.apply(Action::Move(Dir::E));
        assert!(matches!(
            events[0],
            Event::Attacked {
                target_kind: Kind::LeakedBlock,
                ..
            }
        ));
        assert_eq!(game.player_pos(), Pos::new(1, 1));
    }

    /// Takes `game` down the stairs to the last depth.
    fn to_the_bottom(game: &mut Game) {
        let events = game.skip_to(MAX_DEPTH);
        assert!(events.contains(&Event::Descended { depth: MAX_DEPTH }));
        assert_eq!(game.depth(), MAX_DEPTH);
    }

    /// Lets the Root Cause act until it is in a state that `want` accepts,
    /// with the player waiting where it is.
    fn wait_for_boss(game: &mut Game, want: impl Fn(&BossState) -> bool) -> Vec<Event> {
        let mut seen = Vec::new();
        for _ in 0..20 {
            if game.boss().is_some_and(|(_, s)| want(s)) {
                return seen;
            }
            seen.extend(game.apply(Action::Wait));
        }
        panic!("the Root Cause never got there: {:?}", game.boss());
    }

    /// Takes out every symptom the Root Cause called up.
    fn clear_symptoms(game: &mut Game) {
        let Some((_, BossState::Shielded(symptoms))) = game.boss() else {
            panic!("not shielded: {:?}", game.boss());
        };
        for id in symptoms.clone() {
            game.entities.remove(id);
        }
    }

    /// Puts the player next to the Root Cause, on a free tile.
    fn beside_boss(game: &mut Game) -> Dir {
        let (id, _) = game.boss().expect("a boss");
        let at = game.entities[id].pos;
        let dir = Dir::ALL
            .into_iter()
            .find(|d| game.is_free(at.step(d.opposite())))
            .expect("room beside the boss");
        teleport_player(game, at.step(dir.opposite()));
        dir
    }

    /// A symptom that is only away, like a Flaky Test between blinks,
    /// still shields the Root Cause.
    #[test]
    fn a_flaky_symptom_away_still_shields_the_root_cause() {
        let mut game = Game::new_run(11);
        to_the_bottom(&mut game);
        wait_for_boss(&mut game, |s| matches!(s, BossState::Shielded(_)));
        let (id, BossState::Shielded(symptoms)) = game.boss().map(|(i, s)| (i, s.clone())).unwrap()
        else {
            unreachable!()
        };
        for s in &symptoms[1..] {
            game.entities.remove(*s);
        }
        game.entities[symptoms[0]].ai = Ai::Flaky { here: false };
        let intent = Intent {
            target: game.entities[id].pos,
            kind: IntentKind::Idle,
        };
        let mut events = Vec::new();
        game.boss_acts(id, intent, &mut events);
        assert!(matches!(game.boss(), Some((_, BossState::Shielded(_)))));
        assert!(!events.iter().any(|e| matches!(e, Event::Exposed { .. })));
    }

    #[test]
    fn the_bottom_of_the_stack_holds_the_root_cause_and_no_stairs() {
        let mut game = Game::new_run(11);
        to_the_bottom(&mut game);
        let (w, h) = (game.map().width(), game.map().height());
        assert!(
            (0..h)
                .flat_map(|y| (0..w).map(move |x| Pos::new(x, y)))
                .all(|p| game.map().tile(p) != Tile::StairsDown)
        );
        let bugs: Vec<Kind> = game
            .entities()
            .filter(|(id, _)| *id != game.player)
            .map(|(_, e)| e.kind)
            .collect();
        assert_eq!(bugs, vec![Kind::RootCause]);
        assert_eq!(
            game.boss().map(|(_, s)| s.clone()),
            Some(BossState::Planning)
        );
        assert_eq!(game.apply(Action::Descend), vec![Event::NoStairsHere]);
    }

    #[test]
    fn the_root_cause_shows_where_its_symptoms_will_appear_then_calls_them_up() {
        let mut game = Game::new_run(11);
        to_the_bottom(&mut game);
        wait_for_boss(&mut game, |s| matches!(s, BossState::Summoning(_)));
        let spots = game.summon_spots();
        assert_eq!(spots.len(), SYMPTOMS);
        let (id, _) = game.boss().expect("a boss");
        assert_eq!(game.intent(id).map(|i| i.kind), Some(IntentKind::Summon));
        let events = wait_for_boss(&mut game, |s| matches!(s, BossState::Shielded(_)));
        let summoned: Vec<Pos> = events
            .iter()
            .filter_map(|e| match e {
                Event::Summoned { at, .. } => Some(*at),
                _ => None,
            })
            .collect();
        assert_eq!(summoned, spots);
        for at in summoned {
            let bug = game.entity_at(at).expect("a symptom");
            assert!(!game.entities[bug].kind.is_unkillable());
            assert!(game.entities[bug].kind != Kind::RootCause);
        }
    }

    #[test]
    fn no_item_takes_the_root_cause_away() {
        let mut game = Game::new_run(11);
        to_the_bottom(&mut game);
        let dir = beside_boss(&mut game);
        for item in [ItemKind::Refactor, ItemKind::Kill9] {
            game.inventory.push(item);
            let slot = game.inventory.len() - 1;
            game.apply(Action::Use {
                slot,
                dir: Some(dir),
            });
            assert!(game.boss().is_some(), "{item:?}");
        }
        // Nor does Hot Reload move it off its root.
        let (id, at) = game
            .boss()
            .map(|(id, _)| (id, game.entities[id].pos))
            .unwrap();
        game.role = Some(Role::Frontend);
        game.skill_cooldown = 0;
        game.apply(Action::Skill { at: Some(at) });
        assert_eq!(game.entities[id].pos, at);
    }

    #[test]
    fn the_root_cause_shrugs_off_blows_until_its_symptoms_are_gone() {
        let mut game = Game::new_run(11);
        to_the_bottom(&mut game);
        wait_for_boss(&mut game, |s| matches!(s, BossState::Shielded(_)));
        let (id, _) = game.boss().expect("a boss");
        let dir = beside_boss(&mut game);
        game.apply(Action::Move(dir));
        assert_eq!(game.entities[id].hp, BOSS_FIXES);
        clear_symptoms(&mut game);
        let events = wait_for_boss(&mut game, |s| matches!(s, BossState::Exposed(_)));
        assert!(events.contains(&Event::Exposed {
            turns: BOSS_OPEN_TURNS
        }));
        assert!(matches!(
            game.intent(id).map(|i| i.kind),
            Some(IntentKind::Exposed { .. })
        ));
    }

    #[test]
    fn an_exposed_root_cause_closes_again_if_left_alone() {
        let mut game = Game::new_run(11);
        to_the_bottom(&mut game);
        wait_for_boss(&mut game, |s| matches!(s, BossState::Shielded(_)));
        clear_symptoms(&mut game);
        wait_for_boss(&mut game, |s| matches!(s, BossState::Exposed(_)));
        wait_for_boss(&mut game, |s| matches!(s, BossState::Summoning(_)));
        let (id, _) = game.boss().expect("a boss");
        assert_eq!(game.entities[id].hp, BOSS_FIXES);
    }

    #[test]
    fn fixing_the_exposed_root_cause_three_times_wins_the_run() {
        let mut game = Game::new_run(11);
        to_the_bottom(&mut game);
        for left in (0..BOSS_FIXES).rev() {
            wait_for_boss(&mut game, |s| matches!(s, BossState::Shielded(_)));
            clear_symptoms(&mut game);
            wait_for_boss(&mut game, |s| matches!(s, BossState::Exposed(_)));
            game.entities[game.player].hp = 99;
            let dir = beside_boss(&mut game);
            let events = game.apply(Action::Move(dir));
            assert!(events.contains(&Event::Fixed { left }), "{events:?}");
            if left > 0 {
                assert_eq!(game.outcome(), None);
                // Closed again: it already picked where the next symptoms go.
                assert!(matches!(
                    game.boss(),
                    Some((_, BossState::Planning | BossState::Summoning(_)))
                ));
                assert_eq!(game.entities[game.boss().unwrap().0].hp, left);
            }
        }
        assert_eq!(game.outcome(), Some(Outcome::Won));
        assert!(game.boss().is_none());
        assert!(game.history().iter().any(|f| f.what
            == FrameKind::Killed {
                kind: Kind::RootCause
            }));
        assert_eq!(game.apply(Action::Wait), vec![]);
    }

    #[test]
    fn history_records_hits_and_kills_and_keeps_the_boot() {
        let (mut game, _) = with_loop(ARENA, &[(3, 1), (2, 1), (2, 2), (3, 2)]);
        teleport_player(&mut game, Pos::new(2, 1));
        game.apply(Action::Wait);
        assert_eq!(game.history()[0].what, FrameKind::Boot);
        assert!(matches!(
            game.history()[1].what,
            FrameKind::Hurt {
                by: Cause::Bug(Kind::InfiniteLoop),
                ..
            }
        ));
        for _ in 0..HISTORY_LEN * 2 {
            game.record(FrameKind::Descended);
        }
        assert_eq!(game.history().len(), HISTORY_LEN);
        assert_eq!(game.history()[0].what, FrameKind::Boot);
    }

    fn give(game: &mut Game, item: ItemKind) -> usize {
        game.inventory.push(item);
        game.inventory.len() - 1
    }

    #[test]
    fn picking_up_and_dropping_moves_items_between_floor_and_inventory() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        assert_eq!(
            game.apply(Action::PickUp),
            vec![Event::ItemRefused {
                reason: Refusal::NothingHere
            }]
        );
        game.items.insert(start, ItemKind::Coffee);
        let events = game.apply(Action::PickUp);
        assert_eq!(
            events[0],
            Event::PickedUp {
                item: ItemKind::Coffee
            }
        );
        assert_eq!(game.inventory(), [ItemKind::Coffee]);
        assert_eq!(game.items().count(), 0);
        game.apply(Action::Drop { slot: 0 });
        assert_eq!(
            game.items().collect::<Vec<_>>(),
            [(start, ItemKind::Coffee)]
        );
        assert!(game.inventory().is_empty());
    }

    #[test]
    fn a_full_inventory_refuses_more_and_costs_no_turn() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        for _ in 0..INVENTORY_SLOTS {
            give(&mut game, ItemKind::Sudo);
        }
        game.items.insert(start, ItemKind::Coffee);
        let events = game.apply(Action::PickUp);
        assert_eq!(
            events,
            vec![Event::ItemRefused {
                reason: Refusal::InventoryFull
            }]
        );
        assert_eq!(game.turn(), 0);
    }

    #[test]
    fn coffee_heals_up_to_the_maximum() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let id = game.player;
        game.entities[id].hp = 5;
        let slot = give(&mut game, ItemKind::Coffee);
        game.apply(Action::Use { slot, dir: None });
        assert_eq!(game.player_hp(), (13, 20));
        game.entities[id].hp = 19;
        let slot = give(&mut game, ItemKind::Coffee);
        game.apply(Action::Use { slot, dir: None });
        assert_eq!(game.player_hp(), (20, 20));
        assert!(game.inventory().is_empty());
    }

    #[test]
    fn sudo_doubles_damage_while_it_lasts() {
        let (mut game, bug) = with_loop(ARENA, &[(2, 1), (2, 2)]);
        game.entities[bug].hp = 100;
        let slot = give(&mut game, ItemKind::Sudo);
        game.apply(Action::Use { slot, dir: None });
        assert_eq!(game.sudo_turns(), SUDO_TURNS - 1);
        // Wait for the loop to come back to (2, 1), then hit it.
        while game.entity(bug).unwrap().pos != Pos::new(2, 1) {
            game.apply(Action::Wait);
        }
        let events = game.apply(Action::Move(Dir::E));
        let damage = events
            .iter()
            .find_map(|e| match e {
                Event::Attacked {
                    attacker, damage, ..
                } if *attacker == game.player => Some(*damage),
                _ => None,
            })
            .unwrap();
        assert!((6..=10).contains(&damage), "3 to 5, doubled: {damage}");
    }

    #[test]
    fn a_log_file_widens_sight_for_a_while() {
        let mut game = Game::new_run(42);
        let before = game.visible().iter().count();
        let slot = give(&mut game, ItemKind::LogFile);
        game.apply(Action::Use { slot, dir: None });
        assert!(game.visible().iter().count() >= before);
        assert_eq!(game.log_turns(), LOG_TURNS - 1);
        for _ in 0..LOG_TURNS {
            game.apply(Action::Wait);
        }
        assert_eq!(game.log_turns(), 0);
    }

    #[test]
    fn rm_rf_deletes_an_inner_wall_but_not_the_map_edge() {
        let (map, start) = Map::parse("#####\n#@#.#\n#####").unwrap();
        let mut game = Game::new(1, map, start);
        let slot = give(&mut game, ItemKind::RmRf);
        assert_eq!(
            game.apply(Action::Use { slot, dir: None }),
            vec![Event::ItemRefused {
                reason: Refusal::NeedsDirection
            }]
        );
        assert_eq!(
            game.apply(Action::Use {
                slot,
                dir: Some(Dir::N)
            }),
            vec![Event::ItemRefused {
                reason: Refusal::NothingToDelete
            }],
            "the edge stays"
        );
        let events = game.apply(Action::Use {
            slot,
            dir: Some(Dir::E),
        });
        assert_eq!(
            events[0],
            Event::Used {
                item: ItemKind::RmRf
            }
        );
        assert_eq!(game.map().tile(Pos::new(2, 1)), Tile::Floor);
        assert!(
            game.apply(Action::Move(Dir::E))
                .iter()
                .any(|e| matches!(e, Event::Moved { .. }))
        );
    }

    /// Feature p2-items: one scripted run that uses every item.
    #[test]
    fn a_scripted_run_uses_every_item() {
        let (map, start) = Map::parse("#######\n#@.#..#\n#######").unwrap();
        let mut game = Game::new(1, map, start);
        for (i, item) in ItemKind::TOOLS.into_iter().enumerate() {
            game.items
                .insert(Pos::new(1 + i32::try_from(i % 2).unwrap(), 1), item);
            if i % 2 == 1 {
                game.apply(Action::Move(Dir::E));
            }
            assert_eq!(game.apply(Action::PickUp)[0], Event::PickedUp { item });
            if i % 2 == 1 {
                game.apply(Action::Move(Dir::W));
            }
        }
        let id = game.player;
        game.entities[id].hp = 10;
        let mut used = Vec::new();
        while let Some(&item) = game.inventory().first() {
            let dir = item.needs_direction().then_some(Dir::E);
            if item == ItemKind::RmRf {
                game.apply(Action::Move(Dir::E));
            }
            let events = game.apply(Action::Use { slot: 0, dir });
            assert_eq!(events[0], Event::Used { item }, "{item:?}");
            used.push(item);
        }
        assert_eq!(used, ItemKind::TOOLS);
        assert_eq!(game.player_hp().0, 18);
        assert!(game.sudo_turns() > 0 && game.log_turns() > 0);
        assert_eq!(game.map().tile(Pos::new(3, 1)), Tile::Floor);
    }

    fn pkg(p: PackageKind) -> ItemKind {
        ItemKind::Package(p)
    }

    #[test]
    fn package_names_are_per_seed_distinct_and_hide_what_they_do() {
        let a = Game::new_run(1);
        let b = Game::new_run(1);
        let c = Game::new_run(2);
        let names = |g: &Game| -> Vec<String> {
            PackageKind::ALL
                .iter()
                .map(|p| g.item_name(pkg(*p)))
                .collect()
        };
        assert_eq!(names(&a), names(&b), "same seed, same names");
        assert_ne!(names(&a), names(&c));
        let mut unique = names(&a);
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), PackageKind::COUNT);
        for n in names(&a) {
            assert!(n.starts_with("pkg-") && n.len() == 8, "{n}");
        }
        assert_eq!(
            a.item_description(pkg(PackageKind::Malware)),
            "unknown; install it to find out"
        );
    }

    #[test]
    fn installing_a_package_applies_it_and_identifies_its_kind_for_good() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let id = game.player;
        game.entities[id].hp = 3;
        let slot = give(&mut game, pkg(PackageKind::Hotfix));
        let events = game.apply(Action::Use { slot, dir: None });
        assert!(events.contains(&Event::Identified {
            package: PackageKind::Hotfix
        }));
        assert_eq!(game.player_hp(), (20, 20));
        assert!(game.is_identified(PackageKind::Hotfix));
        assert!(
            game.item_name(pkg(PackageKind::Hotfix))
                .ends_with("(hotfix)")
        );
        // A second one is already known: no new identification.
        let slot = give(&mut game, pkg(PackageKind::Hotfix));
        let events = game.apply(Action::Use { slot, dir: None });
        assert!(!events.iter().any(|e| matches!(e, Event::Identified { .. })));
    }

    #[test]
    fn identification_survives_descending() {
        let mut game = Game::new_run(3);
        let slot = give(&mut game, pkg(PackageKind::CronJob));
        game.apply(Action::Use { slot, dir: None });
        let stairs = find(game.map(), Tile::StairsDown);
        teleport_player(&mut game, stairs);
        game.apply(Action::Descend);
        assert_eq!(game.depth(), 2);
        assert!(game.is_identified(PackageKind::CronJob));
    }

    /// Feature p4-layers: Message Queue conveyors carry whoever stands on
    /// them, front first, and stop at a wall.
    #[test]
    fn conveyors_carry_the_queue_along() {
        let (map, start) = Map::parse(
            "\
#######
#@»»»»#
#.....#
#######",
        )
        .unwrap();
        let mut game = Game::new(1, map, start);
        let bug = add(&mut game, Kind::InfiniteLoop, Pos::new(3, 1), Ai::Heisen);
        game.entities[bug].asleep = true;
        game.apply(Action::Move(Dir::E));
        // The player stepped on at x 2; both rode one tile east, bug first.
        assert_eq!(game.player_pos(), Pos::new(3, 1));
        assert_eq!(game.entities[bug].pos, Pos::new(4, 1));
        game.apply(Action::Wait);
        game.apply(Action::Wait);
        assert_eq!(game.entities[bug].pos, Pos::new(5, 1), "stops at the wall");
        assert_eq!(game.player_pos(), Pos::new(4, 1), "stops behind the bug");
    }

    /// An Infinite Loop never leaves its loop; a Memory Leak that rides
    /// picks its next tile again next to where it lands.
    #[test]
    fn conveyors_leave_loops_alone_and_leaks_replan() {
        let (map, start) = Map::parse(
            "\
##########
#@.......#
#.»»»»»».#
#........#
##########",
        )
        .unwrap();
        let mut game = Game::new(1, map, start);
        let cycle = vec![
            Pos::new(3, 2),
            Pos::new(3, 3),
            Pos::new(2, 3),
            Pos::new(2, 2),
        ];
        let lp = add(
            &mut game,
            Kind::InfiniteLoop,
            Pos::new(3, 2),
            Ai::Loop { cycle, at: 0 },
        );
        game.entities[lp].asleep = true;
        let leak = add(
            &mut game,
            Kind::MemoryLeak,
            Pos::new(5, 2),
            Ai::Leak { next: None },
        );
        game.entities[leak].asleep = true;
        game.plan_leak(leak);
        game.apply(Action::Wait);
        assert_eq!(game.entities[lp].pos, Pos::new(3, 2));
        let leak_at = game.entities[leak].pos;
        assert_eq!(leak_at, Pos::new(6, 2));
        if let Ai::Leak { next: Some(next) } = game.entities[leak].ai {
            assert_eq!(next.chebyshev(leak_at), 1, "shows a tile next to it");
        }
    }

    fn with_door(text: &str, at: Pos, kind: DoorKind) -> Game {
        let (map, start) = Map::parse(text).unwrap();
        let mut game = Game::new(1, map, start);
        game.doors.insert(at, Door::new(kind));
        game
    }

    /// Feature p4-layers: a rate-limited door lets three turns of traffic
    /// through, shuts once the doorway is clear, and opens again.
    #[test]
    fn rate_limited_doors_shut_for_a_while() {
        let door = Pos::new(3, 1);
        // Three turns in the doorway, then out: it shuts behind.
        let mut game = with_door("#######\n#@./..#\n#######", door, DoorKind::RateLimit);
        game.apply(Action::Move(Dir::E));
        game.apply(Action::Move(Dir::E));
        game.apply(Action::Wait);
        game.apply(Action::Wait);
        assert_eq!(game.map().tile(door), Tile::Door, "never shuts on you");
        let events = game.apply(Action::Move(Dir::E));
        assert!(events.contains(&Event::DoorShut {
            at: door,
            kind: DoorKind::RateLimit
        }));
        assert_eq!(game.map().tile(door), Tile::ShutDoor);
        assert_eq!(
            game.apply(Action::Move(Dir::W)).len(),
            1,
            "bumps the shut door"
        );
        for _ in 0..RATE_COOLDOWN {
            game.apply(Action::Wait);
        }
        assert_eq!(game.map().tile(door), Tile::Door);
        assert_eq!(game.door(door).unwrap().requests_left(), RATE_LIMIT);
    }

    /// Feature p4-layers: a Database transaction locks its doors while the
    /// player is inside with a bug, and commits once the bug is gone.
    #[test]
    fn transactions_lock_until_the_bugs_are_gone() {
        let (map, start) = Map::parse(
            "\
#########
#@./....#
###.#####
#########",
        )
        .unwrap();
        let mut game = Game::new(1, map, start);
        let door = Pos::new(3, 1);
        game.doors.insert(door, Door::new(DoorKind::Lock));
        game.locks.push(Rect {
            x: 4,
            y: 1,
            w: 4,
            h: 1,
        });
        let bug = add(&mut game, Kind::InfiniteLoop, Pos::new(7, 1), Ai::Heisen);
        game.entities[bug].asleep = true;
        game.apply(Action::Move(Dir::E));
        game.apply(Action::Move(Dir::E));
        assert_eq!(
            game.map().tile(door),
            Tile::Door,
            "open while in the doorway"
        );
        let events = game.apply(Action::Move(Dir::E));
        assert!(events.contains(&Event::DoorShut {
            at: door,
            kind: DoorKind::Lock
        }));
        assert_eq!(game.map().tile(door), Tile::ShutDoor);
        game.entities.remove(bug);
        let events = game.apply(Action::Wait);
        assert!(events.contains(&Event::DoorOpened {
            at: door,
            kind: DoorKind::Lock
        }));
        assert_eq!(game.map().tile(door), Tile::Door);
    }

    /// A transaction whose last bug burns commits on the same turn.
    #[test]
    fn transactions_commit_when_the_last_bug_burns() {
        let (map, start) = Map::parse(
            "\
#########
#@./....#
###.#####
#########",
        )
        .unwrap();
        let mut game = Game::new(1, map, start);
        let door = Pos::new(3, 1);
        game.doors.insert(door, Door::new(DoorKind::Lock));
        game.locks.push(Rect {
            x: 4,
            y: 1,
            w: 4,
            h: 1,
        });
        let at = Pos::new(7, 1);
        let bug = add(&mut game, Kind::InfiniteLoop, at, Ai::Heisen);
        game.entities[bug].asleep = true;
        for _ in 0..3 {
            game.apply(Action::Move(Dir::E));
        }
        assert_eq!(game.map().tile(door), Tile::ShutDoor);
        game.entities[bug].hp = 1;
        game.fields.ignite(at, FIRE_MAX_TURNS);
        let events = game.apply(Action::Wait);
        assert!(!game.entities.contains_key(bug), "burned");
        assert!(events.contains(&Event::DoorOpened {
            at: door,
            kind: DoorKind::Lock
        }));
        assert_eq!(game.map().tile(door), Tile::Door);
    }

    /// A timeout door never shuts the player into a dead end: past its time
    /// it stays open while the player's only way to the stairs runs through
    /// it.
    #[test]
    fn timeout_doors_never_strand_the_player() {
        let door = Pos::new(3, 1);
        let mut game = with_door("#######\n#@./.>#\n#######", door, DoorKind::Timeout);
        for _ in 0..TIMEOUT_TURNS + 5 {
            game.apply(Action::Wait);
        }
        assert_eq!(game.map().tile(door), Tile::Door);
    }

    /// Feature p4-layers: timeout doors shut for good once the depth's time
    /// is up, with a warning first.
    #[test]
    fn timeout_doors_shut_for_good() {
        let door = Pos::new(3, 1);
        let mut game = with_door("#######\n#@./..#\n#######", door, DoorKind::Timeout);
        assert_eq!(game.timeout_in(), Some(TIMEOUT_TURNS));
        let mut warned = false;
        for _ in 0..TIMEOUT_TURNS {
            let events = game.apply(Action::Wait);
            warned |= events.contains(&Event::TimeoutSoon {
                turns: TIMEOUT_WARNING,
            });
        }
        assert!(warned);
        assert_eq!(game.map().tile(door), Tile::ShutDoor);
        assert_eq!(game.timeout_in(), None);
        assert!(
            !game.visible().is_visible(Pos::new(4, 1)),
            "a shut door blocks sight"
        );
        for _ in 0..20 {
            game.apply(Action::Wait);
        }
        assert_eq!(game.map().tile(door), Tile::ShutDoor, "for good");
    }

    /// A hall with the player at (1, 1).
    const ROOM: &str = "\
##########
#@.......#
#........#
#........#
#........#
##########";

    fn in_room() -> Game {
        let (map, start) = Map::parse(ROOM).unwrap();
        Game::new(1, map, start)
    }

    /// Feature p4-bestiary-a: a Stack Overflow overflows on the last frame
    /// and hits everything next to it, the player included.
    #[test]
    fn stack_overflow_overflows_on_the_last_frame() {
        let mut game = in_room();
        let so = add(
            &mut game,
            Kind::StackOverflow,
            Pos::new(2, 1),
            Ai::Stack { frames: 0 },
        );
        game.entities[so].hp = 100;
        let mut overflowed = false;
        for _ in 0..OVERFLOW_FRAMES {
            let events = game.apply(Action::Move(Dir::E));
            overflowed |= events.iter().any(|e| matches!(e, Event::Overflowed { .. }));
        }
        assert!(overflowed);
        assert_eq!(game.entities[so].frames(), Some(0), "starts again");
        assert!(game.player_hp().0 <= Kind::Player.stats().max_hp - OVERFLOW_DAMAGE);
    }

    /// Feature p4-bestiary-a: a Timeout counts down, shows its burst one
    /// action ahead and hits everything within two tiles.
    #[test]
    fn timeout_goes_off_within_two_tiles() {
        let mut game = in_room();
        // Next to the player it holds still and ticks.
        let t = add(
            &mut game,
            Kind::Timeout,
            Pos::new(2, 2),
            Ai::Countdown { left: 2 },
        );
        let bystander = add(&mut game, Kind::Heisenbug, Pos::new(4, 3), Ai::Heisen);
        game.entities[bystander].asleep = true;
        let full = game.player_hp().0;
        game.apply(Action::Wait);
        assert_eq!(game.intent(t).map(|i| i.kind), Some(IntentKind::Burst));
        let events = game.apply(Action::Wait);
        assert!(events.contains(&Event::Burst {
            entity: t,
            at: Pos::new(2, 2)
        }));
        assert_eq!(game.entities[t].countdown(), Some(TIMEOUT_FUSE));
        assert_eq!(game.player_hp().0, full - TIMEOUT_DAMAGE);
        assert!(
            game.entities
                .get(bystander)
                .is_none_or(|b| b.hp < Kind::Heisenbug.stats().max_hp)
        );
    }

    /// Feature p4-bestiary-a: a Merge Conflict copies each step the other
    /// way round, and walls stop it.
    #[test]
    fn merge_conflict_mirrors_steps() {
        let mut game = in_room();
        let x = add(&mut game, Kind::MergeConflict, Pos::new(6, 3), Ai::Mirror);
        game.apply(Action::Move(Dir::E));
        assert_eq!(game.entities[x].pos, Pos::new(5, 3));
        game.apply(Action::Move(Dir::S));
        assert_eq!(game.entities[x].pos, Pos::new(5, 2));
        game.apply(Action::Wait);
        assert_eq!(game.entities[x].pos, Pos::new(5, 2), "no step, no copy");
        game.apply(Action::Move(Dir::S));
        game.apply(Action::Move(Dir::S));
        assert_eq!(game.entities[x].pos, Pos::new(5, 1), "the wall stops it");
    }

    /// Feature p4-bestiary-a: a Priority Inversion acts only on turns the
    /// player hits something else.
    #[test]
    fn priority_inversion_acts_when_you_hit_something_else() {
        let mut game = in_room();
        let p = add(
            &mut game,
            Kind::PriorityInversion,
            Pos::new(5, 1),
            Ai::Inversion,
        );
        let other = add(&mut game, Kind::Heisenbug, Pos::new(1, 2), Ai::Heisen);
        game.entities[other].asleep = true;
        game.entities[other].hp = 100;
        game.apply(Action::Wait);
        game.apply(Action::Wait);
        assert_eq!(game.entities[p].pos, Pos::new(5, 1));
        game.apply(Action::Move(Dir::S));
        assert_ne!(
            game.entities[p].pos,
            Pos::new(5, 1),
            "it moved while you hit"
        );
    }

    /// Feature p4-bestiary-a: a Spinlock holds a walking player for a turn;
    /// a wait or a blow lets them go.
    #[test]
    fn spinlock_holds_you_until_you_wait_or_hit() {
        let mut game = in_room();
        let l = add(&mut game, Kind::Spinlock, Pos::new(5, 3), Ai::Chase);
        teleport_player(&mut game, Pos::new(4, 3));
        // Just walked up to it.
        game.unspun = false;
        let events = game.apply(Action::Move(Dir::W));
        assert!(events.contains(&Event::Spun { entity: l }));
        assert_eq!(game.player_pos(), Pos::new(4, 3));
        // After the spin the next step is free.
        game.apply(Action::Move(Dir::W));
        assert_eq!(game.player_pos(), Pos::new(3, 3));
        // Asleep, it holds nobody.
        game.entities[l].asleep = true;
        game.entities[l].pos = Pos::new(5, 3);
        teleport_player(&mut game, Pos::new(4, 3));
        game.unspun = false;
        game.apply(Action::Move(Dir::W));
        assert_eq!(game.player_pos(), Pos::new(3, 3));
    }

    /// Feature p4-bestiary-a: a Buffer Overflow's blow carries on to the
    /// tile behind its target.
    #[test]
    fn buffer_overflow_hits_the_tile_behind() {
        let mut game = in_room();
        let v = add(&mut game, Kind::BufferOverflow, Pos::new(3, 1), Ai::Chase);
        let behind = add(&mut game, Kind::Heisenbug, Pos::new(1, 1), Ai::Heisen);
        game.entities[behind].asleep = true;
        teleport_player(&mut game, Pos::new(2, 1));
        game.apply(Action::Wait);
        assert!(game.player_hp().0 < Kind::Player.stats().max_hp);
        assert!(game.entities[behind].hp < Kind::Heisenbug.stats().max_hp);
        let _ = v;
    }

    /// A Timeout boxed in by a leaked block still ticks down and goes off.
    #[test]
    fn a_blocked_timeout_keeps_ticking() {
        let (map, start) = Map::parse("#######\n#@....#\n#######").unwrap();
        let mut game = Game::new(1, map, start);
        let t = add(
            &mut game,
            Kind::Timeout,
            Pos::new(5, 1),
            Ai::Countdown { left: 3 },
        );
        block(&mut game, 4, 1);
        let mut burst = false;
        for _ in 0..4 {
            let events = game.apply(Action::Wait);
            burst |= events.iter().any(|e| matches!(e, Event::Burst { .. }));
        }
        assert!(burst, "{:?}", game.entities[t].countdown());
    }

    /// A Timeout given two actions in one turn (the player wading) ticks
    /// once, so its blast is always shown a turn ahead.
    #[test]
    fn a_timeout_never_goes_off_unannounced() {
        let mut game = in_room();
        let t = add(
            &mut game,
            Kind::Timeout,
            Pos::new(6, 3),
            Ai::Countdown { left: 2 },
        );
        game.fields.add_flood(Pos::new(2, 1), 5);
        let events = game.apply(Action::Move(Dir::E));
        assert!(!events.iter().any(|e| matches!(e, Event::Burst { .. })));
        assert_eq!(game.entities[t].countdown(), Some(1));
        assert_eq!(game.intent(t).map(|i| i.kind), Some(IntentKind::Burst));
    }

    /// A Merge Conflict copies a step once, however many actions it gets.
    #[test]
    fn a_merge_conflict_copies_each_step_once() {
        let mut game = in_room();
        let x = add(&mut game, Kind::MergeConflict, Pos::new(7, 3), Ai::Mirror);
        game.entities[x].haste = 5;
        game.apply(Action::Move(Dir::E));
        assert_eq!(game.entities[x].pos, Pos::new(6, 3), "hasted");
        game.fields.add_flood(Pos::new(3, 1), 5);
        game.apply(Action::Move(Dir::E));
        assert_eq!(game.entities[x].pos, Pos::new(5, 3), "wading");
    }

    /// A thrown hit counts as hitting something else.
    #[test]
    fn a_thrown_hit_sets_off_a_priority_inversion() {
        let mut game = in_room();
        let p = add(
            &mut game,
            Kind::PriorityInversion,
            Pos::new(5, 3),
            Ai::Inversion,
        );
        let other = add(&mut game, Kind::Heisenbug, Pos::new(5, 1), Ai::Heisen);
        game.entities[other].asleep = true;
        game.entities[other].hp = 100;
        let slot = give(&mut game, ItemKind::Coffee);
        game.apply(Action::Throw {
            slot,
            at: Pos::new(5, 1),
        });
        assert!(game.entities[other].hp < 100);
        assert_ne!(game.entities[p].pos, Pos::new(5, 3), "it moved");
    }

    /// The blow that kills a Stack Overflow on its last frame still
    /// overflows.
    #[test]
    fn a_stack_overflow_overflows_as_it_dies() {
        let mut game = in_room();
        let so = add(
            &mut game,
            Kind::StackOverflow,
            Pos::new(2, 1),
            Ai::Stack {
                frames: OVERFLOW_FRAMES - 1,
            },
        );
        game.entities[so].hp = 1;
        let events = game.apply(Action::Move(Dir::E));
        assert!(game.entities.get(so).is_none());
        assert!(events.iter().any(|e| matches!(e, Event::Overflowed { .. })));
        assert_eq!(
            game.player_hp().0,
            Kind::Player.stats().max_hp - OVERFLOW_DAMAGE
        );
    }

    /// A Buffer Overflow's carried-on blow stacks a frame on a Stack
    /// Overflow behind its target.
    #[test]
    fn a_carried_blow_stacks_a_frame() {
        let mut game = in_room();
        add(&mut game, Kind::BufferOverflow, Pos::new(3, 1), Ai::Chase);
        let so = add(
            &mut game,
            Kind::StackOverflow,
            Pos::new(1, 1),
            Ai::Stack { frames: 0 },
        );
        game.entities[so].asleep = true;
        game.entities[so].hp = 100;
        teleport_player(&mut game, Pos::new(2, 1));
        game.apply(Action::Wait);
        assert_eq!(game.entities[so].frames(), Some(1));
    }

    /// Feature p4-bestiary-a: a Garbage Collector eats items and leaked
    /// blocks, and backs away from the player instead of fighting.
    #[test]
    fn garbage_collector_eats_and_keeps_away() {
        let mut game = in_room();
        let g = add(
            &mut game,
            Kind::GarbageCollector,
            Pos::new(6, 3),
            Ai::Collect,
        );
        game.items.insert(Pos::new(8, 3), ItemKind::Coffee);
        game.apply(Action::Wait);
        game.apply(Action::Wait);
        let events = game.apply(Action::Wait);
        assert!(game.items.is_empty(), "{events:?}");
        let next_to = game.entities[g].pos.step(Dir::W);
        teleport_player(&mut game, next_to);
        let before = game.entities[g].pos;
        game.apply(Action::Wait);
        assert!(game.entities[g].pos.chebyshev(game.player_pos()) > 1);
        assert_ne!(game.entities[g].pos, before);
        assert_eq!(game.player_hp().0, Kind::Player.stats().max_hp);
    }

    /// Feature p4-bestiary-a: walls next to where a Bit Rot walks rot into
    /// legacy floor, never the map's edge.
    #[test]
    fn bit_rot_rots_walls_into_legacy_floor() {
        let mut rotted = false;
        for seed in 0..20 {
            let (map, start) = Map::parse(
                "\
###########
#@........#
#.#######.#
#.........#
###########",
            )
            .unwrap();
            let mut game = Game::new(seed, map, start);
            add(&mut game, Kind::BitRot, Pos::new(8, 3), Ai::Chase);
            for _ in 0..6 {
                for e in game.apply(Action::Wait) {
                    if let Event::Rotted { at } = e {
                        rotted = true;
                        assert_eq!(game.map().tile(at), Tile::Legacy);
                        assert!(at.x > 0 && at.y > 0 && at.x < 10 && at.y < 4);
                    }
                }
            }
        }
        assert!(rotted);
    }

    /// Feature p4-bestiary-b: below half health a Kernel Panic shows its
    /// panic an action ahead, then hits everything it sees, once.
    #[test]
    fn kernel_panic_panics_once_below_half() {
        let mut game = in_room();
        let k = add(
            &mut game,
            Kind::KernelPanic,
            Pos::new(2, 1),
            Ai::Panic {
                left: None,
                spent: false,
            },
        );
        game.entities[k].hp = 6;
        let far = add(&mut game, Kind::Heisenbug, Pos::new(7, 4), Ai::Heisen);
        game.entities[far].asleep = true;
        game.entities[far].hp = 100;
        game.apply(Action::Move(Dir::E));
        assert_eq!(
            game.intent(k).map(|i| i.kind),
            Some(IntentKind::Panic { actions_left: 1 }),
            "shown an action ahead"
        );
        let events = game.apply(Action::Wait);
        assert!(events.contains(&Event::Panicked {
            entity: k,
            at: Pos::new(2, 1)
        }));
        assert_eq!(game.entities[far].hp, 100 - PANIC_DAMAGE);
        let mut events = Vec::new();
        game.harm(k, 1, Cause::Fire, false, &mut events);
        assert!(
            matches!(
                game.entities[k].ai,
                Ai::Panic {
                    left: None,
                    spent: true
                }
            ),
            "only once"
        );
    }

    /// Feature p4-bestiary-b: a Daemon can't be seen until it is next to
    /// the player, and walks towards the last noise it heard.
    #[test]
    fn daemon_is_unseen_and_follows_noise() {
        let mut game = in_room();
        let d = add(&mut game, Kind::Daemon, Pos::new(8, 4), Ai::Lurk);
        assert!(game.visible().is_visible(Pos::new(8, 4)));
        assert!(!game.shows(d), "in sight but unseen");
        game.apply(Action::Wait);
        assert_eq!(game.entities[d].pos, Pos::new(8, 4), "no noise, no move");
        let mut events = Vec::new();
        game.make_noise(game.player_pos(), 20, &mut events);
        for _ in 0..10 {
            if game.entities[d].pos.chebyshev(game.player_pos()) == 1 {
                break;
            }
            assert!(!game.shows(d));
            game.apply(Action::Wait);
        }
        assert_eq!(game.entities[d].pos.chebyshev(game.player_pos()), 1);
        assert!(game.shows(d), "next to you, it shows");
    }

    /// Feature p4-bestiary-b: a Thundering Herd comes as a sleeping group,
    /// and when one wakes they all do.
    #[test]
    fn thundering_herd_wakes_together() {
        let mut game = in_room();
        let room = Rect {
            x: 4,
            y: 1,
            w: 5,
            h: 4,
        };
        let herd = game.place_bug(Kind::ThunderingHerd, room, Pos::new(1, 4));
        assert_eq!(herd.len(), HERD_SIZE);
        game.put_some_to_sleep();
        assert!(herd.iter().all(|h| game.entities[*h].asleep));
        let mut events = Vec::new();
        let first = game.entities[herd[0]].pos;
        game.make_noise(first, 0, &mut events);
        assert!(herd.iter().all(|h| !game.entities[*h].asleep));
        let woke = events
            .iter()
            .filter(|e| matches!(e, Event::Woke { .. }))
            .count();
        assert_eq!(woke, HERD_SIZE);
    }

    /// Feature p4-bestiary-b: a Load Balancer shares the damage it takes
    /// evenly with the bugs near it.
    #[test]
    fn load_balancer_shares_damage() {
        let mut game = in_room();
        let lb = add(&mut game, Kind::LoadBalancer, Pos::new(4, 2), Ai::Chase);
        let near = add(&mut game, Kind::Heisenbug, Pos::new(5, 3), Ai::Heisen);
        let edge = add(&mut game, Kind::Heisenbug, Pos::new(6, 2), Ai::Heisen);
        let far = add(&mut game, Kind::Heisenbug, Pos::new(8, 4), Ai::Heisen);
        for id in [lb, near, edge, far] {
            game.entities[id].hp = 100;
        }
        let mut events = Vec::new();
        game.harm(lb, 10, Cause::Fire, false, &mut events);
        assert_eq!(game.entities[near].hp, 97);
        assert_eq!(game.entities[edge].hp, 97);
        assert_eq!(game.entities[far].hp, 100, "too far to share");
        assert_eq!(game.entities[lb].hp, 96, "keeps the rest");
        let shared = events
            .iter()
            .filter(|e| matches!(e, Event::Shared { .. }))
            .count();
        assert_eq!(shared, 2);
    }

    /// Feature p4-bestiary-b: when a Regression dies, the last bug the
    /// player killed on this depth comes back.
    #[test]
    fn regression_brings_back_the_last_kill() {
        let mut game = in_room();
        let first = add(&mut game, Kind::Heisenbug, Pos::new(2, 1), Ai::Heisen);
        game.entities[first].hp = 1;
        let r = add(&mut game, Kind::Regression, Pos::new(2, 2), Ai::Chase);
        game.entities[r].asleep = true;
        game.entities[r].hp = 1;
        game.apply(Action::Move(Dir::E));
        assert!(!game.entities.contains_key(first));
        let events = game.apply(Action::Move(Dir::SE));
        assert!(!game.entities.contains_key(r));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Regressed {
                kind: Kind::Heisenbug,
                at,
                ..
            } if *at == Pos::new(2, 1)
        )));
        assert!(
            game.entities
                .values()
                .any(|e| e.kind == Kind::Heisenbug && e.pos == Pos::new(2, 1))
        );
        assert_eq!(game.last_killed, None, "used up");
    }

    /// A Kernel Panic armed while the player wades still waits a turn, so
    /// its panic shows first.
    #[test]
    fn a_kernel_panic_never_goes_off_unannounced() {
        let mut game = in_room();
        let k = add(
            &mut game,
            Kind::KernelPanic,
            Pos::new(3, 1),
            Ai::Panic {
                left: Some(2),
                spent: false,
            },
        );
        game.entities[k].hp = 100;
        game.fields.add_flood(Pos::new(1, 2), 5);
        let events = game.apply(Action::Move(Dir::S));
        assert!(!events.iter().any(|e| matches!(e, Event::Panicked { .. })));
        assert_eq!(
            game.intent(k).map(|i| i.kind),
            Some(IntentKind::Panic { actions_left: 1 })
        );
    }

    /// Fog blocks a Kernel Panic's sight like the player's.
    #[test]
    fn a_kernel_panic_cannot_see_through_fog() {
        let mut game = in_room();
        let k = add(
            &mut game,
            Kind::KernelPanic,
            Pos::new(8, 1),
            Ai::Panic {
                left: Some(1),
                spent: false,
            },
        );
        game.entities[k].hp = 100;
        for y in 1..=4 {
            game.fields.add_fog(Pos::new(5, y), FOG_MAX);
        }
        let full = game.player_hp().0;
        let events = game.apply(Action::Wait);
        assert!(events.iter().any(|e| matches!(e, Event::Panicked { .. })));
        assert_eq!(game.player_hp().0, full);
    }

    /// A Regression brings no Fork Bomb back past the cap.
    #[test]
    fn a_regression_keeps_to_the_fork_bomb_cap() {
        let mut game = in_room();
        for x in 0..MAX_FORK_BOMBS {
            let b = add(
                &mut game,
                Kind::ForkBomb,
                Pos::new(2 + i32::try_from(x).unwrap(), 4),
                Ai::Fork {
                    fuse: FORK_FUSE,
                    spot: None,
                },
            );
            game.entities[b].asleep = true;
        }
        let mut events = Vec::new();
        game.regress(Kind::ForkBomb, Pos::new(6, 2), &mut events);
        assert_eq!(game.fork_bombs(), MAX_FORK_BOMBS);
        assert!(events.is_empty());
    }

    /// A Timeout's blast goes on when shared damage kills the Timeout.
    #[test]
    fn a_timeout_blast_survives_its_source() {
        let mut game = in_room();
        let t = add(
            &mut game,
            Kind::Timeout,
            Pos::new(5, 2),
            Ai::Countdown { left: 1 },
        );
        game.entities[t].hp = 1;
        let lb = add(&mut game, Kind::LoadBalancer, Pos::new(6, 2), Ai::Chase);
        game.entities[lb].asleep = true;
        game.entities[lb].hp = 100;
        let far = add(&mut game, Kind::Heisenbug, Pos::new(7, 4), Ai::Heisen);
        game.entities[far].asleep = true;
        game.entities[far].hp = 100;
        let mut events = Vec::new();
        game.burst(t, &mut events);
        assert!(!game.entities.contains_key(t), "the shared hit killed it");
        assert!(game.entities[far].hp < 100, "the blast went on");
    }

    /// Feature p4-bestiary-b: Spaghetti Code tangles the floor it leaves,
    /// and stepping onto a tangle takes two turns.
    #[test]
    fn spaghetti_code_tangles_the_floor() {
        let mut game = in_room();
        let j = add(&mut game, Kind::SpaghettiCode, Pos::new(6, 3), Ai::Chase);
        let events = game.apply(Action::Wait);
        assert!(events.contains(&Event::Tangled { at: Pos::new(6, 3) }));
        assert_ne!(game.entities[j].pos, Pos::new(6, 3));
        assert_eq!(game.map().tile(Pos::new(6, 3)), Tile::Tangle);
        let bug_moves = |tangled: bool| {
            let (mut game, bug) = with_loop(ARENA, &[(4, 1), (5, 1), (5, 2), (4, 2)]);
            if tangled {
                game.map.set(Pos::new(2, 1), Tile::Tangle);
            }
            game.apply(Action::Move(Dir::E))
                .iter()
                .filter(|e| matches!(e, Event::Moved { entity, .. } if *entity == bug))
                .count()
        };
        assert_eq!(bug_moves(false), 1);
        assert_eq!(bug_moves(true), 2);
    }

    /// Feature p4-bestiary-b: a Cache Poisoning turns known items back into
    /// unknown packages, and leaves packages known to be malicious alone.
    #[test]
    fn cache_poisoning_turns_known_items_unknown() {
        let mut game = in_room();
        game.identified[PackageKind::Malware.index()] = true;
        add(&mut game, Kind::CachePoisoning, Pos::new(5, 3), Ai::Poison);
        game.items.insert(Pos::new(6, 3), ItemKind::Coffee);
        game.items
            .insert(Pos::new(4, 3), ItemKind::Package(PackageKind::Malware));
        let events = game.apply(Action::Wait);
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Poisoned { at, .. } if *at == Pos::new(6, 3)
        )));
        let Some(ItemKind::Package(p)) = game.items.get(&Pos::new(6, 3)).copied() else {
            panic!("the coffee is a package now");
        };
        assert!(!game.is_identified(p), "and an unknown one");
        assert_eq!(
            game.items.get(&Pos::new(4, 3)),
            Some(&ItemKind::Package(PackageKind::Malware))
        );
    }

    /// Feature p4-bestiary-b: nothing kills Legacy Code, it never holds a
    /// transaction shut, and it never spawns in a transaction room.
    #[test]
    fn legacy_code_cannot_be_killed() {
        let mut game = in_room();
        let a = add(&mut game, Kind::LegacyCode, Pos::new(2, 1), Ai::Chase);
        let full = game.entities[a].hp;
        for _ in 0..3 {
            let events = game.apply(Action::Move(Dir::E));
            assert!(events.iter().any(|e| matches!(
                e,
                Event::Attacked { target, damage: 0, .. } if *target == a
            )));
        }
        let mut events = Vec::new();
        game.harm(a, 1_000, Cause::Fire, false, &mut events);
        assert_eq!(game.entities[a].hp, full);

        let (map, start) = Map::parse(
            "\
#########
#@./....#
###.#####
#########",
        )
        .unwrap();
        let mut game = Game::new(1, map, start);
        let door = Pos::new(3, 1);
        game.doors.insert(door, Door::new(DoorKind::Lock));
        let lock = Rect {
            x: 4,
            y: 1,
            w: 4,
            h: 1,
        };
        game.locks.push(lock);
        let a = add(&mut game, Kind::LegacyCode, Pos::new(7, 1), Ai::Chase);
        game.entities[a].asleep = true;
        for _ in 0..3 {
            game.apply(Action::Move(Dir::E));
        }
        assert_eq!(game.map().tile(door), Tile::Door, "nothing to commit");
        assert!(
            game.place_bug(Kind::LegacyCode, lock, Pos::new(1, 1))
                .is_empty()
        );
    }

    /// Feature p4-layers: Kernel space hurts anything without root, and
    /// sudo is root.
    #[test]
    fn kernel_space_hurts_all_but_root() {
        let (map, start) = Map::parse(
            "\
######
#@%%.#
#....#
######",
        )
        .unwrap();
        let mut game = Game::new(1, map, start);
        let full = game.player_hp().0;
        game.apply(Action::Move(Dir::E));
        assert_eq!(game.player_hp().0, full - PRIVILEGED_DAMAGE);
        game.sudo_turns = 5;
        game.apply(Action::Wait);
        assert_eq!(game.player_hp().0, full - PRIVILEGED_DAMAGE, "root is safe");
        let bug = add(&mut game, Kind::InfiniteLoop, Pos::new(3, 1), Ai::Heisen);
        game.entities[bug].asleep = true;
        game.entities[bug].hp = 1;
        let events = game.apply(Action::Wait);
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Died {
                killer: Cause::Privileged,
                ..
            }
        )));
        game.sudo_turns = 0;
        game.entities[game.player].hp = 1;
        game.apply(Action::Wait);
        assert_eq!(game.killer(), Some(Cause::Privileged));
    }

    #[test]
    fn malicious_packages_ring_you_with_fire_or_summon() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let id = game.player;
        game.entities[id].hp = 3;
        let me = game.player_pos();
        let slot = give(&mut game, pkg(PackageKind::Malware));
        game.apply(Action::Use { slot, dir: None });
        assert!(!game.fields().is_burning(me), "never under the player");
        assert!(game.fields().is_burning(me.step(Dir::E)));
        assert!(game.fields().is_burning(me.step(Dir::SE)));
        // Standing still in the eye of the fire is safe on plain floor.
        game.apply(Action::Wait);
        assert_eq!(game.player_hp().0, 3);
        // Walking into it is not.
        game.apply(Action::Move(Dir::E));
        assert!(game.is_over());
        assert_eq!(game.killer(), Some(Cause::Fire));
        assert!(matches!(
            game.history().last().map(|f| f.what),
            Some(FrameKind::Hurt {
                by: Cause::Fire,
                damage: 3
            })
        ));

        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let id = game.player;
        game.entities[id].hp = 1;

        let slot = give(&mut game, pkg(PackageKind::DependencyConfusion));
        game.apply(Action::Use { slot, dir: None });
        let np = game
            .entities()
            .find(|(_, e)| e.kind == Kind::NullPointer)
            .expect("a NullPointer appears");
        assert_eq!(np.1.pos.chebyshev(game.player_pos()), 1);
        assert_eq!(game.player_hp().0, 1, "it waits a turn before it hits");
    }

    #[test]
    fn cron_job_doubles_and_cryptominer_halves_player_actions() {
        // Count bug moves per player action: haste halves them, slow doubles.
        let moves_per_wait = |package: Option<PackageKind>| {
            let (mut game, bug) = with_loop(ARENA, &[(4, 1), (5, 1), (5, 2), (4, 2)]);
            if let Some(p) = package {
                let slot = give(&mut game, pkg(p));
                game.apply(Action::Use { slot, dir: None });
            }
            let mut moves = 0;
            for _ in 0..4 {
                moves += game
                    .apply(Action::Wait)
                    .iter()
                    .filter(|e| matches!(e, Event::Moved { entity, .. } if *entity == bug))
                    .count();
            }
            moves
        };
        assert_eq!(moves_per_wait(None), 4);
        assert_eq!(moves_per_wait(Some(PackageKind::CronJob)), 2);
        assert_eq!(moves_per_wait(Some(PackageKind::Cryptominer)), 8);
    }

    #[test]
    fn rollback_moves_the_player_to_a_free_tile() {
        let mut game = Game::new_run(4);
        let before = game.player_pos();
        let slot = give(&mut game, pkg(PackageKind::Rollback));
        game.apply(Action::Use { slot, dir: None });
        let after = game.player_pos();
        assert_ne!(after, before);
        assert!(game.map().tile(after).is_walkable());
    }

    #[test]
    fn the_rubber_duck_identifies_one_package_and_is_used_up() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let duck = give(&mut game, ItemKind::RubberDuck);
        let coffee = give(&mut game, ItemKind::Coffee);
        let package = give(&mut game, pkg(PackageKind::Malware));
        assert_eq!(
            game.apply(Action::Use {
                slot: duck,
                dir: None
            }),
            vec![Event::ItemRefused {
                reason: Refusal::NeedsTarget
            }]
        );
        assert_eq!(
            game.apply(Action::Identify {
                duck,
                target: coffee
            }),
            vec![Event::ItemRefused {
                reason: Refusal::NotAPackage
            }]
        );
        let events = game.apply(Action::Identify {
            duck,
            target: package,
        });
        assert!(events.contains(&Event::Identified {
            package: PackageKind::Malware
        }));
        assert!(game.is_identified(PackageKind::Malware));
        assert_eq!(
            game.inventory(),
            [ItemKind::Coffee, pkg(PackageKind::Malware)]
        );
    }

    const FIELD: &str = "\
############
#@.........#
#..........#
#......#...#
############";

    fn field_game() -> Game {
        let (map, start) = Map::parse(FIELD).unwrap();
        Game::new(1, map, start)
    }

    #[test]
    fn a_thrown_tool_flies_to_the_target_and_lands() {
        let mut game = field_game();
        let slot = give(&mut game, ItemKind::Coffee);
        let at = Pos::new(5, 1);
        let events = game.apply(Action::Throw { slot, at });
        assert_eq!(
            events[0],
            Event::Thrown {
                item: ItemKind::Coffee,
                to: at
            }
        );
        assert_eq!(game.items().collect::<Vec<_>>(), [(at, ItemKind::Coffee)]);
        assert!(game.inventory().is_empty());
    }

    #[test]
    fn a_thrown_tool_stops_at_the_first_bug_and_bonks_it() {
        let mut game = field_game();
        let bug = add(
            &mut game,
            Kind::MemoryLeak,
            Pos::new(4, 1),
            Ai::Leak { next: None },
        );
        let slot = give(&mut game, ItemKind::RmRf);
        let events = game.apply(Action::Throw {
            slot,
            at: Pos::new(8, 1),
        });
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Attacked { target, damage: 1, .. } if *target == bug
        )));
        assert_eq!(
            game.items().collect::<Vec<_>>(),
            [(Pos::new(3, 1), ItemKind::RmRf)],
            "lands in front of the bug"
        );
    }

    #[test]
    fn throws_out_of_sight_or_range_are_refused() {
        let mut game = field_game();
        let slot = give(&mut game, ItemKind::Coffee);
        for at in [game.player_pos(), Pos::new(10, 3), Pos::new(30, 30)] {
            let far = game.player_pos().chebyshev(at) > THROW_RANGE || at == game.player_pos();
            if far || !game.visible().is_visible(at) {
                assert_eq!(
                    game.apply(Action::Throw { slot, at }),
                    vec![Event::ItemRefused {
                        reason: Refusal::OutOfRange
                    }]
                );
            }
        }
        assert_eq!(game.inventory().len(), 1);
    }

    #[test]
    fn a_thrown_package_shatters_on_the_first_bug_and_hits_its_neighbours() {
        let mut game = field_game();
        let a = add(
            &mut game,
            Kind::NullPointer,
            Pos::new(5, 1),
            Ai::Blink {
                charge: 0,
                target: None,
            },
        );
        let b = add(
            &mut game,
            Kind::NullPointer,
            Pos::new(6, 2),
            Ai::Blink {
                charge: 0,
                target: None,
            },
        );
        let far = add(
            &mut game,
            Kind::NullPointer,
            Pos::new(9, 1),
            Ai::Blink {
                charge: 0,
                target: None,
            },
        );
        for id in [a, b, far] {
            game.entities[id].hp = 1;
        }
        let slot = give(&mut game, pkg(PackageKind::Hotfix));
        let events = game.apply(Action::Throw {
            slot,
            at: Pos::new(9, 1),
        });
        assert!(events.contains(&Event::Shattered {
            package: PackageKind::Hotfix,
            at: Pos::new(5, 1)
        }));
        assert_eq!(game.entity(a).map(|e| e.hp), Some(4), "healed");
        assert_eq!(game.entity(b).map(|e| e.hp), Some(4));
        assert_eq!(game.entity(far).map(|e| e.hp), Some(1), "out of the blast");
        assert!(game.is_identified(PackageKind::Hotfix), "seen breaking");
        assert_eq!(game.player_hp(), (20, 20));
    }

    #[test]
    fn a_thrown_cryptominer_slows_the_bugs_it_hits() {
        let (mut game, bug) = with_loop(ARENA, &[(4, 1), (5, 1), (5, 2), (4, 2)]);
        let slot = give(&mut game, pkg(PackageKind::Cryptominer));
        game.apply(Action::Throw {
            slot,
            at: Pos::new(4, 1),
        });
        assert!(game.entity(bug).unwrap().slow > 0);
        let moves: usize = (0..4)
            .map(|_| {
                game.apply(Action::Wait)
                    .iter()
                    .filter(|e| matches!(e, Event::Moved { entity, .. } if *entity == bug))
                    .count()
            })
            .sum();
        assert_eq!(moves, 2, "half speed");
    }

    #[test]
    fn generated_levels_have_items_off_the_start_and_stairs() {
        for seed in 0..50 {
            let game = Game::new_run(seed);
            let stairs = find(game.map(), Tile::StairsDown);
            let items: Vec<_> = game.items().collect();
            assert!(!items.is_empty(), "seed {seed}");
            for (pos, _) in items {
                assert!(game.map().tile(pos).is_walkable());
                assert_ne!(pos, game.player_pos());
                assert_ne!(pos, stairs);
            }
        }
    }

    #[test]
    fn sandbox_parses_and_starts_on_floor() {
        let game = Game::sandbox(42).unwrap();
        assert!(game.map().tile(game.player_pos()).is_walkable());
    }

    #[test]
    fn same_commands_same_state() {
        let script = [
            Action::Move(Dir::E),
            Action::Move(Dir::N),
            Action::Wait,
            Action::Move(Dir::W),
        ];
        let mut a = Game::sandbox(5).unwrap();
        let mut b = Game::sandbox(5).unwrap();
        let ea: Vec<_> = script.iter().flat_map(|x| a.apply(*x)).collect();
        let eb: Vec<_> = script.iter().flat_map(|x| b.apply(*x)).collect();
        assert_eq!(ea, eb);
        assert_eq!(a.player_pos(), b.player_pos());
    }

    fn block(game: &mut Game, x: i32, y: i32) -> EntityId {
        let owner = game.player;
        add(game, Kind::LeakedBlock, Pos::new(x, y), Ai::Block { owner })
    }

    #[test]
    fn thrown_malware_burns_whatever_stays_in_it_from_the_next_turn() {
        let mut game = field_game();
        let a = block(&mut game, 6, 1);
        let b = block(&mut game, 7, 2);
        let far = block(&mut game, 9, 1);
        let slot = give(&mut game, pkg(PackageKind::Malware));
        game.apply(Action::Throw {
            slot,
            at: Pos::new(9, 1),
        });
        assert!(game.fields().is_burning(Pos::new(6, 1)));
        assert!(game.fields().is_burning(Pos::new(7, 2)));
        assert!(game.entity(a).is_some(), "fresh fire burns nobody yet");
        let events = game.apply(Action::Wait);
        assert!(events.contains(&Event::Burned {
            entity: a,
            kind: Kind::LeakedBlock,
            damage: FIRE_DAMAGE
        }));
        assert!(events.contains(&Event::Died {
            entity: b,
            kind: Kind::LeakedBlock,
            killer: Cause::Fire,
            at: Pos::new(7, 2),
        }));
        assert!(game.entity(a).is_none() && game.entity(b).is_none());
        assert!(game.entity(far).is_some());
        assert!(
            !game
                .history()
                .iter()
                .any(|f| matches!(f.what, FrameKind::Killed { .. })),
            "fire kills are nobody's"
        );
    }

    #[test]
    fn wading_through_a_flood_gives_bugs_a_second_turn() {
        let bug_moves = |flooded: bool| {
            let (mut game, bug) = with_loop(ARENA, &[(4, 1), (5, 1), (5, 2), (4, 2)]);
            if flooded {
                game.fields.add_flood(Pos::new(2, 1), 5);
            }
            game.apply(Action::Move(Dir::E))
                .iter()
                .filter(|e| matches!(e, Event::Moved { entity, .. } if *entity == bug))
                .count()
        };
        assert_eq!(bug_moves(false), 1);
        assert_eq!(bug_moves(true), 2);
    }

    #[test]
    fn a_memory_dump_hides_the_room_behind_its_fog() {
        let mut game = field_game();
        let behind = Pos::new(8, 2);
        assert!(game.visible().is_visible(behind));
        let slot = give(&mut game, pkg(PackageKind::MemoryDump));
        game.apply(Action::Throw {
            slot,
            at: Pos::new(4, 2),
        });
        assert!(game.fields().blocks_sight(Pos::new(4, 2)));
        assert!(
            !game.visible().is_visible(Pos::new(4, 2)),
            "fog hides its own cell"
        );
        assert!(!game.visible().is_visible(behind));
        assert!(game.is_identified(PackageKind::MemoryDump));
    }

    #[test]
    fn a_data_migration_puts_out_a_fire() {
        let mut game = field_game();
        for x in 4..=6 {
            game.fields.ignite(Pos::new(x, 2), FIRE_MAX_TURNS);
        }
        let slot = give(&mut game, pkg(PackageKind::DataMigration));
        game.apply(Action::Throw {
            slot,
            at: Pos::new(5, 2),
        });
        assert!((4..=6).all(|x| !game.fields().is_burning(Pos::new(x, 2))));
        assert!(game.fields().is_flooded(Pos::new(5, 2)));
    }

    #[test]
    fn each_depth_starts_calm() {
        let mut game = Game::new_run(3);
        let here = game.player_pos();
        game.fields.add_fog(here, FOG_MAX);
        let stairs = find(game.map(), Tile::StairsDown);
        teleport_player(&mut game, stairs);
        game.apply(Action::Descend);
        assert!(game.fields().is_calm());
    }

    const DORM: &str = "\
####################
#@.................#
#..................#
#..................#
####################";

    fn sleeper(game: &mut Game, x: i32, y: i32) -> EntityId {
        let id = add(
            game,
            Kind::NullPointer,
            Pos::new(x, y),
            Ai::Blink {
                charge: 0,
                target: None,
            },
        );
        game.entities[id].asleep = true;
        id
    }

    fn woke(events: &[Event], id: EntityId) -> bool {
        events
            .iter()
            .any(|e| matches!(e, Event::Woke { entity, .. } if *entity == id))
    }

    #[test]
    fn a_sleeping_bug_does_nothing_and_says_so() {
        let (map, start) = Map::parse(DORM).unwrap();
        let mut game = Game::new(1, map, start);
        let bug = sleeper(&mut game, 10, 2);
        assert_eq!(game.intent(bug).map(|i| i.kind), Some(IntentKind::Sleep));
        for _ in 0..10 {
            game.apply(Action::Wait);
        }
        assert_eq!(game.entity(bug).map(|e| e.pos), Some(Pos::new(10, 2)));
        assert!(game.entity(bug).is_some_and(|e| e.asleep));
    }

    #[test]
    fn a_bug_out_of_earshot_stays_asleep_and_footsteps_close_by_wake_it() {
        let (map, start) = Map::parse(DORM).unwrap();
        let mut game = Game::new(1, map, start);
        let bug = sleeper(&mut game, 12, 2);
        // Walk east along the top row until three steps away: still asleep.
        for _ in 0..8 {
            let events = game.apply(Action::Move(Dir::E));
            assert!(!woke(&events, bug), "at {:?}", game.player_pos());
        }
        assert_eq!(game.player_pos(), Pos::new(9, 1));
        // One more step puts the footstep within earshot.
        let events = game.apply(Action::Move(Dir::E));
        assert!(woke(&events, bug));
        assert!(game.entity(bug).is_some_and(|e| !e.asleep));
    }

    #[test]
    fn walls_muffle_noise() {
        let (map, start) = Map::parse(
            "\
#########
#@..#...#
#...#...#
#...#...#
#...#...#
##..#####
#########",
        )
        .unwrap();
        let mut game = Game::new(1, map, start);
        // Two cells away through the wall, but a long way round.
        let bug = sleeper(&mut game, 5, 1);
        teleport_player(&mut game, Pos::new(2, 1));
        let events = game.apply(Action::Move(Dir::E));
        assert!(!woke(&events, bug));
    }

    #[test]
    fn a_thrown_item_wakes_bugs_near_where_it_lands() {
        let (map, start) = Map::parse(DORM).unwrap();
        let mut game = Game::new(1, map, start);
        let near = sleeper(&mut game, 12, 3);
        let far = sleeper(&mut game, 18, 1);
        let slot = give(&mut game, ItemKind::Coffee);
        let events = game.apply(Action::Throw {
            slot,
            at: Pos::new(8, 3),
        });
        assert!(woke(&events, near));
        assert!(!woke(&events, far));
    }

    #[test]
    fn hitting_a_sleeping_bug_wakes_it() {
        let (map, start) = Map::parse(DORM).unwrap();
        let mut game = Game::new(1, map, start);
        let bug = add(
            &mut game,
            Kind::MemoryLeak,
            Pos::new(2, 1),
            Ai::Leak { next: None },
        );
        game.entities[bug].asleep = true;
        let events = game.apply(Action::Move(Dir::E));
        assert!(woke(&events, bug));
    }

    #[test]
    fn a_null_pointer_out_of_sight_hunts_a_noise() {
        let (map, start) = Map::parse(
            "\
###########
#@..#.....#
#...#.....#
#.........#
###########",
        )
        .unwrap();
        let mut game = Game::new(4, map, start);
        let np = add(
            &mut game,
            Kind::NullPointer,
            Pos::new(9, 1),
            Ai::Blink {
                charge: 0,
                target: None,
            },
        );
        assert!(!game.visible().is_visible(Pos::new(9, 1)));
        let landing = Pos::new(3, 3);
        let slot = give(&mut game, ItemKind::Coffee);
        game.apply(Action::Throw { slot, at: landing });
        assert_eq!(game.entities[np].heard, Some(landing));
        let before = Pos::new(9, 1).chebyshev(landing);
        // Charge, then blink: it lands closer to the noise than it was.
        let mut gap = before;
        for _ in 0..BLINK_CHARGE + 1 {
            game.apply(Action::Wait);
            if let Some(e) = game.entity(np) {
                gap = gap.min(e.pos.chebyshev(landing));
            }
        }
        assert!(gap <= 2, "from {before} to {gap}");
    }

    #[test]
    fn new_depths_have_some_bugs_asleep() {
        let asleep: usize = (0..20)
            .map(|seed| {
                Game::new_run(seed)
                    .entities()
                    .filter(|(_, e)| e.asleep)
                    .count()
            })
            .sum();
        assert!(asleep > 0);
    }

    const TWO_ROOMS: &str = "\
###############
#@....#.......#
#.....#.......#
#.............#
###############";

    #[test]
    fn a_heisenbug_moves_only_while_unseen() {
        let (map, start) = Map::parse(TWO_ROOMS).unwrap();
        let mut game = Game::new(1, map, start);
        let bug = add(&mut game, Kind::Heisenbug, Pos::new(12, 1), Ai::Heisen);
        assert!(!game.visible().is_visible(Pos::new(12, 1)));
        // Unseen, it creeps closer until it comes into view.
        let mut seen_at = None;
        for _ in 0..20 {
            game.apply(Action::Wait);
            let pos = game.entity(bug).unwrap().pos;
            if game.visible().is_visible(pos) {
                seen_at = Some(pos);
                break;
            }
        }
        let seen_at = seen_at.expect("it walks into view");
        assert_eq!(game.intent(bug).map(|i| i.kind), Some(IntentKind::Frozen));
        // Watched, it doesn't move.
        for _ in 0..5 {
            game.apply(Action::Wait);
        }
        assert_eq!(game.entity(bug).unwrap().pos, seen_at);
    }

    #[test]
    fn a_watched_heisenbug_still_hits_when_adjacent() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        add(&mut game, Kind::Heisenbug, Pos::new(2, 2), Ai::Heisen);
        game.apply(Action::Wait);
        assert!(game.player_hp().0 < 20);
    }

    #[test]
    fn an_off_by_one_hits_two_tiles_away_in_a_line_and_never_adjacent() {
        let (map, start) = Map::parse(HALL).unwrap();
        // Two away in a straight line: it lunges.
        let mut game = Game::new(1, map.clone(), start);
        let obo = add(&mut game, Kind::OffByOne, Pos::new(3, 1), Ai::Lunge);
        assert_eq!(
            game.intent(obo),
            Some(Intent {
                target: game.player_pos(),
                kind: IntentKind::Attack
            })
        );
        game.apply(Action::Wait);
        assert!(game.player_hp().0 < 20);

        // Adjacent: it steps back to two away in a line instead of hitting.
        let mut game = Game::new(1, map.clone(), start);
        let obo = add(&mut game, Kind::OffByOne, Pos::new(2, 2), Ai::Lunge);
        game.apply(Action::Wait);
        assert_eq!(game.player_hp().0, 20);
        let at = game.entity(obo).unwrap().pos;
        let (dx, dy) = (at.x - 1, at.y - 1);
        assert_eq!(at.chebyshev(Pos::new(1, 1)), 2);
        assert!(dx % 2 == 0 && dy % 2 == 0, "{at:?} is in line");

        // A knight's move away is not a line: it closes in, no hit.
        let mut game = Game::new(1, map, start);
        let obo = add(&mut game, Kind::OffByOne, Pos::new(3, 2), Ai::Lunge);
        assert_eq!(game.intent(obo).map(|i| i.kind), Some(IntentKind::Step));
    }

    #[test]
    fn a_flaky_test_that_isnt_there_cant_be_hit_or_block() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let flaky = add(
            &mut game,
            Kind::FlakyTest,
            Pos::new(2, 1),
            Ai::Flaky { here: false },
        );
        assert_eq!(game.intent(flaky).map(|i| i.kind), Some(IntentKind::Absent));
        // Walking "into" it walks onto its tile.
        let events = game.apply(Action::Move(Dir::E));
        assert!(!events.iter().any(|e| matches!(e, Event::Attacked { .. })));
        assert_eq!(game.player_pos(), Pos::new(2, 1));
        // It can't come back where the player stands.
        assert!(game.entity(flaky).is_some_and(|e| !e.is_present()));
    }

    #[test]
    fn a_flaky_test_comes_and_goes() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let flaky = add(
            &mut game,
            Kind::FlakyTest,
            Pos::new(8, 3),
            Ai::Flaky { here: true },
        );
        game.entities[game.player].hp = 1_000;
        let (mut here, mut gone) = (0, 0);
        for _ in 0..40 {
            game.apply(Action::Wait);
            match game.entity(flaky).map(Entity::is_present) {
                Some(true) => here += 1,
                Some(false) => gone += 1,
                None => {}
            }
        }
        assert!(here > 5 && gone > 5, "{here} here, {gone} gone");
    }

    fn pair(game: &mut Game, kind: Kind, a: Pos, b: Pos) -> (EntityId, EntityId) {
        let placeholder = game.player;
        let first = add(
            game,
            kind,
            a,
            Ai::Pair {
                partner: placeholder,
            },
        );
        let second = add(game, kind, b, Ai::Pair { partner: first });
        game.entities[first].ai = Ai::Pair { partner: second };
        (first, second)
    }

    #[test]
    fn killing_one_race_condition_speeds_up_the_other() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let (a, b) = pair(
            &mut game,
            Kind::RaceCondition,
            Pos::new(2, 1),
            Pos::new(8, 3),
        );
        game.entities[a].hp = 1;
        let events = game.apply(Action::Move(Dir::E));
        assert!(game.entity(a).is_none());
        assert!(events.contains(&Event::Sped {
            entity: b,
            kind: Kind::RaceCondition
        }));
        // From now on it takes two steps for each of the player's turns.
        let before = game.entity(b).unwrap().pos;
        let moves = game
            .apply(Action::Wait)
            .iter()
            .filter(|e| matches!(e, Event::Moved { entity, .. } if *entity == b))
            .count();
        assert_eq!(moves, 2, "from {before:?}");
    }

    #[test]
    fn deadlocks_next_to_each_other_are_stuck() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let (a, b) = pair(&mut game, Kind::Deadlock, Pos::new(2, 2), Pos::new(3, 2));
        assert_eq!(game.intent(a).map(|i| i.kind), Some(IntentKind::Deadlocked));
        for _ in 0..5 {
            game.apply(Action::Wait);
        }
        assert_eq!(game.player_hp().0, 20, "stuck, even next to the player");
        assert_eq!(game.entity(b).unwrap().pos, Pos::new(3, 2));
    }

    #[test]
    fn deadlocks_apart_hunt_and_lock_when_they_meet_in_a_corridor() {
        let (map, start) = Map::parse(
            "\
###############
#@............#
###############",
        )
        .unwrap();
        let mut game = Game::new(1, map, start);
        let (a, b) = pair(&mut game, Kind::Deadlock, Pos::new(6, 1), Pos::new(9, 1));
        // The front one walks up to the player and stops; the back one
        // catches up right behind it, and then both are stuck.
        let mut turns = 0;
        while game.intent(b).map(|i| i.kind) != Some(IntentKind::Deadlocked) {
            game.apply(Action::Wait);
            turns += 1;
            assert!(turns < 10, "never locked");
        }
        let hp = game.player_hp().0;
        for _ in 0..5 {
            game.apply(Action::Wait);
        }
        assert_eq!(game.player_hp().0, hp, "no more hits once locked");
        assert_eq!(game.entity(a).unwrap().pos, Pos::new(2, 1));
    }

    #[test]
    fn deep_depths_spawn_pairs_that_know_each_other() {
        let mut found = 0;
        for seed in 0..60 {
            let mut game = Game::new_run(seed);
            game.depth = 4;
            let level = mapgen::generate(game.rng.stream(Stream::Mapgen));
            game.entities.retain(|id, _| id == game.player);
            game.map = level.map.clone();
            game.spawn_bugs(&level);
            for (id, e) in game.entities() {
                if let Ai::Pair { partner } = e.ai {
                    found += 1;
                    let other = game.entity(partner).expect("partner exists");
                    assert_eq!(other.kind, e.kind);
                    assert!(matches!(other.ai, Ai::Pair { partner: p } if p == id));
                }
            }
        }
        assert!(found > 0);
    }

    #[test]
    fn a_fork_bomb_copies_itself_when_its_fuse_runs_out() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let bomb = add(
            &mut game,
            Kind::ForkBomb,
            Pos::new(7, 2),
            Ai::Fork {
                fuse: FORK_FUSE,
                spot: None,
            },
        );
        let count = |g: &Game| {
            g.entities()
                .filter(|(_, e)| e.kind == Kind::ForkBomb)
                .count()
        };
        for turn in 1..FORK_FUSE {
            game.apply(Action::Wait);
            assert_eq!(count(&game), 1, "turn {turn}");
        }
        assert_eq!(
            game.intent(bomb).map(|i| i.kind),
            Some(IntentKind::Fork { actions_left: 1 })
        );
        let spot = game.intent(bomb).unwrap().target;
        let events = game.apply(Action::Wait);
        assert!(events.contains(&Event::Forked {
            entity: bomb,
            at: spot
        }));
        assert_eq!(count(&game), 2);
        // Left alone they fill the depth, up to the cap.
        for _ in 0..60 {
            game.apply(Action::Wait);
        }
        assert_eq!(count(&game), MAX_FORK_BOMBS);
    }

    #[test]
    fn a_killed_zombie_rises_unless_reaped() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        game.entities[game.player].hp = 1_000;
        let zombie = add(
            &mut game,
            Kind::ZombieProcess,
            Pos::new(2, 1),
            Ai::Zombie { defunct: None },
        );
        game.entities[zombie].hp = 1;
        let events = game.apply(Action::Move(Dir::E));
        assert!(events.contains(&Event::Defunct { entity: zombie }));
        let z = game.entity(zombie).unwrap();
        assert!(z.is_defunct() && !z.is_present());
        // Nothing to reap from too far away, and the refusal costs no turn.
        teleport_player(&mut game, Pos::new(6, 3));
        let turn = game.turn();
        assert_eq!(
            game.apply(Action::Reap),
            vec![Event::ItemRefused {
                reason: Refusal::NothingToReap
            }]
        );
        assert_eq!(game.turn(), turn);
        // Left alone, it gets up with full health.
        let mut rose = false;
        for _ in 0..ZOMBIE_RISE {
            rose |= game
                .apply(Action::Wait)
                .contains(&Event::Rose { entity: zombie });
        }
        assert!(rose);
        assert_eq!(game.entity(zombie).map(|e| e.hp), Some(5));
    }

    #[test]
    fn reaping_a_defunct_zombie_ends_it() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let zombie = add(
            &mut game,
            Kind::ZombieProcess,
            Pos::new(2, 1),
            Ai::Zombie { defunct: None },
        );
        game.entities[zombie].hp = 1;
        game.apply(Action::Move(Dir::E));
        let events = game.apply(Action::Reap);
        assert!(events.contains(&Event::Reaped { count: 1 }));
        assert!(game.entity(zombie).is_none());
    }

    #[test]
    fn a_defunct_zombie_can_be_walked_over_and_waits_to_rise() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let zombie = add(
            &mut game,
            Kind::ZombieProcess,
            Pos::new(2, 1),
            Ai::Zombie { defunct: Some(1) },
        );
        game.apply(Action::Move(Dir::E));
        assert_eq!(game.player_pos(), Pos::new(2, 1));
        for _ in 0..3 {
            game.apply(Action::Wait);
        }
        assert!(game.entity(zombie).is_some_and(Entity::is_defunct));
    }

    fn bomb(game: &mut Game, x: i32, y: i32, fuse: u8) -> EntityId {
        add(
            game,
            Kind::ForkBomb,
            Pos::new(x, y),
            Ai::Fork { fuse, spot: None },
        )
    }

    #[test]
    fn a_fork_bomb_keeps_counting_and_forks_while_the_player_is_next_to_it() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        game.entities[game.player].hp = 1_000;
        let b = bomb(&mut game, 2, 1, FORK_FUSE);
        let mut forked = false;
        for _ in 0..FORK_FUSE {
            forked |= game
                .apply(Action::Wait)
                .iter()
                .any(|e| matches!(e, Event::Forked { entity, .. } if *entity == b));
        }
        assert!(forked);
    }

    #[test]
    fn a_fork_bomb_puts_its_copy_where_it_said() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let a = bomb(&mut game, 6, 2, 2);
        let b = bomb(&mut game, 8, 2, 2);
        game.apply(Action::Wait);
        let (ta, tb) = (game.intent(a).unwrap(), game.intent(b).unwrap());
        assert_eq!(ta.kind, IntentKind::Fork { actions_left: 1 });
        let events = game.apply(Action::Wait);
        for (id, shown) in [(a, ta.target), (b, tb.target)] {
            if let Some(Event::Forked { at, .. }) = events
                .iter()
                .find(|e| matches!(e, Event::Forked { entity, .. } if *entity == id))
            {
                assert_eq!(*at, shown, "the copy lands on the marked tile");
            }
        }
    }

    #[test]
    fn a_fork_bomb_at_the_cap_shows_no_countdown() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let ids: Vec<EntityId> = (0..MAX_FORK_BOMBS)
            .map(|i| bomb(&mut game, 3 + i32::try_from(i % 6).unwrap(), 3, 1))
            .collect();
        assert_eq!(game.intent(ids[0]), None);
    }

    #[test]
    fn chasers_walk_round_a_crowd_instead_of_waiting_behind_it() {
        let (map, start) = Map::parse(
            "\
##########
#........#
#@.......#
#........#
#........#
##########",
        )
        .unwrap();
        let mut game = Game::new(1, map, start);
        game.entities[game.player].hp = 1_000;
        for y in 1..=3 {
            block(&mut game, 6, y);
        }
        let zombie = add(
            &mut game,
            Kind::ZombieProcess,
            Pos::new(7, 2),
            Ai::Zombie { defunct: None },
        );
        for _ in 0..8 {
            game.apply(Action::Wait);
        }
        let at = game.entity(zombie).unwrap().pos;
        assert_eq!(at.chebyshev(game.player_pos()), 1, "got round to {at:?}");
    }

    fn use_item(game: &mut Game, item: ItemKind, dir: Option<Dir>) -> Vec<Event> {
        let slot = give(game, item);
        game.apply(Action::Use { slot, dir })
    }

    /// Feature p4-items: a mechanical keyboard in hand adds 1 to every blow.
    #[test]
    fn a_mechanical_keyboard_adds_one_damage() {
        let blow = |keyboard: bool| {
            let mut game = in_room();
            if keyboard {
                use_item(&mut game, ItemKind::MechanicalKeyboard, None);
            }
            assert_eq!(game.tool().is_some(), keyboard);
            let bug = add(&mut game, Kind::Heisenbug, Pos::new(2, 1), Ai::Heisen);
            game.entities[bug].hp = 100;
            game.apply(Action::Move(Dir::E));
            100 - game.entities[bug].hp
        };
        assert_eq!(blow(true), blow(false) + 1);
    }

    /// Feature p4-items: with a laptop, a blow also hits whoever stands
    /// behind the target.
    #[test]
    fn a_laptop_hits_two_tiles_in_a_line() {
        let mut game = in_room();
        use_item(&mut game, ItemKind::Laptop, None);
        let front = add(&mut game, Kind::Heisenbug, Pos::new(2, 1), Ai::Heisen);
        let back = add(&mut game, Kind::Heisenbug, Pos::new(3, 1), Ai::Heisen);
        for id in [front, back] {
            game.entities[id].hp = 100;
        }
        game.apply(Action::Move(Dir::E));
        assert!(game.entities[front].hp < 100);
        assert_eq!(game.entities[back].hp, game.entities[front].hp);
    }

    /// Feature p4-items: a fire extinguisher puts out fire where you step
    /// and the tile beyond.
    #[test]
    fn a_fire_extinguisher_puts_out_fire_in_front() {
        let mut game = in_room();
        use_item(&mut game, ItemKind::FireExtinguisher, None);
        game.fields.ignite(Pos::new(2, 1), FIRE_MAX_TURNS);
        game.fields.ignite(Pos::new(3, 1), FIRE_MAX_TURNS);
        game.apply(Action::Move(Dir::E));
        assert!(!game.fields.is_burning(Pos::new(2, 1)));
        assert!(!game.fields.is_burning(Pos::new(3, 1)));
        assert_eq!(game.player_hp().0, Kind::Player.stats().max_hp);
    }

    /// Feature p4-items: a hoodie takes 1 off every blow; putting on another
    /// wear swaps it back into the inventory.
    #[test]
    fn a_hoodie_takes_one_off_every_blow() {
        let mut game = in_room();
        use_item(&mut game, ItemKind::Hoodie, None);
        assert_eq!(game.wear(), Some(ItemKind::Hoodie));
        assert!(game.inventory().is_empty());
        let bug = add(&mut game, Kind::Heisenbug, Pos::new(2, 1), Ai::Heisen);
        let mut events = Vec::new();
        game.deal_damage(bug, game.player, 3, &mut events);
        assert_eq!(game.player_hp().0, Kind::Player.stats().max_hp - 2);
        use_item(&mut game, ItemKind::Headphones, None);
        assert_eq!(game.wear(), Some(ItemKind::Headphones));
        assert_eq!(game.inventory(), &[ItemKind::Hoodie]);
    }

    /// Feature p4-items: with noise-cancelling headphones footsteps wake
    /// nobody.
    #[test]
    fn headphones_make_footsteps_silent() {
        let woke = |headphones: bool| {
            let mut game = in_room();
            if headphones {
                use_item(&mut game, ItemKind::Headphones, None);
            }
            let bug = add(&mut game, Kind::Heisenbug, Pos::new(4, 1), Ai::Heisen);
            game.entities[bug].asleep = true;
            game.apply(Action::Move(Dir::E));
            !game.entities[bug].asleep
        };
        assert!(woke(false));
        assert!(!woke(true));
    }

    /// Feature p4-items: a rubber ducky shirt identifies one carried package
    /// per depth.
    #[test]
    fn a_ducky_shirt_identifies_once_per_depth() {
        let mut game = in_room();
        give(&mut game, pkg(PackageKind::Hotfix));
        give(&mut game, pkg(PackageKind::Rollback));
        let events = use_item(&mut game, ItemKind::DuckyShirt, None);
        assert!(events.contains(&Event::Identified {
            package: PackageKind::Hotfix
        }));
        assert!(!game.is_identified(PackageKind::Rollback), "once per depth");
        let mut events = Vec::new();
        game.shirt_ready = true;
        game.wear_shirt(&mut events);
        assert!(
            game.is_identified(PackageKind::Rollback),
            "again next depth"
        );
    }

    /// Feature p4-items: a refactor removes Legacy Code next to you, or
    /// cleans legacy and tangled floor.
    #[test]
    fn a_refactor_removes_legacy_code_or_cleans_floor() {
        let mut game = in_room();
        let a = add(&mut game, Kind::LegacyCode, Pos::new(2, 1), Ai::Chase);
        use_item(&mut game, ItemKind::Refactor, Some(Dir::E));
        assert!(!game.entities.contains_key(a));
        game.map.set(Pos::new(1, 2), Tile::Legacy);
        use_item(&mut game, ItemKind::Refactor, Some(Dir::S));
        assert_eq!(game.map().tile(Pos::new(1, 2)), Tile::Floor);
        let events = use_item(&mut game, ItemKind::Refactor, Some(Dir::S));
        assert_eq!(
            events,
            vec![Event::ItemRefused {
                reason: Refusal::NothingToRefactor
            }]
        );
    }

    /// Feature p4-items: a breakpoint freezes every bug in sight for three
    /// turns.
    #[test]
    fn a_breakpoint_freezes_bugs_in_sight() {
        let mut game = in_room();
        let bug = add(&mut game, Kind::Heisenbug, Pos::new(5, 3), Ai::Chase);
        let events = use_item(&mut game, ItemKind::Breakpoint, None);
        assert!(events.contains(&Event::Froze { count: 1 }));
        for _ in 0..BREAKPOINT_TURNS - 1 {
            assert_eq!(game.intent(bug).map(|i| i.kind), Some(IntentKind::Frozen));
            game.apply(Action::Wait);
        }
        assert_eq!(game.entities[bug].pos, Pos::new(5, 3));
        game.apply(Action::Wait);
        assert_ne!(game.entities[bug].pos, Pos::new(5, 3), "moves again");
    }

    /// Feature p4-items: kill -9 kills one bug next to you, but not Legacy
    /// Code.
    #[test]
    fn kill_9_kills_one_bug_next_to_you() {
        let mut game = in_room();
        let bug = add(
            &mut game,
            Kind::StackOverflow,
            Pos::new(2, 1),
            Ai::Stack { frames: 0 },
        );
        use_item(&mut game, ItemKind::Kill9, Some(Dir::E));
        assert!(!game.entities.contains_key(bug));
        add(&mut game, Kind::LegacyCode, Pos::new(1, 2), Ai::Chase);
        let events = use_item(&mut game, ItemKind::Kill9, Some(Dir::S));
        assert_eq!(
            events,
            vec![Event::ItemRefused {
                reason: Refusal::NothingToKill
            }]
        );
    }

    /// Feature p4-items: a firewall stands on a free tile for ten turns.
    #[test]
    fn a_firewall_stands_for_ten_turns() {
        let mut game = in_room();
        use_item(&mut game, ItemKind::Firewall, Some(Dir::E));
        let at = Pos::new(2, 1);
        assert_eq!(game.map().tile(at), Tile::Firewall);
        assert!(!game.map().tile(at).is_walkable());
        let mut down = false;
        for _ in 0..FIREWALL_TURNS {
            down |= game
                .apply(Action::Wait)
                .contains(&Event::FirewallDown { at });
        }
        assert!(down);
        assert_eq!(game.map().tile(at), Tile::Floor);
    }

    /// Feature p4-items: a profiler shows the whole depth.
    #[test]
    fn a_profiler_shows_the_whole_map() {
        let mut game = Game::new_run(1);
        let map = game.map();
        let unseen = (0..map.height())
            .flat_map(|y| (0..map.width()).map(move |x| Pos::new(x, y)))
            .find(|p| map.tile(*p).is_walkable() && !game.explored().is_visible(*p))
            .expect("depth 1 is bigger than one room");
        use_item(&mut game, ItemKind::Profiler, None);
        assert!(game.explored().is_visible(unseen));
    }

    /// Feature p4-items: a linter identifies the unknown packages carried and
    /// in sight, and refuses when there is none.
    #[test]
    fn a_linter_identifies_packages_in_sight() {
        let mut game = in_room();
        give(&mut game, pkg(PackageKind::Hotfix));
        game.items.insert(Pos::new(4, 2), pkg(PackageKind::Malware));
        use_item(&mut game, ItemKind::Linter, None);
        assert!(game.is_identified(PackageKind::Hotfix));
        assert!(game.is_identified(PackageKind::Malware));
        assert!(!game.is_identified(PackageKind::Rollback));
        let events = use_item(&mut game, ItemKind::Linter, None);
        assert_eq!(
            events,
            vec![Event::ItemRefused {
                reason: Refusal::NothingToIdentify
            }]
        );
    }

    /// Feature p4-items: a runbook heals two a turn for five turns.
    #[test]
    fn a_runbook_heals_over_five_turns() {
        let mut game = in_room();
        game.entities[game.player].hp = 1;
        use_item(&mut game, ItemKind::Runbook, None);
        for _ in 0..10 {
            game.apply(Action::Wait);
        }
        let healed = RUNBOOK_HEAL * i32::try_from(RUNBOOK_TURNS).unwrap();
        assert_eq!(game.player_hp().0, 1 + healed);
    }

    /// Feature p4-items: a pizza heals and lets you act twice before the
    /// bugs do.
    #[test]
    fn a_pizza_heals_and_hastes_for_a_turn() {
        let mut game = in_room();
        game.entities[game.player].hp = 1;
        let (mut with, bug) = {
            let (g, b) = with_loop(ARENA, &[(4, 1), (5, 1), (5, 2), (4, 2)]);
            (g, b)
        };
        let slot = give(&mut with, ItemKind::Pizza);
        let moves = with
            .apply(Action::Use { slot, dir: None })
            .iter()
            .filter(|e| matches!(e, Event::Moved { entity, .. } if *entity == bug))
            .count();
        assert_eq!(moves, 0, "you act again before the loop does");
        use_item(&mut game, ItemKind::Pizza, None);
        assert_eq!(game.player_hp().0, 1 + PIZZA_HEAL);
    }

    /// Feature p4-items: a patch adds two maximum hit points, and a hotfix
    /// then heals up to the new maximum.
    #[test]
    fn a_patch_raises_max_hp() {
        let mut game = in_room();
        use_item(&mut game, pkg(PackageKind::Patch), None);
        let max = Kind::Player.stats().max_hp + PATCH_HP;
        assert_eq!(game.player_hp(), (max, max));
        game.entities[game.player].hp = 1;
        use_item(&mut game, pkg(PackageKind::Hotfix), None);
        assert_eq!(game.player_hp().0, max);
    }

    /// Feature p4-items: telemetry shows every bug on the depth for a while,
    /// a Daemon included.
    #[test]
    fn telemetry_shows_every_bug() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        let far = Pos::new(game.map().width() - 2, 1);
        let d = add(&mut game, Kind::Daemon, far, Ai::Lurk);
        assert!(!game.shows(d));
        use_item(&mut game, pkg(PackageKind::Telemetry), None);
        assert!(game.shows(d));
        for _ in 0..TELEMETRY_TURNS {
            game.apply(Action::Wait);
        }
        assert!(!game.shows(d), "only for a while");
    }

    /// Feature p4-items: left-pad drops one of your items next to you.
    #[test]
    fn left_pad_drops_an_item() {
        let mut game = in_room();
        give(&mut game, ItemKind::Coffee);
        let events = use_item(&mut game, pkg(PackageKind::LeftPad), None);
        assert!(events.contains(&Event::Lost {
            item: ItemKind::Coffee
        }));
        assert!(game.inventory().is_empty());
        assert!(game.items().any(|(_, i)| i == ItemKind::Coffee));
    }

    fn as_role(role: Role) -> Game {
        let mut game = in_room();
        game.role = Some(role);
        game
    }

    /// Feature p4-roles: each role starts with its kit.
    #[test]
    fn each_role_starts_with_its_kit() {
        let frontend = Game::new_run_as(5, Role::Frontend);
        assert_eq!(
            frontend.inventory(),
            &[ItemKind::LogFile, ItemKind::RubberDuck]
        );
        let backend = Game::new_run_as(5, Role::Backend);
        let max = Kind::Player.stats().max_hp + BACKEND_HP;
        assert_eq!(backend.player_hp(), (max, max));
        assert_eq!(backend.tool(), Some(ItemKind::MechanicalKeyboard));
        let sre = Game::new_run_as(5, Role::Sre);
        assert_eq!(sre.tool(), Some(ItemKind::FireExtinguisher));
        assert_eq!(sre.inventory(), &[ItemKind::Runbook]);
        for seed in 0..20 {
            let data = Game::new_run_as(seed, Role::Data);
            let packages: Vec<PackageKind> = data
                .inventory()
                .iter()
                .filter_map(|i| match i {
                    ItemKind::Package(p) => Some(*p),
                    _ => None,
                })
                .collect();
            assert_eq!(packages.len(), 2);
            assert_ne!(packages[0], packages[1]);
            assert!(
                packages
                    .iter()
                    .all(|p| data.is_identified(*p) && !p.is_malicious())
            );
        }
        assert_eq!(Game::new_run(5).role(), None);
    }

    /// Feature p4-roles: Hot Reload swaps places with a bug in sight, then
    /// cools down.
    #[test]
    fn hot_reload_swaps_places_with_a_bug_in_sight() {
        let mut game = as_role(Role::Frontend);
        let bug = add(&mut game, Kind::Heisenbug, Pos::new(6, 3), Ai::Heisen);
        game.entities[bug].asleep = true;
        let events = game.apply(Action::Skill {
            at: Some(Pos::new(6, 3)),
        });
        assert!(events.contains(&Event::Skilled {
            role: Role::Frontend
        }));
        assert_eq!(game.player_pos(), Pos::new(6, 3));
        assert_eq!(game.entities[bug].pos, Pos::new(1, 1));
        assert_eq!(
            game.apply(Action::Skill {
                at: Some(Pos::new(1, 1))
            }),
            vec![Event::ItemRefused {
                reason: Refusal::SkillCooling
            }]
        );
        let mut fresh = as_role(Role::Frontend);
        assert_eq!(
            fresh.apply(Action::Skill {
                at: Some(Pos::new(4, 2))
            }),
            vec![Event::ItemRefused {
                reason: Refusal::NothingToSwap
            }]
        );
        // Telemetry shows a bug out of sight, but Hot Reload can't reach it.
        let (map, start) = Map::parse("#######\n#@.#..#\n#######").unwrap();
        let mut walled = Game::new(1, map, start);
        walled.role = Some(Role::Frontend);
        let hidden = add(&mut walled, Kind::Heisenbug, Pos::new(5, 1), Ai::Heisen);
        walled.entities[hidden].asleep = true;
        walled.telemetry_turns = 5;
        assert!(walled.shows(hidden));
        assert_eq!(
            walled.apply(Action::Skill {
                at: Some(Pos::new(5, 1))
            }),
            vec![Event::ItemRefused {
                reason: Refusal::NothingToSwap
            }]
        );
    }

    /// Feature p4-roles: Retry makes the next blow land twice.
    #[test]
    fn retry_lands_the_next_blow_twice() {
        let mut game = as_role(Role::Backend);
        let bug = add(&mut game, Kind::Heisenbug, Pos::new(2, 1), Ai::Heisen);
        game.entities[bug].hp = 100;
        game.apply(Action::Skill { at: None });
        assert!(game.retry_armed());
        let events = game.apply(Action::Move(Dir::E));
        let blows = events
            .iter()
            .filter(|e| matches!(e, Event::Attacked { target, .. } if *target == bug))
            .count();
        assert_eq!(blows, 2);
        assert!(!game.retry_armed());
        let events = game.apply(Action::Move(Dir::E));
        let blows = events
            .iter()
            .filter(|e| matches!(e, Event::Attacked { target, .. } if *target == bug))
            .count();
        assert_eq!(blows, 1, "only the next one");
    }

    /// Retry's second blow stacks its own frame on a Stack Overflow, and
    /// overflows it when that frame is the last.
    #[test]
    fn retry_stacks_a_frame_for_each_blow() {
        let mut game = as_role(Role::Backend);
        let so = add(
            &mut game,
            Kind::StackOverflow,
            Pos::new(2, 1),
            Ai::Stack { frames: 0 },
        );
        game.entities[so].hp = 100;
        game.apply(Action::Skill { at: None });
        game.apply(Action::Move(Dir::E));
        assert_eq!(game.entities[so].frames(), Some(2));
        // Two frames short: the second blow overflows it.
        let mut game = as_role(Role::Backend);
        let so = add(
            &mut game,
            Kind::StackOverflow,
            Pos::new(2, 1),
            Ai::Stack {
                frames: OVERFLOW_FRAMES - 2,
            },
        );
        game.entities[so].hp = 100;
        game.apply(Action::Skill { at: None });
        let events = game.apply(Action::Move(Dir::E));
        assert!(events.iter().any(|e| matches!(e, Event::Overflowed { .. })));
        assert_eq!(game.entities[so].frames(), Some(0));
    }

    /// Retry doesn't land on a target the first blow killed.
    #[test]
    fn retry_doesnt_hit_a_dead_zombie() {
        let mut game = as_role(Role::Backend);
        let z = add(
            &mut game,
            Kind::ZombieProcess,
            Pos::new(2, 1),
            Ai::Zombie { defunct: None },
        );
        game.entities[z].hp = 1;
        game.apply(Action::Skill { at: None });
        let events = game.apply(Action::Move(Dir::E));
        let deaths = events
            .iter()
            .filter(|e| matches!(e, Event::Died { entity, .. } if *entity == z))
            .count();
        assert_eq!(deaths, 1);
        assert!(!game.retry_armed(), "used up all the same");
    }

    /// Hot Reload leaves an Infinite Loop on its loop, and a Memory Leak or
    /// Fork Bomb it moves plans again from where it lands.
    #[test]
    fn hot_reload_replans_what_it_moves() {
        let mut game = as_role(Role::Frontend);
        let cycle = vec![
            Pos::new(4, 2),
            Pos::new(5, 2),
            Pos::new(5, 3),
            Pos::new(4, 3),
        ];
        let lp = add(
            &mut game,
            Kind::InfiniteLoop,
            Pos::new(4, 2),
            Ai::Loop { cycle, at: 0 },
        );
        game.entities[lp].asleep = true;
        assert_eq!(
            game.apply(Action::Skill {
                at: Some(Pos::new(4, 2))
            }),
            vec![Event::ItemRefused {
                reason: Refusal::NothingToSwap
            }]
        );
        let mut game = as_role(Role::Frontend);
        let fb = add(
            &mut game,
            Kind::ForkBomb,
            Pos::new(6, 3),
            Ai::Fork {
                fuse: 2,
                spot: Some(Pos::new(7, 3)),
            },
        );
        game.entities[fb].asleep = true;
        game.apply(Action::Skill {
            at: Some(Pos::new(6, 3)),
        });
        let Ai::Fork { spot, .. } = game.entities[fb].ai else {
            panic!("still a fork bomb");
        };
        if let Some(spot) = spot {
            assert_eq!(spot.chebyshev(game.entities[fb].pos), 1);
        }
        let mut game = as_role(Role::Frontend);
        let leak = add(
            &mut game,
            Kind::MemoryLeak,
            Pos::new(6, 3),
            Ai::Leak {
                next: Some(Pos::new(7, 3)),
            },
        );
        game.entities[leak].asleep = true;
        game.apply(Action::Skill {
            at: Some(Pos::new(6, 3)),
        });
        let Ai::Leak { next } = game.entities[leak].ai else {
            panic!("still a memory leak");
        };
        assert_ne!(next, Some(Pos::new(7, 3)));
    }

    /// Feature p4-roles: Rollback goes back to where the player stood three
    /// turns ago, with the hit points they had then.
    #[test]
    fn rollback_returns_three_turns_back() {
        let mut game = as_role(Role::Sre);
        assert_eq!(
            game.apply(Action::Skill { at: None }),
            vec![Event::ItemRefused {
                reason: Refusal::NoWayBack
            }]
        );
        game.apply(Action::Move(Dir::E));
        let (then, hp) = (game.player_pos(), game.player_hp().0);
        // One turn in, the trail doesn't reach back three yet.
        assert_eq!(
            game.apply(Action::Skill { at: None }),
            vec![Event::ItemRefused {
                reason: Refusal::NoWayBack
            }]
        );
        game.apply(Action::Move(Dir::E));
        game.apply(Action::Move(Dir::E));
        game.entities[game.player].hp = 3;
        game.apply(Action::Skill { at: None });
        assert_eq!(game.player_pos(), then);
        assert_eq!(game.player_hp().0, hp);
    }

    /// Feature p4-roles: Query shows every bug on the depth for a turn.
    #[test]
    fn query_shows_every_bug_for_a_turn() {
        let (map, start) = Map::parse(HALL).unwrap();
        let mut game = Game::new(1, map, start);
        game.role = Some(Role::Data);
        let far = Pos::new(game.map().width() - 2, 1);
        let d = add(&mut game, Kind::Daemon, far, Ai::Lurk);
        assert!(!game.shows(d));
        game.apply(Action::Skill { at: None });
        assert!(game.shows(d));
        game.apply(Action::Wait);
        assert!(!game.shows(d), "for one turn");
    }

    /// Feature p4-roles: a run without a role has no skill.
    #[test]
    fn no_role_no_skill() {
        let mut game = in_room();
        assert_eq!(
            game.apply(Action::Skill { at: None }),
            vec![Event::ItemRefused {
                reason: Refusal::NoSkill
            }]
        );
    }
}
