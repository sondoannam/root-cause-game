//! The game state and the only way to change it: `Game::apply`.
//!
//! Front ends turn input into an [`Action`], call [`Game::apply`], and read the
//! returned [`Event`]s. They never write to the state directly (decision 0004).

use slotmap::{SlotMap, new_key_type};

use crate::fov::{self, Visibility};
use crate::geom::{Dir, Pos};
use crate::map::{Map, MapParseError, Tile};
use crate::mapgen;
use crate::rng::{RunRng, Stream};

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
    /// Take the stairs down, when standing on them.
    Descend,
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
    /// The player went down to `depth`.
    Descended {
        /// The new depth, from 1.
        depth: u32,
    },
    /// `Descend` was asked for away from the stairs; no turn was spent.
    NoStairsHere,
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
}

impl Game {
    /// A run on `map`, with the player at `start`.
    pub fn new(seed: u64, map: Map, start: Pos) -> Self {
        let mut entities = SlotMap::with_key();
        let player = entities.insert(Entity {
            kind: Kind::Player,
            pos: start,
        });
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
        };
        game.update_sight();
        game
    }

    /// Recomputes what the player sees and adds it to what they remember.
    fn update_sight(&mut self) {
        self.visible = fov::compute(&self.map, self.player_pos(), fov::FOV_RADIUS);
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

    /// A new run: depth 1 generated from `seed`.
    pub fn new_run(seed: u64) -> Self {
        let mut rng = RunRng::new(seed);
        let level = mapgen::generate(rng.stream(Stream::Mapgen));
        let mut game = Self::new(seed, level.map, level.start);
        game.rng = rng;
        game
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

    /// Current depth, from 1.
    pub const fn depth(&self) -> u32 {
        self.depth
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
                self.update_sight();
                events.push(Event::Moved {
                    entity: player,
                    from,
                    to,
                });
            }
            Action::Wait => {}
            Action::Descend => {
                if self.map.tile(self.entities[player].pos) != Tile::StairsDown {
                    events.push(Event::NoStairsHere);
                    return events;
                }
                let level = mapgen::generate(self.rng.stream(Stream::Mapgen));
                self.explored = Visibility::empty(level.map.width(), level.map.height());
                self.map = level.map;
                self.entities[player].pos = level.start;
                self.depth += 1;
                self.update_sight();
                events.push(Event::Descended { depth: self.depth });
            }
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
