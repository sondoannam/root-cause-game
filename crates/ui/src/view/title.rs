//! The title screen: the name in half blocks over a quiet incident log, and
//! a menu that works by key and by mouse.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Widget};

use super::GameView;
use crate::play::TitleItem;

/// The letters of the name, 5 pixels wide and 6 high, `#` lit.
fn letter(c: char) -> [&'static str; 6] {
    match c {
        'R' => ["####.", "#...#", "####.", "#.#..", "#..#.", "#...#"],
        'O' => [".###.", "#...#", "#...#", "#...#", "#...#", ".###."],
        'T' => ["#####", "..#..", "..#..", "..#..", "..#..", "..#.."],
        'C' => [".####", "#....", "#....", "#....", "#....", ".####"],
        'A' => [".###.", "#...#", "#####", "#...#", "#...#", "#...#"],
        'U' => ["#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
        'S' => [".####", "#....", ".###.", "....#", "....#", "####."],
        'E' => ["#####", "#....", "####.", "#....", "#....", "#####"],
        _ => ["....."; 6],
    }
}

/// `text` in half blocks: three rows of characters, two pixels to a cell.
pub(super) fn logo(text: &str) -> [String; 3] {
    let mut pixels = vec![String::new(); 6];
    for (i, c) in text.chars().enumerate() {
        for (row, line) in pixels.iter_mut().enumerate() {
            if i > 0 {
                line.push('.');
            }
            line.push_str(if c == ' ' { ".." } else { letter(c)[row] });
        }
    }
    let half = |top: &str, bottom: &str| -> String {
        top.chars()
            .zip(bottom.chars())
            .map(|(t, b)| match (t == '#', b == '#') {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            })
            .collect()
    };
    [
        half(&pixels[0], &pixels[1]),
        half(&pixels[2], &pixels[3]),
        half(&pixels[4], &pixels[5]),
    ]
}

/// Lines of an incident log, behind the name.
const INCIDENT: [&str; 12] = [
    "02:14:07 WARN  p99 latency over budget on /checkout",
    "02:14:09 ERROR NullPointerException at CartService.java:212",
    "02:14:11 INFO  retrying request 3/5",
    "02:14:15 ERROR connection pool exhausted (64/64)",
    "02:14:16 WARN  queue depth 18233 and rising",
    "02:14:20 ERROR deadlock detected on table orders",
    "02:14:22 INFO  rolling back deploy 4f9c2e1",
    "02:14:31 ERROR rollback failed: migration 0042 irreversible",
    "02:14:33 WARN  kernel: out of memory, killing process 4412",
    "02:14:40 ERROR legacy module PAYROLL.CBL returned -1",
    "02:14:41 INFO  paging on-call engineer",
    "02:14:42 INFO  on-call engineer acknowledged",
];

/// Whether the screen has room for the big name: wide enough, and tall
/// enough for it over all `rows` of the menu.
fn wide(area: Rect, rows: u16) -> bool {
    area.width >= 60 && area.height.saturating_sub(1) >= rows + 6
}

/// Rows from the top of the name to the first menu item: the logo's three
/// rows, a line under it and a gap when wide; else the name and a gap; on a
/// screen too short for the gap, the name alone; and on one too short for
/// that, no name, so every item of the menu still shows.
fn lead(area: Rect, rows: u16) -> u16 {
    let room = area.height.saturating_sub(1);
    if wide(area, rows) {
        6
    } else if room < rows + 1 {
        0
    } else if room < rows + 3 {
        1
    } else {
        3
    }
}

/// Where the title screen puts each menu item on a screen of `area`: the
/// row of each, and the columns they span.
pub(super) fn menu_rows(area: Rect, quit: bool, board: bool) -> (Vec<u16>, u16, u16) {
    let menu = TitleItem::menu(quit, board);
    let rows = u16::try_from(menu.len()).unwrap_or(0);
    let lead = lead(area, rows);
    let block = lead + rows;
    let top = area.y + area.height.saturating_sub(1).saturating_sub(block) / 2;
    let first = top + lead;
    let width = 16;
    let left = area.x + area.width.saturating_sub(width) / 2;
    ((first..first + rows).collect(), left, left + width)
}

impl GameView<'_> {
    /// The title screen over `area`.
    pub(super) fn render_title(&self, selected: usize, quit: bool, area: Rect, buf: &mut Buffer) {
        Clear.render(area, buf);
        let p = self.palette;
        // The incident, faint, from the top.
        // A line every second and a half, while motion is on.
        let scroll = self.effects.map_or(0, |fx| fx.phase(2) / 3);
        let skip = usize::try_from((self.game.seed() + scroll) % 12).unwrap_or(0);
        for (row, text) in (area.y..area.bottom()).zip(INCIDENT.iter().cycle().skip(skip)) {
            Line::styled(*text, Style::new().fg(p.memory).add_modifier(Modifier::DIM)).render(
                Rect {
                    x: area.x + 1,
                    y: row,
                    width: area.width.saturating_sub(1),
                    height: 1,
                },
                buf,
            );
        }
        let board = self.seat.is_some();
        let (rows, left, right) = menu_rows(area, quit, board);
        let Some(&first) = rows.first() else { return };
        let width = right - left;
        let center = |text_width: u16| area.x + area.width.saturating_sub(text_width) / 2;
        let clear_row = |buf: &mut Buffer, y: u16, x: u16, w: u16| {
            if y >= area.bottom() {
                return;
            }
            for cx in x..(x + w).min(area.right()) {
                buf[(cx, y)].reset();
            }
        };
        // A quiet box round the name and the menu, so the log stays behind.
        let wide = wide(area, u16::try_from(rows.len()).unwrap_or(0));
        let box_w: u16 = if wide { 60 } else { 24 };
        let lead = lead(area, u16::try_from(rows.len()).unwrap_or(0));
        let box_top = first.saturating_sub(lead).max(area.y);
        let box_bottom = (rows.last().copied().unwrap_or(first) + 1).min(area.bottom() - 1);
        for y in box_top..=box_bottom {
            clear_row(buf, y, center(box_w), box_w);
        }
        let name = Style::new().fg(p.bug).add_modifier(Modifier::BOLD);
        let tagline = "find it before it finds you";
        if wide {
            let lines = logo("ROOT CAUSE");
            let w = u16::try_from(lines[0].chars().count()).unwrap_or(0);
            let x = center(w);
            let y0 = first - 5;
            for (y, line) in (y0..).zip(&lines) {
                clear_row(buf, y, x.saturating_sub(1), w + 2);
                Line::styled(line.clone(), name).render(Rect::new(x, y, w, 1), buf);
            }
            let tw = u16::try_from(tagline.len()).unwrap_or(0);
            clear_row(buf, y0 + 3, center(tw).saturating_sub(1), tw + 2);
            Line::styled(tagline, Style::new().fg(p.dim))
                .render(Rect::new(center(tw), y0 + 3, tw, 1), buf);
        } else if lead > 0 {
            let text = "ROOT CAUSE";
            let w = u16::try_from(text.len()).unwrap_or(0);
            let y = first - lead.min(2);
            clear_row(buf, y, center(w).saturating_sub(1), w + 2);
            Line::styled(text, name).render(Rect::new(center(w), y, w, 1), buf);
        }
        for ((y, item), i) in rows.iter().zip(TitleItem::menu(quit, board)).zip(0..) {
            // A screen too short for the whole menu shows what fits.
            if *y >= area.bottom() {
                continue;
            }
            clear_row(buf, *y, left.saturating_sub(1), width + 2);
            let here = i == selected;
            let style = if here {
                Style::new()
                    .fg(p.player)
                    .add_modifier(Modifier::BOLD | Modifier::REVERSED)
            } else {
                Style::new().fg(p.status)
            };
            Line::from(vec![
                Span::styled(format!(" {} ", item.key()), Style::new().fg(p.item)),
                Span::styled(format!(" {:<11}", item.label()), style),
            ])
            .render(Rect::new(left, *y, width, 1), buf);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_is_three_rows_of_half_blocks() {
        let lines = logo("ROOT CAUSE");
        let widths: Vec<usize> = lines.iter().map(|l| l.chars().count()).collect();
        assert_eq!(widths, [56, 56, 56]);
        assert!(lines.iter().all(|l| l.chars().all(|c| " ▀▄█".contains(c))));
    }

    #[test]
    fn menu_rows_fit_small_screens() {
        for (w, h) in [(40, 10), (80, 10), (80, 11), (80, 14), (80, 24), (120, 40)] {
            let area = Rect::new(0, 0, w, h);
            let (rows, left, right) = menu_rows(area, true, false);
            assert_eq!(rows.len(), 8);
            assert!(rows.iter().all(|y| *y < h - 1), "{w}x{h}");
            let (rows, _, _) = menu_rows(area, true, true);
            assert_eq!(rows.len(), 9, "with the board");
            assert!(rows.iter().all(|y| *y < h - 1), "{w}x{h} with the board");
            assert!(rows.iter().all(|y| *y < h - 1), "{w}x{h}");
            assert!(right <= w && left < right);
        }
    }

    /// Every small size the game allows draws the title, with Quit and
    /// without (the browser), without running off the screen.
    #[test]
    fn the_title_draws_on_every_small_screen() {
        let palette = crate::Palette::new(crate::ColorMode::TrueColor);
        for quit in [true, false] {
            let play = if quit {
                crate::Play::titled(1)
            } else {
                crate::Play::titled(1).without_quit()
            };
            for h in crate::MIN_HEIGHT..=14 {
                for w in [crate::MIN_WIDTH, 59, 60, 80] {
                    let mut terminal =
                        ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
                    terminal
                        .draw(|f| f.render_widget(GameView::of(&play, palette), f.area()))
                        .unwrap();
                }
            }
        }
    }
}
