//! The game state and the only way to change it: `Game::apply`.
//!
//! Front ends turn input into an [`Action`], call [`Game::apply`], and read the
//! returned [`Event`]s. They never write to the state directly (decision 0004).

use slotmap::{SlotMap, new_key_type};

pub use crate::actor::{ACTION_COST, Ai, Kind, Stats};
use crate::fov::{self, Visibility};
use crate::geom::{Dir, Pos};
use crate::map::{Map, MapParseError, Tile};
use crate::mapgen::{self, Level};
use crate::rng::{RunRng, Stream};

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
    energy: i32,
    ai: Ai,
}

impl Entity {
    fn new(kind: Kind, pos: Pos, ai: Ai) -> Self {
        Self {
            kind,
            pos,
            hp: kind.stats().max_hp,
            energy: 0,
            ai,
        }
    }

    /// The tile it means to step onto or strike on its next action.
    pub fn intent(&self) -> Option<Pos> {
        self.ai.intent()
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
    },
    /// An entity ran out of hit points. For the player, the run is over.
    Died {
        /// Who died. A dead bug's id no longer resolves.
        entity: EntityId,
        /// What it was.
        kind: Kind,
        /// What killed it.
        killer: Kind,
    },
    /// The player went down to a new depth.
    Descended {
        /// The new depth, from 1.
        depth: u32,
    },
    /// The player tried to descend away from the stairs. Costs no turn.
    NoStairsHere,
    /// A player turn finished.
    TurnEnded {
        /// Turns completed so far.
        turn: u32,
    },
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
    killer: Option<Kind>,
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
            killer: None,
        };
        game.update_sight();
        game
    }

    /// A new run: depth 1 generated from `seed`, with its bugs.
    pub fn new_run(seed: u64) -> Self {
        let mut rng = RunRng::new(seed);
        let level = mapgen::generate(rng.stream(Stream::Mapgen));
        let mut game = Self::new(seed, level.map.clone(), level.start);
        game.rng = rng;
        game.spawn_bugs(&level);
        game
    }

    /// The phase 0 sandbox.
    pub fn sandbox(seed: u64) -> Result<Self, MapParseError> {
        let (map, start) = Map::parse(SANDBOX_MAP)?;
        Ok(Self::new(seed, map, start))
    }

    /// Puts bugs in the rooms of `level`, never in the first room, where the
    /// player starts. Deeper levels get more.
    fn spawn_bugs(&mut self, level: &Level) {
        let rng = self.rng.stream(Stream::Mapgen);
        let mut rooms: Vec<_> = level.rooms.iter().skip(1).copied().collect();
        let wanted = (1 + self.depth as usize).min(rooms.len());
        for i in 0..wanted {
            // Partial Fisher-Yates: rooms[..=i] are the picks so far.
            let left = u32::try_from(rooms.len() - i).unwrap_or(u32::MAX);
            let j = i + rng.below(left) as usize;
            rooms.swap(i, j);
            let Some(ai) = Ai::loop_around(rooms[i], rng) else {
                continue;
            };
            let Some(pos) = ai.current() else { continue };
            self.entities
                .insert(Entity::new(Kind::InfiniteLoop, pos, ai));
        }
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

    /// Whether the player has died. A finished game ignores actions.
    pub const fn is_over(&self) -> bool {
        self.killer.is_some()
    }

    /// What killed the player, once the run is over.
    pub const fn killer(&self) -> Option<Kind> {
        self.killer
    }

    /// The player's hit points: (left, maximum).
    pub fn player_hp(&self) -> (i32, i32) {
        let p = &self.entities[self.player];
        (p.hp, p.kind.stats().max_hp)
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
        if !self.player_acts(action, &mut events) {
            return events;
        }
        self.entities[self.player].energy -= ACTION_COST;
        self.run_bugs(&mut events);
        self.update_sight();
        if !self.is_over() {
            self.turn += 1;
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
                if let Some(target) = self.entity_at(to) {
                    self.attack(player, target, events);
                } else if self.map.tile(to).is_walkable() {
                    self.entities[player].pos = to;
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
            Action::Wait => {}
            Action::Descend => {
                if self.map.tile(self.entities[player].pos) != Tile::StairsDown {
                    events.push(Event::NoStairsHere);
                    return false;
                }
                self.descend(events);
            }
        }
        true
    }

    fn descend(&mut self, events: &mut Vec<Event>) {
        let level = mapgen::generate(self.rng.stream(Stream::Mapgen));
        let player = self.player;
        self.entities.retain(|id, _| id == player);
        self.explored = Visibility::empty(level.map.width(), level.map.height());
        self.map = level.map.clone();
        self.entities[player].pos = level.start;
        self.depth += 1;
        self.spawn_bugs(&level);
        self.update_sight();
        events.push(Event::Descended { depth: self.depth });
    }

    /// Gives every actor energy and lets the bugs spend theirs, until the
    /// player can act again or dies.
    fn run_bugs(&mut self, events: &mut Vec<Event>) {
        while !self.is_over() && self.entities[self.player].energy < ACTION_COST {
            // Slot order is stable for a given history, so this stays
            // deterministic without sorting.
            let ids: Vec<EntityId> = self.entities.keys().collect();
            for &id in &ids {
                let e = &mut self.entities[id];
                e.energy += e.kind.stats().speed;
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
                    if let Some(e) = self.entities.get_mut(id) {
                        e.energy -= ACTION_COST;
                    }
                }
            }
        }
    }

    fn bug_acts(&mut self, id: EntityId, events: &mut Vec<Event>) {
        let Some(next) = self.entities[id].intent() else {
            return;
        };
        if let Some(target) = self.entity_at(next) {
            self.attack(id, target, events);
            return;
        }
        if !self.map.tile(next).is_walkable() {
            return;
        }
        let e = &mut self.entities[id];
        let from = e.pos;
        e.pos = next;
        if let Ai::Loop { cycle, at } = &mut e.ai {
            *at = (*at + 1) % cycle.len();
        }
        events.push(Event::Moved {
            entity: id,
            from,
            to: next,
        });
    }

    /// `attacker` hits `target` for a roll of its damage range.
    fn attack(&mut self, attacker: EntityId, target: EntityId, events: &mut Vec<Event>) {
        let attacker_kind = self.entities[attacker].kind;
        let target_kind = self.entities[target].kind;
        let stats = attacker_kind.stats();
        let damage = self
            .rng
            .stream(Stream::Combat)
            .range_inclusive(stats.attack_min, stats.attack_max);
        let t = &mut self.entities[target];
        t.hp -= damage;
        let dead = t.hp <= 0;
        events.push(Event::Attacked {
            attacker,
            attacker_kind,
            target,
            target_kind,
            damage,
        });
        if !dead {
            return;
        }
        events.push(Event::Died {
            entity: target,
            kind: target_kind,
            killer: attacker_kind,
        });
        if target == self.player {
            self.killer = Some(attacker_kind);
        } else {
            self.entities.remove(target);
        }
    }

    fn entity_at(&self, pos: Pos) -> Option<EntityId> {
        self.entities
            .iter()
            .find(|(_, e)| e.pos == pos)
            .map(|(id, _)| id)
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
        assert_eq!(game.entity(bug).unwrap().intent(), Some(Pos::new(5, 1)));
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
            killer: Kind::InfiniteLoop
        }));
        assert!(!events.iter().any(|e| matches!(e, Event::TurnEnded { .. })));
        assert!(game.is_over());
        assert_eq!(game.killer(), Some(Kind::InfiniteLoop));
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
    fn generated_levels_have_loops_outside_the_start_room() {
        for seed in 0..100 {
            let game = Game::new_run(seed);
            let bugs: Vec<_> = game
                .entities()
                .filter(|(id, _)| *id != game.player())
                .collect();
            assert!(!bugs.is_empty(), "seed {seed}");
            for (_, bug) in bugs {
                assert!(game.map().tile(bug.pos).is_walkable(), "seed {seed}");
                assert_ne!(bug.pos, game.player_pos(), "seed {seed}");
                assert!(game.map().tile(bug.intent().unwrap()).is_walkable());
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
