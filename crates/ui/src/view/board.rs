//! The daily board's screens: a day's ranking, and the name prompt.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Widget};

use super::{GameView, panel, thousands, wrap_words};
use crate::play::Seat;
use crate::style;

impl GameView<'_> {
    /// `area` inside a round frame titled `title`, when there is room for
    /// one and the look is crafted.
    pub(super) fn board_frame(&self, title: &str, area: Rect, buf: &mut Buffer) -> Rect {
        ratatui::widgets::Clear.render(area, buf);
        let p = self.palette;
        if p.crafted && area.width >= 30 && area.height >= 8 {
            panel::frame(
                buf,
                area,
                style::LineStyle::Round,
                Style::new().fg(p.dim),
                Some((title, Style::new().fg(p.bug).add_modifier(Modifier::BOLD))),
            )
        } else {
            area
        }
    }

    /// The board of the day at `day`, with the run at `selected` picked.
    pub(super) fn render_board(&self, day: usize, selected: usize, area: Rect, buf: &mut Buffer) {
        let area = self.board_frame("DAILY BOARD", area, buf);
        let p = self.palette;
        let width = usize::from(area.width);
        let height = usize::from(area.height);
        let Some(board) = self.boards.get(day) else {
            Paragraph::new(Line::styled(
                "No board yet.",
                Style::new().fg(p.status).add_modifier(Modifier::BOLD),
            ))
            .render(area, buf);
            return;
        };
        let when = if day == 0 { " (today)" } else { "" };
        let runs = match board.len() {
            1 => "1 run".to_string(),
            n => format!("{n} runs"),
        };
        let mut lines = vec![Line::styled(
            format!("{}{when}: {runs}", board.date()),
            Style::new().fg(p.status).add_modifier(Modifier::BOLD),
        )];
        if board.is_empty() {
            lines.push(Line::styled(
                "Nobody has finished today's daily yet. Each player's first try counts.",
                Style::new().fg(p.dim),
            ));
            Paragraph::new(lines).render(area, buf);
            return;
        }
        let me = match self.seat {
            Some(Seat::Named(name)) => Some(name.as_str()),
            _ => None,
        };
        // The list scrolls to keep the selected run in sight, with room
        // for the header and the two lines about it.
        let rows = height.saturating_sub(4).max(1);
        let first = selected.saturating_sub(rows - 1);
        for (i, entry) in board.ranked().iter().enumerate().skip(first).take(rows) {
            let run = &entry.run;
            let result = if run.won { "won " } else { "died" };
            let text = format!(
                " {:>3}. {:<16} {result}  depth {}  {:<8} {:>5} turns  {:>7}",
                i + 1,
                entry.name,
                run.depth,
                run.role.as_deref().unwrap_or("-"),
                run.turns,
                thousands(run.score),
            );
            let text: String = text.chars().take(width).collect();
            let color = if me == Some(entry.name.as_str()) {
                p.player
            } else if run.won {
                p.stairs
            } else {
                p.status
            };
            let style = if i == selected {
                Style::new()
                    .fg(color)
                    .add_modifier(Modifier::BOLD | Modifier::REVERSED)
            } else {
                Style::new().fg(color)
            };
            lines.push(Line::styled(text, style));
        }
        if let Some(entry) = board.ranked().get(selected) {
            lines.push(Line::raw(""));
            let about = match &entry.run.killer {
                Some(killer) => format!("killed by {killer} at depth {}", entry.run.depth),
                None => "the Root Cause fixed".into(),
            };
            lines.extend(
                wrap_words(
                    &format!("{}: {about}; Enter watches it", entry.name),
                    width,
                    0,
                )
                .into_iter()
                .map(|l| Line::styled(l, Style::new().fg(p.dim))),
            );
        }
        Paragraph::new(lines).render(area, buf);
    }

    /// The prompt for a board name.
    pub(super) fn render_name(&self, area: Rect, buf: &mut Buffer) {
        let area = self.board_frame("DAILY BOARD", area, buf);
        let p = self.palette;
        let width = usize::from(area.width);
        let mut lines = vec![Line::styled(
            "Pick a name for the daily board",
            Style::new().fg(p.status).add_modifier(Modifier::BOLD),
        )];
        lines.extend(
            wrap_words(
                &format!(
                    "{} to {} letters and digits. It stays with your SSH key.",
                    crate::NAME_MIN,
                    crate::NAME_MAX
                ),
                width,
                0,
            )
            .into_iter()
            .map(|l| Line::styled(l, Style::new().fg(p.dim))),
        );
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            format!(" > {}_", self.name_entry),
            Style::new().fg(p.player).add_modifier(Modifier::BOLD),
        ));
        if let Some(note) = self.name_note {
            lines.extend(
                wrap_words(note, width, 0)
                    .into_iter()
                    .map(|l| Line::styled(l, Style::new().fg(p.danger))),
            );
        }
        Paragraph::new(lines).render(area, buf);
    }
}
