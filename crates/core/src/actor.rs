//! Who is on the map: kinds, their numbers, and how bugs decide what to do.

use crate::geom::Pos;
use crate::mapgen::Rect;
use crate::rng::GameRng;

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
        }
    }

    /// The name players read.
    pub const fn name(self) -> &'static str {
        match self {
            Kind::Player => "you",
            Kind::InfiniteLoop => "Infinite Loop",
        }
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

    /// The tile this actor means to step onto or strike next, if it has a
    /// plan. Front ends show it so a bug never surprises the player.
    pub fn intent(&self) -> Option<Pos> {
        match self {
            Ai::Player => None,
            Ai::Loop { cycle, at } => cycle.get((at + 1) % cycle.len()).copied(),
        }
    }

    /// Where this actor stands, according to its plan.
    pub fn current(&self) -> Option<Pos> {
        match self {
            Ai::Player => None,
            Ai::Loop { cycle, at } => cycle.get(*at).copied(),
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
