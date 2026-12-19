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
}

impl PackageKind {
    /// How many kinds there are.
    pub const COUNT: usize = 8;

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
        }
    }

    /// Whether it hurts whoever installs it.
    pub const fn is_malicious(self) -> bool {
        matches!(
            self,
            PackageKind::Malware | PackageKind::Cryptominer | PackageKind::DependencyConfusion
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
    pub const ALL: [ItemKind; 13] = [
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
        }
    }

    /// Whether using it needs another inventory item as its target.
    pub const fn needs_target(self) -> bool {
        matches!(self, ItemKind::RubberDuck)
    }

    /// Whether using it needs a direction.
    pub const fn needs_direction(self) -> bool {
        matches!(self, ItemKind::RmRf)
    }

    /// How often it turns up, out of the sum of all weights.
    pub(crate) const fn weight(self) -> u32 {
        match self {
            ItemKind::Coffee => 4,
            ItemKind::Sudo | ItemKind::LogFile | ItemKind::RmRf | ItemKind::RubberDuck => 2,
            ItemKind::Package(_) => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_rm_rf_asks_for_a_direction() {
        let directed: Vec<_> = ItemKind::ALL
            .into_iter()
            .filter(|k| k.needs_direction())
            .collect();
        assert_eq!(directed, [ItemKind::RmRf]);
    }

    #[test]
    fn package_indices_match_their_order() {
        for (i, k) in PackageKind::ALL.iter().enumerate() {
            assert_eq!(k.index(), i);
        }
        assert_eq!(
            PackageKind::ALL.iter().filter(|k| k.is_malicious()).count(),
            3
        );
    }

    #[test]
    fn every_item_can_turn_up() {
        assert!(ItemKind::ALL.iter().all(|k| k.weight() > 0));
    }
}
