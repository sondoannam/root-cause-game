//! The game state and the only way to change it: `Game::apply`.
//!
//! Front ends turn input into an [`Action`], call [`Game::apply`], and read the
//! returned [`Event`]s. They never write to the state directly (decision 0004).

use slotmap::{SlotMap, new_key_type};

use crate::geom::{Dir, Pos};
use crate::map::{Map, MapParseError};
use crate::rng::RunRng;

new_key_type! {
    /// Stable id of an entity. Hold this, never a reference.
    pub struct EntityId;
}

/// What an entity is, which decides how front ends draw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// The debug process the player controls.
    Player,
}

/// Something on the map.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entity {
    /// What it is.
    pub kind: Kind,
    /// Where it stands.
    pub pos: Pos,
}

/// Something the player (or later, a monster) asks to do this turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Step one cell.
    Move(Dir),
    /// Let a turn pass.
    Wait,
}

/// What happened as a result of an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// `entity` moved from `from` to `to`.
    Moved {
        /// Who moved.
        entity: EntityId,
        /// Where it was.
        from: Pos,
        /// Where it is now.
        to: Pos,
    },
    /// `entity` walked into something solid at `at`; no turn was spent.
    Bumped {
        /// Who bumped.
        entity: EntityId,
        /// The blocked cell.
        at: Pos,
    },
    /// A turn passed.
    TurnEnded {
        /// Turns completed so far.
        turn: u32,
    },
}

/// The phase 0 sandbox: a static map to walk around in.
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

/// One run.
#[derive(Clone, Debug)]
pub struct Game {
    seed: u64,
    // Read by the rules from phase 1 (combat, AI); never handed out, so random
    // state only changes inside `apply` (decision 0004).
    #[expect(dead_code, reason = "first used by phase 1 rules")]
    rng: RunRng,
    map: Map,
    entities: SlotMap<EntityId, Entity>,
    player: EntityId,
    turn: u32,
}

impl Game {
    /// A run on `map`, with the player at `start`.
    pub fn new(seed: u64, map: Map, start: Pos) -> Self {
        let mut entities = SlotMap::with_key();
        let player = entities.insert(Entity {
            kind: Kind::Player,
            pos: start,
        });
        Self {
            seed,
            rng: RunRng::new(seed),
            map,
            entities,
            player,
            turn: 0,
        }
    }

    /// The phase 0 sandbox.
    pub fn sandbox(seed: u64) -> Result<Self, MapParseError> {
        let (map, start) = Map::parse(SANDBOX_MAP)?;
        Ok(Self::new(seed, map, start))
    }

    /// The run's seed.
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Turns completed.
    pub const fn turn(&self) -> u32 {
        self.turn
    }

    /// The current map.
    pub const fn map(&self) -> &Map {
        &self.map
    }

    /// The player's id.
    pub const fn player(&self) -> EntityId {
        self.player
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

    /// Performs the player's `action` and returns what happened.
    pub fn apply(&mut self, action: Action) -> Vec<Event> {
        let mut events = Vec::new();
        let player = self.player;
        match action {
            Action::Move(dir) => {
                let from = self.entities[player].pos;
                let to = from.step(dir);
                if !self.map.tile(to).is_walkable() || self.occupied(to) {
                    events.push(Event::Bumped {
                        entity: player,
                        at: to,
                    });
                    return events;
                }
                self.entities[player].pos = to;
                events.push(Event::Moved {
                    entity: player,
                    from,
                    to,
                });
            }
            Action::Wait => {}
        }
        self.turn += 1;
        events.push(Event::TurnEnded { turn: self.turn });
        events
    }

    fn occupied(&self, pos: Pos) -> bool {
        self.entities.values().any(|e| e.pos == pos)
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
}
