//! The crafted side panel: a frame in the layer's line style round the
//! player's health, skill and depth, then each bug in sight with its health
//! and its plan. Close up, the bug in focus (the one under the look cursor,
//! or else the nearest in sight) is drawn large under the list, and the
//! whole floor in braille under that; in the letters look, the Root
//! Cause's portrait when it is in sight.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};
use root_cause_core::{Kind, MAX_DEPTH};

use super::{GameView, describe, glyph_of, state_note, wrap_words};
use crate::style::{self, LineStyle};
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

/// Draws a box round `area` in `lines`, colored `style`, with `title` in
/// its top edge, and returns what is inside it.
pub(super) fn frame(
    buf: &mut Buffer,
    area: Rect,
    lines: LineStyle,
    style: Style,
    title: Option<(&str, Style)>,
) -> Rect {
    if area.width < 2 || area.height < 2 {
        return area;
    }
    let g = |mask| walls::glyph(mask, lines).to_string();
    let (left, right) = (area.left(), area.right() - 1);
    let (top, bottom) = (area.top(), area.bottom() - 1);
    for x in left..=right {
        buf[(x, top)].set_symbol(&g(E | W)).set_style(style);
        buf[(x, bottom)].set_symbol(&g(E | W)).set_style(style);
    }
    for y in top..=bottom {
        buf[(left, y)].set_symbol(&g(N | S)).set_style(style);
        buf[(right, y)].set_symbol(&g(N | S)).set_style(style);
    }
    buf[(left, top)].set_symbol(&g(E | S));
    buf[(right, top)].set_symbol(&g(S | W));
    buf[(left, bottom)].set_symbol(&g(N | E));
    buf[(right, bottom)].set_symbol(&g(N | W));
    if let Some((text, title_style)) = title {
        Line::from(Span::styled(format!(" {text} "), title_style)).render(
            Rect {
                x: left + 2,
                y: top,
                width: area.width.saturating_sub(4),
                height: 1,
            },
            buf,
        );
    }
    Rect {
        x: left + 2,
        y: top + 1,
        width: area.width.saturating_sub(4),
        height: area.height.saturating_sub(2),
    }
}

impl GameView<'_> {
    /// The card that names a layer on arrival, in the middle of `area`.
    pub(super) fn render_depth_card(&self, depth: u32, area: Rect, buf: &mut Buffer) {
        let p = self.palette;
        let Some(layer) = root_cause_core::Layer::ALL
            .get(usize::try_from(depth).unwrap_or(0).saturating_sub(1))
            .copied()
        else {
            return;
        };
        let look = style::layer_style(layer);
        let tagline = style::tagline(layer);
        let name = layer.name().to_uppercase();
        let text_w = tagline.chars().count().max(name.chars().count() + 4) + 4;
        let w = u16::try_from(text_w).unwrap_or(u16::MAX).min(area.width);
        let h = 6.min(area.height);
        if w < 16 || h < 6 {
            return;
        }
        let card = Rect {
            x: area.x + (area.width - w) / 2,
            y: area.y + (area.height - h) / 2,
            width: w,
            height: h,
        };
        ratatui::widgets::Clear.render(card, buf);
        let wall = Style::new().fg(look.wall_color(&p));
        let inner = frame(
            buf,
            card,
            look.lines,
            wall,
            Some((
                &format!("depth {depth} of {MAX_DEPTH}"),
                Style::new().fg(p.dim),
            )),
        );
        let center = |text: &str, y: u16, s: Style, buf: &mut Buffer| {
            let tw = u16::try_from(text.chars().count())
                .unwrap_or(0)
                .min(inner.width);
            Line::from(Span::styled(text.to_string(), s))
                .render(Rect::new(inner.x + (inner.width - tw) / 2, y, tw, 1), buf);
        };
        center(
            &name,
            inner.y + 1,
            Style::new()
                .fg(look.wall_color(&p))
                .add_modifier(Modifier::BOLD),
            buf,
        );
        center(tagline, inner.y + 2, Style::new().fg(p.status), buf);
    }

    /// The crafted side panel in `area`.
    /// The HP the panel shows while Rollback runs: from what the player had
    /// before it to what they have now, a step a frame; None when no
    /// rewind runs or it has nothing to count.
    fn rewinding_hp(&self) -> Option<i32> {
        let effects = self
            .effects
            .filter(|fx| fx.motion() != crate::fx::Motion::Still)?;
        let now = self.game.player_hp().0;
        effects.active().find_map(|(effect, frame)| match effect {
            crate::fx::Effect::Rewind { hp, .. } if hp != now => {
                let count = crate::skillfx::REWIND_FRAMES * 2 / 3;
                let frame = i64::try_from(frame.min(count)).unwrap_or(0);
                let count = i64::try_from(count).unwrap_or(1);
                let (hp, now) = (i64::from(hp), i64::from(now));
                i32::try_from(hp + (now - hp) * frame / count).ok()
            }
            _ => None,
        })
    }

    pub(super) fn render_panel(&self, area: Rect, buf: &mut Buffer, pixels: bool) {
        if area.width < 8 || area.height < 4 {
            return;
        }
        let p = self.palette;
        let game = self.game;
        let layer = game.layer();
        let lines = style::layer_style(layer).lines;
        let frame_style = Style::new().fg(style::layer_style(layer).wall_color(&p));
        let g = |mask| walls::glyph(mask, lines).to_string();
        let (left, right) = (area.left(), area.right() - 1);
        let bottom = area.bottom() - 1;
        let title = if game.is_staging() {
            "Staging".to_string()
        } else {
            format!("{} {}/{MAX_DEPTH}", layer.name(), layer.depth())
        };
        let inner = frame(
            buf,
            area,
            lines,
            frame_style,
            Some((
                &title,
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )),
        );
        let width = usize::from(inner.width);
        let mut out = Vec::new();

        // Health, spelled out as well as colored (pillar 4).
        let (hp, max_hp) = game.player_hp();
        // Rollback counts the HP back to what it was (feature p8-skills).
        let hp = self.rewinding_hp().unwrap_or(hp);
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
        // The bug in focus: under the look cursor, or else the Root Cause,
        // or else the nearest; only ever one the list shows, so never one
        // behind a wall.
        let cursor = match self.look {
            Some((at, true)) => bugs.iter().find(|(_, e)| e.pos == at),
            _ => None,
        };
        let focus = cursor
            .or_else(|| bugs.iter().find(|(_, e)| e.kind == Kind::RootCause))
            .or(bugs.first())
            .map(|(id, e)| (*id, e.kind, e.hp));
        if bugs.is_empty() {
            out.push(Line::styled("no bugs", Style::new().fg(p.dim)));
        }
        let boss_in_sight = bugs.iter().any(|(_, e)| e.kind == Kind::RootCause);
        for (id, bug) in bugs {
            let max = self.game.max_hp_of(bug.kind).max(bug.hp);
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
        let show_portrait = !pixels
            && boss_in_sight
            && inner.width >= 14
            && inner.height > text_rows + portrait_rows;
        Paragraph::new(out).render(inner, buf);
        // A divider under the player's own lines.
        let divider = inner.y + u16::try_from(divider_row).unwrap_or(0);
        if divider < bottom {
            for x in left..=right {
                buf[(x, divider)]
                    .set_symbol(&g(E | W))
                    .set_style(frame_style);
            }
            buf[(left, divider)].set_symbol(&g(N | E | S));
            buf[(right, divider)].set_symbol(&g(N | S | W));
        }
        // Close up: the bug in focus drawn large at the bottom, and the
        // whole floor in braille above it, each where there is room.
        let mut free = inner.height.saturating_sub(text_rows + 1);
        let mut floor = inner.bottom();
        if pixels && let Some((id, kind, hp)) = focus {
            // As large as fits: up to three pixels a sprite pixel (the
            // Root Cause, twice the size, up to two), down to one.
            let side: u16 = if kind == Kind::RootCause { 8 } else { 4 };
            let most = if kind == Kind::RootCause { 2 } else { 3 };
            let fits = (1..=most)
                .rev()
                .find(|k| free >= side * k / 2 + 2 && inner.width >= side * k + 2);
            if let Some(k) = fits {
                let art = side * k / 2;
                let at = Rect {
                    y: floor - art - 2,
                    height: art + 2,
                    ..inner
                };
                self.render_focus(id, kind, hp, usize::from(k), at, buf);
                free -= art + 2;
                floor = at.y;
            }
        }
        let map_rows = free.min(6);
        if pixels && map_rows >= 3 {
            let at = Rect {
                y: floor - map_rows,
                height: map_rows,
                ..inner
            };
            braille_map(game, at, buf, &p);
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

impl GameView<'_> {
    /// The bug `id` (a `kind` with `hp` left) drawn large in `area`: its
    /// sprite `k` pixels a pixel, lit from the top
    /// left on a glow of its own color, then its name and health, and what
    /// it is about to do.
    #[allow(clippy::cast_precision_loss)]
    fn render_focus(
        &self,
        id: root_cause_core::EntityId,
        kind: Kind,
        hp: i32,
        k: usize,
        area: Rect,
        buf: &mut Buffer,
    ) {
        use crate::closeup::{Edge, stamp};
        use crate::pixels::{Canvas, DepthPalette, Grade, Rgb};
        let p = self.palette;
        let game = self.game;
        let sprite = crate::sprites::of_kind(kind, None);
        let (rows, body) = if kind == Kind::RootCause {
            (
                crate::sprites::ROOT_CAUSE.to_vec(),
                crate::sprites::ROOT_CAUSE_BODY,
            )
        } else {
            (sprite.rows.to_vec(), sprite.body)
        };
        let big: Vec<String> = rows
            .iter()
            .flat_map(|r| {
                let wide: String = r.chars().flat_map(|c| std::iter::repeat_n(c, k)).collect();
                std::iter::repeat_n(wide, k)
            })
            .collect();
        let big: Vec<&str> = big.iter().map(String::as_str).collect();
        let art_rows = area.height - 2;
        let mut canvas = Canvas::new(usize::from(area.width), usize::from(art_rows) * 2);
        let (w, h) = (canvas.width() as f32, canvas.height() as f32);
        let glow = Rgb::from_bytes(body);
        for y in 0..canvas.height() {
            for x in 0..canvas.width() {
                let (dx, dy) = ((x as f32 - w / 2.0) / w, (y as f32 - h / 2.0) / h);
                let d2 = dx * dx * 2.0 + dy * dy * 2.0;
                let base = Rgb::new(0.04, 0.047, 0.063);
                canvas.set(x, y, base + glow * (0.22 * (1.0 - d2.min(1.0)).powi(2)));
            }
        }
        let x0 = (canvas.width().saturating_sub(big.len())) / 2;
        let y0 = (canvas.height().saturating_sub(big.len())) / 2;
        stamp(&mut canvas, (x0, y0), &big, glow * 1.1, Edge::Dark, 0);
        // A light from the top left: the upper left of the body brighter.
        for (r, row) in big.iter().enumerate() {
            for (c, ch) in row.bytes().enumerate() {
                if ch == b'#' {
                    let lit = 1.15 - 0.35 * (r + c) as f32 / (2 * big.len()) as f32;
                    canvas.set(x0 + c, y0 + r, glow * lit);
                }
            }
        }
        let slow = self
            .effects
            .is_some_and(|fx| fx.rate() == crate::fx::FrameRate::SSH);
        let colors = DepthPalette::for_depth(game.depth());
        let art = Rect {
            height: art_rows,
            ..area
        };
        canvas.blit(art, buf, Grade::for_mode(p.mode, slow, &colors));
        // Its name and health, then its plan.
        let max = game.max_hp_of(kind).max(hp);
        let (full, empty) = pips(hp, max);
        let tint = ratatui::style::Color::Rgb(body[0], body[1], body[2]);
        let tint = crate::style::resolve(body, p.mode, tint);
        Line::from(vec![
            Span::styled(
                kind.name(),
                Style::new().fg(tint).add_modifier(Modifier::BOLD),
            ),
            Span::raw(" "),
            Span::styled("●".repeat(full), Style::new().fg(p.bug)),
            Span::styled("○".repeat(empty), Style::new().fg(p.dim)),
        ])
        .render(
            Rect {
                y: area.y + art_rows,
                height: 1,
                ..area
            },
            buf,
        );
        let (plan, danger) = describe(game.intent(id), game.player_pos(), game);
        // One row: cut a long plan short where a word ends.
        let room = usize::from(area.width);
        let plan = if plan.chars().count() <= room {
            plan
        } else {
            let mut cut = String::new();
            for word in plan.split(' ') {
                if cut.chars().count() + word.chars().count() + 2 > room {
                    break;
                }
                if !cut.is_empty() {
                    cut.push(' ');
                }
                cut.push_str(word);
            }
            cut.push('…');
            cut
        };
        let style = if danger {
            Style::new().fg(p.danger).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(p.dim)
        };
        Line::styled(plan, style).render(
            Rect {
                y: area.y + art_rows + 1,
                height: 1,
                ..area
            },
            buf,
        );
    }
}

/// The known floor of `game` in braille, scaled to fit `area`: a dot for
/// every block with a known tile to stand on; the player's cell in the
/// player's color, the stairs' in theirs.
fn braille_map(
    game: &root_cause_core::Game,
    area: Rect,
    buf: &mut Buffer,
    p: &crate::palette::Palette,
) {
    const BITS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
    let map = game.map();
    let (dw, dh) = (i32::from(area.width) * 2, i32::from(area.height) * 4);
    let k = ((map.width() + dw - 1) / dw)
        .max((map.height() + dh - 1) / dh)
        .max(1);
    // The dots used, so the map sits in the middle of the area.
    let (used_w, used_h) = ((map.width() + k - 1) / k, (map.height() + k - 1) / k);
    let x_off = u16::try_from((dw - used_w).max(0) / 4).unwrap_or(0);
    let y_off = u16::try_from((dh - used_h).max(0) / 8).unwrap_or(0);
    let known = |x: i32, y: i32| {
        let at = root_cause_core::Pos::new(x, y);
        map.contains(at) && game.explored().is_visible(at) && map.tile(at).is_walkable()
    };
    let player = game.player_pos();
    for cy in 0..area.height.saturating_sub(y_off) {
        for cx in 0..area.width.saturating_sub(x_off) {
            let mut bits = 0;
            let mut here = None;
            for (dx, column) in BITS.iter().enumerate() {
                for (dy, bit) in column.iter().enumerate() {
                    let (bx, by) = (
                        (i32::from(cx) * 2 + i32::try_from(dx).unwrap_or(0)) * k,
                        (i32::from(cy) * 4 + i32::try_from(dy).unwrap_or(0)) * k,
                    );
                    let block = (by..by + k).flat_map(|y| (bx..bx + k).map(move |x| (x, y)));
                    for (x, y) in block {
                        if known(x, y) {
                            bits |= bit;
                        }
                        if root_cause_core::Pos::new(x, y) == player {
                            here = Some(p.player);
                        } else if here.is_none()
                            && known(x, y)
                            && map.tile(root_cause_core::Pos::new(x, y))
                                == root_cause_core::Tile::StairsDown
                        {
                            here = Some(p.stairs);
                        }
                    }
                }
            }
            if bits == 0 && here.is_none() {
                continue;
            }
            let glyph = char::from_u32(0x2800 + bits).unwrap_or(' ');
            let mut b = [0; 4];
            buf[(area.x + x_off + cx, area.y + y_off + cy)]
                .set_symbol(glyph.encode_utf8(&mut b))
                .set_style(Style::new().fg(here.unwrap_or(p.dim)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
