//! Travel: where auto-explore and the walk to the stairs step next.
//!
//! These only answer "which way?" from what the player knows: tiles they
//! have seen, never the rest of the map. Front ends decide when to keep
//! walking and when to stop (a bug in sight, an item, a hit).

use crate::dijkstra::DijkstraMap;
use crate::game::Game;
use crate::geom::{Dir, Pos};
use crate::map::Tile;

impl Game {
    /// The first step towards the nearest explored floor that borders the
    /// unexplored, walking only on explored floor and around fire. `None`
    /// when everything the player can reach is explored, or the way is
    /// blocked.
    pub fn explore_step(&self) -> Option<Dir> {
        let map = self.map();
        let explored = self.explored();
        let mut frontier = Vec::new();
        for y in 0..map.height() {
            for x in 0..map.width() {
                let p = Pos::new(x, y);
                if self.travelable(p)
                    && Dir::ALL.iter().any(|d| {
                        let q = p.step(*d);
                        map.contains(q) && !explored.is_visible(q)
                    })
                {
                    frontier.push((p, 0));
                }
            }
        }
        self.step_towards(&frontier)
    }

    /// The first step towards stairs the player has seen. `None` without
    /// known stairs, when standing on them, or when the way is blocked.
    pub fn stairs_step(&self) -> Option<Dir> {
        let map = self.map();
        let mut stairs = Vec::new();
        for y in 0..map.height() {
            for x in 0..map.width() {
                let p = Pos::new(x, y);
                if map.tile(p) == Tile::StairsDown && self.explored().is_visible(p) {
                    stairs.push((p, 0));
                }
            }
        }
        self.step_towards(&stairs)
    }

    /// The first step towards `target`, a tile the player has seen and could
    /// stand on. `None` when it is not one (a conveyor isn't), when already
    /// there, or when the way is blocked.
    pub fn step_to(&self, target: Pos) -> Option<Dir> {
        // Nobody can stop on a conveyor: it would carry them off the target
        // and the walk would chase it forever.
        if !self.travelable(target) || self.map().tile(target).conveys().is_some() {
            return None;
        }
        self.step_towards(&[(target, 0)])
    }

    /// Whether the player knows `p` as floor they could walk on and it
    /// doesn't hurt: not burning, and not Kernel space unless sudo runs.
    fn travelable(&self, p: Pos) -> bool {
        self.explored().is_visible(p)
            && self.map().tile(p).is_walkable()
            && !self.fields().is_burning(p)
            && (self.map().tile(p) != Tile::Privileged || self.sudo_turns() > 0)
    }

    /// The first step on a shortest walk to any of `goals` that goes round
    /// whoever stands in the way: walking never attacks. It keeps off
    /// conveyors where it can, since a walk along one against the flow
    /// never gets anywhere, and crosses one only when it must.
    fn step_towards(&self, goals: &[(Pos, i32)]) -> Option<Dir> {
        if goals.is_empty() {
            return None;
        }
        let me = self.player_pos();
        let occupied: Vec<Pos> = self
            .entities()
            .map(|(_, e)| e.pos)
            .filter(|p| *p != me)
            .collect();
        let open = |p: Pos| self.travelable(p) && !occupied.contains(&p);
        let dry = |p: Pos| open(p) && self.map().tile(p).conveys().is_none();
        DijkstraMap::compute(self.map(), goals, dry)
            .downhill(me, dry)
            .or_else(|| DijkstraMap::compute(self.map(), goals, open).downhill(me, open))
    }
}

#[cfg(test)]
mod tests {
    use crate::game::{Action, Game};
    use crate::map::Tile;

    #[test]
    fn exploring_reaches_everything_then_stops() {
        let mut game = Game::sandbox(3).unwrap();
        let map = game.map().clone();
        let mut steps = 0;
        while let Some(dir) = game.explore_step() {
            game.apply(Action::Move(dir));
            steps += 1;
            assert!(steps < 500, "it keeps finding somewhere new");
        }
        assert!(steps > 10, "the sandbox has more than one room");
        for y in 0..map.height() {
            for x in 0..map.width() {
                let p = crate::geom::Pos::new(x, y);
                if map.tile(p).is_walkable() {
                    assert!(game.explored().is_visible(p), "{p:?} left unexplored");
                }
            }
        }
    }

    #[test]
    fn a_walk_never_ends_on_a_conveyor() {
        let (map, start) = crate::map::Map::parse(
            "\
#######
#.....#
#@»»».#
#.....#
#######",
        )
        .unwrap();
        let game = Game::new(1, map, start);
        assert_eq!(game.step_to(crate::geom::Pos::new(3, 2)), None);
        assert!(game.step_to(crate::geom::Pos::new(5, 2)).is_some());
    }

    #[test]
    fn the_walk_to_the_stairs_needs_seen_stairs_and_ends_on_them() {
        let mut game = Game::new_run(7);
        if game
            .explored()
            .iter()
            .all(|p| game.map().tile(p) != Tile::StairsDown)
        {
            assert_eq!(game.stairs_step(), None, "unknown stairs");
        }
        // Explore until the stairs are known, then walk to them.
        while game.stairs_step().is_none() && !game.is_over() {
            let Some(dir) = game.explore_step() else {
                break;
            };
            game.apply(Action::Move(dir));
        }
        let mut steps = 0;
        while let Some(dir) = game.stairs_step() {
            game.apply(Action::Move(dir));
            steps += 1;
            if game.is_over() || steps > 300 {
                break;
            }
        }
        if !game.is_over() {
            assert_eq!(game.map().tile(game.player_pos()), Tile::StairsDown);
        }
    }

    #[test]
    fn a_walk_to_a_seen_tile_gets_there_and_unseen_tiles_are_refused() {
        let mut game = Game::sandbox(3).unwrap();
        let me = game.player_pos();
        let target = crate::geom::Pos::new(me.x - 5, me.y - 3);
        assert!(game.explored().is_visible(target));
        let mut steps = 0;
        while let Some(dir) = game.step_to(target) {
            game.apply(Action::Move(dir));
            steps += 1;
            assert!(steps <= 5, "a straight walk, diagonals count one");
        }
        assert_eq!(game.player_pos(), target);
        assert_eq!(game.step_to(crate::geom::Pos::new(0, 0)), None, "a wall");
        assert_eq!(
            game.step_to(crate::geom::Pos::new(1, 13)),
            None,
            "never seen"
        );
    }
}
