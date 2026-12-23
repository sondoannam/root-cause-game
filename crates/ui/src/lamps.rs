//! Light per pixel for the close-up, with shadows.
//!
//! Every lamp is a point: the player's torch in the layer's light color, each
//! bug in sight in its own color, the stairs in sight, and fire. A lamp
//! reaches the tiles it can see (the same shadowcasting as the player's
//! sight, so walls cast real shadows), and its light falls off smoothly with
//! the distance to each pixel. Lamps add.
//!
//! What a lamp reaches depends only on the turn: the light changes when
//! something moves, never between frames. Only fire flickers, by `phase`.

use root_cause_core::fov::{self, FOV_RADIUS, Visibility};
use root_cause_core::items::LOG_SIGHT_BONUS;
use root_cause_core::{Game, Kind, Pos, Tile};

use crate::floors::mix;
use crate::light::to_rgb;
use crate::palette::Palette;
use crate::pixels::Rgb;
use crate::style::BACKGROUND;

/// One light source.
#[derive(Clone, Debug)]
struct Lamp {
    at: Pos,
    color: Rgb,
    /// Tiles from the lamp where its light ends.
    radius: f32,
    /// What it reaches; `None` for the player's torch, which reaches what
    /// the player sees.
    reach: Option<Visibility>,
}

/// The lamps of one turn.
#[derive(Clone, Debug)]
pub struct Lamps {
    lamps: Vec<Lamp>,
    ambient: Rgb,
}

/// Light everywhere in sight, however far from a lamp: a faint, cool fill.
const AMBIENT: Rgb = Rgb::new(0.26, 0.27, 0.31);

impl Lamps {
    /// The lamps of `game` as it is now, in `palette`'s colors with the
    /// torch in `torch`; `phase` makes fire flicker (0 is still).
    pub fn of(game: &Game, palette: &Palette, torch: [u8; 3], phase: u64) -> Self {
        let of = |c| Rgb::from_bytes(to_rgb(c).unwrap_or(BACKGROUND));
        let map = game.map();
        let fields = game.fields();
        let visible = game.visible();
        let reach =
            |at: Pos, radius: i32| fov::compute_with(map, at, radius, |p| fields.blocks_sight(p));
        let bonus = if game.log_turns() > 0 {
            LOG_SIGHT_BONUS
        } else {
            0
        };
        #[allow(clippy::cast_precision_loss)]
        let sight = (FOV_RADIUS + bonus) as f32;
        let me = game.player_pos();
        let mut lamps = vec![Lamp {
            at: me,
            color: Rgb::from_bytes(torch) * 1.5,
            radius: sight + 0.5,
            reach: None,
        }];
        for (id, e) in game.entities() {
            if e.kind != Kind::Player && game.shows(id) && visible.is_visible(e.pos) {
                // Each bug glows in its own sprite's color.
                let body = crate::sprites::of_kind(e.kind, None).body;
                lamps.push(Lamp {
                    at: e.pos,
                    color: Rgb::from_bytes(body) * 0.8,
                    radius: 2.5,
                    reach: Some(reach(e.pos, 3)),
                });
            }
        }
        // Stairs and fire within the player's sight.
        let r = FOV_RADIUS + bonus;
        for y in me.y - r..=me.y + r {
            for x in me.x - r..=me.x + r {
                let p = Pos::new(x, y);
                if !map.contains(p) || !visible.is_visible(p) {
                    continue;
                }
                if map.tile(p) == Tile::StairsDown {
                    lamps.push(Lamp {
                        at: p,
                        color: of(palette.stairs) * 0.9,
                        radius: 2.8,
                        reach: Some(reach(p, 3)),
                    });
                }
                if fields.is_burning(p) {
                    let tile =
                        (u64::from(p.x.unsigned_abs()) << 32) | u64::from(p.y.unsigned_abs());
                    #[allow(clippy::cast_precision_loss)]
                    let n = (mix(tile ^ phase.wrapping_mul(0x9E37_79B9)) >> 40) as f32
                        / (1u64 << 24) as f32;
                    let flicker = if phase == 0 { 1.0 } else { 0.8 + 0.4 * n };
                    lamps.push(Lamp {
                        at: p,
                        color: of(palette.fire) * flicker,
                        radius: 3.2,
                        reach: Some(reach(p, 4)),
                    });
                }
            }
        }
        Self {
            lamps,
            ambient: AMBIENT,
        }
    }

    /// The light on the pixel at `(wx, wy)` in map units (tile `at` covers
    /// `at.x..at.x + 1`), a tile the player sees.
    pub fn at(&self, game: &Game, at: Pos, wx: f32, wy: f32) -> Rgb {
        let mut sum = self.ambient;
        for lamp in &self.lamps {
            let reached = match &lamp.reach {
                Some(v) => v.is_visible(at),
                None => game.visible().is_visible(at),
            };
            if !reached {
                continue;
            }
            #[allow(clippy::cast_precision_loss)]
            let (lx, ly) = (lamp.at.x as f32 + 0.5, lamp.at.y as f32 + 0.5);
            let d = ((wx - lx).powi(2) + (wy - ly).powi(2)).sqrt();
            let k = (1.0 - (d / lamp.radius).powi(2)).max(0.0);
            sum += lamp.color * (k * k);
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::ColorMode;
    use root_cause_core::Map;

    fn game(text: &str) -> Game {
        let (map, start) = Map::parse(text).unwrap();
        Game::new(3, map, start)
    }

    fn lamps(game: &Game) -> Lamps {
        Lamps::of(
            game,
            &Palette::new(ColorMode::TrueColor),
            [255, 214, 150],
            0,
        )
    }

    fn luma(c: Rgb) -> f32 {
        c.luma()
    }

    #[test]
    fn light_falls_off_with_distance() {
        let g = game("##########\n#@.......#\n##########");
        let l = lamps(&g);
        let mut last = f32::MAX;
        for x in 1..9 {
            #[allow(clippy::cast_precision_loss)]
            let v = luma(l.at(&g, Pos::new(x, 1), x as f32 + 0.5, 1.5));
            assert!(v <= last, "x {x}");
            last = v;
        }
        let near = luma(l.at(&g, Pos::new(2, 1), 2.5, 1.5));
        let far = luma(l.at(&g, Pos::new(8, 1), 8.5, 1.5));
        assert!(near > far * 1.5, "{near} {far}");
        assert!(
            far >= AMBIENT.luma() - 1e-6,
            "never below the ambient light"
        );
    }

    #[test]
    fn a_wall_casts_a_shadow_from_a_lamp() {
        // Stairs (a lamp) at the right; a wall stub between them and the
        // tile below-left of it.
        let g = game("#######\n#@...>#\n#...#.#\n#.....#\n#######");
        let l = lamps(&g);
        let stairs = l.lamps.iter().find(|m| m.at == Pos::new(5, 1)).unwrap();
        let reach = stairs.reach.as_ref().unwrap();
        assert!(reach.is_visible(Pos::new(5, 2)), "open below the stairs");
        assert!(!reach.is_visible(Pos::new(3, 3)), "behind the wall stub");
    }

    #[test]
    fn lamps_add() {
        let g = game("#########\n#@..>...#\n#########");
        let both = lamps(&g);
        let torch_only = Lamps {
            lamps: both.lamps.iter().take(1).cloned().collect(),
            ambient: AMBIENT,
        };
        let at = Pos::new(4, 1);
        let (a, b) = (both.at(&g, at, 4.5, 1.5), torch_only.at(&g, at, 4.5, 1.5));
        assert!(a.r > b.r && a.g > b.g && a.b > b.b, "{a:?} {b:?}");
    }

    #[test]
    fn a_bug_lights_the_tile_it_stands_on() {
        let mut g = game("###########\n#@........#\n###########");
        let far = Pos::new(8, 1);
        let before = luma(lamps(&g).at(&g, far, 8.5, 1.5));
        g.put_bug(root_cause_core::Kind::NullPointer, far, false);
        let after = luma(lamps(&g).at(&g, far, 8.5, 1.5));
        assert!(after > before * 1.3, "{before} {after}");
    }
}
