//! The offer of staging before a first run, and the one question about
//! sharing after it.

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
        // How to move comes before the long description, so a 10-row screen
        // still shows it.
        for text in [
            "Move with the arrows or hjkl. Walk into a bug to hit it.",
            "Staging is a quiet floor before the incident: about two minutes that \
             show how to move, fight, use a package and throw one. Dying there costs \
             nothing; its stairs start your run.",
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

    /// The question asked once after the first finished run.
    pub(super) fn render_ask_share(&self, area: Rect, buf: &mut Buffer) {
        let area = self.board_frame("SHARING", area, buf);
        let p = self.palette;
        let width = usize::from(area.width);
        let mut lines = vec![Line::styled(
            "One question, asked once.",
            Style::new().fg(p.status).add_modifier(Modifier::BOLD),
        )];
        for text in [
            crate::QUESTION,
            "A summary is the game and rules versions, seed, role, severity, how the run \
             ended, depth, killer, turns and score. It is always kept where you \
             play; it leaves only if you say yes.",
        ] {
            lines.push(Line::raw(""));
            lines.extend(
                wrap_words(text, width, 0)
                    .into_iter()
                    .map(|l| Line::styled(l, Style::new().fg(p.dim))),
            );
        }
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            " y shares   n does not",
            Style::new().fg(p.player).add_modifier(Modifier::BOLD),
        ));
        Paragraph::new(lines).render(area, buf);
    }
}
