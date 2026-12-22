//! The offer of staging before a first run.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Widget};

use super::{GameView, wrap_words};

impl GameView<'_> {
    /// Staging, offered before a first run as `role`.
    pub(super) fn render_offer(&self, role: root_cause_core::Role, area: Rect, buf: &mut Buffer) {
        let area = self.board_frame("STAGING", area, buf);
        let p = self.palette;
        let width = usize::from(area.width);
        // The keys come first, so even the smallest screen shows them.
        let mut lines = vec![
            Line::styled(
                format!("First time on call, {}?", role.name()),
                Style::new().fg(p.status).add_modifier(Modifier::BOLD),
            ),
            Line::styled(
                " Enter plays staging   s skips to depth 1",
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            ),
        ];
        for text in [
            "Staging is a quiet floor before the incident: about two minutes that \
             show how to move, fight, use a package and throw one. Dying there costs \
             nothing; its stairs start your run.",
            "Move with the arrows or hjkl. Walk into a bug to hit it.",
        ] {
            lines.push(Line::raw(""));
            lines.extend(
                wrap_words(text, width, 0)
                    .into_iter()
                    .map(|l| Line::styled(l, Style::new().fg(p.dim))),
            );
        }
        Paragraph::new(lines).render(area, buf);
    }
}
