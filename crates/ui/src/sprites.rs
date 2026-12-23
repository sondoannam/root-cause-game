//! Small pictures for the close-up: a 4x4 sprite for every bug, the player
//! per role and every kind of item, and an 8x8 one for the Root Cause.
//!
//! Drawn by hand as masks, one color each, so they stay legible in 256
//! colors. In a mask `#` is the body, `+` a lit part of it, `o` an eye
//! (white), `x` a dark part and `.` nothing. Every bug has its own shape;
//! no bug is the player's yellow or the danger red (tested).

use root_cause_core::{ItemKind, Kind, Role};

use crate::pixels::Rgb;

/// A 4x4 picture and its color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sprite {
    /// Rows, top first.
    pub rows: [&'static str; 4],
    /// The body's color, as bytes.
    pub body: [u8; 3],
    /// Whether it bobs a pixel when idle.
    pub bobs: bool,
}

/// The Root Cause: roots round a dark core, 8x8.
pub const ROOT_CAUSE: [&str; 8] = [
    "#..##..#", ".#.##.#.", "..####..", "###oo###", "###xx###", "..####..", ".#.##.#.", "#..##..#",
];

/// The Root Cause's color.
pub const ROOT_CAUSE_BODY: [u8; 3] = [222, 102, 236];

/// The player's warm yellow, as the palette's player color.
const PLAYER: [u8; 3] = [255, 207, 106];

// Bug colors by family: no yellow (the player) and no pure red (danger).
const PINK: [u8; 3] = [255, 112, 196];
const VIOLET: [u8; 3] = [178, 132, 255];
const CYAN: [u8; 3] = [96, 220, 255];
const TEAL: [u8; 3] = [72, 230, 190];
const GREEN: [u8; 3] = [150, 236, 110];
const ORANGE: [u8; 3] = [255, 160, 40];
const MAGENTA: [u8; 3] = [236, 96, 236];
const PALE: [u8; 3] = [220, 226, 240];
const SLIME: [u8; 3] = [160, 200, 120];

/// The sprite of `kind`, a bug or the player (as `role`).
pub const fn of_kind(kind: Kind, role: Option<Role>) -> Sprite {
    const fn s(rows: [&'static str; 4], body: [u8; 3], bobs: bool) -> Sprite {
        Sprite { rows, body, bobs }
    }
    match kind {
        Kind::Player => s(player_rows(role), PLAYER, false),
        Kind::InfiniteLoop => s([".##.", "#..#", "#..#", ".##."], PINK, true),
        Kind::NullPointer => s(["..#.", ".o.#", "####", "..#."], CYAN, false),
        Kind::MemoryLeak => s([".##.", "#oo#", "####", "#.#."], TEAL, true),
        Kind::LeakedBlock => s(["....", ".##.", ".##.", "...."], SLIME, false),
        Kind::Heisenbug => s(["#.#.", ".#.#", "#o#.", ".#.#"], VIOLET, true),
        Kind::OffByOne => s([".#..", "##..", ".#..", "###."], CYAN, false),
        Kind::FlakyTest => s(["##.#", "#o##", "#.##", "##.#"], PALE, true),
        Kind::RaceCondition => s(["o.o.", "####", ".#.#", "#.#."], ORANGE, true),
        Kind::Deadlock => s([".##.", "#..#", "####", "#xx#"], PALE, false),
        Kind::ForkBomb => s(["#..#", ".##.", "..#.", ".###"], ORANGE, true),
        Kind::ZombieProcess => s(["##..", "#o##", "##..", "#.#."], GREEN, true),
        Kind::StackOverflow => s([".##.", "####", ".##.", "####"], VIOLET, false),
        Kind::Timeout => s(["####", "#.+#", "#..#", "####"], PINK, false),
        Kind::MergeConflict => s(["#..#", ".##.", ".##.", "#..#"], MAGENTA, false),
        Kind::PriorityInversion => s(["####", ".##.", ".##.", "...."], TEAL, false),
        Kind::Spinlock => s([".#..", "..##", "##..", "..#."], CYAN, true),
        Kind::BufferOverflow => s([".+..", "#+.#", "#..#", "####"], TEAL, false),
        Kind::GarbageCollector => s(["####", ".#..", "####", "#.#."], GREEN, false),
        Kind::BitRot => s(["#..#", ".#..", "..#.", "#..#"], SLIME, true),
        Kind::KernelPanic => s(["+.+.", ".##.", "#oo#", ".##."], ORANGE, true),
        Kind::Daemon => s(["#..#", "####", "#oo#", ".##."], MAGENTA, true),
        Kind::ThunderingHerd => s(["#...", "###.", "#.#.", "#.#."], PALE, true),
        Kind::LoadBalancer => s(["..#.", "####", "#..#", "#..#"], CYAN, false),
        Kind::Regression => s(["..#.", ".#..", "####", ".#.."], VIOLET, false),
        Kind::SpaghettiCode => s(["#.##", "##.#", "#.##", ".#.#"], ORANGE, true),
        Kind::CachePoisoning => s(["..#.", ".##.", "#xx#", ".##."], GREEN, false),
        Kind::LegacyCode => s(["#.#.", "####", "#..#", "####"], PALE, false),
        // Drawn 8x8 from [`ROOT_CAUSE`]; this is its middle, for anything
        // that wants a 4x4.
        Kind::RootCause => s([".##.", "#oo#", "#xx#", ".##."], ROOT_CAUSE_BODY, false),
    }
}

/// The player's shape per role; the Frontend's when there is none.
const fn player_rows(role: Option<Role>) -> [&'static str; 4] {
    match role {
        Some(Role::Backend) => ["####", ".oo.", "####", "#..#"],
        Some(Role::Sre) => ["+##+", ".oo.", "####", ".#.#"],
        Some(Role::Data) => [".##.", "#oo#", ".##.", "#..#"],
        Some(Role::Frontend) | None => [".##.", ".oo.", "####", ".#.#"],
    }
}

/// The sprite of an item, low in its tile so it reads as lying there, in
/// `color` (the palette's item color).
pub const fn of_item(item: ItemKind, color: [u8; 3]) -> Sprite {
    let rows = match item {
        ItemKind::Coffee => ["....", ".###", ".##.", "...."],
        ItemKind::Sudo => ["..#.", ".###", "..#.", "...."],
        ItemKind::LogFile => ["....", ".##.", ".#+.", ".##."],
        ItemKind::RmRf => ["....", "...#", "..#.", ".#.."],
        ItemKind::RubberDuck => ["....", ".##.", "###.", ".##."],
        ItemKind::Package(_) => ["....", ".++.", ".##.", "...."],
        ItemKind::MechanicalKeyboard => ["....", "....", "####", "+#+#"],
        ItemKind::Laptop => ["....", ".##.", ".##.", "####"],
        ItemKind::FireExtinguisher => ["..#.", ".##.", ".##.", ".##."],
        ItemKind::Hoodie => ["....", "####", ".##.", ".##."],
        ItemKind::Headphones => ["....", ".##.", "#..#", "#..#"],
        ItemKind::DuckyShirt => ["....", "#++#", ".##.", ".##."],
        ItemKind::Refactor => ["....", "#..#", ".##.", "#..#"],
        ItemKind::Breakpoint => ["....", ".##.", "#++#", ".##."],
        ItemKind::Kill9 => ["....", "#.#.", "##..", "#.#."],
        ItemKind::Firewall => ["....", "####", "#.#.", "####"],
        ItemKind::Profiler => ["....", "...#", ".#.#", "##.#"],
        ItemKind::Linter => ["....", "#...", "#...", "###."],
        ItemKind::Runbook => ["....", "###.", "#+#.", "###."],
        ItemKind::Pizza => ["....", "####", ".##.", "..#."],
    };
    Sprite {
        rows,
        body: color,
        bobs: false,
    }
}

/// What a mask character is drawn as, given the body's light, or `None`
/// for nothing.
pub fn ink(ch: u8, body: Rgb) -> Option<Rgb> {
    match ch {
        b'#' => Some(body),
        b'+' => Some(body * 1.35),
        b'o' => Some(Rgb::new(1.2, 1.2, 1.2)),
        b'x' => Some(Rgb::new(0.03, 0.03, 0.05)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind of bug on the codex, the Leaked Block and the Root Cause.
    const BUGS: [Kind; 28] = [
        Kind::InfiniteLoop,
        Kind::NullPointer,
        Kind::MemoryLeak,
        Kind::LeakedBlock,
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
        Kind::RootCause,
    ];

    #[test]
    fn no_two_bugs_share_a_shape_and_masks_are_4x4() {
        for (i, a) in BUGS.iter().enumerate() {
            let sa = of_kind(*a, None);
            assert!(sa.rows.iter().all(|r| r.len() == 4), "{a:?}");
            assert!(sa.rows.iter().any(|r| r.contains('#')), "{a:?} has a body");
            for b in &BUGS[i + 1..] {
                let sb = of_kind(*b, None);
                assert_ne!(sa.rows, sb.rows, "{a:?} and {b:?} share a shape");
            }
        }
        assert!(ROOT_CAUSE.iter().all(|r| r.len() == 8));
    }

    #[test]
    fn no_bug_wears_the_players_yellow_or_the_danger_red() {
        let danger = crate::light::to_rgb(
            crate::palette::Palette::new(crate::palette::ColorMode::TrueColor).danger,
        )
        .unwrap();
        let far = |a: [u8; 3], b: [u8; 3]| {
            (0..3).map(|i| u32::from(a[i].abs_diff(b[i]))).sum::<u32>() > 90
        };
        for kind in BUGS {
            let body = of_kind(kind, None).body;
            assert!(far(body, PLAYER), "{kind:?} looks like the player");
            assert!(far(body, danger), "{kind:?} looks like danger");
        }
    }

    #[test]
    fn every_role_has_its_own_player_and_every_item_a_picture() {
        let roles = [Role::Frontend, Role::Backend, Role::Sre, Role::Data];
        for (i, a) in roles.iter().enumerate() {
            for b in &roles[i + 1..] {
                assert_ne!(player_rows(Some(*a)), player_rows(Some(*b)));
            }
        }
        let items = [
            ItemKind::Coffee,
            ItemKind::Sudo,
            ItemKind::LogFile,
            ItemKind::RmRf,
            ItemKind::RubberDuck,
            ItemKind::Package(root_cause_core::PackageKind::Malware),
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
        for (i, a) in items.iter().enumerate() {
            for b in &items[i + 1..] {
                assert_ne!(
                    of_item(*a, [0; 3]).rows,
                    of_item(*b, [0; 3]).rows,
                    "{a:?} {b:?}"
                );
            }
        }
    }
}
