//! Things the player can carry and use. Power comes from items, never from
//! experience (vision, pillar 3).

/// Slots in the player's inventory.
pub const INVENTORY_SLOTS: usize = 10;
/// Hit points a coffee restores.
pub const COFFEE_HEAL: i32 = 8;
/// Turns `sudo` doubles the player's damage.
pub const SUDO_TURNS: u32 = 10;
/// Turns a log file widens sight.
pub const LOG_TURNS: u32 = 50;
/// Extra sight radius while a log file is open.
pub const LOG_SIGHT_BONUS: i32 = 4;
/// Turns a cron job hastes, or a cryptominer slows, the player.
pub const SPEED_TURNS: u32 = 10;
/// How far an item can be thrown, in steps.
pub const THROW_RANGE: i32 = 8;
/// Turns a breakpoint freezes the bugs in sight.
pub const BREAKPOINT_TURNS: u32 = 3;
/// Turns a firewall stands.
pub const FIREWALL_TURNS: u32 = 10;
/// Turns a runbook heals over, and what it heals each turn.
pub const RUNBOOK_TURNS: u32 = 5;
/// See [`RUNBOOK_TURNS`].
pub const RUNBOOK_HEAL: i32 = 2;
/// Hit points a pizza restores.
pub const PIZZA_HEAL: i32 = 5;
/// Maximum hit points a patch adds.
pub const PATCH_HP: i32 = 2;
/// Turns telemetry shows every bug on the depth.
pub const TELEMETRY_TURNS: u32 = 30;

/// What an unidentified package really does. Names are shuffled per run, so
/// players learn by installing, by asking the rubber duck, or the hard way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PackageKind {
    /// Restores all hit points.
    Hotfix,
    /// Teleports the player to a random free tile on this depth.
    Rollback,
    /// The player acts twice per turn for [`SPEED_TURNS`] turns.
    CronJob,
    /// Malicious: production fire in the 3 by 3 around it.
    Malware,
    /// Malicious: the player acts every other turn for [`SPEED_TURNS`] turns.
    Cryptominer,
    /// Malicious: a NullPointer appears next to the player.
    DependencyConfusion,
    /// Thick fog in the 3 by 3 around it.
    MemoryDump,
    /// A data flood spreading from the 3 by 3 around it.
    DataMigration,
    /// Adds [`PATCH_HP`] to the player's maximum hit points, and heals as
    /// much.
    Patch,
    /// Shows every bug on the depth for [`TELEMETRY_TURNS`] turns.
    Telemetry,
    /// Malicious: drops an item from the player's inventory.
    LeftPad,
}

impl PackageKind {
    /// How many kinds there are.
    pub const COUNT: usize = 11;

    /// Every kind, in a fixed order.
    pub const ALL: [PackageKind; Self::COUNT] = [
        PackageKind::Hotfix,
        PackageKind::Rollback,
        PackageKind::CronJob,
        PackageKind::Malware,
        PackageKind::Cryptominer,
        PackageKind::DependencyConfusion,
        PackageKind::MemoryDump,
        PackageKind::DataMigration,
        PackageKind::Patch,
        PackageKind::Telemetry,
        PackageKind::LeftPad,
    ];

    /// What it turns out to be.
    pub const fn name(self) -> &'static str {
        match self {
            PackageKind::Hotfix => "hotfix",
            PackageKind::Rollback => "rollback",
            PackageKind::CronJob => "cron job",
            PackageKind::Malware => "malware",
            PackageKind::Cryptominer => "cryptominer",
            PackageKind::DependencyConfusion => "dependency confusion",
            PackageKind::MemoryDump => "memory dump",
            PackageKind::DataMigration => "data migration",
            PackageKind::Patch => "patch",
            PackageKind::Telemetry => "telemetry",
            PackageKind::LeftPad => "left-pad",
        }
    }

    /// What it does once known, in one line. Installed it works on you;
    /// thrown, on everyone within one tile of where it breaks.
    pub const fn description(self) -> &'static str {
        match self {
            PackageKind::Hotfix => "restores all HP",
            PackageKind::Rollback => "teleports whoever it touches",
            PackageKind::CronJob => "double speed for 10 turns",
            PackageKind::Malware => "malicious: sets the floor around it on fire",
            PackageKind::Cryptominer => "malicious: half speed for 10 turns",
            PackageKind::DependencyConfusion => "malicious: summons a NullPointer",
            PackageKind::MemoryDump => "thick fog around it that blocks sight",
            PackageKind::DataMigration => {
                "floods the floor around it: slow to cross, puts out fire"
            }
            PackageKind::Patch => "+2 max HP",
            PackageKind::Telemetry => "shows every bug on the depth for 30 turns",
            PackageKind::LeftPad => "malicious: drops one of your items",
        }
    }

    /// Whether it hurts whoever installs it.
    pub const fn is_malicious(self) -> bool {
        matches!(
            self,
            PackageKind::Malware
                | PackageKind::Cryptominer
                | PackageKind::DependencyConfusion
                | PackageKind::LeftPad
        )
    }

    pub(crate) const fn index(self) -> usize {
        self as usize
    }
}

/// What an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemKind {
    /// Restores [`COFFEE_HEAL`] hit points.
    Coffee,
    /// Doubles the player's damage for [`SUDO_TURNS`] turns.
    Sudo,
    /// Widens sight by [`LOG_SIGHT_BONUS`] for [`LOG_TURNS`] turns.
    LogFile,
    /// Deletes one wall next to the player; the map edge stays.
    RmRf,
    /// Identifies one package in the inventory.
    RubberDuck,
    /// An unidentified package; see [`PackageKind`].
    Package(PackageKind),
    /// Tool: +1 damage.
    MechanicalKeyboard,
    /// Tool: a blow also hits whoever stands behind the target.
    Laptop,
    /// Tool: blows and steps put out fire on that tile and the next.
    FireExtinguisher,
    /// Wear: one less damage from every blow.
    Hoodie,
    /// Wear: footsteps make no noise.
    Headphones,
    /// Wear: once per depth, identifies a package you carry.
    DuckyShirt,
    /// Removes Legacy Code next to you, or turns legacy or tangled floor
    /// back to floor.
    Refactor,
    /// Freezes every bug in sight for [`BREAKPOINT_TURNS`] turns.
    Breakpoint,
    /// Kills one bug next to you; Legacy Code ignores it.
    Kill9,
    /// A wall on a free tile next to you for [`FIREWALL_TURNS`] turns.
    Firewall,
    /// Shows the whole map of this depth.
    Profiler,
    /// Identifies every package in sight and in your inventory.
    Linter,
    /// Heals [`RUNBOOK_HEAL`] a turn for [`RUNBOOK_TURNS`] turns.
    Runbook,
    /// Heals [`PIZZA_HEAL`] and lets you act twice before the bugs do.
    Pizza,
}

/// Where a piece of equipment is worn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    /// In hand.
    Tool,
    /// On you.
    Wear,
}

impl ItemKind {
    /// The tools: items whose effect is known from the start.
    pub const TOOLS: [ItemKind; 4] = [
        ItemKind::Coffee,
        ItemKind::Sudo,
        ItemKind::LogFile,
        ItemKind::RmRf,
    ];

    /// Every kind, in a fixed order.
    pub const ALL: [ItemKind; 30] = [
        ItemKind::Coffee,
        ItemKind::Sudo,
        ItemKind::LogFile,
        ItemKind::RmRf,
        ItemKind::RubberDuck,
        ItemKind::Package(PackageKind::Hotfix),
        ItemKind::Package(PackageKind::Rollback),
        ItemKind::Package(PackageKind::CronJob),
        ItemKind::Package(PackageKind::Malware),
        ItemKind::Package(PackageKind::Cryptominer),
        ItemKind::Package(PackageKind::DependencyConfusion),
        ItemKind::Package(PackageKind::MemoryDump),
        ItemKind::Package(PackageKind::DataMigration),
        ItemKind::Package(PackageKind::Patch),
        ItemKind::Package(PackageKind::Telemetry),
        ItemKind::Package(PackageKind::LeftPad),
        ItemKind::MechanicalKeyboard,
        ItemKind::Laptop,
        ItemKind::FireExtinguisher,
        ItemKind::Hoodie,
        ItemKind::Headphones,
        ItemKind::DuckyShirt,
        ItemKind::Refactor,
        ItemKind::Breakpoint,
        ItemKind::Kill9,
        ItemKind::Firewall,
        ItemKind::Profiler,
        ItemKind::Linter,
        ItemKind::Runbook,
        ItemKind::Pizza,
    ];

    /// The name of a tool. Packages have per-run names: ask
    /// `Game::item_name`.
    pub const fn name(self) -> &'static str {
        match self {
            ItemKind::Coffee => "coffee",
            ItemKind::Sudo => "sudo",
            ItemKind::LogFile => "log file",
            ItemKind::RmRf => "rm -rf",
            ItemKind::RubberDuck => "rubber duck",
            ItemKind::Package(_) => "package",
            ItemKind::MechanicalKeyboard => "mechanical keyboard",
            ItemKind::Laptop => "laptop",
            ItemKind::FireExtinguisher => "fire extinguisher",
            ItemKind::Hoodie => "hoodie",
            ItemKind::Headphones => "noise-cancelling headphones",
            ItemKind::DuckyShirt => "rubber ducky shirt",
            ItemKind::Refactor => "refactor",
            ItemKind::Breakpoint => "breakpoint",
            ItemKind::Kill9 => "kill -9",
            ItemKind::Firewall => "firewall",
            ItemKind::Profiler => "profiler",
            ItemKind::Linter => "linter",
            ItemKind::Runbook => "runbook",
            ItemKind::Pizza => "pizza",
        }
    }

    /// What a tool does, in one line. Packages: ask
    /// `Game::item_description`.
    pub const fn description(self) -> &'static str {
        match self {
            ItemKind::Coffee => "restores 8 HP",
            ItemKind::Sudo => "double damage for 10 turns",
            ItemKind::LogFile => "see 4 tiles further for 50 turns",
            ItemKind::RmRf => "deletes one wall next to you",
            ItemKind::RubberDuck => "explain a package to it to learn what it does",
            ItemKind::Package(_) => "unknown; install it to find out",
            ItemKind::MechanicalKeyboard => "tool: +1 damage",
            ItemKind::Laptop => "tool: your blows also hit whoever stands behind",
            ItemKind::FireExtinguisher => "tool: puts out fire where you step or hit",
            ItemKind::Hoodie => "wear: 1 less damage from every blow",
            ItemKind::Headphones => "wear: your footsteps make no noise",
            ItemKind::DuckyShirt => "wear: identifies a package you carry once per depth",
            ItemKind::Refactor => "removes Legacy Code, or cleans legacy or tangled floor",
            ItemKind::Breakpoint => "freezes every bug in sight for 3 turns",
            ItemKind::Kill9 => "kills one bug next to you (not Legacy Code)",
            ItemKind::Firewall => "a wall next to you for 10 turns",
            ItemKind::Profiler => "shows the whole map of this depth",
            ItemKind::Linter => "identifies every package in sight and carried",
            ItemKind::Runbook => "heals 2 a turn for 5 turns",
            ItemKind::Pizza => "heals 5; you act twice before the bugs do",
        }
    }

    /// Where it is worn, for equipment.
    pub const fn slot(self) -> Option<Slot> {
        match self {
            ItemKind::MechanicalKeyboard | ItemKind::Laptop | ItemKind::FireExtinguisher => {
                Some(Slot::Tool)
            }
            ItemKind::Hoodie | ItemKind::Headphones | ItemKind::DuckyShirt => Some(Slot::Wear),
            _ => None,
        }
    }

    /// Whether using it needs another inventory item as its target.
    pub const fn needs_target(self) -> bool {
        matches!(self, ItemKind::RubberDuck)
    }

    /// Whether using it needs a direction.
    pub const fn needs_direction(self) -> bool {
        matches!(
            self,
            ItemKind::RmRf | ItemKind::Refactor | ItemKind::Kill9 | ItemKind::Firewall
        )
    }

    /// How often it turns up, out of the sum of all weights.
    pub(crate) const fn weight(self) -> u32 {
        match self {
            ItemKind::Coffee => 4,
            ItemKind::Sudo | ItemKind::LogFile | ItemKind::RmRf | ItemKind::RubberDuck => 2,
            ItemKind::Pizza => 3,
            ItemKind::Breakpoint
            | ItemKind::Firewall
            | ItemKind::Profiler
            | ItemKind::Linter
            | ItemKind::Runbook => 2,
            ItemKind::Package(_)
            | ItemKind::MechanicalKeyboard
            | ItemKind::Laptop
            | ItemKind::FireExtinguisher
            | ItemKind::Hoodie
            | ItemKind::Headphones
            | ItemKind::DuckyShirt
            | ItemKind::Refactor
            | ItemKind::Kill9 => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_aimed_items_ask_for_a_direction() {
        let directed: Vec<_> = ItemKind::ALL
            .into_iter()
            .filter(|k| k.needs_direction())
            .collect();
        assert_eq!(
            directed,
            [
                ItemKind::RmRf,
                ItemKind::Refactor,
                ItemKind::Kill9,
                ItemKind::Firewall
            ]
        );
    }

    #[test]
    fn three_tools_and_three_wears() {
        let count = |slot| {
            ItemKind::ALL
                .iter()
                .filter(|k| k.slot() == Some(slot))
                .count()
        };
        assert_eq!(count(Slot::Tool), 3);
        assert_eq!(count(Slot::Wear), 3);
    }

    #[test]
    fn package_indices_match_their_order() {
        for (i, k) in PackageKind::ALL.iter().enumerate() {
            assert_eq!(k.index(), i);
        }
        assert_eq!(
            PackageKind::ALL.iter().filter(|k| k.is_malicious()).count(),
            4
        );
    }

    #[test]
    fn every_item_can_turn_up() {
        assert!(ItemKind::ALL.iter().all(|k| k.weight() > 0));
    }
}
