//! The game screen.

use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget, Wrap};
use root_cause_core::{Game, Kind, Pos, Tile};

use crate::palette::Palette;

/// Smallest area the game screen draws into. Smaller areas get a message.
pub const MIN_WIDTH: u16 = 40;
/// See [`MIN_WIDTH`].
pub const MIN_HEIGHT: u16 = 10;

/// Draws the map, the entities on it, and a status line.
#[derive(Debug)]
pub struct GameView<'a> {
    game: &'a Game,
    palette: Palette,
    quit_hint: bool,
}

impl<'a> GameView<'a> {
    /// A view of `game` drawn with `palette`.
    pub const fn new(game: &'a Game, palette: Palette) -> Self {
        Self {
            game,
            palette,
            quit_hint: true,
        }
    }

    /// Leaves "q quit" out of the hints, for front ends with nothing to quit
    /// to (a browser tab).
    pub const fn without_quit_hint(mut self) -> Self {
        self.quit_hint = false;
        self
    }

    fn render_too_small(&self, area: Rect, buf: &mut Buffer) {
        let text = format!(
            "Root Cause needs at least {MIN_WIDTH}x{MIN_HEIGHT}; this is {}x{}.",
            area.width, area.height
        );
        Paragraph::new(text)
            .style(Style::new().fg(self.palette.status))
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true })
            .render(area, buf);
    }

    fn render_status(&self, area: Rect, buf: &mut Buffer) {
        let p = self.palette;
        let line = Line::from(vec![
            Span::styled(
                " Root Cause ",
                Style::new().fg(p.status).add_modifier(Modifier::BOLD),
            ),
            // The turn comes before the seed: a 20-digit seed must not push
            // the counter off a 40-column screen.
            Span::styled(
                format!(
                    " depth {}  turn {}  seed {} ",
                    self.game.depth(),
                    self.game.turn(),
                    self.game.seed()
                ),
                Style::new().fg(p.status),
            ),
            Span::styled(
                if self.quit_hint {
                    " hjkl/arrows move  > descend  . wait  q quit"
                } else {
                    " hjkl/arrows move  > descend  . wait"
                },
                Style::new().fg(p.dim),
            ),
        ]);
        line.render(area, buf);
    }

    fn render_map(&self, area: Rect, buf: &mut Buffer) {
        let map = self.game.map();
        let origin = viewport_origin(
            map.width(),
            map.height(),
            i32::from(area.width),
            i32::from(area.height),
            self.game.player_pos(),
        );
        let p = self.palette;
        for sy in 0..area.height {
            for sx in 0..area.width {
                let world = Pos::new(origin.x + i32::from(sx), origin.y + i32::from(sy));
                if !map.contains(world) {
                    continue;
                }
                let seen = self.game.visible().is_visible(world);
                if !seen && !self.game.explored().is_visible(world) {
                    continue;
                }
                let (glyph, color) = match map.tile(world) {
                    Tile::Wall => ("#", p.wall),
                    Tile::Floor => (".", p.floor),
                    Tile::StairsDown => (">", p.stairs),
                };
                // Remembered cells keep their glyph but lose their color.
                let cell = &mut buf[(area.x + sx, area.y + sy)];
                cell.set_symbol(glyph);
                if seen {
                    cell.set_fg(color);
                } else {
                    // Dim as well as recolored: in 16 colors the memory and
                    // floor colors can be the same.
                    cell.set_fg(p.memory)
                        .set_style(Style::new().add_modifier(Modifier::DIM));
                }
            }
        }
        for (_, entity) in self.game.entities() {
            if !self.game.visible().is_visible(entity.pos) {
                continue;
            }
            let (sx, sy) = (entity.pos.x - origin.x, entity.pos.y - origin.y);
            let (Ok(sx), Ok(sy)) = (u16::try_from(sx), u16::try_from(sy)) else {
                continue;
            };
            if sx >= area.width || sy >= area.height {
                continue;
            }
            let (glyph, style) = match entity.kind {
                Kind::Player => ("@", Style::new().fg(p.player).add_modifier(Modifier::BOLD)),
            };
            buf[(area.x + sx, area.y + sy)]
                .set_symbol(glyph)
                .set_style(style);
        }
    }
}

impl Widget for GameView<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
            self.render_too_small(area, buf);
            return;
        }
        let map_area = Rect {
            height: area.height - 1,
            ..area
        };
        let status_area = Rect {
            y: area.y + area.height - 1,
            height: 1,
            ..area
        };
        self.render_map(map_area, buf);
        self.render_status(status_area, buf);
    }
}

/// Map coordinates of the top-left screen cell. A map that fits is centered;
/// a larger one follows the player, clamped so no space is wasted at an edge.
fn viewport_origin(map_w: i32, map_h: i32, view_w: i32, view_h: i32, focus: Pos) -> Pos {
    let axis = |map: i32, view: i32, focus: i32| {
        if map <= view {
            -(view - map) / 2
        } else {
            (focus - view / 2).clamp(0, map - view)
        }
    };
    Pos::new(axis(map_w, view_w, focus.x), axis(map_h, view_h, focus.y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::ColorMode;
    use insta::assert_snapshot;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use root_cause_core::{Action, Dir};

    fn draw(game: &Game, w: u16, h: u16) -> Terminal<TestBackend> {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal
            .draw(|f| {
                f.render_widget(
                    GameView::new(game, Palette::new(ColorMode::TrueColor)),
                    f.area(),
                )
            })
            .unwrap();
        terminal
    }

    /// Feature p0-walk-local: the buffer before and after one move.
    #[test]
    fn snapshot_before_and_after_a_move() {
        let mut game = Game::sandbox(42).unwrap();
        assert_snapshot!("sandbox_start", draw(&game, 60, 18).backend());
        game.apply(Action::Move(Dir::E));
        assert_snapshot!("sandbox_after_move_east", draw(&game, 60, 18).backend());
    }

    #[test]
    fn small_view_follows_the_player() {
        let game = Game::sandbox(42).unwrap();
        assert_snapshot!("sandbox_small_view", draw(&game, 40, 10).backend());
    }

    #[test]
    fn too_small_shows_a_message() {
        let game = Game::sandbox(42).unwrap();
        assert_snapshot!("too_small", draw(&game, 30, 6).backend());
    }

    #[test]
    fn turn_counter_survives_the_largest_seed_at_minimum_width() {
        let mut game = Game::sandbox(u64::MAX).unwrap();
        game.apply(Action::Wait);
        let terminal = draw(&game, MIN_WIDTH, MIN_HEIGHT);
        let buf = terminal.backend().buffer();
        let last: String = (0..MIN_WIDTH)
            .map(|x| buf[(x, MIN_HEIGHT - 1)].symbol())
            .collect();
        assert!(last.contains("turn 1"), "{last:?}");
    }

    #[test]
    fn quit_hint_can_be_left_out() {
        let game = Game::sandbox(1).unwrap();
        let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
        let palette = Palette::new(ColorMode::TrueColor);
        terminal
            .draw(|f| f.render_widget(GameView::new(&game, palette).without_quit_hint(), f.area()))
            .unwrap();
        let buf = terminal.backend().buffer();
        let last: String = (0..80).map(|x| buf[(x, 11)].symbol()).collect();
        assert!(
            last.contains(". wait") && !last.contains("quit"),
            "{last:?}"
        );
    }

    #[test]
    fn player_is_drawn_in_its_color() {
        let game = Game::sandbox(42).unwrap();
        let terminal = draw(&game, 60, 18);
        let buf = terminal.backend().buffer();
        let at = buf.content.iter().position(|c| c.symbol() == "@").unwrap();
        assert_eq!(
            buf.content[at].fg,
            Palette::new(ColorMode::TrueColor).player
        );
    }

    #[test]
    fn viewport_centers_small_maps_and_clamps_large_ones() {
        assert_eq!(
            viewport_origin(10, 4, 20, 10, Pos::new(0, 0)),
            Pos::new(-5, -3)
        );
        assert_eq!(
            viewport_origin(100, 50, 20, 10, Pos::new(1, 1)),
            Pos::new(0, 0)
        );
        assert_eq!(
            viewport_origin(100, 50, 20, 10, Pos::new(99, 49)),
            Pos::new(80, 40)
        );
        assert_eq!(
            viewport_origin(100, 50, 20, 10, Pos::new(50, 25)),
            Pos::new(40, 20)
        );
    }
}
