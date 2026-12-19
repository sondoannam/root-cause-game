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
}

impl ItemKind {
    /// Every kind, in a fixed order.
    pub const ALL: [ItemKind; 4] = [
        ItemKind::Coffee,
        ItemKind::Sudo,
        ItemKind::LogFile,
        ItemKind::RmRf,
    ];

    /// The name players read.
    pub const fn name(self) -> &'static str {
        match self {
            ItemKind::Coffee => "coffee",
            ItemKind::Sudo => "sudo",
            ItemKind::LogFile => "log file",
            ItemKind::RmRf => "rm -rf",
        }
    }

    /// What it does, in one line.
    pub const fn description(self) -> &'static str {
        match self {
            ItemKind::Coffee => "restores 8 HP",
            ItemKind::Sudo => "double damage for 10 turns",
            ItemKind::LogFile => "see 4 tiles further for 50 turns",
            ItemKind::RmRf => "deletes one wall next to you",
        }
    }

    /// Whether using it needs a direction.
    pub const fn needs_direction(self) -> bool {
        matches!(self, ItemKind::RmRf)
    }

    /// How often it turns up, out of the sum of all weights.
    pub(crate) const fn weight(self) -> u32 {
        match self {
            ItemKind::Coffee => 4,
            ItemKind::Sudo | ItemKind::LogFile | ItemKind::RmRf => 2,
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
    fn every_item_can_turn_up() {
        assert!(ItemKind::ALL.iter().all(|k| k.weight() > 0));
    }
}
