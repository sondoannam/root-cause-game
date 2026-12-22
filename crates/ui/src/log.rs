//! The message log: what happened, in words, with repeats folded together.

use root_cause_core::{Cause, DoorKind, Event, Game, ItemKind, Kind, Refusal};

/// How many lines the log keeps.
pub const LOG_CAPACITY: usize = 100;

/// One line of the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// What happened.
    pub text: String,
    /// How many times in a row; shown as "x3" when above one.
    pub count: u32,
    /// Whether it hurt the player, so the view can mark it.
    pub danger: bool,
}

impl Message {
    /// The line as shown, with its repeat count.
    pub fn display(&self) -> String {
        if self.count > 1 {
            format!("{} x{}", self.text, self.count)
        } else {
            self.text.clone()
        }
    }
}

/// Recent messages, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MessageLog {
    lines: Vec<Message>,
}

impl MessageLog {
    /// An empty log.
    pub const fn new() -> Self {
        Self { lines: Vec::new() }
    }

    /// Adds a line, or bumps the count of the last one if it says the same.
    pub fn push(&mut self, text: String, danger: bool) {
        if let Some(last) = self.lines.last_mut()
            && last.text == text
        {
            last.count += 1;
            last.danger |= danger;
            return;
        }
        if self.lines.len() == LOG_CAPACITY {
            self.lines.remove(0);
        }
        self.lines.push(Message {
            text,
            count: 1,
            danger,
        });
    }

    /// Adds a line for each event worth reading about.
    pub fn record(&mut self, game: &Game, events: &[Event]) {
        let player = game.player();
        let seen = |pos| game.visible().is_visible(pos);
        for event in events {
            match *event {
                Event::Attacked {
                    attacker,
                    attacker_kind,
                    target,
                    target_kind,
                    damage,
                    ..
                } => {
                    let involves_player = attacker == player || target == player;
                    let pos = game.entity(attacker).or(game.entity(target)).map(|e| e.pos);
                    if !involves_player && !pos.is_some_and(seen) {
                        continue;
                    }
                    let text = if target_kind.is_unkillable() && damage == 0 {
                        format!(
                            "The {} shrugs it off. It can't be killed: walk round it.",
                            target_kind.name()
                        )
                    } else if attacker == player {
                        format!("You hit the {} for {damage}.", target_kind.name())
                    } else if target == player {
                        format!("The {} hits you for {damage}.", attacker_kind.name())
                    } else {
                        format!(
                            "The {} hits the {} for {damage}.",
                            attacker_kind.name(),
                            target_kind.name()
                        )
                    };
                    self.push(text, target == player);
                }
                Event::Died { kind, killer, .. } => {
                    // The Root Cause's end has its own line, Won.
                    if matches!(kind, Kind::LeakedBlock | Kind::RootCause) {
                        continue;
                    }
                    if kind == Kind::Player {
                        let text = match killer {
                            Cause::Privileged => "You crash: permission denied.".into(),
                            _ => format!("You crash. The {} got you.", killer.name()),
                        };
                        self.push(text, true);
                    } else {
                        self.push(format!("The {} is terminated.", kind.name()), false);
                    }
                }
                Event::Forked { entity, at } => {
                    if seen(at) || game.entity(entity).is_some_and(|e| seen(e.pos)) {
                        self.push("The Fork Bomb forks.".into(), false);
                    }
                }
                Event::Defunct { entity } => {
                    if game.entity(entity).is_some_and(|e| seen(e.pos)) {
                        self.push(
                            "The Zombie Process is defunct. Reap it (r) before it rises.".into(),
                            false,
                        );
                    }
                }
                Event::Rose { entity } => {
                    if game.entity(entity).is_some_and(|e| seen(e.pos)) {
                        self.push("The Zombie Process rises again.".into(), true);
                    }
                }
                Event::Reaped { count } => {
                    let text = if count == 1 {
                        "You reap the Zombie Process for good.".to_string()
                    } else {
                        format!("You reap {count} Zombie Processes for good.")
                    };
                    self.push(text, false);
                }
                Event::Sped { entity, kind } => {
                    if game.entity(entity).is_some_and(|e| seen(e.pos)) {
                        self.push(
                            format!("The other {} lost the race: it speeds up.", kind.name()),
                            true,
                        );
                    }
                }
                Event::Woke { entity, kind } => {
                    if game.shows(entity) {
                        self.push(format!("The {} wakes up.", kind.name()), false);
                    }
                }
                Event::Burned {
                    entity,
                    kind,
                    damage,
                } => {
                    if entity == player {
                        self.push(format!("The production fire burns you for {damage}."), true);
                    } else if kind != Kind::LeakedBlock && game.shows(entity) {
                        self.push(format!("The {} burns.", kind.name()), false);
                    }
                }
                Event::Blinked { from, to, .. } => {
                    if seen(from) || seen(to) {
                        self.push("The NullPointer blinks.".into(), false);
                    }
                }
                Event::Freed { blocks } if blocks > 0 => {
                    self.push(format!("{blocks} leaked blocks are freed."), false);
                }
                Event::PickedUp { item } => {
                    self.push(format!("You pick up the {}.", game.item_name(item)), false);
                }
                Event::Thrown { item, .. } => {
                    self.push(format!("You throw the {}.", game.item_name(item)), false);
                }
                Event::Shattered { package, .. } => {
                    self.push(format!("{} shatters.", game.package_code(package)), false);
                }
                Event::Dropped { item } => {
                    self.push(format!("You drop the {}.", game.item_name(item)), false);
                }
                Event::Used { item } => match item {
                    ItemKind::Package(package) => {
                        self.push(
                            format!("You install {}.", game.package_code(package)),
                            false,
                        );
                    }
                    _ => self.push(used(item).into(), false),
                },
                Event::Identified { package } => self.push(
                    format!(
                        "{} is {}: {}.",
                        game.package_code(package),
                        package.name(),
                        package.description()
                    ),
                    package.is_malicious(),
                ),
                Event::ItemRefused { reason } => self.push(refused(reason).into(), false),
                Event::Won => {
                    self.push("You fix the root cause. The build is green.".into(), false)
                }
                Event::Descended { depth } => {
                    let layer = root_cause_core::Layer::at_depth(depth).name();
                    self.push(format!("You descend to the {layer}, depth {depth}."), false);
                }
                Event::NoStairsHere => self.push("There are no stairs here.".into(), false),
                Event::LeftStaging => {
                    self.push("Staging done. The incident is live: depth 1.".into(), false);
                }
                Event::DoorShut { at, kind } if seen(at) => self.push(
                    match kind {
                        DoorKind::RateLimit => "429 Too Many Requests: a door slams shut.".into(),
                        DoorKind::Timeout => "504 Gateway Timeout: a door shuts for good.".into(),
                        DoorKind::Lock => {
                            "BEGIN TRANSACTION: the doors lock until every bug in here is gone."
                                .into()
                        }
                    },
                    kind == DoorKind::Lock,
                ),
                Event::DoorOpened { at, kind } if seen(at) => self.push(
                    match kind {
                        DoorKind::Lock => "COMMIT: the doors unlock.".into(),
                        _ => "A rate-limited door opens again.".into(),
                    },
                    false,
                ),
                Event::TimeoutSoon { turns } => self.push(
                    format!("This depth's doors time out in {turns} turns."),
                    true,
                ),
                Event::Overflowed { at, .. } if seen(at) => self.push(
                    "The Stack Overflow overflows onto everything next to it!".into(),
                    at.chebyshev(game.player_pos()) <= 1,
                ),
                Event::Burst { at, .. } if seen(at) => self.push(
                    "The Timeout goes off!".into(),
                    at.chebyshev(game.player_pos()) <= 2,
                ),
                Event::Spun { .. } => self.push(
                    "The Spinlock holds you for a turn. Your next step is free.".into(),
                    true,
                ),
                Event::Collected { at, .. } if seen(at) => {
                    self.push("The Garbage Collector eats something.".into(), false);
                }
                Event::Summoned { kind, at, .. } => self.push(
                    if seen(at) {
                        format!("The Root Cause manifests a {}.", kind.name())
                    } else {
                        "The Root Cause manifests a symptom out of sight.".into()
                    },
                    true,
                ),
                Event::Exposed { turns } => self.push(
                    format!(
                        "No symptoms left: the Root Cause is exposed for {turns} turns. Hit it."
                    ),
                    false,
                ),
                Event::Fixed { left } if left > 0 => self.push(
                    format!(
                        "You fix part of the Root Cause. {left} more to go; it hides behind new symptoms."
                    ),
                    false,
                ),
                Event::Fixed { .. } => {}
                Event::Rotted { at } if seen(at) => {
                    self.push("A wall rots into legacy floor.".into(), false);
                }
                Event::Skilled { role } => self.push(
                    match role {
                        root_cause_core::Role::Frontend => {
                            "Hot Reload: you and the bug swap places.".into()
                        }
                        root_cause_core::Role::Backend => {
                            "Retry: your next blow lands twice.".into()
                        }
                        root_cause_core::Role::Sre => {
                            "Rollback: you are back where you stood three turns ago.".into()
                        }
                        root_cause_core::Role::Data => {
                            "Query: every bug on this depth shows for a turn.".into()
                        }
                    },
                    false,
                ),
                Event::Equipped { item } => {
                    let how = if item.slot() == Some(root_cause_core::Slot::Tool) {
                        "take up"
                    } else {
                        "put on"
                    };
                    self.push(format!("You {how} the {}.", item.name()), false);
                }
                Event::Lost { item } => self.push(
                    format!("left-pad: your {} falls out.", game.item_name(item)),
                    true,
                ),
                Event::Froze { count } => self.push(
                    match count {
                        0 => "Nothing in sight stops.".into(),
                        1 => "One bug stops at the breakpoint.".into(),
                        n => format!("{n} bugs stop at the breakpoint."),
                    },
                    false,
                ),
                Event::FirewallDown { at } if seen(at) => {
                    self.push("A firewall comes down.".into(), false);
                }
                Event::Panicked { at, .. } if seen(at) => {
                    self.push("KERNEL PANIC: it hits everything in sight!".into(), true)
                }
                Event::Shared { to, damage, .. } => {
                    if game.shows(to) {
                        let name = game.entity(to).map_or("bug", |e| e.kind.name());
                        self.push(
                            format!("The Load Balancer passes {damage} on to the {name}."),
                            false,
                        );
                    }
                }
                Event::Regressed { kind, at, .. } if seen(at) => {
                    self.push(format!("Regression! The {} is back.", kind.name()), true)
                }
                Event::Poisoned { at, .. } if seen(at) => self.push(
                    "The Cache Poisoning turns an item into an unknown package.".into(),
                    false,
                ),
                Event::OutOfDepth { kind, .. } => self.push(
                    format!(
                        "Warning: a {} from deeper down is on this depth.",
                        kind.name()
                    ),
                    true,
                ),
                Event::Conveyed { entity, .. } if entity == player => {
                    self.push("The queue carries you along.".into(), false);
                }
                Event::Denied {
                    entity,
                    at,
                    kind,
                    damage,
                } => {
                    // By where it stood: a bug Kernel space kills is gone by
                    // the time the log reads the events.
                    if entity == player {
                        self.push(
                            format!("Permission denied: Kernel space takes {damage} from you."),
                            true,
                        );
                    } else if seen(at) {
                        self.push(format!("Kernel space denies the {}.", kind.name()), false);
                    }
                }
                Event::Moved { .. }
                | Event::Refactored { .. }
                | Event::FirewallDown { .. }
                | Event::Panicked { .. }
                | Event::Regressed { .. }
                | Event::Poisoned { .. }
                | Event::Tangled { .. }
                | Event::Overflowed { .. }
                | Event::Burst { .. }
                | Event::Collected { .. }
                | Event::Rotted { .. }
                | Event::Conveyed { .. }
                | Event::DoorShut { .. }
                | Event::DoorOpened { .. }
                | Event::Bumped { .. }
                | Event::Leaked { .. }
                | Event::Freed { .. }
                | Event::TurnEnded { .. } => {}
            }
        }
    }

    /// The last `n` lines, oldest first.
    pub fn recent(&self, n: usize) -> &[Message] {
        &self.lines[self.lines.len().saturating_sub(n)..]
    }
}

/// What using an item reads like.
const fn used(item: ItemKind) -> &'static str {
    match item {
        ItemKind::Coffee => "You drink the coffee. You feel awake.",
        ItemKind::Sudo => "You run sudo. Your hits land twice as hard.",
        ItemKind::LogFile => "You open the log file. You see further.",
        ItemKind::RmRf => "rm -rf: the wall is gone.",
        ItemKind::RubberDuck => "You explain the package to the rubber duck.",
        ItemKind::Package(_) => "You install the package.",
        ItemKind::Refactor => "You refactor it.",
        ItemKind::Breakpoint => "You set a breakpoint.",
        ItemKind::Kill9 => "kill -9: no more of that.",
        ItemKind::Firewall => "You put up a firewall.",
        ItemKind::Profiler => "The profiler maps the whole depth.",
        ItemKind::Linter => "The linter checks every package in sight.",
        ItemKind::Runbook => "You follow the runbook. You start to feel better.",
        ItemKind::Pizza => "You eat the pizza. You feel quick.",
        ItemKind::MechanicalKeyboard
        | ItemKind::Laptop
        | ItemKind::FireExtinguisher
        | ItemKind::Hoodie
        | ItemKind::Headphones
        | ItemKind::DuckyShirt => "You put it on.",
    }
}

/// Why an item action did nothing, in words.
const fn refused(reason: Refusal) -> &'static str {
    match reason {
        Refusal::NothingHere => "There is nothing here to pick up.",
        Refusal::InventoryFull => "Your inventory is full.",
        Refusal::NoSuchItem => "You have no such item.",
        Refusal::NoRoomToDrop => "Something already lies here.",
        Refusal::NeedsDirection => "That needs a direction.",
        Refusal::NothingToDelete => "There is no wall there that rm -rf can delete.",
        Refusal::NotAPackage => "The rubber duck only listens to packages.",
        Refusal::AlreadyKnown => "You already know what that package does.",
        Refusal::NeedsTarget => "Pick a package to explain to the duck.",
        Refusal::OutOfRange => "You can only throw at a tile you see, up to 8 steps away.",
        Refusal::NothingToReap => "There is no defunct process next to you to reap.",
        Refusal::NothingToKill => "There is no bug there that kill -9 can kill.",
        Refusal::NoRoomForWall => "There is no free floor there for a firewall.",
        Refusal::NothingToRefactor => "There is nothing there to refactor.",
        Refusal::NothingToIdentify => "There is no unknown package in sight or carried.",
        Refusal::NoSkill => "This run has no role, so no skill.",
        Refusal::SkillCooling => "Your skill isn't ready yet.",
        Refusal::NothingToSwap => "Hot Reload needs a bug you can see.",
        Refusal::NoWayBack => "There is nowhere to roll back to.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats_fold_into_a_count() {
        let mut log = MessageLog::new();
        log.push("a".into(), false);
        log.push("a".into(), false);
        log.push("a".into(), true);
        log.push("b".into(), false);
        let shown: Vec<_> = log.recent(5).iter().map(Message::display).collect();
        assert_eq!(shown, ["a x3", "b"]);
        assert!(log.recent(5)[0].danger);
    }

    #[test]
    fn keeps_only_the_newest_lines() {
        let mut log = MessageLog::new();
        for i in 0..LOG_CAPACITY + 5 {
            log.push(i.to_string(), false);
        }
        assert_eq!(log.recent(usize::MAX).len(), LOG_CAPACITY);
        assert_eq!(log.recent(1)[0].text, (LOG_CAPACITY + 4).to_string());
    }
}
