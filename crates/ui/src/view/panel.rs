//! The crafted side panel: a frame in the layer's line style round the
//! player's health, skill and depth, then each bug in sight with its health
//! and its plan, and the Root Cause's portrait when it is in sight.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};
use root_cause_core::{Kind, MAX_DEPTH};

use super::{GameView, describe, glyph_of, state_note, wrap_words};
use crate::style;
use crate::walls::{self, E, N, S, W};

/// The Root Cause, drawn in half blocks: an eye with roots under it.
const PORTRAIT: [&str; 7] = [
    "   ▄▄████▄▄   ",
    " ▄██▀▀  ▀▀██▄ ",
    "▐█▌ ▄▀▀▀▄ ▐█▌",
    "▐█▌ ▀▄▄▄▀ ▐█▌",
    " ▀██▄▄  ▄▄██▀ ",
    "  ▄▀▀█▀▀█▀▀▄  ",
    " ▀  ▀   ▀  ▀  ",
];

/// Most pips a bug's health is drawn with; more health is scaled down.
const MAX_PIPS: i32 = 8;

/// A health bar `width` cells wide, `hp` of `max` full.
pub(super) fn bar(hp: i32, max: i32, width: usize) -> String {
    let max = max.max(1);
    let width_i = i32::try_from(width).unwrap_or(0);
    let full = usize::try_from((hp.clamp(0, max) * width_i + max - 1) / max).unwrap_or(0);
    let full = full.min(width);
    format!("{}{}", "█".repeat(full), "░".repeat(width - full))
}

/// A bug's health as pips: one per point, or scaled to [`MAX_PIPS`]; a
/// living bug always shows at least one.
pub(super) fn pips(hp: i32, max: i32) -> (usize, usize) {
    let max = max.max(1);
    let total = max.min(MAX_PIPS);
    let mut full = (hp.clamp(0, max) * total + max - 1) / max;
    if hp > 0 {
        full = full.max(1);
    }
    let full = usize::try_from(full).unwrap_or(0);
    (full, usize::try_from(total).unwrap_or(0) - full)
}

impl GameView<'_> {
    /// The crafted side panel in `area`.
    pub(super) fn render_panel(&self, area: Rect, buf: &mut Buffer) {
        if area.width < 8 || area.height < 4 {
            return;
        }
        let p = self.palette;
        let game = self.game;
        let layer = game.layer();
        let lines = style::layer_style(layer).lines;
        let frame = Style::new().fg(style::layer_style(layer).wall_color(&p));
        let g = |mask| walls::glyph(mask, lines).to_string();
        let (left, right) = (area.left(), area.right() - 1);
        let (top, bottom) = (area.top(), area.bottom() - 1);
        for x in left..=right {
            buf[(x, top)].set_symbol(&g(E | W)).set_style(frame);
            buf[(x, bottom)].set_symbol(&g(E | W)).set_style(frame);
        }
        for y in top..=bottom {
            buf[(left, y)].set_symbol(&g(N | S)).set_style(frame);
            buf[(right, y)].set_symbol(&g(N | S)).set_style(frame);
        }
        buf[(left, top)].set_symbol(&g(E | S));
        buf[(right, top)].set_symbol(&g(S | W));
        buf[(left, bottom)].set_symbol(&g(N | E));
        buf[(right, bottom)].set_symbol(&g(N | W));
        // The layer's name in the top edge.
        let title = format!(" {} {}/{MAX_DEPTH} ", layer.name(), layer.depth());
        Line::from(Span::styled(
            title,
            Style::new().fg(p.player).add_modifier(Modifier::BOLD),
        ))
        .render(
            Rect {
                x: left + 2,
                y: top,
                width: area.width.saturating_sub(4),
                height: 1,
            },
            buf,
        );
        let inner = Rect {
            x: left + 2,
            y: top + 1,
            width: area.width.saturating_sub(4),
            height: area.height.saturating_sub(2),
        };
        let width = usize::from(inner.width);
        let mut out = Vec::new();

        // Health, spelled out as well as colored (pillar 4).
        let (hp, max_hp) = game.player_hp();
        let (color, word) = if hp * 4 <= max_hp {
            (p.danger, " LOW")
        } else if hp * 2 <= max_hp {
            (p.player, "")
        } else {
            (p.stairs, "")
        };
        let numbers = format!(" {}/{max_hp}{word}", hp.max(0));
        let bar_width = width
            .saturating_sub(3 + numbers.chars().count())
            .clamp(3, 12);
        out.push(Line::from(vec![
            Span::styled(
                "HP ",
                Style::new().fg(p.status).add_modifier(Modifier::BOLD),
            ),
            Span::styled(bar(hp, max_hp, bar_width), Style::new().fg(color)),
            Span::styled(numbers, Style::new().fg(color).add_modifier(Modifier::BOLD)),
        ]));
        // On a short screen only health stays above the divider, so the
        // bugs in sight still show (the status bar has the skill and depth).
        let compact = inner.height < 10;
        if let Some(role) = game.role().filter(|_| !compact) {
            let (state, s) = match game.skill_cooldown() {
                0 => (
                    "ready".to_string(),
                    Style::new().fg(p.stairs).add_modifier(Modifier::BOLD),
                ),
                n => (format!("in {n}"), Style::new().fg(p.dim)),
            };
            out.push(Line::from(vec![
                Span::styled(format!("{} ", role.skill()), Style::new().fg(p.status)),
                Span::styled(state, s),
            ]));
        }
        // The call stack, one cell a layer, down to the Root Cause.
        let depth = game.depth();
        let mut track = vec![Span::styled("stack ", Style::new().fg(p.status))];
        for d in 1..=MAX_DEPTH {
            let (cell, s) = match d.cmp(&depth) {
                std::cmp::Ordering::Less => ("■", Style::new().fg(p.dim)),
                std::cmp::Ordering::Equal => {
                    ("■", Style::new().fg(p.player).add_modifier(Modifier::BOLD))
                }
                std::cmp::Ordering::Greater => ("□", Style::new().fg(p.dim)),
            };
            track.push(Span::styled(cell, s));
        }
        if !compact {
            out.push(Line::from(track));
        }
        if let Some(turns) = game.timeout_in() {
            let warn = turns <= root_cause_core::door::TIMEOUT_WARNING;
            out.push(Line::styled(
                format!("Timeout in {turns}"),
                Style::new().fg(if warn { p.danger } else { p.dim }),
            ));
        }
        let divider_row = out.len();
        out.push(Line::default());

        if !compact {
            out.push(Line::styled(
                "In sight",
                Style::new().fg(p.status).add_modifier(Modifier::BOLD),
            ));
        }
        let player = game.player_pos();
        let mut bugs: Vec<_> = game
            .entities()
            .filter(|(id, e)| {
                !matches!(e.kind, Kind::Player | Kind::LeakedBlock) && game.shows(*id)
            })
            .collect();
        bugs.sort_by_key(|(_, e)| e.pos.chebyshev(player));
        if bugs.is_empty() {
            out.push(Line::styled("no bugs", Style::new().fg(p.dim)));
        }
        let boss_in_sight = bugs.iter().any(|(_, e)| e.kind == Kind::RootCause);
        for (id, bug) in bugs {
            let max = bug.kind.stats().max_hp;
            out.push(Line::from(vec![
                Span::styled(
                    format!("{} ", glyph_of(bug.kind)),
                    Style::new().fg(p.bug).add_modifier(Modifier::BOLD),
                ),
                Span::styled(bug.kind.name(), Style::new().fg(p.status)),
            ]));
            let (full, empty) = pips(bug.hp, max);
            out.push(Line::from(vec![
                Span::raw("  "),
                Span::styled("●".repeat(full), Style::new().fg(p.bug)),
                Span::styled("○".repeat(empty), Style::new().fg(p.dim)),
                Span::styled(format!(" {}/{max}", bug.hp), Style::new().fg(p.dim)),
            ]));
            let (text, danger) = describe(game.intent(id), player, game);
            let plan = if danger {
                Style::new().fg(p.danger).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(p.dim)
            };
            // "deep:" leads the plan, and the plan wraps instead of being
            // cut at the frame.
            let text = if bug.out_of_depth {
                format!("deep: {text}")
            } else {
                text
            };
            for (i, line) in wrap_words(&text, width, 2).into_iter().enumerate() {
                if i == 0 && bug.out_of_depth {
                    let rest = line.trim_start().trim_start_matches("deep:").to_string();
                    out.push(Line::from(vec![
                        Span::raw("  "),
                        Span::styled(
                            "deep:",
                            Style::new().fg(p.danger).add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(rest, plan),
                    ]));
                } else {
                    out.push(Line::styled(line, plan));
                }
            }
            if let Some(note) = state_note(bug) {
                for line in wrap_words(&note, width, 2) {
                    out.push(Line::styled(line, Style::new().fg(p.dim)));
                }
            }
        }
        let portrait_rows = u16::try_from(PORTRAIT.len()).unwrap_or(u16::MAX);
        let text_rows = u16::try_from(out.len()).unwrap_or(u16::MAX);
        let show_portrait =
            boss_in_sight && inner.width >= 14 && inner.height > text_rows + portrait_rows;
        Paragraph::new(out).render(inner, buf);
        // A divider under the player's own lines.
        let divider = inner.y + u16::try_from(divider_row).unwrap_or(0);
        if divider < bottom {
            for x in left..=right {
                buf[(x, divider)].set_symbol(&g(E | W)).set_style(frame);
            }
            buf[(left, divider)].set_symbol(&g(N | E | S));
            buf[(right, divider)].set_symbol(&g(N | S | W));
        }
        if show_portrait {
            let y0 = bottom - portrait_rows;
            let x0 = inner.x + (inner.width.saturating_sub(14)) / 2;
            for (row, text) in (y0..).zip(PORTRAIT) {
                Line::styled(text, Style::new().fg(p.bug)).render(
                    Rect {
                        x: x0,
                        y: row,
                        width: 14,
                        height: 1,
                    },
                    buf,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::LineStyle;

    #[test]
    fn a_health_bar_fills_by_share_and_never_empties_too_soon() {
        assert_eq!(bar(20, 20, 10), "██████████");
        assert_eq!(bar(0, 20, 10), "░░░░░░░░░░");
        assert_eq!(bar(1, 20, 10), "█░░░░░░░░░");
        assert_eq!(bar(10, 20, 10), "█████░░░░░");
        assert_eq!(bar(-3, 20, 4), "░░░░");
    }

    #[test]
    fn pips_scale_down_and_keep_one_while_alive() {
        assert_eq!(pips(4, 6), (4, 2));
        assert_eq!(pips(40, 40), (8, 0));
        assert_eq!(pips(1, 40), (1, 7));
        assert_eq!(pips(0, 40), (0, 8));
    }

    #[test]
    fn every_line_style_frames_the_panel() {
        for lines in [
            LineStyle::Round,
            LineStyle::Thin,
            LineStyle::Double,
            LineStyle::Heavy,
            LineStyle::Broken,
        ] {
            let corner = walls::glyph(E | S, lines);
            assert_ne!(corner, walls::glyph(E | W, lines));
        }
    }
}
