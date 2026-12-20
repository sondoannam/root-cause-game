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

    /// Whether the player knows `p` as floor they could walk on and it is
    /// not burning.
    fn travelable(&self, p: Pos) -> bool {
        self.explored().is_visible(p)
            && self.map().tile(p).is_walkable()
            && !self.fields().is_burning(p)
    }

    /// The first step on a shortest walk to any of `goals` that goes round
    /// whoever stands in the way: walking never attacks.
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
        let field = DijkstraMap::compute(self.map(), goals, open);
        field.downhill(me, open)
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
}
