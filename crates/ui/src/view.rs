//! The game screen.

use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget, Wrap};
use root_cause_core::{
    Cause, Dir, Door, DoorKind, FrameKind, Game, Intent, IntentKind, ItemKind, Kind, MAX_DEPTH,
    Outcome, Pos, Score, Tile, seed,
};

use crate::closeup::{self, Drawn, Scale};
use crate::fx::{Effect, Effects, FrameRate, Tone};
use crate::keymap::{Binding, Keymap, key_name};
use crate::light::Light;
use crate::log::MessageLog;
use crate::options::{Look, Options, Setting};
use crate::palette::Palette;
use crate::pixels::{DepthPalette, Grade, Rgb};
use crate::play::{MenuPurpose, Mode, Play, PlaybackState, slot_letter};
use crate::{floors, style, walls};

mod board;
mod panel;
mod staging;
mod title;

/// Smallest area the game screen draws into. Smaller areas get a message.
pub const MIN_WIDTH: u16 = 40;
/// See [`MIN_WIDTH`].
pub const MIN_HEIGHT: u16 = 10;
/// Rows of the message log under the map.
pub const LOG_ROWS: u16 = 2;
/// Columns of the bug sidebar, divider included.
pub const SIDEBAR_WIDTH: u16 = 26;
/// Narrower screens leave the sidebar out; the map markers stay.
pub const SIDEBAR_MIN_WIDTH: u16 = 70;
/// The close-up board shows on screens at least this wide and
/// [`CLOSEUP_MIN_HEIGHT`] tall; smaller ones keep a character a tile.
pub const CLOSEUP_MIN_WIDTH: u16 = 80;
/// See [`CLOSEUP_MIN_WIDTH`].
pub const CLOSEUP_MIN_HEIGHT: u16 = 24;

/// Which parts of the map a pass draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pass {
    /// Everything.
    All,
    /// The tiles alone.
    Terrain,
    /// Everything but the fields (the close-up paints those itself).
    NoFields,
}

/// Draws the map, the entities on it, the latest messages and a status line.
#[derive(Debug)]
pub struct GameView<'a> {
    /// Where the close-up was last drawn, kept by the session.
    drawn: Option<&'a std::cell::Cell<Option<Drawn>>>,
    /// How much craft goes into the map.
    style_look: Look,
    /// Whether the player asked for the whole floor.
    overview: bool,
    game: &'a Game,
    log: Option<&'a MessageLog>,
    effects: Option<&'a Effects>,
    /// A tile being looked at, and whether with the look cursor (else the
    /// mouse is over it).
    look: Option<(Pos, bool)>,
    keymap: Option<&'a Keymap>,
    help_note: Option<&'a str>,
    options: Option<Options>,
    mode: Mode,
    palette: Palette,
    quit_hint: bool,
    /// The seed code being typed in the role picker.
    seed_entry: &'a str,
    /// What the role picker says about the seed.
    seed_note: Option<&'a str>,
    /// The replay being watched, if one is.
    playback: Option<PlaybackState>,
    /// The runs finished so far.
    history: Option<&'a crate::History>,
    /// The daily this run is, if it is one.
    daily: Option<crate::Daily>,
    /// The codex pages opened so far.
    codex: Option<&'a crate::Codex>,
    /// The severity level the next run starts at.
    next_severity: root_cause_core::Severity,
    /// How the daily board knows the player, where there is a board.
    seat: Option<&'a crate::play::Seat>,
    /// The daily boards, newest day first.
    boards: &'a [crate::DayBoard],
    /// The board name being typed.
    name_entry: &'a str,
    /// Why the name typed was refused.
    name_note: Option<&'a str>,
    /// The staging hint to show on the status line, while in staging.
    staging_hint: Option<String>,
}

impl<'a> GameView<'a> {
    /// A view of `game` drawn with `palette`, with an empty log.
    pub const fn new(game: &'a Game, palette: Palette) -> Self {
        Self {
            drawn: None,
            style_look: Look::Crafted,
            overview: false,
            game,
            log: None,
            effects: None,
            look: None,
            keymap: None,
            help_note: None,
            options: None,
            mode: Mode::Play,
            palette,
            quit_hint: true,
            seed_entry: "",
            seed_note: None,
            playback: None,
            history: None,
            daily: None,
            codex: None,
            next_severity: root_cause_core::Severity::Sev4,
            seat: None,
            boards: &[],
            name_entry: "",
            name_note: None,
            staging_hint: None,
        }
    }

    /// A view of a whole session: its run, log and open menu.
    pub fn of(play: &'a Play, palette: Palette) -> Self {
        Self {
            drawn: Some(play.drawn()),
            style_look: play.options().look,
            overview: play.overview(),
            log: Some(play.log()),
            effects: Some(play.effects()),
            look: match play.mode() {
                Mode::Look { cursor } => Some((cursor, true)),
                _ => play.hover().map(|p| (p, false)),
            },
            keymap: Some(play.keymap()),
            help_note: play.help_note(),
            mode: play.mode(),
            options: Some(play.options()),
            seed_entry: play.seed_entry(),
            seed_note: play.seed_note(),
            playback: play.playback(),
            history: Some(play.history()),
            daily: play.daily(),
            codex: Some(play.codex()),
            next_severity: play.severity(),
            seat: play.seat(),
            boards: play.boards(),
            name_entry: play.name_entry(),
            name_note: play.name_note(),
            staging_hint: play.staging_hint(),
            ..Self::new(play.game(), {
                let mut p = Palette::scheme(palette.mode, play.options().colors);
                p.crafted &= play.options().look != Look::Plain;
                p
            })
        }
    }

    /// The same view in `look`: crafted pixels, crafted letters or plain.
    #[must_use]
    /// The view with the look cursor on `at`.
    #[cfg(test)]
    const fn with_cursor(mut self, at: Pos) -> Self {
        self.look = Some((at, true));
        self
    }

    pub const fn with_look(mut self, look: Look) -> Self {
        self.style_look = look;
        if matches!(look, Look::Plain) {
            self.palette.crafted = false;
        }
        self
    }

    /// Shows the last lines of `log` under the map.
    pub const fn with_log(mut self, log: &'a MessageLog) -> Self {
        self.log = Some(log);
        self
    }

    /// Draws `effects` over the map.
    pub const fn with_effects(mut self, effects: &'a Effects) -> Self {
        self.effects = Some(effects);
        self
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
        let (hp, max_hp) = self.game.player_hp();
        // Low health is spelled out as well as colored (pillar 4).
        let hp_style = if hp * 4 <= max_hp {
            Style::new().fg(p.danger).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(p.status).add_modifier(Modifier::BOLD)
        };
        let mut buffs = String::new();
        if self.game.sudo_turns() > 0 {
            buffs.push_str(&format!(" sudo {} ", self.game.sudo_turns()));
        }
        if self.game.log_turns() > 0 {
            buffs.push_str(&format!(" log {} ", self.game.log_turns()));
        }
        if self.game.haste_turns() > 0 {
            buffs.push_str(&format!(" haste {} ", self.game.haste_turns()));
        }
        if self.game.slow_turns() > 0 {
            buffs.push_str(&format!(" slow {} ", self.game.slow_turns()));
        }
        if self.game.regen_turns() > 0 {
            buffs.push_str(&format!(" regen {} ", self.game.regen_turns()));
        }
        if let Some(role) = self.game.role() {
            match self.game.skill_cooldown() {
                0 => buffs.push_str(&format!(" {} ready ", role.skill())),
                n => buffs.push_str(&format!(" {} {n} ", role.skill())),
            }
        }
        if self.game.telemetry_turns() > 0 {
            buffs.push_str(&format!(" telemetry {} ", self.game.telemetry_turns()));
        }
        let hints = if let Some(watch) = self.playback {
            let state = if watch.played >= watch.total {
                "over".to_string()
            } else if watch.paused {
                "paused".to_string()
            } else {
                format!("x{}", watch.speed)
            };
            Span::styled(
                format!(
                    " replay {}/{} {state}: space pauses, . steps, +/- speed, q leaves",
                    watch.played, watch.total
                ),
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if let Mode::Target { slot, .. } = self.mode {
            let name = self
                .game
                .inventory()
                .get(slot)
                .map_or_else(|| "item".into(), |i| self.game.item_name(*i));
            Span::styled(
                format!(" throw {name}: move the cursor, Enter throws, Esc cancels"),
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if let Mode::Swap { .. } = self.mode {
            Span::styled(
                " Hot Reload: move the cursor onto a bug, Enter swaps, Esc cancels",
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if let Mode::Title { .. } = self.mode
            && self.options.is_some_and(|o| !o.welcomed)
            && self.history.is_none_or(crate::History::is_empty)
        {
            Span::styled(
                " new here? Enter starts a run, and ? in it lists the keys",
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if let Mode::Title { .. } = self.mode {
            Span::styled(
                " arrows and Enter, or the key beside each item",
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if let Mode::PickRole { .. } = self.mode {
            Span::styled(
                " pick a role: arrows or 1-4, Enter starts; s seed, h history",
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if let Mode::Codex { .. } = self.mode {
            Span::styled(
                " arrows pick a page, Esc goes back",
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if let Mode::Board { .. } = self.mode {
            Span::styled(
                " arrows pick a run and a day: Enter watches it, Esc goes back",
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if let Mode::EnterName = self.mode {
            Span::styled(
                " type a name: Enter keeps it, Esc goes back",
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if let Mode::History { .. } = self.mode {
            Span::styled(
                " arrows pick a run: Enter watches it, s plays its seed, Esc goes back",
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if let Mode::EnterSeed { .. } = self.mode {
            Span::styled(
                " type a seed code: Enter sets it, Esc goes back",
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if let Mode::Aim { slot } = self.mode {
            let name = self
                .game
                .inventory()
                .get(slot)
                .map_or_else(|| "item".into(), |i| self.game.item_name(*i));
            Span::styled(
                format!(" {name}: which direction? Esc cancels"),
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if let Mode::AskShare { .. } = self.mode {
            Span::styled(
                " y shares run summaries, n does not",
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if let Mode::OfferStaging { .. } = self.mode {
            Span::styled(
                " Enter plays it, s skips",
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if let (Mode::Play, Some(hint)) = (self.mode, &self.staging_hint) {
            Span::styled(
                format!(" {hint}"),
                Style::new().fg(p.player).add_modifier(Modifier::BOLD),
            )
        } else if self.game.is_over() && self.game.is_replayable() {
            Span::styled(
                " r: replay  any key: new run",
                Style::new().fg(p.danger).add_modifier(Modifier::BOLD),
            )
        } else if self.game.is_over() {
            Span::styled(
                " any key: new run",
                Style::new().fg(p.danger).add_modifier(Modifier::BOLD),
            )
        } else {
            Span::styled(self.key_hints(), Style::new().fg(p.dim))
        };
        // Health and the turn come first: a 20-digit seed must not push them
        // off a 40-column screen.
        let before_run = matches!(
            self.mode,
            Mode::Title { .. }
                | Mode::OfferStaging { .. }
                | Mode::PickRole { .. }
                | Mode::EnterSeed { .. }
                | Mode::History { .. }
                | Mode::Board { .. }
                | Mode::EnterName
        ) || (matches!(self.mode, Mode::Codex { .. })
            && self.game.role().is_none());
        let line = if p.crafted && before_run {
            // No run yet: only the seed it will start from.
            Line::from(vec![
                Span::styled(format!(" {} ", self.seed_segment()), Style::new().fg(p.dim)),
                Span::styled("│", Style::new().fg(p.dim)),
                hints,
            ])
        } else if matches!(self.mode, Mode::Play) && self.staging_hint.is_some() {
            // A staging hint needs the room more than the turn count does,
            // and more than health too when a long key name would clip it.
            let health = format!(" HP {}/{max_hp} ", hp.max(0));
            let room = usize::from(area.width);
            if health.chars().count() + 1 + hints.width() > room {
                Line::from(vec![hints])
            } else {
                Line::from(vec![
                    Span::styled(health, hp_style),
                    Span::styled("│", Style::new().fg(p.dim)),
                    hints,
                ])
            }
        } else if p.crafted {
            // Segments, split by thin bars.
            let bar = || Span::styled("│", Style::new().fg(p.dim));
            let mut spans = vec![
                Span::styled(format!(" HP {}/{max_hp} ", hp.max(0)), hp_style),
                bar(),
                Span::styled(
                    format!(" depth {} ", self.game.depth()),
                    Style::new().fg(p.status),
                ),
                bar(),
                Span::styled(
                    format!(" turn {} ", self.game.turn()),
                    Style::new().fg(p.status),
                ),
                bar(),
                Span::styled(format!(" {} ", self.seed_segment()), Style::new().fg(p.dim)),
                bar(),
            ];
            if !buffs.is_empty() {
                spans.push(Span::styled(
                    buffs,
                    Style::new().fg(p.stairs).add_modifier(Modifier::BOLD),
                ));
                spans.push(bar());
            }
            spans.push(hints);
            Line::from(spans)
        } else {
            Line::from(vec![
                Span::styled(format!(" HP {}/{max_hp} ", hp.max(0)), hp_style),
                Span::styled(
                    format!(
                        " depth {}  turn {}  {} ",
                        self.game.depth(),
                        self.game.turn(),
                        self.seed_segment()
                    ),
                    Style::new().fg(p.status),
                ),
                Span::styled(
                    buffs,
                    Style::new().fg(p.stairs).add_modifier(Modifier::BOLD),
                ),
                hints,
            ])
        };
        line.render(area, buf);
    }

    fn render_log(&self, area: Rect, buf: &mut Buffer) {
        let Some(log) = self.log else { return };
        let p = self.palette;
        let lines = log.recent(usize::from(area.height));
        for (row, message) in (area.y..).zip(lines) {
            let style = if message.danger {
                Style::new().fg(p.danger)
            } else {
                Style::new().fg(p.status)
            };
            let line_area = Rect {
                y: row,
                height: 1,
                ..area
            };
            if p.crafted {
                // A gutter that marks warnings at a glance.
                let mark = if message.danger { p.danger } else { p.dim };
                Line::from(vec![
                    Span::styled("▌", Style::new().fg(mark)),
                    Span::styled(format!(" {}", message.display()), style),
                ])
                .render(line_area, buf);
            } else {
                Line::styled(format!(" {}", message.display()), style).render(line_area, buf);
            }
        }
    }

    /// What a bare floor at `at` looks like: its texture in the crafted
    /// look, a dot in the plain one.
    fn floor_glyph(&self, at: Pos) -> char {
        if self.palette.crafted {
            let style = style::layer_style(self.game.layer());
            floors::floor(&style, self.game.seed(), self.game.depth(), at)
        } else {
            '.'
        }
    }

    /// Whether the cell at `at` shows nothing but bare floor.
    fn shows_bare_floor(&self, buf: &Buffer, cell: (u16, u16), at: Pos) -> bool {
        let mut glyph = [0; 4];
        self.game.map().tile(at) == Tile::Floor
            && buf[cell].symbol() == self.floor_glyph(at).encode_utf8(&mut glyph)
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
        self.render_map_at(area, buf, origin, Pass::All);
    }

    /// The map with `origin` at the top left of `area`, drawing what `pass`
    /// asks for.
    fn render_map_at(&self, area: Rect, buf: &mut Buffer, origin: Pos, pass: Pass) {
        let map = self.game.map();
        let p = self.palette;
        // A crafted layer has its own colors, so the light adds no tint.
        let style = style::layer_style(self.game.layer());
        let light = Light::of(self.game, p.mode).with_ambient(!p.crafted);
        // The crafted look glows: the player's light and the stairs shine
        // behind the floor.
        let light = if p.crafted {
            light.with_glow(style.light, p.stairs)
        } else {
            light
        };
        let memory = if p.crafted {
            style.memory_color(&p)
        } else {
            p.memory
        };
        // What the player knows of the map, for joining walls.
        let known = |at: Pos| {
            (map.contains(at)
                && (self.game.explored().is_visible(at) || self.game.visible().is_visible(at)))
            .then(|| map.tile(at))
        };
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
                let tile = map.tile(world);
                let color = match tile {
                    Tile::Wall | Tile::ConveyorEast | Tile::ConveyorWest => style.wall_color(&p),
                    Tile::Floor => style.floor_color(&p),
                    Tile::StairsDown => p.stairs,
                    Tile::Legacy | Tile::Tangle => p.legacy,
                    Tile::Privileged | Tile::ShutDoor => p.danger,
                    Tile::Door | Tile::Firewall => p.item,
                };
                let glyph = match tile {
                    _ if !p.crafted => tile.glyph(),
                    Tile::Wall => {
                        // Solid rock behind a wall face stays blank.
                        if !walls::is_face(&known, world) {
                            continue;
                        }
                        walls::glyph(walls::mask(&known, world), style.lines)
                    }
                    // Remembered floor is sparse: half its grain drops
                    // away out of sight.
                    Tile::Floor
                        if !seen
                            && !floors::remembered(self.game.seed(), self.game.depth(), world) =>
                    {
                        continue;
                    }
                    Tile::Floor => self.floor_glyph(world),
                    _ => floors::glyph(tile),
                };
                let mut glyph_buf = [0; 4];
                let glyph: &str = glyph.encode_utf8(&mut glyph_buf);
                // Remembered cells keep their glyph but lose their color.
                let cell = &mut buf[(area.x + sx, area.y + sy)];
                cell.set_symbol(glyph);
                if seen {
                    // The stairs stay at full color, so the way out always
                    // reads; the rest is lit.
                    if tile == Tile::StairsDown {
                        cell.set_fg(color);
                    } else {
                        cell.set_fg(light.shade(color, world));
                    }
                    if tile.is_walkable()
                        && let Some(glow) = light.floor(world)
                    {
                        cell.set_bg(glow);
                    }
                } else {
                    // Dim as well as recolored: in 16 colors the memory and
                    // floor colors can be the same.
                    cell.set_fg(memory);
                    // Joined walls are thin lines already; dimmed as well
                    // they all but vanish.
                    if !(p.crafted && tile == Tile::Wall) {
                        cell.set_style(Style::new().add_modifier(Modifier::DIM));
                    }
                }
            }
        }
        if pass == Pass::Terrain {
            return;
        }
        let to_screen = |pos: Pos| {
            let (sx, sy) = (pos.x - origin.x, pos.y - origin.y);
            let (Ok(sx), Ok(sy)) = (u16::try_from(sx), u16::try_from(sy)) else {
                return None;
            };
            (sx < area.width && sy < area.height).then_some((area.x + sx, area.y + sy))
        };
        if pass == Pass::All {
            self.render_fields(area, buf, origin);
        }
        for (pos, item) in self.game.items() {
            if !self.game.visible().is_visible(pos) {
                continue;
            }
            if let Some(cell) = to_screen(pos) {
                buf[cell]
                    .set_symbol(item_glyph(item))
                    .set_style(Style::new().fg(p.item).add_modifier(Modifier::BOLD));
            }
        }
        let player = self.game.player_pos();
        let mut player_threatened = false;
        // Telegraphs first, so an entity standing on a marked tile still
        // shows. Each kind of plan has its own glyph, not just a color.
        for (id, entity) in self.game.entities() {
            if !self.game.shows(id) {
                continue;
            }
            let Some(intent) = self.game.intent(id) else {
                continue;
            };
            if intent.kind == IntentKind::Attack && intent.target == player {
                player_threatened = true;
                continue;
            }
            // A Timeout about to go off with the player in reach: shown on
            // the map too, for screens with no sidebar.
            if intent.kind == IntentKind::Burst
                && intent.target.chebyshev(player) <= root_cause_core::actor::TIMEOUT_REACH
            {
                player_threatened = true;
            }
            // A Kernel Panic about to go off hits everything it sees, and
            // it sees the player when the player sees it.
            if matches!(intent.kind, IntentKind::Panic { actions_left } if actions_left <= 1) {
                player_threatened = true;
            }
            if intent.kind == IntentKind::Sleep {
                // A little z above and to the right, where nothing stands.
                let z = entity.pos.step(Dir::NE);
                let empty = self.game.entities().all(|(_, e)| e.pos != z);
                if empty
                    && self.game.visible().is_visible(z)
                    && self.game.map().tile(z).is_walkable()
                    && let Some(cell) = to_screen(z)
                {
                    buf[cell]
                        .set_symbol("z")
                        .set_style(Style::new().fg(p.dim).add_modifier(Modifier::ITALIC));
                }
                continue;
            }
            let Some(glyph) = marker(intent.kind) else {
                continue;
            };
            if !self.game.visible().is_visible(intent.target) {
                continue;
            }
            if let Some(cell) = to_screen(intent.target) {
                buf[cell]
                    .set_symbol(glyph)
                    .set_style(Style::new().fg(p.danger).add_modifier(Modifier::BOLD));
            }
        }
        // Every tile the Root Cause is about to call a symptom up on.
        for spot in self.game.summon_spots() {
            if self.game.visible().is_visible(spot)
                && let Some(cell) = to_screen(spot)
            {
                buf[cell]
                    .set_symbol("◊")
                    .set_style(Style::new().fg(p.danger).add_modifier(Modifier::BOLD));
            }
        }
        // The Root Cause corrupts the code round it: glitches flicker on
        // the tiles near it, under whoever stands there and off any item.
        if p.crafted
            && let Some(fx) = self.effects
            && let Some((id, _)) = self.game.boss()
            && self.game.shows(id)
            && let Some(boss) = self.game.entity(id).map(|e| e.pos)
        {
            for dy in -2..=2 {
                for dx in -2..=2 {
                    let at = Pos::new(boss.x + dx, boss.y + dy);
                    if at == boss
                        || !self.game.visible().is_visible(at)
                        || self.game.items().any(|(pos, _)| pos == at)
                    {
                        continue;
                    }
                    if let (Some(glyph), Some(cell)) = (fx.glitch(at), to_screen(at)) {
                        let mut b = [0; 4];
                        buf[cell]
                            .set_symbol(glyph.encode_utf8(&mut b))
                            .set_style(Style::new().fg(p.bug).add_modifier(Modifier::DIM));
                    }
                }
            }
        }
        for (id, entity) in self.game.entities() {
            if !self.game.shows(id) {
                continue;
            }
            let Some(cell) = to_screen(entity.pos) else {
                continue;
            };
            let bold = Style::new().add_modifier(Modifier::BOLD);
            let (glyph, style) = match entity.kind {
                // A bug about to hit the player turns the @ inside out.
                Kind::Player if player_threatened => (
                    "@",
                    bold.fg(p.player)
                        .bg(p.danger)
                        .add_modifier(Modifier::REVERSED),
                ),
                Kind::Player => ("@", bold.fg(p.player)),
                Kind::LeakedBlock => ("%", Style::new().fg(p.bug)),
                // A Flaky Test that isn't there is a faint outline.
                kind if !entity.is_present() => (
                    glyph_of(kind),
                    Style::new().fg(p.dim).add_modifier(if entity.out_of_depth {
                        Modifier::DIM | Modifier::UNDERLINED
                    } else {
                        Modifier::DIM
                    }),
                ),
                // From deeper down: the danger color, underlined, so it
                // reads as more than its glyph.
                kind if entity.out_of_depth => (
                    glyph_of(kind),
                    bold.fg(p.danger).add_modifier(Modifier::UNDERLINED),
                ),
                kind => (glyph_of(kind), bold.fg(p.bug)),
            };
            buf[cell].set_symbol(glyph).set_style(style);
        }
        self.render_effects(area, &to_screen, buf, pass != Pass::All);
        if let Some((at, cursor)) = self.look
            && let Some(cell) = to_screen(at)
        {
            let c = &mut buf[cell];
            let marked = if cursor {
                Modifier::REVERSED
            } else {
                Modifier::UNDERLINED
            };
            c.set_style(c.style().add_modifier(marked));
        }
        if let Mode::Swap { cursor } = self.mode
            && let Some(screen) = to_screen(cursor)
        {
            let c = &mut buf[screen];
            c.set_style(c.style().add_modifier(Modifier::REVERSED));
        }
        if let Mode::Target { cursor, .. } = self.mode {
            // The flight path, then the cursor itself, inverted.
            for cell in player.line_to(cursor) {
                let Some(screen) = to_screen(cell) else {
                    continue;
                };
                if cell == cursor {
                    let c = &mut buf[screen];
                    c.set_style(c.style().add_modifier(Modifier::REVERSED));
                } else if self.shows_bare_floor(buf, screen, cell) {
                    buf[screen]
                        .set_symbol("*")
                        .set_style(Style::new().fg(p.item));
                }
            }
        }
    }

    /// The effect that ends a run, the panic or the build, if one is
    /// playing, and its frame.
    fn ending_frame(&self) -> Option<(Effect, u64)> {
        if !self.game.is_over() {
            return None;
        }
        self.effects?
            .active()
            .find(|(effect, _)| matches!(effect, Effect::Panic { .. } | Effect::Build { .. }))
    }

    /// The end of a run: a stack trace of how the player died, or the exit
    /// code of a win. While the panic types itself in, `typed` says how far
    /// along it is (0 to 1): the frame is whole, the text stops at a cursor.
    fn render_end(&self, area: Rect, buf: &mut Buffer, typed: Option<f32>) {
        let p = self.palette;
        let game = self.game;
        let head = Style::new().fg(p.status).add_modifier(Modifier::BOLD);
        let text = Style::new().fg(p.status);
        let dim = Style::new().fg(p.dim);
        let framed = p.crafted && area.width >= 30 && area.height >= 8;
        let outer = Rect {
            x: area.x + 1,
            y: area.y + 1,
            width: area.width.saturating_sub(2),
            height: area.height.saturating_sub(1),
        };
        // Inside the frame: two columns in from each side, a row in from
        // the top edge and a blank row under it, a row from the bottom.
        let inner = if framed {
            Rect {
                x: outer.x + 2,
                y: outer.y + 2,
                width: outer.width.saturating_sub(4),
                height: outer.height.saturating_sub(3),
            }
        } else {
            outer
        };
        // The trace fits what is inside, footer and all, and the daily's
        // and the severity's lines under it when there are.
        let below = u16::from(self.daily.is_some())
            + u16::from(game.severity() != root_cause_core::Severity::Sev4);
        let room = Rect {
            height: (inner.height + 1).saturating_sub(below),
            ..inner
        };
        let (turn, depth) = (game.turn(), game.depth());
        let mut lines = Vec::new();
        match game.outcome() {
            Some(Outcome::Won) => {
                let kills = game.kills();
                lines.push(Line::styled(
                    "process exited with code 0",
                    head.fg(p.stairs),
                ));
                lines.push(Line::styled(
                    format!("  root cause fixed at depth {depth}, turn {turn}"),
                    text,
                ));
                lines.push(Line::styled(format!("  bugs terminated: {kills}"), text));
                lines.push(Line::styled(
                    format!("  score {}", thousands(Score::of(game).points)),
                    head.fg(p.stairs),
                ));
                lines.push(Line::default());
                lines.push(Line::styled("the stack you unwound:", head));
                push_frames(&mut lines, game, room, text, dim);
            }
            Some(Outcome::Died { killer }) => {
                lines.push(Line::styled(
                    format!("thread 'main' panicked at depth {depth}, turn {turn}:"),
                    head.fg(p.danger),
                ));
                lines.push(Line::styled(format!("  killed by {}", killer.name()), text));
                lines.push(Line::styled(
                    format!(
                        "  bugs terminated: {}   score {}",
                        game.kills(),
                        thousands(Score::of(game).points)
                    ),
                    text,
                ));
                lines.push(Line::default());
                lines.push(Line::styled(
                    "stack backtrace (most recent call first):",
                    head,
                ));
                push_frames(&mut lines, game, room, text, dim);
            }
            None => {}
        }
        lines.push(Line::default());
        if let Some(d) = self.daily {
            let says = if d.practice {
                "practice: the day's first try is the one that counts"
            } else {
                "this was the day's attempt that counts"
            };
            lines.push(Line::styled(
                format!("daily {}: {says}", day_label(d.day)),
                Style::new().fg(p.item),
            ));
        }
        if game.severity() != root_cause_core::Severity::Sev4 {
            lines.push(Line::styled(
                format!("{}: {}", game.severity(), game.severity().rule()),
                Style::new().fg(p.danger),
            ));
        }
        let next = if self.playback.is_some() {
            "q leaves the replay"
        } else if game.is_replayable() {
            "r watches it again, any other key: new run"
        } else {
            "any key: new run"
        };
        lines.push(Line::styled(
            format!("seed {}  {next}", seed::label(game.seed())),
            Style::new().fg(p.player).add_modifier(Modifier::BOLD),
        ));
        if framed {
            // A panic in heavy red, a clean exit in double green, the frame
            // as tall as what it holds.
            let (lines_style, color, title) = match game.outcome() {
                Some(Outcome::Won) => (style::LineStyle::Double, p.stairs, "exit 0"),
                _ => (style::LineStyle::Heavy, p.danger, "panic"),
            };
            let rows = u16::try_from(lines.len()).unwrap_or(u16::MAX);
            let box_area = Rect {
                height: outer.height.min(rows.saturating_add(3)),
                ..outer
            };
            panel::frame(
                buf,
                box_area,
                lines_style,
                Style::new().fg(color),
                Some((title, Style::new().fg(color).add_modifier(Modifier::BOLD))),
            );
        }
        let lines = match typed {
            Some(t) => type_in(lines, t, Style::new().fg(p.danger)),
            None => lines,
        };
        Paragraph::new(lines).render(inner, buf);
    }

    /// The role picker, over everything but the status line. On a screen
    /// too short for every role's kit and skill, only the selected role's
    /// show, and the list scrolls to keep it in sight.
    fn render_roles(&self, selected: usize, area: Rect, buf: &mut Buffer) {
        ratatui::widgets::Clear.render(area, buf);
        // The crafted look frames the picker like the title screen's menu.
        let area = if self.palette.crafted && area.width >= 30 && area.height >= 8 {
            panel::frame(
                buf,
                area,
                style::LineStyle::Round,
                Style::new().fg(self.palette.dim),
                Some((
                    "ROOT CAUSE",
                    Style::new()
                        .fg(self.palette.bug)
                        .add_modifier(Modifier::BOLD),
                )),
            )
        } else {
            area
        };
        // Close up, in color: the chosen role's portrait on the right and
        // its skill's preview under the list (feature p8-roles).
        let pixels = self.style_look == Look::Crafted
            && self.palette.crafted
            && self.palette.mode != crate::palette::ColorMode::Ansi16
            && area.width >= 80
            && area.height >= 16;
        let list = if pixels {
            Rect {
                width: area.width - 28,
                ..area
            }
        } else {
            area
        };
        let width = usize::from(list.width);
        let height = usize::from(list.height);
        let (mut lines, mut at) = self.role_lines(selected, width, false);
        if lines.len() > height {
            (lines, at) = self.role_lines(selected, width, true);
        }
        // Scroll just enough to show the selected role whole, its name
        // first if it can't all fit.
        let (first, last) = at;
        let scroll = last.saturating_sub(height).min(first);
        let shown = lines.len().saturating_sub(scroll).min(height);
        Paragraph::new(lines)
            .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0))
            .render(list, buf);
        if pixels && let Some(role) = root_cause_core::Role::ALL.get(selected) {
            self.render_role_art(*role, area, shown, buf);
        }
    }

    /// The chosen role's portrait at the right of `area` and, below the
    /// `listed` rows of the list when there is room, its skill's preview.
    fn render_role_art(
        &self,
        role: root_cause_core::Role,
        area: Rect,
        listed: usize,
        buf: &mut Buffer,
    ) {
        use crate::portraits;
        let p = self.palette;
        let slow = self.effects.is_some_and(|fx| fx.rate() == FrameRate::SSH);
        let moving = self
            .effects
            .filter(|fx| fx.motion() == crate::fx::Motion::Full)
            .map(|fx| fx.phase(1000));
        let colors = crate::pixels::DepthPalette::for_depth(1);
        let grade = Grade::for_mode(p.mode, slow, &colors);
        let side = u16::try_from(portraits::SIDE).unwrap_or(24);
        let face = Rect {
            x: area.right().saturating_sub(side + 2),
            y: area.y + 1,
            width: side,
            height: side / 2,
        };
        portraits::portrait(role, moving.unwrap_or(0), moving.is_some() && !slow)
            .blit(face, buf, grade);
        let caption = format!("{}  {}", role.name(), role.skill());
        let caption_at = Rect {
            y: face.bottom() + 1,
            height: 1,
            width: area.right().saturating_sub(face.x).min(28),
            ..face
        };
        Paragraph::new(Line::styled(
            caption,
            Style::new().fg(p.player).add_modifier(Modifier::BOLD),
        ))
        .render(caption_at, buf);
        // The preview: a caption, then ten tiles by four.
        let (w, h) = portraits::PREVIEW;
        let (w, h) = (
            u16::try_from(w).unwrap_or(40),
            u16::try_from(h / 2).unwrap_or(8),
        );
        let top = area.y + u16::try_from(listed).unwrap_or(u16::MAX).saturating_add(1);
        if top + 1 + h > area.bottom() || area.width < w + 2 {
            return;
        }
        Paragraph::new(Line::styled(
            "skill preview, loops:",
            Style::new().fg(p.dim),
        ))
        .render(
            Rect {
                x: area.x + 2,
                y: top,
                width: w,
                height: 1,
            },
            buf,
        );
        let spot = Rect {
            x: area.x + 2,
            y: top + 1,
            width: w,
            height: h,
        };
        portraits::preview(role, moving, slow).blit(spot, buf, grade);
    }

    /// The codex: the pages down the left, `???` for the ones not opened,
    /// and the selected page's words beside them, or under them on a
    /// narrow screen.
    fn render_codex(&self, selected: usize, area: Rect, buf: &mut Buffer) {
        ratatui::widgets::Clear.render(area, buf);
        let p = self.palette;
        let area = if p.crafted && area.width >= 30 && area.height >= 8 {
            panel::frame(
                buf,
                area,
                style::LineStyle::Round,
                Style::new().fg(p.dim),
                Some((
                    "DOCUMENTATION",
                    Style::new().fg(p.bug).add_modifier(Modifier::BOLD),
                )),
            )
        } else {
            area
        };
        let default = crate::Codex::default();
        let codex = self.codex.unwrap_or(&default);
        let pages = crate::Page::all();
        let wide = area.width >= 60;
        let list_width: u16 = if wide { 24 } else { area.width };
        let list_height = if wide {
            area.height
        } else {
            area.height.saturating_sub(5).max(1)
        };
        let rows = usize::from(list_height.saturating_sub(1)).max(1);
        let first = selected.saturating_sub(rows - 1);
        let mut list = vec![Line::styled(
            format!("{}/{} pages", codex.open_count(), pages.len()),
            Style::new().fg(p.status).add_modifier(Modifier::BOLD),
        )];
        for (i, page) in pages.iter().enumerate().skip(first).take(rows) {
            let open = codex.is_open(*page);
            let (glyph, name, color) = match (*page, open) {
                (_, false) => (" ", "???".to_string(), p.dim),
                (crate::Page::Bug(kind), true) => (glyph_of(kind), page.title(), p.bug),
                (crate::Page::Item(item), true) => (item_glyph(item), page.title(), p.item),
            };
            let style = if i == selected {
                Style::new()
                    .fg(color)
                    .add_modifier(Modifier::BOLD | Modifier::REVERSED)
            } else {
                Style::new().fg(color)
            };
            let text: String = format!(" {glyph} {name}")
                .chars()
                .take(usize::from(list_width))
                .collect();
            list.push(Line::styled(text, style));
        }
        let list_area = Rect {
            width: list_width,
            height: list_height,
            ..area
        };
        Paragraph::new(list).render(list_area, buf);
        let text_area = if wide {
            Rect {
                x: area.x + list_width + 2,
                width: area.width.saturating_sub(list_width + 2),
                ..area
            }
        } else {
            Rect {
                y: area.y + list_height,
                height: area.height.saturating_sub(list_height),
                ..area
            }
        };
        let Some(page) = pages.get(selected) else {
            return;
        };
        let width = usize::from(text_area.width);
        let mut lines = Vec::new();
        if codex.is_open(*page) {
            lines.push(Line::styled(
                page.title(),
                Style::new().fg(p.status).add_modifier(Modifier::BOLD),
            ));
            lines.extend(
                wrap_words(&page.text(), width, 0)
                    .into_iter()
                    .map(|l| Line::styled(l, Style::new().fg(p.status))),
            );
        } else {
            lines.extend(
                wrap_words(
                    "Not seen yet: the page opens the first time you see one.",
                    width,
                    0,
                )
                .into_iter()
                .map(|l| Line::styled(l, Style::new().fg(p.dim))),
            );
        }
        Paragraph::new(lines).render(text_area, buf);
    }

    /// What the status line says about the seed: its code, or that this is
    /// the daily, and whether it counts.
    fn seed_segment(&self) -> String {
        // Staging has no seed worth naming.
        if self.game.is_staging() && matches!(self.mode, Mode::Play) {
            return "staging".into();
        }
        let seed = match self.daily {
            Some(d) if d.practice => format!("daily {} practice", day_label(d.day)),
            Some(d) => format!("daily {}", day_label(d.day)),
            None => format!("seed {}", seed::label(self.game.seed())),
        };
        // Before a run, the level it will start at; in one, its own.
        let level = if self.daily.is_some() {
            root_cause_core::Severity::Sev4
        } else if matches!(self.mode, Mode::PickRole { .. } | Mode::EnterSeed { .. }) {
            self.next_severity
        } else {
            self.game.severity()
        };
        match level {
            root_cause_core::Severity::Sev4 => seed,
            level => format!("{level} {seed}"),
        }
    }

    /// The runs finished so far, newest first, one a line; the selected
    /// one says more under the list.
    fn render_history(&self, selected: usize, area: Rect, buf: &mut Buffer) {
        ratatui::widgets::Clear.render(area, buf);
        let p = self.palette;
        let area = if p.crafted && area.width >= 30 && area.height >= 8 {
            panel::frame(
                buf,
                area,
                style::LineStyle::Round,
                Style::new().fg(p.dim),
                Some((
                    "HISTORY",
                    Style::new().fg(p.bug).add_modifier(Modifier::BOLD),
                )),
            )
        } else {
            area
        };
        let width = usize::from(area.width);
        let height = usize::from(area.height);
        let Some(history) = self.history.filter(|h| !h.is_empty()) else {
            Paragraph::new(vec![
                Line::styled(
                    "No finished runs yet.",
                    Style::new().fg(p.status).add_modifier(Modifier::BOLD),
                ),
                Line::styled(
                    "Every run you finish is kept here, with its replay.",
                    Style::new().fg(p.dim),
                ),
            ])
            .render(area, buf);
            return;
        };
        let mut lines = vec![Line::styled(
            match history.len() {
                1 => "1 run".to_string(),
                n => format!("{n} runs, newest first"),
            },
            Style::new().fg(p.status).add_modifier(Modifier::BOLD),
        )];
        // The list scrolls to keep the selected run in sight, with room
        // for the header and the two lines about it.
        let rows = height.saturating_sub(4).max(1);
        let first = selected.saturating_sub(rows - 1);
        for (i, run) in history.newest_first().enumerate().skip(first).take(rows) {
            let result = if run.won { "won " } else { "died" };
            let seed = if run.daily && run.practice {
                "daily, practice".to_string()
            } else if run.daily {
                "daily".to_string()
            } else {
                run.seed.clone()
            };
            let text = format!(
                " {}  {result} {}  depth {}  {:<8} {:>5} turns  {:>7}  {}",
                run.day(),
                run.severity,
                run.depth,
                run.role.as_deref().unwrap_or("-"),
                run.turns,
                thousands(run.score),
                seed,
            );
            let text: String = text.chars().take(width).collect();
            let color = if run.won { p.stairs } else { p.status };
            let style = if i == selected {
                Style::new()
                    .fg(color)
                    .add_modifier(Modifier::BOLD | Modifier::REVERSED)
            } else {
                Style::new().fg(color)
            };
            lines.push(Line::styled(text, style));
        }
        if let Some(run) = history.nth_newest(selected) {
            lines.push(Line::raw(""));
            let about = match &run.killer {
                Some(killer) => format!("killed by {killer} at depth {}", run.depth),
                None => "the Root Cause fixed".into(),
            };
            lines.extend(
                wrap_words(
                    &format!("{about}; Enter watches it, s plays seed {}", run.seed),
                    width,
                    0,
                )
                .into_iter()
                .map(|l| Line::styled(l, Style::new().fg(p.dim))),
            );
        }
        Paragraph::new(lines).render(area, buf);
    }

    /// The picker's lines, wrapped to `width`, and where the selected
    /// role's lines start and end.
    fn role_lines(
        &self,
        selected: usize,
        width: usize,
        compact: bool,
    ) -> (Vec<Line<'static>>, (usize, usize)) {
        let p = self.palette;
        let mut lines = vec![Line::styled(
            "Who are you on this incident?",
            Style::new().fg(p.status).add_modifier(Modifier::BOLD),
        )];
        lines.extend(self.seed_lines(width));
        if !compact {
            lines.push(Line::raw(""));
        }
        let mut at = (0, 0);
        for (i, role) in root_cause_core::Role::ALL.iter().enumerate() {
            let here = i == selected;
            let name_style = if here {
                Style::new()
                    .fg(p.player)
                    .add_modifier(Modifier::BOLD | Modifier::REVERSED)
            } else {
                Style::new().fg(p.player).add_modifier(Modifier::BOLD)
            };
            let first = lines.len();
            let name = format!(" {} {:<9}", i + 1, role.name());
            let kit = format!("starts with {}", role.kit());
            let show = !compact || here;
            if show && name.chars().count() + 2 + kit.chars().count() <= width {
                lines.push(Line::from(vec![
                    Span::styled(name, name_style),
                    Span::styled(format!("  {kit}"), Style::new().fg(p.status)),
                ]));
            } else {
                lines.push(Line::styled(name, name_style));
                if show {
                    lines.extend(
                        wrap_words(&kit, width, 6)
                            .into_iter()
                            .map(|l| Line::styled(l, Style::new().fg(p.status))),
                    );
                }
            }
            if show {
                let skill = format!("skill {}: {}", role.skill(), role.skill_description());
                lines.extend(
                    wrap_words(&skill, width, 6)
                        .into_iter()
                        .map(|l| Line::styled(l, Style::new().fg(p.dim))),
                );
            }
            if here {
                at = (first, lines.len());
            }
        }
        if !compact {
            lines.push(Line::raw(""));
            lines.extend(
                wrap_words(
                    &format!(
                        "Skills come back {} turns after you use them.",
                        root_cause_core::role::SKILL_COOLDOWN
                    ),
                    width,
                    0,
                )
                .into_iter()
                .map(|l| Line::styled(l, Style::new().fg(p.dim))),
            );
        }
        (lines, at)
    }

    /// The picker's seed: the code the run will start from, or the code
    /// being typed, and the note on the last one typed.
    fn seed_lines(&self, width: usize) -> Vec<Line<'static>> {
        let p = self.palette;
        let mut lines = Vec::new();
        if let Mode::EnterSeed { .. } = self.mode {
            lines.push(Line::from(vec![
                Span::styled("seed: ", Style::new().fg(p.status)),
                Span::styled(
                    format!("{}_", self.seed_entry),
                    Style::new().fg(p.player).add_modifier(Modifier::BOLD),
                ),
            ]));
        } else if let Some(d) = self.daily {
            let line = if d.practice {
                format!(
                    "today's daily ({}), as practice: you have played it today",
                    day_label(d.day)
                )
            } else {
                format!(
                    "today's daily ({}): one try counts, the same dungeon for everyone",
                    day_label(d.day)
                )
            };
            lines.extend(
                wrap_words(&line, width, 0)
                    .into_iter()
                    .map(|l| Line::styled(l, Style::new().fg(p.item))),
            );
        } else {
            lines.extend(
                wrap_words(
                    &format!("seed {}  (s types another)", seed::label(self.game.seed())),
                    width,
                    0,
                )
                .into_iter()
                .map(|l| Line::styled(l, Style::new().fg(p.dim))),
            );
        }
        if self.daily.is_none()
            && self
                .history
                .is_some_and(|h| h.unlocked() > root_cause_core::Severity::Sev4)
        {
            let level = self.next_severity;
            lines.extend(
                wrap_words(
                    &format!("severity {level}: {}  (left/right change it)", level.rule()),
                    width,
                    0,
                )
                .into_iter()
                .map(|l| Line::styled(l, Style::new().fg(p.danger))),
            );
        }
        if let Some(note) = self.seed_note {
            lines.extend(
                wrap_words(note, width, 0)
                    .into_iter()
                    .map(|l| Line::styled(l, Style::new().fg(p.item))),
            );
        }
        lines
    }

    /// The inventory, drawn over the map while choosing a slot.
    fn render_menu(&self, purpose: MenuPurpose, area: Rect, buf: &mut Buffer) {
        let p = self.palette;
        let items = self.game.inventory();
        let title = match purpose {
            MenuPurpose::Use => "Use which item? Esc cancels",
            MenuPurpose::Drop => "Drop which item? Esc cancels",
            MenuPurpose::Throw => "Throw which item? Esc cancels",
            MenuPurpose::Identify { .. } => "Explain which package to the duck? Esc cancels",
        };
        let worn: Vec<String> = [("tool", self.game.tool()), ("wear", self.game.wear())]
            .into_iter()
            .filter_map(|(slot, item)| item.map(|i| format!("{slot}: {}", i.name())))
            .collect();
        let width = area.width.min(52);
        let extra = u16::from(!worn.is_empty());
        let height = (u16::try_from(items.len()).unwrap_or(u16::MAX) + 3 + extra).min(area.height);
        let rect = Rect {
            x: area.x + (area.width - width) / 2,
            y: area.y + (area.height - height) / 2,
            width,
            height,
        };
        ratatui::widgets::Clear.render(rect, buf);
        let mut lines = vec![Line::styled(
            title,
            Style::new().fg(p.status).add_modifier(Modifier::BOLD),
        )];
        for (slot, item) in items.iter().enumerate() {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{}) ", slot_letter(slot)),
                    Style::new().fg(p.player).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("{} ", item_glyph(*item)),
                    Style::new().fg(p.item).add_modifier(Modifier::BOLD),
                ),
                Span::styled(self.game.item_name(*item), Style::new().fg(p.status)),
                Span::styled(
                    format!("  {}", self.game.item_description(*item)),
                    Style::new().fg(p.dim),
                ),
            ]));
        }
        if !worn.is_empty() {
            lines.push(Line::styled(
                format!("worn: {}", worn.join(", ")),
                Style::new().fg(p.dim),
            ));
        }
        Paragraph::new(lines)
            .block(ratatui::widgets::Block::bordered().border_style(Style::new().fg(p.dim)))
            .render(rect, buf);
    }

    /// The status line's reminder of the main keys, as they are bound now,
    /// the help key first so it shows on any width.
    fn key_hints(&self) -> String {
        let default = Keymap::default();
        let keymap = self.keymap.unwrap_or(&default);
        let mut hints = String::new();
        for (binding, label) in [
            (Binding::Help, "keys"),
            (Binding::Explore, "explore"),
            (Binding::Descend, "descend"),
            (Binding::Wait, "wait"),
            (Binding::PickUp, "get"),
            (Binding::Use, "use"),
            (Binding::Throw, "throw"),
            (Binding::Drop, "drop"),
            (Binding::Quit, "quit"),
        ] {
            if binding == Binding::Quit && !self.quit_hint {
                continue;
            }
            if let Some(key) = keymap.keys_of(binding).first() {
                hints.push_str(&format!(" {} {label} ", key_name(*key)));
            }
        }
        hints
    }

    /// Every binding with its keys and what it does; the chosen one is
    /// highlighted, and the bottom line says how to change it.
    fn render_help(&self, selected: usize, rebinding: bool, area: Rect, buf: &mut Buffer) {
        let p = self.palette;
        let default = Keymap::default();
        let keymap = self.keymap.unwrap_or(&default);
        ratatui::widgets::Clear.render(area, buf);
        let hint = if rebinding {
            self.help_note.unwrap_or("Press the new key.").to_string()
        } else {
            let base = "up/down choose, Enter changes a key, Esc closes";
            self.help_note
                .map_or(base.to_string(), |n| format!("{n}  {base}"))
        };
        // The hint sits beside the heading, so every key fits under it.
        let mut lines = vec![Line::from(vec![
            Span::styled(
                "Keys  ",
                Style::new().fg(p.status).add_modifier(Modifier::BOLD),
            ),
            Span::styled(hint, Style::new().fg(p.item)),
        ])];
        for (i, binding) in Binding::ALL.iter().enumerate() {
            let keys: Vec<String> = keymap
                .keys_of(*binding)
                .iter()
                .map(|k| key_name(*k))
                .collect();
            let keys = if keys.is_empty() {
                "(none)".to_string()
            } else {
                keys.join(" ")
            };
            let mut style = Style::new().fg(p.status);
            if i == selected {
                style = style.add_modifier(Modifier::REVERSED);
            }
            lines.push(Line::from(vec![
                Span::styled(format!(" {:<10} ", binding.name()), style),
                Span::styled(
                    format!("{keys:<13}"),
                    Style::new().fg(p.player).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!(" {}", binding.description()),
                    Style::new().fg(p.dim),
                ),
            ]));
        }
        Paragraph::new(lines).render(area, buf);
    }

    fn render_options(&self, selected: usize, area: Rect, buf: &mut Buffer) {
        let p = self.palette;
        let options = self.options.unwrap_or_default();
        ratatui::widgets::Clear.render(area, buf);
        let mut lines = vec![Line::styled(
            "Options",
            Style::new().fg(p.status).add_modifier(Modifier::BOLD),
        )];
        for (i, setting) in Setting::ALL.iter().enumerate() {
            let mut name = Style::new().fg(p.status);
            if i == selected {
                name = name.add_modifier(Modifier::REVERSED);
            }
            let mut spans = vec![Span::styled(format!(" {:<8} ", setting.name()), name)];
            let current = options.value(*setting);
            for choice in setting.choices() {
                let style = if *choice == current {
                    Style::new().fg(p.player).add_modifier(Modifier::BOLD)
                } else {
                    Style::new().fg(p.dim)
                };
                let text = if *choice == current {
                    format!("[{choice}]")
                } else {
                    format!(" {choice} ")
                };
                spans.push(Span::styled(text, style));
            }
            lines.push(Line::from(spans));
        }
        // A sample of every role, so a color scheme can be judged here.
        lines.push(Line::from(vec![
            Span::styled(" @ you ", Style::new().fg(p.player)),
            Span::styled(" b bug ", Style::new().fg(p.bug)),
            Span::styled(" ! item ", Style::new().fg(p.item)),
            Span::styled(" ^ fire ", Style::new().fg(p.fire)),
            Span::styled(" > stairs ", Style::new().fg(p.stairs)),
        ]));
        lines.push(Line::styled(
            "up/down pick, left/right change, Esc",
            Style::new().fg(p.item),
        ));
        // Narrow screens wrap a long row of choices rather than cut it.
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .render(area, buf);
    }

    fn render_sidebar(&self, area: Rect, buf: &mut Buffer) {
        let p = self.palette;
        for y in area.top()..area.bottom() {
            buf[(area.x, y)].set_symbol("│").set_fg(p.dim);
        }
        let inner = Rect {
            x: area.x + 2,
            width: area.width.saturating_sub(2),
            ..area
        };
        let player = self.game.player_pos();
        let mut bugs: Vec<_> = self
            .game
            .entities()
            .filter(|(id, e)| {
                !matches!(e.kind, Kind::Player | Kind::LeakedBlock) && self.game.shows(*id)
            })
            .collect();
        bugs.sort_by_key(|(_, e)| e.pos.chebyshev(player));
        let layer = self.game.layer();
        let mut lines = vec![Line::styled(
            if self.game.is_staging() {
                "Staging".to_string()
            } else {
                format!("{} {}/{MAX_DEPTH}", layer.name(), layer.depth())
            },
            Style::new().fg(p.player).add_modifier(Modifier::BOLD),
        )];
        if let Some(turns) = self.game.timeout_in() {
            lines.push(Line::styled(
                format!("Timeout in {turns}"),
                Style::new().fg(if turns <= root_cause_core::door::TIMEOUT_WARNING {
                    p.danger
                } else {
                    p.dim
                }),
            ));
        }
        lines.extend([
            Line::default(),
            Line::styled(
                "In sight",
                Style::new().fg(p.status).add_modifier(Modifier::BOLD),
            ),
        ]);
        if bugs.is_empty() {
            lines.push(Line::styled("no bugs", Style::new().fg(p.dim)));
        }
        for (id, bug) in bugs {
            let max = self.game.max_hp_of(bug.kind).max(bug.hp);
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{} ", glyph_of(bug.kind)),
                    Style::new().fg(p.bug).add_modifier(Modifier::BOLD),
                ),
                Span::styled(bug.kind.name(), Style::new().fg(p.status)),
                Span::styled(format!(" {}/{max}", bug.hp), Style::new().fg(p.dim)),
            ]));
            let (text, danger) = describe(self.game.intent(id), player, self.game);
            let style = if danger {
                Style::new().fg(p.danger).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(p.dim)
            };
            // "deep" leads the plan line, where a long name can't push it
            // off the sidebar.
            let deep = if bug.out_of_depth {
                Span::styled(
                    "deep: ",
                    Style::new().fg(p.danger).add_modifier(Modifier::BOLD),
                )
            } else {
                Span::raw("")
            };
            lines.push(Line::from(vec![
                Span::raw("  "),
                deep,
                Span::styled(text, style),
            ]));
            if let Some(note) = state_note(bug) {
                lines.push(Line::styled(format!("  {note}"), Style::new().fg(p.dim)));
            }
        }
        Paragraph::new(lines).render(inner, buf);
    }
}

/// The run's stack frames under the end screen's heading, as many as fit
/// above the footer.
fn push_frames(lines: &mut Vec<Line<'_>>, game: &Game, area: Rect, text: Style, dim: Style) {
    // The screen starts a row down, and two rows stay free for the footer.
    let room = usize::from(area.height).saturating_sub(lines.len() + 3);
    let frames = trace(game);
    // A cut trace needs a row for the line that says so.
    let shown = if frames.len() > room {
        room.saturating_sub(1)
    } else {
        frames.len()
    };
    for (i, (call, detail)) in frames.iter().take(shown).enumerate() {
        lines.push(Line::from(vec![
            Span::styled(format!("{i:>4}: "), dim),
            Span::styled(format!("{call:<32}"), text),
            Span::styled(detail.clone(), dim),
        ]));
    }
    if shown < frames.len() {
        lines.push(Line::styled(
            format!("      ... {} older frames", frames.len() - shown),
            dim,
        ));
    }
}

/// A UTC day, in days since 1970, as `YYYY-MM-DD`.
fn day_label(day: u64) -> String {
    let (y, m, d) = crate::history::civil_date(day);
    format!("{y:04}-{m:02}-{d:02}")
}

/// `n` with a comma between each three digits: 23,456.
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The run's history as stack frames, newest first. Hits in a row from the
/// same kind of bug fold into one frame.
fn trace(game: &Game) -> Vec<(String, String)> {
    let mut frames: Vec<(String, String)> = Vec::new();
    // Cause, damage, hits, newest turn, oldest turn.
    type Fold = Option<(Cause, i32, u32, u32, u32)>;
    let mut fold: Fold = None;
    let flush = |frames: &mut Vec<(String, String)>, fold: &mut Fold| {
        if let Some((kind, damage, hits, newest, oldest)) = fold.take() {
            let detail = if hits > 1 {
                format!("-{damage} HP x{hits}  turns {oldest}-{newest}")
            } else {
                format!("-{damage} HP  turn {newest}")
            };
            frames.push((frame_name(kind), detail));
        }
    };
    for frame in game.history().iter().rev() {
        match frame.what {
            FrameKind::Hurt { by, damage } => match &mut fold {
                Some((kind, total, hits, _, oldest)) if *kind == by => {
                    *total += damage;
                    *hits += 1;
                    *oldest = frame.turn;
                }
                _ => {
                    flush(&mut frames, &mut fold);
                    fold = Some((by, damage, 1, frame.turn, frame.turn));
                }
            },
            FrameKind::Killed { kind } => {
                flush(&mut frames, &mut fold);
                let call = if kind == Kind::RootCause {
                    "fix"
                } else {
                    "terminate"
                };
                frames.push((
                    format!("you::{call}({})", type_name(kind)),
                    format!("turn {}", frame.turn),
                ));
            }
            FrameKind::Descended => {
                flush(&mut frames, &mut fold);
                frames.push((
                    format!("stairs::descend(depth {})", frame.depth),
                    format!("turn {}", frame.turn),
                ));
            }
            FrameKind::Boot => {
                flush(&mut frames, &mut fold);
                frames.push((
                    format!("main::boot(seed {})", seed::label(game.seed())),
                    "turn 0".into(),
                ));
            }
        }
    }
    flush(&mut frames, &mut fold);
    frames
}

impl GameView<'_> {
    /// Draws the effects in flight over the map. Most only restyle cells
    /// already drawn or put a glyph on a floor tile, so a frame costs a few
    /// bytes; the hurt tint is the one that repaints the map, and it pulses
    /// the edges instead over SSH and in 16 colors.
    /// `pixels` is set when drawing the scratch maps under the pixel
    /// board, which draws the depth card and a dying bug itself.
    fn render_effects(
        &self,
        area: Rect,
        to_screen: &impl Fn(Pos) -> Option<(u16, u16)>,
        buf: &mut Buffer,
        pixels: bool,
    ) {
        let Some(effects) = self.effects else { return };
        let p = self.palette;
        let visible = self.game.visible();
        let map = self.game.map();
        // A glyph on a floor tile in sight, leaving walls and whoever
        // stands there alone.
        let on_floor = |pos: Pos, buf: &Buffer| -> Option<(u16, u16)> {
            let cell = to_screen(pos)?;
            (visible.is_visible(pos)
                && map.tile(pos).is_walkable()
                && (matches!(buf[cell].symbol(), "." | ":" | " ")
                    || self.shows_bare_floor(buf, cell, pos)))
            .then_some(cell)
        };
        for (effect, frame) in effects.active() {
            match effect {
                // Close up, the board draws these itself, in pixels.
                Effect::Dissolve { .. }
                | Effect::DepthCard { .. }
                | Effect::HitFlash { .. }
                | Effect::Flight { .. }
                | Effect::Trail { .. }
                | Effect::Burst { .. }
                    if pixels => {}
                // The ends of a run are drawn on the pixel board or not at
                // all.
                Effect::Dissolve { .. } | Effect::Panic { .. } | Effect::Build { .. } => {}
                // The skills show on the pixel board only.
                Effect::Rewind { .. }
                | Effect::Scan { .. }
                | Effect::Swap { .. }
                | Effect::Echo { .. } => {}
                Effect::DepthCard { depth } => {
                    if p.crafted {
                        // The new map sweeps in from the left, then the
                        // card names it.
                        if frame < crate::fx::SWEEP_FRAMES {
                            let shown =
                                u64::from(area.width) * (frame + 1) / crate::fx::SWEEP_FRAMES;
                            let edge = area.x + u16::try_from(shown).unwrap_or(area.width);
                            let light = style::resolve(
                                style::layer_style(self.game.layer()).light,
                                p.mode,
                                p.player,
                            );
                            for y in area.top()..area.bottom() {
                                for x in edge..area.right() {
                                    buf[(x, y)].reset();
                                }
                                if edge > area.x {
                                    buf[(edge - 1, y)]
                                        .set_symbol("▐")
                                        .set_style(Style::new().fg(light));
                                }
                            }
                        }
                        self.render_depth_card(depth, area, buf);
                    }
                }
                Effect::HitFlash { at, player } => {
                    // The player's tile blinks: on, off, on, off.
                    if player && frame % 2 == 1 {
                        continue;
                    }
                    let Some(cell) = to_screen(at) else { continue };
                    // A solid block in the danger color with the glyph cut
                    // out of it, whoever was hit. Reversed rather than a
                    // background color, so it reads in 16 colors too, and
                    // unlike the threatened @ (player color on danger).
                    buf[cell].set_style(
                        Style::new()
                            .fg(p.danger)
                            .bg(Color::Reset)
                            .add_modifier(Modifier::BOLD | Modifier::REVERSED),
                    );
                }
                Effect::Hurt => match p.hurt_tint {
                    Some(tint) if effects.rate() != FrameRate::SSH => {
                        for y in area.top()..area.bottom() {
                            for x in area.left()..area.right() {
                                buf[(x, y)].set_bg(tint);
                            }
                        }
                    }
                    _ if frame == 0 => {
                        for y in area.top()..area.bottom() {
                            for x in [area.left(), area.right().saturating_sub(1)] {
                                buf[(x, y)].set_bg(p.danger);
                            }
                        }
                    }
                    _ => {}
                },
                Effect::Flight { from, to, item } => {
                    let at = Effect::flight_at(from, to, frame);
                    if visible.is_visible(at)
                        && let Some(cell) = to_screen(at)
                    {
                        buf[cell]
                            .set_symbol(item_glyph(item))
                            .set_style(Style::new().fg(p.item).add_modifier(Modifier::BOLD));
                    }
                }
                Effect::Trail { from, to } => {
                    let style = match frame {
                        0 => Style::new().fg(p.bug),
                        1 => Style::new().fg(p.dim),
                        _ => Style::new().fg(p.dim).add_modifier(Modifier::DIM),
                    };
                    for pos in std::iter::once(from).chain(from.line_to(to)) {
                        if pos == to {
                            continue;
                        }
                        if let Some(cell) = on_floor(pos, buf) {
                            buf[cell].set_symbol("·").set_style(style);
                        }
                    }
                }
                Effect::Burst { at, tone, seed } => {
                    let color = match tone {
                        Tone::Bug => p.bug,
                        Tone::Package => p.item,
                    };
                    // A dying bug dissolves where it stood.
                    if p.crafted
                        && tone == Tone::Bug
                        && let Some(cell) = on_floor(at, buf)
                    {
                        let glyph = match frame {
                            0 => "▓",
                            1 => "▒",
                            _ => "░",
                        };
                        buf[cell]
                            .set_symbol(glyph)
                            .set_style(Style::new().fg(color));
                    }
                    for (pos, bright) in Effect::particles(at, seed, frame) {
                        if let Some(cell) = on_floor(pos, buf) {
                            let (glyph, style) = if bright {
                                ("*", Style::new().fg(color).add_modifier(Modifier::BOLD))
                            } else {
                                ("·", Style::new().fg(color))
                            };
                            buf[cell].set_symbol(glyph).set_style(style);
                        }
                    }
                }
            }
        }
    }

    /// Fire, flood and fog over the map. Items and creatures draw on top and
    /// keep the background, so a bug standing in fire still shows it.
    fn render_fields(&self, area: Rect, buf: &mut Buffer, origin: Pos) {
        let fields = self.game.fields();
        if fields.is_calm() {
            return;
        }
        let p = self.palette;
        let visible = self.game.visible();
        for sy in 0..area.height {
            for sx in 0..area.width {
                let world = Pos::new(origin.x + i32::from(sx), origin.y + i32::from(sy));
                let cell = &mut buf[(area.x + sx, area.y + sy)];
                if visible.is_visible(world) {
                    if fields.is_burning(world) {
                        // Flames flicker while effects play.
                        let flicker = self.effects.is_some_and(|fx| fx.flicker(world));
                        cell.set_symbol(if flicker { "*" } else { "^" }).set_style(
                            Style::new()
                                .fg(p.fire)
                                .bg(p.ember)
                                .add_modifier(Modifier::BOLD),
                        );
                    } else if fields.is_flooded(world) {
                        // Water shimmers in the crafted look, as fire does.
                        let shimmer = p.crafted && self.effects.is_some_and(|fx| fx.flicker(world));
                        cell.set_symbol(if shimmer { "~" } else { "≈" })
                            .set_style(Style::new().fg(p.flood).bg(p.water));
                    }
                } else if fields.blocks_sight(world)
                    && std::iter::once(world)
                        .chain(Dir::ALL.iter().map(|d| world.step(*d)))
                        .any(|q| visible.is_visible(q))
                {
                    // The wall of fog you can see, though not into.
                    cell.set_symbol("░")
                        .set_style(Style::new().fg(p.fog).remove_modifier(Modifier::DIM));
                }
            }
        }
    }
}

/// The stack frame for whatever hurt the player.
fn frame_name(cause: Cause) -> String {
    match cause {
        Cause::Bug(kind) => format!("{}::{}", type_name(kind), verb(kind)),
        Cause::Fire => "ProductionFire::burn".into(),
        Cause::Privileged => "Kernel::check_privilege".into(),
    }
}

/// A bug's name as a Rust type.
const fn type_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Player => "you",
        Kind::InfiniteLoop => "InfiniteLoop",
        Kind::NullPointer => "NullPointer",
        Kind::MemoryLeak => "MemoryLeak",
        Kind::LeakedBlock => "LeakedBlock",
        Kind::Heisenbug => "Heisenbug",
        Kind::OffByOne => "OffByOne",
        Kind::FlakyTest => "FlakyTest",
        Kind::RaceCondition => "RaceCondition",
        Kind::Deadlock => "Deadlock",
        Kind::ForkBomb => "ForkBomb",
        Kind::ZombieProcess => "ZombieProcess",
        Kind::StackOverflow => "StackOverflow",
        Kind::Timeout => "Timeout",
        Kind::MergeConflict => "MergeConflict",
        Kind::PriorityInversion => "PriorityInversion",
        Kind::Spinlock => "Spinlock",
        Kind::BufferOverflow => "BufferOverflow",
        Kind::GarbageCollector => "GarbageCollector",
        Kind::BitRot => "BitRot",
        Kind::KernelPanic => "KernelPanic",
        Kind::Daemon => "Daemon",
        Kind::ThunderingHerd => "ThunderingHerd",
        Kind::LoadBalancer => "LoadBalancer",
        Kind::Regression => "Regression",
        Kind::SpaghettiCode => "SpaghettiCode",
        Kind::CachePoisoning => "CachePoisoning",
        Kind::RootCause => "RootCause",
        Kind::LegacyCode => "LegacyCode",
    }
}

/// What a bug's attack is called in a stack frame.
const fn verb(kind: Kind) -> &'static str {
    match kind {
        Kind::InfiniteLoop => "iterate",
        Kind::NullPointer => "dereference",
        Kind::MemoryLeak => "alloc",
        Kind::Heisenbug => "observe",
        Kind::OffByOne => "index",
        Kind::FlakyTest => "assert",
        Kind::RaceCondition => "race",
        Kind::Deadlock => "acquire",
        Kind::ForkBomb => "fork",
        Kind::ZombieProcess => "bite",
        Kind::StackOverflow => "recurse",
        Kind::Timeout => "expire",
        Kind::MergeConflict => "merge",
        Kind::PriorityInversion => "preempt",
        Kind::Spinlock => "spin",
        Kind::BufferOverflow => "write",
        Kind::GarbageCollector => "collect",
        Kind::BitRot => "decay",
        Kind::KernelPanic => "panic",
        Kind::Daemon => "fork_off",
        Kind::ThunderingHerd => "stampede",
        Kind::LoadBalancer => "route",
        Kind::Regression => "revert",
        Kind::SpaghettiCode => "goto",
        Kind::CachePoisoning => "invalidate",
        Kind::RootCause => "manifest",
        Kind::LegacyCode => "maintain",
        Kind::Player | Kind::LeakedBlock => "hit",
    }
}

/// The map glyph of an item.
const fn item_glyph(item: ItemKind) -> &'static str {
    match item {
        ItemKind::Coffee => "c",
        ItemKind::Sudo => "$",
        ItemKind::LogFile => "?",
        ItemKind::RmRf => "/",
        ItemKind::RubberDuck => "d",
        ItemKind::Package(_) => "&",
        ItemKind::MechanicalKeyboard | ItemKind::Laptop | ItemKind::FireExtinguisher => "(",
        ItemKind::Hoodie | ItemKind::Headphones | ItemKind::DuckyShirt => "[",
        ItemKind::Refactor => "x",
        ItemKind::Breakpoint => "b",
        ItemKind::Kill9 => "k",
        ItemKind::Firewall => "=",
        ItemKind::Profiler => "p",
        ItemKind::Linter => "l",
        ItemKind::Runbook => "m",
        ItemKind::Pizza => ",",
    }
}

/// The map glyph of a bug.
const fn glyph_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Player => "@",
        Kind::InfiniteLoop => "O",
        Kind::NullPointer => "N",
        Kind::MemoryLeak => "M",
        Kind::LeakedBlock => "%",
        Kind::Heisenbug => "H",
        Kind::OffByOne => "1",
        Kind::FlakyTest => "F",
        Kind::RaceCondition => "R",
        Kind::Deadlock => "D",
        Kind::ForkBomb => "B",
        Kind::ZombieProcess => "Z",
        Kind::StackOverflow => "S",
        Kind::Timeout => "T",
        Kind::MergeConflict => "X",
        Kind::PriorityInversion => "P",
        Kind::Spinlock => "L",
        Kind::BufferOverflow => "V",
        Kind::GarbageCollector => "G",
        Kind::BitRot => "W",
        Kind::KernelPanic => "K",
        Kind::Daemon => "E",
        Kind::ThunderingHerd => "h",
        Kind::LoadBalancer => "Q",
        Kind::Regression => "U",
        Kind::SpaghettiCode => "J",
        Kind::CachePoisoning => "C",
        Kind::RootCause => "Ω",
        Kind::LegacyCode => "A",
    }
}

/// The glyph that marks the tile a plan touches; `None` for plans with no
/// tile to mark.
const fn marker(kind: IntentKind) -> Option<&'static str> {
    match kind {
        IntentKind::Step => Some("+"),
        IntentKind::Attack => Some("!"),
        IntentKind::Blink => Some("*"),
        IntentKind::Grow => Some("~"),
        IntentKind::Fork { actions_left: 1 } => Some("f"),
        IntentKind::Collect => Some("$"),
        IntentKind::Poison => Some("?"),
        IntentKind::Summon => Some("◊"),
        IntentKind::Exposed { .. }
        | IntentKind::Panic { .. }
        | IntentKind::Charge { .. }
        | IntentKind::Sleep
        | IntentKind::Frozen
        | IntentKind::Absent
        | IntentKind::Deadlocked
        | IntentKind::Rise { .. }
        | IntentKind::Fork { .. }
        | IntentKind::Burst
        | IntentKind::Idle => None,
    }
}

/// A bug's plan in words, and whether it hurts the player.
fn describe(intent: Option<Intent>, player: Pos, game: &Game) -> (String, bool) {
    let Some(intent) = intent else {
        return ("idle".into(), false);
    };
    match intent.kind {
        IntentKind::Attack if intent.target == player => ("HITS YOU next".into(), true),
        IntentKind::Attack => {
            let victim = game
                .entities()
                .find(|(_, e)| e.pos == intent.target)
                .map_or("something", |(_, e)| e.kind.name());
            (format!("hits {victim} (!)"), false)
        }
        IntentKind::Step => ("steps to +".into(), false),
        IntentKind::Blink if intent.target.chebyshev(player) == 1 => {
            ("blinks next to you (*)".into(), true)
        }
        IntentKind::Blink => ("blinks to *".into(), false),
        IntentKind::Grow => ("leaks into ~".into(), false),
        IntentKind::Charge { actions_left } => {
            (format!("charging, blinks in {actions_left}"), false)
        }
        IntentKind::Sleep => ("asleep (z)".into(), false),
        IntentKind::Frozen => ("frozen while you watch".into(), false),
        IntentKind::Absent => ("not there right now".into(), false),
        IntentKind::Deadlocked => ("deadlocked with its pair".into(), false),
        IntentKind::Fork { actions_left: 1 } => ("forks into f next".into(), false),
        IntentKind::Fork { actions_left } => (format!("forks in {actions_left}"), false),
        IntentKind::Rise { actions_left } => {
            (format!("defunct, rises in {actions_left} (r reaps)"), false)
        }
        IntentKind::Burst => (
            "GOES OFF next, 2 tiles round".into(),
            intent.target.chebyshev(player) <= 2,
        ),
        IntentKind::Collect => ("eats what lies on $".into(), false),
        IntentKind::Poison => ("poisons the item on ?".into(), false),
        // Sight is symmetric: if the player sees it, they are in its sight.
        IntentKind::Panic { actions_left: 1 } => ("PANICS next, hits all in sight".into(), true),
        IntentKind::Panic { actions_left } => {
            (format!("panicking, goes off in {actions_left}"), false)
        }
        IntentKind::Summon => ("calls up symptoms on ◊".into(), false),
        IntentKind::Exposed { actions_left } => (
            format!("EXPOSED: hit it to fix it, {actions_left} turns left"),
            false,
        ),
        IntentKind::Idle => {
            let waiting_for = match game
                .entities()
                .find(|(_, e)| e.pos == intent.target)
                .map(|(_, e)| e.kind)
            {
                Some(Kind::MergeConflict) => "copies your steps backwards",
                Some(Kind::PriorityInversion) => "acts when you hit something else",
                Some(Kind::Timeout) => "ticking",
                Some(Kind::GarbageCollector) => "nothing to collect",
                Some(Kind::Daemon) => "listening for noise",
                Some(Kind::RootCause) => "hides behind its symptoms",
                _ => "idle",
            };
            (waiting_for.into(), false)
        }
    }
}

/// What else a bug's state tells: a Timeout's countdown, a Stack
/// Overflow's frames.
fn state_note(e: &root_cause_core::Entity) -> Option<String> {
    if e.kind == Kind::RootCause {
        return Some(format!("fixes left {}; hit it while exposed", e.hp));
    }
    if e.kind.is_unkillable() {
        return Some("can't be killed: walk round it".into());
    }
    if let Some(left) = e.countdown() {
        return Some(format!("goes off in {left}"));
    }
    e.frames().map(|f| {
        format!(
            "{f}/{} frames, overflows on the last",
            root_cause_core::actor::OVERFLOW_FRAMES
        )
    })
}

impl GameView<'_> {
    /// How the map is drawn in pixels, if it is: the crafted look with more
    /// than 16 colors draws close up on a screen of at least 80x24, and the
    /// whole floor when the player asks for it or the screen is smaller.
    fn board_scale(&self, area: Rect) -> Option<Scale> {
        let pixels = self.style_look == Look::Crafted
            && self.palette.crafted
            && self.palette.mode != crate::palette::ColorMode::Ansi16;
        let fits = area.width >= CLOSEUP_MIN_WIDTH && area.height >= CLOSEUP_MIN_HEIGHT;
        pixels.then_some(if fits && !self.overview {
            closeup::CLOSE
        } else {
            closeup::WHOLE
        })
    }

    /// The green build's pipeline across the top of the board, each stage
    /// ticking green in turn, and the checks falling once it ticks; over
    /// SSH (`light`) the strip alone.
    fn render_pipeline(&self, frame: u64, seed: u64, light: bool, board: Rect, buf: &mut Buffer) {
        let p = self.palette;
        let done = crate::ending::ticked(frame, light);
        let mut spans = vec![Span::raw(" ")];
        for (i, stage) in crate::ending::PIPELINE.iter().enumerate() {
            if i > 0 {
                spans.push(Span::raw(" \u{2500}\u{2500} "));
            }
            let mark = if i < done { "\u{2713}" } else { "\u{25cb}" };
            spans.push(Span::raw(format!("{stage} {mark}")));
        }
        spans.push(Span::raw(" "));
        let line = Line::from(spans);
        let width = u16::try_from(line.width()).unwrap_or(u16::MAX);
        if width + 2 <= board.width && board.height > 2 {
            let x = board.x + (board.width - width) / 2;
            let strip = Rect::new(x, board.y + 1, width, 1);
            let style = if done == crate::ending::PIPELINE.len() {
                Style::new()
                    .fg(Color::Black)
                    .bg(p.stairs)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::new()
                    .fg(p.stairs)
                    .bg(Color::Black)
                    .add_modifier(Modifier::BOLD)
            };
            line.style(style).render(strip, buf);
        }
        if light {
            return;
        }
        for (x, y) in crate::ending::checks(frame, seed, board.width, board.height) {
            buf[(board.x + x, board.y + y)]
                .set_symbol("\u{2713}")
                .set_style(Style::new().fg(p.stairs).add_modifier(Modifier::BOLD));
        }
    }

    /// The diff's margin while the old floor melts away: a hunk header on
    /// the board's top row, then `-` on each row still the old floor and
    /// `+` on each row the new floor has reached (`rows`, per pixel column).
    fn render_hunk(&self, depth: u32, rows: &[usize], board: Rect, buf: &mut Buffer) {
        let p = self.palette;
        let name = |d: u32| {
            root_cause_core::Layer::ALL
                .get(usize::try_from(d).unwrap_or(0).wrapping_sub(1))
                .map_or("staging", |l| l.name())
        };
        let (minus, plus) = (
            Style::new().fg(p.danger).add_modifier(Modifier::BOLD),
            Style::new().fg(p.stairs).add_modifier(Modifier::BOLD),
        );
        let gutter = rows.get(1).copied().unwrap_or(0);
        for y in board.top() + 1..board.bottom() {
            let px = usize::from(y - board.y) * 2;
            let (glyph, style) = if px + 1 < gutter {
                ("+", plus)
            } else {
                ("-", minus)
            };
            buf[(board.x, y)]
                .set_symbol(glyph)
                .set_style(style.bg(Color::Black));
        }
        let header = format!(
            " @@ -{},1 +{depth},1 @@ {} \u{2192} {} ",
            depth.saturating_sub(1),
            name(depth.saturating_sub(1)),
            name(depth)
        );
        Line::styled(
            header,
            Style::new()
                .fg(p.status)
                .bg(Color::Black)
                .add_modifier(Modifier::BOLD),
        )
        .render(Rect { height: 1, ..board }, buf);
    }

    /// The short effects close up, in pixels: whoever is hit flashes white
    /// on red, a thrown item flies as its sprite with a fading wake, a
    /// NullPointer's jump leaves a dotted line, and a broken package throws
    /// shards. Only on tiles in sight; the hurt tint and the card are drawn
    /// elsewhere.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn paint_effects(&self, canvas: &mut crate::pixels::Canvas, drawn: &Drawn) {
        let Some(effects) = self.effects else { return };
        let p = self.palette;
        let game = self.game;
        let n = drawn.scale.px;
        let rgb =
            |c: Color| crate::light::to_rgb(c).map_or(Rgb::new(1.0, 1.0, 1.0), Rgb::from_bytes);
        let (danger, item, bug) = (rgb(p.danger), rgb(p.item), rgb(p.bug));
        // The pixel origin of tile `at`, if it is on the board and in sight.
        let tile = |at: Pos| {
            let (tx, ty) = (at.x - drawn.origin.x, at.y - drawn.origin.y);
            (tx >= 0 && ty >= 0 && game.visible().is_visible(at))
                .then(|| (tx as usize * n, ty as usize * n))
        };
        for (effect, frame) in effects.active() {
            match effect {
                Effect::HitFlash { at, player } => {
                    // The player's tile blinks: on, off, on, off.
                    if player && frame % 2 == 1 {
                        continue;
                    }
                    let Some((x0, y0)) = tile(at) else { continue };
                    for y in y0..y0 + n {
                        for x in x0..x0 + n {
                            let c = canvas.get(x, y);
                            let lit = c.r + c.g + c.b > 0.6;
                            canvas.set(
                                x,
                                y,
                                if lit {
                                    c.mix(Rgb::new(1.4, 1.35, 1.3), 0.75)
                                } else {
                                    c.mix(danger, 0.6)
                                },
                            );
                        }
                    }
                }
                Effect::Flight {
                    from,
                    to,
                    item: kind,
                } => {
                    // Its wake: the two tiles behind it, fading.
                    for back in 1..=2u64 {
                        if let Some(prev) = frame.checked_sub(back)
                            && let Some((x0, y0)) = tile(Effect::flight_at(from, to, prev))
                        {
                            let k = if back == 1 { 0.7 } else { 0.35 };
                            canvas.add(x0 + n / 2, y0 + n / 2, item * k);
                        }
                    }
                    let at = Effect::flight_at(from, to, frame);
                    if let Some((x0, y0)) = tile(at) {
                        let sprite = crate::sprites::of_item(kind, [255, 255, 255]);
                        if n == 4 {
                            crate::closeup::stamp(
                                canvas,
                                (x0, y0),
                                &sprite.rows,
                                item * 1.2,
                                crate::closeup::Edge::Dark,
                                1,
                            );
                        } else {
                            canvas.set(x0, y0, item * 1.2);
                            canvas.set(x0 + 1, y0 + 1, item * 1.2);
                        }
                    }
                }
                Effect::Trail { from, to } => {
                    let fade = [0.9, 0.5, 0.25][usize::try_from(frame).unwrap_or(2).min(2)];
                    for pos in std::iter::once(from).chain(from.line_to(to)) {
                        if pos == to {
                            continue;
                        }
                        if let Some((x0, y0)) = tile(pos) {
                            canvas.add(x0 + n / 2, y0 + n / 2, bug * fade);
                        }
                    }
                }
                Effect::Burst {
                    at,
                    tone: Tone::Package,
                    seed,
                } => {
                    for (pos, bright) in Effect::particles(at, seed, frame) {
                        if let Some((x0, y0)) = tile(pos) {
                            let c = if bright { item * 1.3 } else { item * 0.6 };
                            canvas.set(x0 + n / 2, y0 + n / 2 - 1, c);
                            if bright {
                                canvas.set(x0 + n / 2 - 1, y0 + n / 2, c * 0.7);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        self.paint_skills(canvas, drawn);
    }

    /// Dust in the light of fire, the air rippling above it and its embers
    /// (feature `p8-atmosphere`): locally only, and never under still
    /// motion.
    #[allow(clippy::cast_precision_loss)]
    fn paint_air(&self, canvas: &mut crate::pixels::Canvas, drawn: &Drawn) {
        use crate::air::{self, Light};
        let Some(effects) = self
            .effects
            .filter(|fx| fx.motion() == crate::fx::Motion::Full && fx.rate() != FrameRate::SSH)
        else {
            return;
        };
        let game = self.game;
        let n = drawn.scale.px;
        let (cols, rows) = closeup::view_tiles(drawn.area, drawn.scale);
        let in_view = |at: Pos| {
            let (tx, ty) = (at.x - drawn.origin.x, at.y - drawn.origin.y);
            let (Ok(tx), Ok(ty)) = (usize::try_from(tx), usize::try_from(ty)) else {
                return None;
            };
            (tx < usize::from(cols) && ty < usize::from(rows)).then_some((tx * n, ty * n))
        };
        let key = |at: Pos| (u64::from(at.x.unsigned_abs()) << 32) | u64::from(at.y.unsigned_abs());
        let light = |at: Pos, tiles: f32, fire: bool| {
            in_view(at).map(|(x, y)| Light {
                x: (x + n / 2) as f32,
                y: (y + n / 2) as f32,
                radius: tiles * n as f32,
                fire,
                key: key(at) ^ u64::from(fire),
            })
        };
        // Fire only: the torch's light stays still, so a screen at rest
        // does not redraw.
        let mut lights: Vec<Light> = Vec::new();
        let fields = game.fields();
        let visible = game.visible();
        for ty in 0..i32::from(rows) {
            for tx in 0..i32::from(cols) {
                let at = Pos::new(drawn.origin.x + tx, drawn.origin.y + ty);
                if game.map().contains(at) && visible.is_visible(at) && fields.is_burning(at) {
                    lights.extend(light(at, 2.5, true));
                }
            }
        }
        let origin = drawn.origin;
        let lit = |x: usize, y: usize| {
            let (Ok(tx), Ok(ty)) = (i32::try_from(x / n), i32::try_from(y / n)) else {
                return false;
            };
            let at = Pos::new(origin.x + tx, origin.y + ty);
            tx < i32::from(cols)
                && ty < i32::from(rows)
                && game.map().contains(at)
                && visible.is_visible(at)
                && game.map().tile(at).is_walkable()
        };
        air::paint(canvas, &lights, effects.phase(1000), lit);
    }

    /// The Root Cause's roots on its floor (feature `p8-boss`), under
    /// everything that stands there; returns how long ago the heartbeat
    /// began, while one runs.
    fn paint_roots(&self, canvas: &mut crate::pixels::Canvas, drawn: &Drawn) -> Option<u64> {
        use crate::roots::{self, Sap};
        let game = self.game;
        let (id, state) = game.boss()?;
        let from = game.entity(id)?.pos;
        let n = drawn.scale.px;
        let (cols, rows) = closeup::view_tiles(drawn.area, drawn.scale);
        let tile = |at: Pos| {
            let (tx, ty) = (at.x - drawn.origin.x, at.y - drawn.origin.y);
            let (Ok(tx), Ok(ty)) = (usize::try_from(tx), usize::try_from(ty)) else {
                return None;
            };
            (tx < usize::from(cols) && ty < usize::from(rows)).then_some((tx * n, ty * n))
        };
        // A root pixel shows only on a floor tile in sight, whichever tile
        // its line wavers into.
        let origin = drawn.origin;
        let lit = |x: usize, y: usize| {
            let (Ok(tx), Ok(ty)) = (i32::try_from(x / n), i32::try_from(y / n)) else {
                return false;
            };
            let at = Pos::new(origin.x + tx, origin.y + ty);
            tx < i32::from(cols)
                && ty < i32::from(rows)
                && game.map().contains(at)
                && game.visible().is_visible(at)
                && game.map().tile(at).is_walkable()
        };
        let beat = self
            .effects
            .filter(|fx| fx.motion() == crate::fx::Motion::Full)
            .map(|fx| {
                let every = if fx.rate() == FrameRate::SSH {
                    roots::SSH_BEAT_MS
                } else {
                    roots::BEAT_MS
                };
                roots::beat_at(fx.phase(1000), every)
            });
        let slow = self.effects.is_some_and(|fx| fx.rate() == FrameRate::SSH);
        let sap = if matches!(state, root_cause_core::BossState::Exposed(_)) {
            Sap::Dry
        } else if slow {
            // Over SSH: one flash, on and off, every three seconds.
            if beat.is_some_and(|since| since < roots::FLASH_MS) {
                Sap::Flash
            } else {
                Sap::Alive(None)
            }
        } else {
            Sap::Alive(beat)
        };
        let paths = roots::paths(game.map(), from, game.seed());
        // A tile close up is four pixels; the whole floor's two grow half as
        // far in pixels, the same in tiles.
        let grown = roots::grown(game.turns_on_depth()) * u32::try_from(n).unwrap_or(4)
            / u32::try_from(closeup::CLOSE.px).unwrap_or(4);
        roots::paint(canvas, &paths, from, tile, lit, n, grown, sap, game.seed());
        match sap {
            Sap::Alive(beat) => beat,
            Sap::Dry | Sap::Flash => None,
        }
    }

    /// The role skills' effects (feature `p8-skills`), and Retry's sparks
    /// while it is armed.
    #[allow(clippy::cast_precision_loss)]
    fn paint_skills(&self, canvas: &mut crate::pixels::Canvas, drawn: &Drawn) {
        use crate::skillfx;
        let Some(effects) = self.effects else { return };
        let p = self.palette;
        let game = self.game;
        let n = drawn.scale.px;
        let close = n == closeup::CLOSE.px;
        let slow = effects.rate() == FrameRate::SSH;
        let still = effects.motion() == crate::fx::Motion::Still;
        let rgb =
            |c: Color| crate::light::to_rgb(c).map_or(Rgb::new(1.0, 1.0, 1.0), Rgb::from_bytes);
        // A tile's top-left pixel, on the board or not.
        let tile = |at: Pos| -> Option<skillfx::At> {
            let (tx, ty) = (at.x - drawn.origin.x, at.y - drawn.origin.y);
            let n = isize::try_from(n).ok()?;
            Some((isize::try_from(tx).ok()? * n, isize::try_from(ty).ok()? * n))
        };
        let me = crate::sprites::of_kind(Kind::Player, game.role());
        let me_rows: &[&str] = &me.rows;
        let me_body = rgb(p.player);
        for (effect, frame) in effects.active() {
            match effect {
                Effect::Rewind { from, to, .. } => {
                    if !slow && !still {
                        skillfx::rewind_board(canvas, frame, game.seed() ^ 0x5EED);
                    }
                    if let (Some(a), Some(b)) = (tile(from), tile(to)) {
                        skillfx::rewind_trail(canvas, me_rows, a, b, frame, still || !close);
                    }
                }
                Effect::Scan { at } => {
                    if still {
                        continue;
                    }
                    if let Some((x, y)) = tile(at) {
                        let half = (n / 2).cast_signed();
                        let c = ((x + half) as f32, (y + half) as f32);
                        let reach = scan_reach(canvas, c);
                        skillfx::scan(canvas, c, reach, frame, n, !slow);
                    }
                }
                Effect::Swap { from, to, bug } => {
                    let (Some(a), Some(b)) = (tile(from), tile(to)) else {
                        continue;
                    };
                    let them = crate::sprites::of_kind(bug, game.role());
                    skillfx::swap(
                        canvas,
                        (a, me_rows, me_body),
                        (b, &them.rows, Rgb::from_bytes(them.body)),
                        frame,
                        game.seed(),
                        still || !close,
                    );
                }
                Effect::Echo { from, at } => {
                    if let (Some(a), Some(b)) = (tile(from), tile(at))
                        && close
                    {
                        let frame = if still {
                            skillfx::ECHO_FRAMES - 1
                        } else {
                            frame
                        };
                        skillfx::echo(canvas, me_rows, a, b, frame);
                    }
                }
                _ => {}
            }
        }
        if game.retry_armed()
            && let Some(at) = tile(game.player_pos())
        {
            skillfx::armed(canvas, at, n, effects.phase(if slow { 1 } else { 8 }));
        }
    }

    /// The close-up board in `area`: the tiles painted as pixels, then
    /// whatever stands on them (bugs, items, plans, effects, cursors) from
    /// the map drawn a character a tile, until each has a sprite of its own.
    fn render_pixels(&self, area: Rect, buf: &mut Buffer, scale: Scale) {
        let game = self.game;
        let map = game.map();
        let (cols, rows) = closeup::view_tiles(area, scale);
        let n = scale.px;
        let last = self
            .drawn
            .and_then(std::cell::Cell::get)
            .filter(|d| d.depth == game.depth() && d.area == area && d.scale == scale)
            .map(|d| d.origin);
        let origin = closeup::follow(
            last,
            (map.width(), map.height()),
            (i32::from(cols), i32::from(rows)),
            game.player_pos(),
        );
        let drawn = Drawn {
            depth: game.depth(),
            origin,
            area,
            scale,
        };
        if let Some(cell) = self.drawn {
            cell.set(Some(drawn));
        }
        // The map a character a tile, with and without what stands on it.
        let small = Rect::new(0, 0, cols, rows);
        let mut terrain = Buffer::empty(small);
        let mut things = Buffer::empty(small);
        self.render_map_at(small, &mut terrain, origin, Pass::Terrain);
        self.render_map_at(small, &mut things, origin, Pass::NoFields);

        let p = self.palette;
        let style = style::layer_style(game.layer());
        // Fields, flicker and bobbing step four times a second, once over
        // SSH (decision 0008).
        let slow = self.effects.is_some_and(|fx| fx.rate() == FrameRate::SSH);
        let phase = self
            .effects
            .map_or(0, |fx| fx.phase(if slow { 1 } else { 4 }));
        let lamps = crate::lamps::Lamps::of(game, &p, style.light, phase);
        let mut canvas =
            closeup::paint(game, origin, (cols, rows), scale, &lamps, &style, &p, phase);
        let beat = self.paint_roots(&mut canvas, &drawn);
        // A dying bug comes apart under whoever still stands.
        for (effect, frame) in self.effects.iter().flat_map(|fx| fx.active()) {
            if let Effect::Dissolve { at, kind, seed } = effect {
                closeup::dissolve(&mut canvas, &drawn, at, kind, seed, frame);
            }
        }
        let sprited = self.stamp_sprites(&mut canvas, drawn, phase);
        self.paint_air(&mut canvas, &drawn);
        // The heartbeat pulses the board's edge, locally (over SSH it
        // lights the roots only).
        if let Some(since) = beat
            && !slow
        {
            let pulse = crate::roots::light(since, 0.0, 1.0);
            crate::passes::edge(&mut canvas, crate::roots::BEAT, 0.45 * pulse, 3);
        }
        self.paint_effects(&mut canvas, &drawn);
        // A new depth melts the old floor away as a diff (not over SSH,
        // where the card alone shows the change).
        let mut card = None;
        let mut melted = None;
        for (effect, frame) in self.effects.iter().flat_map(|fx| fx.active()) {
            match effect {
                Effect::DepthCard { depth } if p.crafted => {
                    let melting = !slow && frame < crate::fx::MELT_FRAMES;
                    if melting {
                        let rows = closeup::melt_rows(
                            canvas.width(),
                            canvas.height(),
                            frame,
                            game.seed() ^ u64::from(depth),
                        );
                        closeup::melt(&mut canvas, &rows, game.seed());
                        melted = Some((depth, rows));
                    }
                    if !melting || frame >= crate::fx::MELT_FRAMES / 2 {
                        card = Some(depth);
                    }
                }
                _ => {}
            }
        }
        let ending = self.ending_frame();
        let panic = ending.and_then(|(effect, frame)| match effect {
            Effect::Panic { seed } if !slow => Some((u64::from(seed), frame)),
            _ => None,
        });
        let build = ending.and_then(|(effect, frame)| match effect {
            Effect::Build { at, seed, still } => Some((at, u64::from(seed), still, frame)),
            _ => None,
        });
        let mark = crate::light::to_rgb(p.item).map_or(Rgb::new(1.0, 1.0, 1.0), Rgb::from_bytes);
        for ty in 0..rows {
            for tx in 0..cols {
                let (was, now) = (&terrain[(tx, ty)], &things[(tx, ty)]);
                let (x0, y0) = (usize::from(tx) * n, usize::from(ty) * n);
                // An effect that blanks a tile (the sweep into a new depth)
                // blanks all of it.
                if now.symbol() == " " && was.symbol().trim() != "" {
                    for y in y0..y0 + n {
                        for x in x0..x0 + n {
                            canvas.set(x, y, Rgb::BLACK);
                        }
                    }
                    continue;
                }
                // An effect's background (a flash, the hurt tint) washes
                // over the whole tile.
                if now.bg != was.bg
                    && let Some(rgb) = crate::light::to_rgb(now.bg)
                {
                    let wash = Rgb::from_bytes(rgb);
                    for y in y0..y0 + n {
                        for x in x0..x0 + n {
                            canvas.set(x, y, canvas.get(x, y).mix(wash, 0.5));
                        }
                    }
                }
                // The look cursor and the throw target outline the tile;
                // the pointer underlines it.
                let added = now.modifier - was.modifier;
                if now.symbol() == was.symbol() {
                    let frame = added.contains(Modifier::REVERSED);
                    let under = added.contains(Modifier::UNDERLINED);
                    for dy in 0..n {
                        for dx in 0..n {
                            let edge = dx == 0 || dy == 0 || dx == n - 1 || dy == n - 1;
                            if (frame && edge) || (under && dy == n - 1) {
                                canvas.set(x0 + dx, y0 + dy, mark * 1.1);
                            }
                        }
                    }
                }
            }
        }
        // The palette only where it is used: over SSH and in 256 colors.
        let colors = if slow || p.mode != crate::palette::ColorMode::TrueColor {
            DepthPalette::for_depth(game.depth())
        } else {
            DepthPalette::empty()
        };
        let board = Rect {
            width: cols * scale.cols,
            height: rows * scale.rows,
            ..area
        };
        // The run's end: the board breaks apart, last of all, so whatever
        // was drawn on it goes too (never over SSH).
        if let Some((seed, frame)) = panic {
            crate::ending::paint_panic(&mut canvas, frame, seed);
        }
        // A win turns the floor green (over SSH only the pipeline ticks).
        if let Some((at, seed, still, frame)) = build
            && !slow
        {
            let (tx, ty) = (at.x - drawn.origin.x, at.y - drawn.origin.y);
            let center = (tx >= 0 && ty >= 0 && tx < i32::from(cols) && ty < i32::from(rows))
                .then(|| (tx as usize * n + n / 2, ty as usize * n + n / 2));
            crate::ending::paint_build(&mut canvas, frame, seed, center, still);
        }
        canvas.blit(board, buf, Grade::for_mode(p.mode, slow, &colors));
        // Once the board has fallen apart, nothing stands on it.
        let fallen = panic.is_some_and(|(_, frame)| {
            matches!(crate::ending::stage(frame), crate::ending::Stage::Fall(_))
        });
        // What stands on a tile, as its character in the tile's middle.
        for ty in 0..rows {
            if fallen {
                break;
            }
            for tx in 0..cols {
                let (was, now) = (&terrain[(tx, ty)], &things[(tx, ty)]);
                if now.symbol() == was.symbol() || now.symbol().trim().is_empty() {
                    continue;
                }
                // A sprite already shows what the letter would say.
                if sprited
                    .get(&(tx, ty))
                    .is_some_and(|g| g.contains(&now.symbol()))
                {
                    continue;
                }
                // The tile's middle: a close-up tile's second column of its
                // lower row; an overview tile's first cell.
                let (cx, cy) = (scale.cols / 2 - 1, scale.rows - 1);
                let cell = &mut buf[(area.x + tx * scale.cols + cx, area.y + ty * scale.rows + cy)];
                let bg = cell.bg;
                cell.set_symbol(now.symbol())
                    .set_style(Style::new().fg(now.fg).bg(bg).add_modifier(now.modifier));
                if now.modifier.contains(Modifier::REVERSED) && now.bg != Color::Reset {
                    cell.set_bg(now.bg);
                }
            }
        }
        // Memory garbage flickers over the board while it glitches: the
        // one time letters are drawn over the pixels for an effect.
        if let Some((seed, frame)) = panic {
            for (x, y, word, bright) in
                crate::ending::garbage(frame, seed, board.width, board.height)
            {
                let color = if bright { p.status } else { p.danger };
                buf.set_string(board.x + x, board.y + y, word, Style::new().fg(color));
            }
        }
        if let Some((_, seed, still, frame)) = build
            && !still
        {
            self.render_pipeline(frame, seed, slow, board, buf);
        }
        if let Some((depth, rows)) = melted {
            self.render_hunk(depth, &rows, board, buf);
        }
        if let Some(depth) = card {
            self.render_depth_card(depth, board, buf);
        }
    }
}

impl GameView<'_> {
    /// Draws the sprites of the close-up: items, the red outline of every
    /// tile a bug is about to hit, then the bugs and the player. Returns,
    /// per board tile, the letters the sprites stand for, so they are not
    /// drawn again on top.
    #[allow(clippy::cast_sign_loss)]
    fn stamp_sprites(
        &self,
        canvas: &mut crate::pixels::Canvas,
        drawn: Drawn,
        phase: u64,
    ) -> std::collections::HashMap<(u16, u16), Vec<&'static str>> {
        use crate::closeup::{Edge, stamp};
        use crate::sprites;
        let game = self.game;
        let p = self.palette;
        let rgb = |c: Color| Rgb::from_bytes(crate::light::to_rgb(c).unwrap_or(style::BACKGROUND));
        let danger = rgb(p.danger);
        let mut sprited: std::collections::HashMap<(u16, u16), Vec<&'static str>> =
            std::collections::HashMap::new();
        let scale = drawn.scale;
        let n = scale.px;
        let (cols, rows) = closeup::view_tiles(drawn.area, scale);
        let tile_of = |at: Pos| {
            let (tx, ty) = (at.x - drawn.origin.x, at.y - drawn.origin.y);
            let (Ok(tx), Ok(ty)) = (u16::try_from(tx), u16::try_from(ty)) else {
                return None;
            };
            (tx < cols && ty < rows).then_some((tx, ty))
        };
        let px = |(tx, ty): (u16, u16)| (usize::from(tx) * n, usize::from(ty) * n);
        // The masks are 4x4; the whole floor's tiles 2x2 take one pixel a
        // quarter of the mask.
        let shrink = |rows: &[&'static str]| -> Vec<String> {
            let k = rows.len() * n / closeup::CLOSE.px;
            let step = rows.len() / k;
            (0..k)
                .map(|r| {
                    (0..k)
                        .map(|c| {
                            let block = (0..step).flat_map(|dr| {
                                (0..step)
                                    .map(move |dc| rows[r * step + dr].as_bytes()[c * step + dc])
                            });
                            let mut best = b'.';
                            for ch in block {
                                if ch == b'#'
                                    || (ch == b'+' && best == b'.')
                                    || (ch == b'o' && best == b'.')
                                {
                                    best = b'#';
                                }
                            }
                            char::from(best)
                        })
                        .collect()
                })
                .collect()
        };
        let mask = |rows: &[&'static str]| -> Vec<String> {
            if n == closeup::CLOSE.px {
                rows.iter().map(|r| (*r).to_string()).collect()
            } else {
                shrink(rows)
            }
        };
        let item = crate::light::to_rgb(p.item).unwrap_or([96, 180, 255]);
        for (pos, kind) in game.items() {
            if !game.visible().is_visible(pos) {
                continue;
            }
            if let Some(t) = tile_of(pos) {
                let s = sprites::of_item(kind, item);
                let rows = mask(&s.rows);
                let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
                let edge = if n < closeup::CLOSE.px {
                    Edge::None
                } else {
                    Edge::Dark
                };
                stamp(canvas, px(t), &rows, Rgb::from_bytes(s.body), edge, 0);
                sprited.entry(t).or_default().push(item_glyph(kind));
            }
        }
        // Attack plans: a pulsing red outline on the tile about to be hit.
        let player = game.player_pos();
        let pulse = if phase % 2 == 1 { 1.25 } else { 0.9 };
        let mut threatened = false;
        for (id, _) in game.entities() {
            if !game.shows(id) {
                continue;
            }
            let Some(intent) = game.intent(id) else {
                continue;
            };
            if intent.kind != IntentKind::Attack || !game.visible().is_visible(intent.target) {
                continue;
            }
            if intent.target == player {
                threatened = true;
            }
            if let Some(t) = tile_of(intent.target) {
                let (x0, y0) = px(t);
                for i in 0..n {
                    for (x, y) in [
                        (x0 + i, y0),
                        (x0 + i, y0 + n - 1),
                        (x0, y0 + i),
                        (x0 + n - 1, y0 + i),
                    ] {
                        canvas.set(x, y, danger * pulse);
                    }
                }
                if let Some(g) = marker(IntentKind::Attack) {
                    sprited.entry(t).or_default().push(g);
                }
            }
        }
        let bob = phase % 2 == 1;
        // Query's ring, if it is running: its center in pixels, how far it
        // runs, and its frame.
        let (cols_px, rows_px) = (usize::from(cols) * n, usize::from(rows) * n);
        let scan_at = self.effects.and_then(|fx| {
            fx.active().find_map(|(effect, frame)| match effect {
                Effect::Scan { at } if fx.motion() != crate::fx::Motion::Still => Some((at, frame)),
                _ => None,
            })
        });
        let scan_frame = scan_at.map(|(_, frame)| frame);
        let scan = scan_at.and_then(|(at, _)| {
            let t = tile_of(at)?;
            let (x, y) = px(t);
            let c = ((x + n / 2) as f32, (y + n / 2) as f32);
            let (w, h) = (cols_px as f32, rows_px as f32);
            let (dx, dy) = (c.0.max(w - c.0), c.1.max(h - c.1));
            Some((c, (dx * dx + dy * dy).sqrt()))
        });
        for (id, e) in game.entities() {
            if !game.shows(id) {
                continue;
            }
            let Some(t) = tile_of(e.pos) else { continue };
            let mut s = sprites::of_kind(e.kind, game.role());
            if e.kind == Kind::Player {
                // The player keeps the scheme's own color.
                s.body = crate::light::to_rgb(p.player).unwrap_or(s.body);
            }
            // A bug Query (or telemetry) shows out of sight: outlined in
            // teal, appearing as the ring reaches it.
            let sensed = !game.visible().is_visible(e.pos);
            let glow = if sensed {
                let (x, y) = px(t);
                let (cx, cy) = scan.map_or((0.0, 0.0), |(c, _)| c);
                let (dx, dy) = (x as f32 + 2.0 - cx, y as f32 + 2.0 - cy);
                let reach = scan.map_or(0.0, |(_, r)| r);
                crate::skillfx::scan_outline((dx * dx + dy * dy).sqrt(), reach, scan_frame)
            } else {
                0.0
            };
            if sensed && glow <= 0.0 {
                continue;
            }
            let edge = if e.kind == Kind::Player && threatened || e.out_of_depth {
                Edge::Colored(danger)
            } else if sensed {
                Edge::Colored(crate::skillfx::TEAL * glow)
            } else if !e.is_present() {
                Edge::None
            } else {
                Edge::Dark
            };
            let body = Rgb::from_bytes(s.body) * if e.is_present() { 1.1 } else { 0.35 };
            let lift = usize::from(bob && s.bobs && !e.asleep);
            if e.kind == Kind::RootCause {
                // Exposed, its symptoms fixed: a white outline (p8-boss).
                let edge = if matches!(
                    game.boss(),
                    Some((_, root_cause_core::BossState::Exposed(_)))
                ) {
                    Edge::Colored(Rgb::new(1.0, 1.0, 1.0))
                } else {
                    edge
                };
                let (x0, y0) = px(t);
                let rows = mask(&sprites::ROOT_CAUSE);
                let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
                let half = rows.len().saturating_sub(n) / 2;
                stamp(
                    canvas,
                    (x0.saturating_sub(half), y0.saturating_sub(half)),
                    &rows,
                    Rgb::from_bytes(sprites::ROOT_CAUSE_BODY) * 1.1,
                    edge,
                    0,
                );
            } else {
                let rows = mask(&s.rows);
                let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
                // The whole floor is too small to bob or outline.
                let (edge, lift) = if n < closeup::CLOSE.px {
                    (
                        if matches!(edge, Edge::Colored(_)) {
                            edge
                        } else {
                            Edge::None
                        },
                        0,
                    )
                } else {
                    (edge, lift)
                };
                stamp(canvas, px(t), &rows, body, edge, lift);
            }
            sprited
                .entry(t)
                .or_default()
                .push(if e.kind == Kind::Player {
                    "@"
                } else {
                    glyph_of(e.kind)
                });
        }
        sprited
    }
}

/// How far Query's ring must run from `c` (pixels) to cross the whole
/// canvas: the distance to its farthest corner.
#[allow(clippy::cast_precision_loss)]
fn scan_reach(canvas: &crate::pixels::Canvas, (cx, cy): (f32, f32)) -> f32 {
    let (w, h) = (canvas.width() as f32, canvas.height() as f32);
    let dx = cx.max(w - cx);
    let dy = cy.max(h - cy);
    (dx * dx + dy * dy).sqrt()
}

impl Widget for GameView<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
            self.render_too_small(area, buf);
            return;
        }
        let play_height = area.height - 1 - LOG_ROWS;
        let sidebar = area.width >= SIDEBAR_MIN_WIDTH;
        let map_area = map_area(area);
        let log_area = Rect {
            y: area.y + map_area.height,
            height: LOG_ROWS,
            ..area
        };
        let status_area = Rect {
            y: area.y + area.height - 1,
            height: 1,
            ..area
        };
        // A death plays its panic on the board, close up, before the panic
        // screen types itself in (feature `p8-death`).
        // A win plays its green build on the board before the exit screen
        // (feature `p8-win`).
        let pixels = self.board_scale(area).is_some();
        let ending = self.ending_frame().filter(|_| pixels);
        let on_board = ending.is_some_and(|(effect, frame)| match effect {
            Effect::Panic { .. } => frame < crate::fx::PANIC_BREAK,
            Effect::Build { .. } => true,
            _ => false,
        });
        if self.game.is_over() && !on_board {
            let end_area = Rect {
                height: play_height,
                ..area
            };
            let typed =
                ending.and_then(
                    |(effect, frame)| match (effect, crate::ending::stage(frame)) {
                        (Effect::Panic { .. }, crate::ending::Stage::Typing(t)) if t < 1.0 => {
                            Some(t)
                        }
                        _ => None,
                    },
                );
            self.render_end(end_area, buf, typed);
            self.render_log(log_area, buf);
            self.render_status(status_area, buf);
            // The help and options screens open from the end screen too.
            self.render_screens(area, buf);
            return;
        }
        if let Some(scale) = self.board_scale(area) {
            self.render_pixels(map_area, buf, scale);
        } else {
            // A character a tile: the mouse reads this map, not the last
            // close-up.
            if let Some(cell) = self.drawn {
                cell.set(None);
            }
            self.render_map(map_area, buf);
        }
        if sidebar {
            let sidebar_area = Rect {
                x: area.x + map_area.width,
                width: SIDEBAR_WIDTH,
                ..map_area
            };
            if self.palette.crafted {
                let pixels = self.board_scale(area) == Some(closeup::CLOSE);
                self.render_panel(sidebar_area, buf, pixels);
            } else {
                self.render_sidebar(sidebar_area, buf);
            }
        }
        self.render_log(log_area, buf);
        if let Some((at, _)) = self.look {
            // What is there, in place of the newest message.
            let row = Rect {
                y: log_area.y + log_area.height - 1,
                height: 1,
                ..log_area
            };
            buf.set_style(row, Style::reset());
            for x in row.left()..row.right() {
                buf[(x, row.y)].set_symbol(" ");
            }
            Line::from(vec![
                Span::styled(" » ", Style::new().fg(self.palette.item)),
                Span::styled(
                    describe_tile(self.game, at),
                    Style::new().fg(self.palette.status),
                ),
            ])
            .render(row, buf);
        }
        self.render_status(status_area, buf);
        if let Mode::Menu(purpose) = self.mode {
            self.render_menu(purpose, map_area, buf);
        }
        self.render_screens(area, buf);
    }
}

impl GameView<'_> {
    /// The help or options screen over everything but the status line, when
    /// one is open.
    fn render_screens(&self, area: Rect, buf: &mut Buffer) {
        let screen = Rect {
            height: area.height - 1,
            ..area
        };
        match self.mode {
            Mode::Help {
                selected,
                rebinding,
            } => self.render_help(selected, rebinding, screen, buf),
            Mode::Options { selected } => self.render_options(selected, screen, buf),
            Mode::PickRole { selected } | Mode::EnterSeed { selected } => {
                self.render_roles(selected, screen, buf);
            }
            Mode::History { selected } => self.render_history(selected, screen, buf),
            Mode::Board { day, selected } => self.render_board(day, selected, screen, buf),
            Mode::EnterName => self.render_name(screen, buf),
            Mode::Codex { selected } => self.render_codex(selected, screen, buf),
            Mode::Title { selected, quit } => self.render_title(selected, quit, screen, buf),
            Mode::OfferStaging { role } => self.render_offer(role, screen, buf),
            Mode::AskShare { .. } => self.render_ask_share(screen, buf),
            _ => {}
        }
    }
}

/// The title menu's item under the pointer at `col`, `row` on a screen of
/// `area`, as an index into [`TitleItem::menu`](crate::TitleItem::menu).
pub fn title_item_at(area: Rect, col: u16, row: u16, quit: bool, board: bool) -> Option<usize> {
    let screen = Rect {
        height: area.height.saturating_sub(1),
        ..area
    };
    let (rows, left, right) = title::menu_rows(screen, quit, board);
    if col < left || col >= right {
        return None;
    }
    rows.iter().position(|y| *y == row)
}

/// The title menu's rows and columns on a screen of `area`, with Quit.
#[cfg(test)]
pub fn title_menu_rows(area: Rect) -> (Vec<u16>, u16, u16) {
    title::menu_rows(
        Rect {
            height: area.height.saturating_sub(1),
            ..area
        },
        true,
        false,
    )
}

/// Where the map is drawn on a screen of `area` (left of the sidebar,
/// above the log and status line), when the screen is big enough.
pub(crate) fn map_area(area: Rect) -> Rect {
    let play_height = area.height.saturating_sub(1 + LOG_ROWS);
    let width = if area.width >= SIDEBAR_MIN_WIDTH {
        area.width - SIDEBAR_WIDTH
    } else {
        area.width
    };
    Rect {
        height: play_height,
        width,
        ..area
    }
}

/// `lines` typed in `t` of the way (0 to 1): the text up to that point, and
/// a block cursor in `cursor` where the typing has got to.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn type_in(lines: Vec<Line<'_>>, t: f32, cursor: Style) -> Vec<Line<'_>> {
    let total: usize = lines.iter().map(Line::width).sum();
    let mut left = (t.clamp(0.0, 1.0) * total as f32) as usize;
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let width = line.width();
        if left >= width {
            left -= width;
            out.push(line);
            continue;
        }
        let mut spans = Vec::new();
        for span in line.spans {
            let n = span.content.chars().count();
            if left >= n {
                left -= n;
                spans.push(span);
            } else {
                let cut: String = span.content.chars().take(left).collect();
                spans.push(Span::styled(cut, span.style));
                break;
            }
        }
        spans.push(Span::styled("\u{2588}", cursor));
        out.push(Line::from(spans));
        break;
    }
    out
}

/// The map tile under screen cell `col`, `row` when `game` is drawn on a
/// screen of `area`, for the mouse. `None` off the map, on a screen too small
/// to play, and once the run is over.
pub fn tile_at(game: &Game, area: Rect, col: u16, row: u16) -> Option<Pos> {
    if game.is_over() || area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        return None;
    }
    let map = map_area(area);
    if !map.contains(ratatui::layout::Position::new(col, row)) {
        return None;
    }
    let origin = viewport_origin(
        game.map().width(),
        game.map().height(),
        i32::from(map.width),
        i32::from(map.height),
        game.player_pos(),
    );
    let at = Pos::new(
        origin.x + i32::from(col - map.x),
        origin.y + i32::from(row - map.y),
    );
    game.map().contains(at).then_some(at)
}

/// A door that answers back, as a phrase.
fn describe_door(game: &Game, door: Option<Door>, shut: bool) -> String {
    match (door.map(|d| d.kind), shut) {
        (Some(DoorKind::RateLimit), false) => {
            let left = door.map_or(0, |d| d.requests_left());
            format!("a rate-limited door (/), {left} more turns of traffic before it shuts")
        }
        (Some(DoorKind::RateLimit), true) => {
            let turns = door.map_or(0, |d| d.shut_for);
            format!("a door answering 429 Too Many Requests (+), open again in {turns}")
        }
        (Some(DoorKind::Timeout), false) => match game.timeout_in() {
            Some(turns) => format!("a door (/) that times out in {turns} turns"),
            None => "a door (/)".into(),
        },
        (Some(DoorKind::Timeout), true) => "a door that timed out, 504 (+)".into(),
        (Some(DoorKind::Lock), false) => {
            "a transaction door (/), which locks while you fight inside".into()
        }
        (Some(DoorKind::Lock), true) => {
            "a locked transaction door (+), open once every bug inside is gone".into()
        }
        (None, true) => "a shut door (+)".into(),
        (None, false) => "a door (/)".into(),
    }
}

/// What the player knows of tile `at`, in a sentence: who stands there and
/// what they plan, what lies there, what burns or floods it, what it is.
pub fn describe_tile(game: &Game, at: Pos) -> String {
    let map = game.map();
    if !map.contains(at) || !game.explored().is_visible(at) {
        return "You haven't seen that.".into();
    }
    let door = game.door(at);
    let door_text;
    let ground = match map.tile(at) {
        Tile::Door | Tile::ShutDoor => {
            door_text = describe_door(game, door, map.tile(at) == Tile::ShutDoor);
            door_text.as_str()
        }
        Tile::Wall => "a wall",
        Tile::Floor => "floor",
        Tile::StairsDown => "the stairs down (>)",
        Tile::Legacy => "legacy floor, which burns",
        Tile::Tangle => "tangled spaghetti (§), two turns to step onto",
        Tile::Firewall => "your firewall (≡), up for a few turns",
        Tile::ConveyorEast => "a queue lane, which carries you east (»)",
        Tile::ConveyorWest => "a queue lane, which carries you west («)",
        Tile::Privileged => "Kernel space (%), which hurts without sudo",
    };
    if !game.visible().is_visible(at) {
        return format!("You remember {ground} there.");
    }
    let player = game.player_pos();
    let mut parts = Vec::new();
    if let Some((id, e)) = game
        .entities()
        .find(|(id, e)| e.pos == at && game.shows(*id))
    {
        parts.push(match e.kind {
            Kind::Player => "You".to_string(),
            Kind::LeakedBlock => "A leaked memory block".to_string(),
            kind if !e.is_present() => format!(
                "A {}{} that isn't there right now",
                kind.name(),
                if e.out_of_depth {
                    " from deeper down"
                } else {
                    ""
                }
            ),
            kind => {
                let (plan, _) = describe(game.intent(id), player, game);
                let note = state_note(e).map_or(String::new(), |n| format!(", {n}"));
                format!(
                    "A {}{} ({}/{} HP), {plan}{note}",
                    kind.name(),
                    if e.out_of_depth {
                        " from deeper down"
                    } else {
                        ""
                    },
                    e.hp,
                    game.max_hp_of(kind).max(e.hp),
                )
            }
        });
    }
    if let Some((_, item)) = game.items().find(|(p, _)| *p == at) {
        parts.push(format!("a {}", game.item_name(item)));
    }
    let fields = game.fields();
    let state = if fields.is_burning(at) {
        " on fire"
    } else if fields.is_flooded(at) {
        " under a flood"
    } else {
        ""
    };
    if parts.is_empty() {
        let mut ground = ground.to_string();
        if let Some(first) = ground.get(..1) {
            ground = first.to_uppercase() + &ground[1..];
        }
        format!("{ground}{state}.")
    } else {
        format!("{} on {ground}{state}.", parts.join(", "))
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

/// `text` broken at spaces into lines of at most `width` columns, each
/// starting with `indent` spaces; a word longer than a line is cut.
fn wrap_words(text: &str, width: usize, indent: usize) -> Vec<String> {
    let room = width.saturating_sub(indent).max(1);
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        let word: String = word.chars().take(room).collect();
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > room {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(&word);
    }
    if !line.is_empty() || out.is_empty() {
        out.push(line);
    }
    let pad = " ".repeat(indent);
    out.into_iter().map(|l| format!("{pad}{l}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_are_split() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000), "1,000");
        assert_eq!(thousands(23_456), "23,456");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }
    use crate::palette::ColorMode;
    use insta::assert_snapshot;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use root_cause_core::{Action, Dir};

    /// The screen in the crafted look: pixels, close up from 80x24.
    fn draw_pixels(game: &Game, w: u16, h: u16) -> Terminal<TestBackend> {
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

    /// The screen a character a tile, in the crafted letters look.
    fn draw(game: &Game, w: u16, h: u16) -> Terminal<TestBackend> {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal
            .draw(|f| {
                f.render_widget(
                    GameView::new(game, Palette::new(ColorMode::TrueColor))
                        .with_look(Look::Letters),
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

    /// In 16 colors the memory and floor colors can be the same, so
    /// remembered cells must also be dimmed to stay distinct.
    #[test]
    fn remembered_cells_are_dimmed_in_16_colors() {
        let mut game = Game::sandbox(42).unwrap();
        for dir in [Dir::E; 6].into_iter().chain([Dir::W; 6]) {
            game.apply(Action::Move(dir));
        }
        let mut terminal = Terminal::new(TestBackend::new(60, 18)).unwrap();
        terminal
            .draw(|f| {
                f.render_widget(
                    GameView::new(&game, Palette::new(ColorMode::Ansi16)),
                    f.area(),
                )
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        let floors: Vec<bool> = buf
            .content()
            .iter()
            .filter(|c| c.symbol() == ".")
            .map(|c| c.modifier.contains(Modifier::DIM))
            .collect();
        assert!(floors.contains(&true), "no remembered floor was dimmed");
        assert!(floors.contains(&false), "lit floor was dimmed too");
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
        // Wide enough for every hint after the seed code.
        let mut terminal = Terminal::new(TestBackend::new(120, 12)).unwrap();
        let palette = Palette::new(ColorMode::TrueColor);
        terminal
            .draw(|f| {
                f.render_widget(
                    GameView::new(&game, palette)
                        .with_look(Look::Letters)
                        .without_quit_hint(),
                    f.area(),
                )
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        let last: String = (0..120).map(|x| buf[(x, 11)].symbol()).collect();
        assert!(
            last.contains(". wait") && !last.contains("quit"),
            "{last:?}"
        );
    }

    fn rows(terminal: &Terminal<TestBackend>) -> Vec<String> {
        let buf = terminal.backend().buffer();
        (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect())
            .collect()
    }

    /// Feature p4-threat-budget: a bug from deeper down is marked on the
    /// map and in the sidebar.
    #[test]
    fn out_of_depth_bugs_are_marked() {
        let mut game = Game::sandbox(1).unwrap();
        let at = Pos::new(game.player_pos().x + 2, game.player_pos().y);
        game.put_bug(Kind::RaceCondition, at, true);
        game.apply(Action::Wait);
        let palette = Palette::new(ColorMode::TrueColor);
        // On the map a character a tile; the sidebar draws the same glyph
        // in the bug color.
        let wide = draw(&game, 79, 30);
        let buf = wide.backend().buffer();
        assert!(buf.content.iter().any(|c| {
            c.symbol() == glyph_of(Kind::RaceCondition)
                && c.fg == palette.danger
                && c.modifier.contains(Modifier::UNDERLINED)
        }));
        // Close up, its sprite is outlined in the danger color.
        let close = draw_pixels(&game, 100, 30);
        let map = map_area(Rect::new(0, 0, 100, 30));
        let buf = close.backend().buffer();
        let outlined = (map.top()..map.bottom())
            .flat_map(|y| (map.left()..map.right()).map(move |x| (x, y)))
            .any(|cell| buf[cell].fg == palette.danger || buf[cell].bg == palette.danger);
        assert!(outlined, "a red outline on the board");
        // A long name keeps the whole mark in the sidebar.
        let text = rows(&wide).join("\n");
        assert!(text.contains("Race Condition"), "{text}");
        assert!(text.contains("●●●● 4/4"), "{text}");
        assert!(text.contains("deep: "), "{text}");
        assert!(
            describe_tile(&game, at).contains("from deeper down"),
            "{}",
            describe_tile(&game, at)
        );
    }

    /// Feature p45-panel: the framed panel at the two sizes that matter.
    #[test]
    fn the_crafted_panel_at_80x24_and_40x10() {
        let mut game = Game::new_run(424);
        for _ in 0..17 {
            game.apply(Action::Wait);
        }
        assert_snapshot!("panel_80x24", draw(&game, 80, 24).backend());
        // Feature p7-closeup-map: the close-up board at a roomy size too.
        assert_snapshot!("closeup_120x40", draw_pixels(&game, 120, 40).backend());
        assert_snapshot!("panel_40x10", draw(&game, 40, 10).backend());
        // A short screen keeps the bugs in the panel, and drops the rest.
        let short = draw(&game, 80, 10);
        assert_snapshot!("panel_80x10", short.backend());
        let text = rows(&short).join("\n");
        assert!(text.contains("O Infinite Loop"), "{text}");
    }

    /// A plan longer than the panel wraps instead of being cut.
    #[test]
    fn long_plans_wrap_in_the_panel() {
        let mut game = Game::sandbox(1).unwrap();
        let at = Pos::new(game.player_pos().x + 3, game.player_pos().y);
        let id = game.put_bug(Kind::Heisenbug, at, true);
        // Awake, it freezes while watched: a plan longer than the panel once
        // "deep:" leads it.
        game.wake(id);
        game.apply(Action::Wait);
        let (plan, _) = describe(game.intent(id), game.player_pos(), &game);
        let plan = format!("deep: {plan}");
        // The panel's text is 20 cells wide, less the 2 the plan is indented.
        assert!(plan.chars().count() > 18, "{plan:?} needs no wrapping");
        let text = rows(&draw(&game, 80, 24))
            .iter()
            .map(|r| r.chars().skip(56).collect::<String>())
            .collect::<Vec<_>>()
            .join(" ");
        for word in plan.split(' ') {
            assert!(text.contains(word), "{word:?} cut from the panel: {text}");
        }
    }

    /// Seed 424 has an Infinite Loop walk into sight within 17 turns.
    #[test]
    fn bugs_in_sight_show_their_plan_on_the_map_and_in_the_sidebar() {
        let mut game = Game::new_run(424);
        // Wait for the first loop to walk into sight.
        for _ in 0..17 {
            game.apply(Action::Wait);
        }
        let wide = draw(&game, 100, 30);
        assert_snapshot!("bug_in_sight_with_sidebar", wide.backend());
        let text = rows(&wide).join("\n");
        assert!(text.contains("O Infinite Loop"), "{text}");
        assert!(text.contains("●●●●●● 6/6"), "{text}");
        assert!(text.contains("steps to +"), "{text}");
        // Narrow screens drop the sidebar but keep the marker.
        let narrow = rows(&draw(&game, 60, 20)).join("\n");
        assert!(!narrow.contains("In sight"));
        assert!(narrow.contains('O') && narrow.contains('+'), "{narrow}");
    }

    /// Feature p7-sprites: on the close-up a crowd of bugs are sprites, not
    /// letters, each in its own color, and `;` look still names them.
    /// The text of the panel's rows from `top` down, at 100x30.
    fn panel_text(game: &Game, cursor: Option<Pos>) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal
            .draw(|f| {
                let mut view = GameView::new(game, Palette::new(ColorMode::TrueColor));
                if let Some(at) = cursor {
                    view = view.with_cursor(at);
                }
                f.render_widget(view, f.area());
            })
            .unwrap();
        let buf = terminal.backend().buffer().clone();
        let map = map_area(Rect::new(0, 0, 100, 30));
        (18..buf.area.height)
            .map(|y| {
                (map.right()..buf.area.width)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_panel_draws_the_bug_in_focus() {
        let mut game = Game::sandbox(42).unwrap();
        let me = game.player_pos();
        let spots: Vec<Pos> = Dir::ALL
            .iter()
            .map(|d| me.step(*d))
            .filter(|p| game.map().tile(*p).is_walkable())
            .collect();
        let far = spots
            .iter()
            .flat_map(|p| Dir::ALL.iter().map(move |d| p.step(*d)))
            .find(|p| p.chebyshev(me) == 2 && game.map().tile(*p).is_walkable())
            .expect("room two tiles out");
        game.put_bug(Kind::NullPointer, spots[0], false);
        game.put_bug(Kind::Timeout, far, false);
        // The nearest bug, then the one under the look cursor.
        let text = panel_text(&game, None);
        let named = |k: Kind| format!("{} ●", k.name());
        assert!(
            text.contains(&named(Kind::NullPointer)),
            "nearest in focus:\n{text}"
        );
        let text = panel_text(&game, Some(far));
        assert!(
            text.contains(&named(Kind::Timeout)),
            "cursor in focus:\n{text}"
        );
        // In the letters look there is no focus.
        let screen = draw(&game, 100, 30);
        let buf = screen.backend().buffer();
        assert!(!(0..30).any(|y| buf[(78, y)].symbol() == "\u{2580}"
            && buf[(90, y)].symbol() == "\u{2580}"));
    }

    #[test]
    fn a_crowded_fight_is_drawn_as_sprites() {
        let mut game = Game::sandbox(42).unwrap();
        let me = game.player_pos();
        let kinds = [
            Kind::NullPointer,
            Kind::MemoryLeak,
            Kind::Daemon,
            Kind::Timeout,
        ];
        let spots: Vec<Pos> = Dir::ALL
            .iter()
            .map(|d| me.step(*d))
            .filter(|p| game.map().tile(*p).is_walkable())
            .take(kinds.len())
            .collect();
        assert_eq!(spots.len(), kinds.len(), "room round the player");
        for (kind, at) in kinds.iter().zip(&spots) {
            game.put_bug(*kind, *at, false);
        }
        let screen = draw_pixels(&game, 100, 30);
        assert_snapshot!("crowded_fight_closeup", screen.backend());
        let buf = screen.backend().buffer();
        let map = map_area(Rect::new(0, 0, 100, 30));
        let mut colors = std::collections::HashSet::new();
        for y in map.top()..map.bottom() {
            for x in map.left()..map.right() {
                let cell = &buf[(x, y)];
                assert!(
                    !["N", "M", "E", "T"].contains(&cell.symbol()),
                    "a letter at {x},{y}"
                );
                colors.insert(cell.fg);
                colors.insert(cell.bg);
            }
        }
        for kind in kinds {
            let [r, g, b] = crate::sprites::of_kind(kind, None).body;
            let near = |c: &Color| {
                matches!(c, Color::Rgb(cr, cg, cb)
                    if cr.abs_diff(r) < 40 && cg.abs_diff(g) < 40 && cb.abs_diff(b) < 40)
            };
            assert!(colors.iter().any(near), "{kind:?} is drawn in its color");
        }
        for (kind, at) in kinds.iter().zip(&spots) {
            let said = describe_tile(&game, *at);
            assert!(
                said.replace(' ', "").contains(type_name(*kind)),
                "{kind:?}: {said}"
            );
        }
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
    fn the_crafted_look_redraws_only_the_map_itself() {
        // Plain glyphs of map tiles; anything else is a bug, an item, a
        // marker or the interface, and the crafted look leaves it alone.
        const TILES: &str = "#.>:»«%/+§≡ ";
        for seed in [3, 11, 29] {
            for depth in [1, 4, 7, 8] {
                let mut play = Play::choosing(seed);
                play.key(crate::input::Key::Char('1'), || 0);
                play.skip_to(depth);
                let game = play.game();
                let draw_as = |crafted| {
                    let palette = Palette {
                        crafted,
                        ..Palette::new(ColorMode::TrueColor)
                    };
                    // A character a tile: below the close-up's width.
                    let mut terminal = Terminal::new(TestBackend::new(79, 30)).unwrap();
                    terminal
                        .draw(|f| {
                            f.render_widget(
                                GameView::new(game, palette).with_look(Look::Letters),
                                f.area(),
                            )
                        })
                        .unwrap();
                    terminal.backend().buffer().clone()
                };
                let (plain, crafted) = (draw_as(false), draw_as(true));
                // The map only: the panel, log and status bar have their own
                // crafted look.
                let map = map_area(Rect::new(0, 0, 79, 30));
                for y in map.top()..map.bottom() {
                    for x in map.left()..map.right() {
                        let (a, b) = (&plain[(x, y)], &crafted[(x, y)]);
                        if !TILES.contains(a.symbol()) {
                            assert_eq!(a.symbol(), b.symbol(), "seed {seed} depth {depth}");
                        }
                    }
                }
            }
        }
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

    mod effects {
        use super::*;
        use crate::fx::{Effect, Effects, FrameRate, Tone};
        use ratatui::buffer::Cell;
        use root_cause_core::ItemKind;

        const W: u16 = 60;
        const H: u16 = 18;

        /// The sandbox with `effect` pushed and the clock on `frame`.
        fn at_frame(effect: Effect, rate: FrameRate, frame: u64) -> (Game, Effects) {
            let game = Game::sandbox(42).unwrap();
            let mut fx = Effects::new(rate);
            fx.push(effect);
            fx.tick(0);
            // The middle of the frame, clear of rounding at its edges.
            fx.tick((2 * frame + 1) * 500 / u64::from(rate.fps()));
            (game, fx)
        }

        fn draw_with(game: &Game, fx: &Effects, mode: ColorMode) -> Terminal<TestBackend> {
            let mut terminal = Terminal::new(TestBackend::new(W, H)).unwrap();
            terminal
                .draw(|f| {
                    let view = GameView::new(game, Palette::new(mode))
                        .with_look(Look::Letters)
                        .with_effects(fx);
                    f.render_widget(view, f.area());
                })
                .unwrap();
            terminal
        }

        fn cells(t: &Terminal<TestBackend>) -> Vec<Cell> {
            t.backend().buffer().content().to_vec()
        }

        fn player() -> Pos {
            Game::sandbox(42).unwrap().player_pos()
        }

        fn offset(dx: i32, dy: i32) -> Pos {
            let p = player();
            Pos::new(p.x + dx, p.y + dy)
        }

        /// The sandbox with fire east of the player, water west and fog
        /// south, drawn close up at `ms` on the clock.
        fn fields_at(ms: u64, motion: crate::fx::Motion) -> Terminal<TestBackend> {
            let mut game = Game::sandbox(42).unwrap();
            let me = game.player_pos();
            let around = |dx: i32, dy: i32| Pos::new(me.x + dx, me.y + dy);
            for dy in -1..=1 {
                game.fields_mut().ignite(around(3, dy), 9);
                game.fields_mut().add_flood(around(-3, dy), 9);
                game.fields_mut().add_fog(around(dy, 2), 3);
            }
            let mut fx = Effects::new(FrameRate::LOCAL);
            fx.set_motion(motion);
            fx.tick(0);
            fx.tick(ms);
            let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
            terminal
                .draw(|f| {
                    let view =
                        GameView::new(&game, Palette::new(ColorMode::TrueColor)).with_effects(&fx);
                    f.render_widget(view, f.area());
                })
                .unwrap();
            terminal
        }

        /// Feature p8-atmosphere: over fire the air moves between the
        /// fields' own steps, locally only.
        #[test]
        fn the_air_over_fire_moves_locally_only() {
            use crate::fx::Motion;
            let mut game = Game::sandbox(42).unwrap();
            let me = game.player_pos();
            for dy in -1..=1 {
                game.fields_mut().ignite(Pos::new(me.x + 3, me.y + dy), 9);
            }
            let at = |rate: FrameRate, motion: Motion, ms: u64| {
                let mut fx = Effects::new(rate);
                fx.set_motion(motion);
                fx.tick(0);
                fx.tick(ms);
                let mut t = Terminal::new(TestBackend::new(100, 30)).unwrap();
                t.draw(|f| {
                    let view =
                        GameView::new(&game, Palette::new(ColorMode::TrueColor)).with_effects(&fx);
                    f.render_widget(view, f.area());
                })
                .unwrap();
                cells(&t)
            };
            // Both inside one step of the fire's own flicker.
            let (a, b) = (30, 200);
            assert_ne!(
                at(FrameRate::LOCAL, Motion::Full, a),
                at(FrameRate::LOCAL, Motion::Full, b),
                "embers rise, the air ripples"
            );
            assert_eq!(
                at(FrameRate::SSH, Motion::Full, a),
                at(FrameRate::SSH, Motion::Full, b),
                "over SSH the air stays still"
            );
        }

        /// The sandbox close up at 100x30 with `effect` on `frame`, and
        /// without it.
        fn close_up_with(game: &Game, effect: Effect, frame: u64) -> (Vec<Cell>, Vec<Cell>) {
            let draw = |fx: &Effects| {
                let mut t = Terminal::new(TestBackend::new(100, 30)).unwrap();
                t.draw(|f| {
                    let view =
                        GameView::new(game, Palette::new(ColorMode::TrueColor)).with_effects(fx);
                    f.render_widget(view, f.area());
                })
                .unwrap();
                cells(&t)
            };
            let still = Effects::new(FrameRate::LOCAL);
            let mut fx = Effects::new(FrameRate::LOCAL);
            fx.push(effect);
            fx.tick(0);
            fx.tick((2 * frame + 1) * 500 / u64::from(FrameRate::LOCAL.fps()));
            (draw(&still), draw(&fx))
        }

        /// The Root Cause's floor with the player walked up the corridor
        /// until the Root Cause is in sight, so its roots have grown.
        fn near_the_root_cause() -> Game {
            let mut game = Game::new_run(3);
            game.skip_to(root_cause_core::MAX_DEPTH);
            for _ in 0..40 {
                let (id, _) = game.boss().expect("the Root Cause's floor");
                let boss = game.entity(id).unwrap().pos;
                if game.visible().is_visible(boss) && game.player_pos().chebyshev(boss) <= 8 {
                    break;
                }
                game.apply(root_cause_core::Action::Move(root_cause_core::Dir::E));
            }
            assert!(!game.is_over());
            game
        }

        /// Feature p8-boss: the roots grow in sight, a beat lights them
        /// over SSH too, and still motion keeps them unlit.
        #[test]
        fn the_roots_grow_in_sight_and_a_beat_lights_them() {
            use crate::fx::Motion;
            let game = near_the_root_cause();
            assert!(game.turns_on_depth() > 10, "grown a while");
            let area = Rect::new(0, 0, 100, 30);
            let (cols, rows) = closeup::view_tiles(area, closeup::CLOSE);
            let origin = closeup::follow(
                None,
                (game.map().width(), game.map().height()),
                (i32::from(cols), i32::from(rows)),
                game.player_pos(),
            );
            let drawn = Drawn {
                depth: game.depth(),
                origin,
                area,
                scale: closeup::CLOSE,
            };
            let roots = |rate: FrameRate, motion: Motion, ms: u64| {
                let mut fx = Effects::new(rate);
                fx.set_motion(motion);
                fx.tick(0);
                fx.tick(ms);
                let view =
                    GameView::new(&game, Palette::new(ColorMode::TrueColor)).with_effects(&fx);
                let (w, h) = (usize::from(cols) * 4, usize::from(rows) * 4);
                let mut canvas = crate::pixels::Canvas::new(w, h);
                view.paint_roots(&mut canvas, &drawn);
                canvas
            };
            let pixels = |c: &crate::pixels::Canvas| {
                (0..c.height())
                    .flat_map(|y| (0..c.width()).map(move |x| (x, y)))
                    .filter(|&(x, y)| c.get(x, y) != Rgb::BLACK)
                    .count()
            };
            let unlit = roots(FrameRate::LOCAL, Motion::Still, 0);
            assert!(pixels(&unlit) > 20, "roots in sight: {}", pixels(&unlit));
            let ssh = crate::roots::SSH_BEAT_MS;
            assert_ne!(
                roots(FrameRate::SSH, Motion::Full, ssh + 60),
                unlit,
                "a beat lights the roots over SSH"
            );
            assert_eq!(
                roots(FrameRate::LOCAL, Motion::Still, crate::roots::BEAT_MS + 60),
                unlit,
                "still: no beat"
            );
        }

        /// Feature p8-boss: locally the beat pulses the board's edge; over
        /// SSH it does not.
        #[test]
        fn the_beat_pulses_the_edge_locally_only() {
            use crate::fx::Motion;
            let game = near_the_root_cause();
            let at = |rate: FrameRate, ms: u64| {
                let mut fx = Effects::new(rate);
                fx.set_motion(Motion::Full);
                fx.tick(0);
                fx.tick(ms);
                let mut t = Terminal::new(TestBackend::new(100, 30)).unwrap();
                t.draw(|f| {
                    let view =
                        GameView::new(&game, Palette::new(ColorMode::TrueColor)).with_effects(&fx);
                    f.render_widget(view, f.area());
                })
                .unwrap();
                cells(&t)[0].clone()
            };
            let beat = crate::roots::BEAT_MS;
            assert_ne!(
                at(FrameRate::LOCAL, beat + 60),
                at(FrameRate::LOCAL, beat + 1_500)
            );
            let ssh = crate::roots::SSH_BEAT_MS;
            assert_eq!(
                at(FrameRate::SSH, ssh + 60),
                at(FrameRate::SSH, ssh + 1_500)
            );
        }

        /// Feature p8-skills: Rollback turns the whole board to tape
        /// locally; over SSH only its trail and ring show, near the player.
        #[test]
        fn rollback_tints_the_board_locally_but_not_over_ssh() {
            let game = Game::sandbox(42).unwrap();
            let me = game.player_pos();
            let rewind = Effect::Rewind {
                from: Pos::new(me.x + 3, me.y),
                to: me,
                hp: 5,
            };
            let changed = |rate: FrameRate| {
                let draw = |fx: &Effects| {
                    let mut t = Terminal::new(TestBackend::new(100, 30)).unwrap();
                    t.draw(|f| {
                        let view = GameView::new(&game, Palette::new(ColorMode::TrueColor))
                            .with_effects(fx);
                        f.render_widget(view, f.area());
                    })
                    .unwrap();
                    cells(&t)
                };
                let calm = Effects::new(rate);
                let mut fx = Effects::new(rate);
                fx.push(rewind);
                fx.tick(0);
                fx.tick(2 * 1000 / u64::from(rate.fps()) + 5);
                let (a, b) = (draw(&calm), draw(&fx));
                // The top left of the board, far from the player.
                (0..6usize)
                    .flat_map(|y| (0..12usize).map(move |x| y * 100 + x))
                    .filter(|&i| a[i] != b[i])
                    .count()
            };
            assert!(changed(FrameRate::LOCAL) > 20, "the whole board, locally");
            assert_eq!(changed(FrameRate::SSH), 0, "no board-wide tint over SSH");
        }

        /// Close up, a hit and a throw show in pixels, not as letters.
        #[test]
        fn close_up_hits_and_throws_are_drawn_in_pixels() {
            let mut game = Game::sandbox(42).unwrap();
            let at = offset(2, 0);
            game.put_bug(Kind::NullPointer, at, false);
            let changed = |(a, b): (Vec<Cell>, Vec<Cell>)| {
                let letters = b
                    .iter()
                    .zip(&a)
                    .filter(|(x, y)| x != y && !matches!(x.symbol(), "\u{2580}" | " "))
                    .count();
                (a.iter().zip(&b).filter(|(x, y)| x != y).count(), letters)
            };
            let (hit, letters) = changed(close_up_with(
                &game,
                Effect::HitFlash { at, player: false },
                0,
            ));
            assert!(hit >= 4, "the bug's tile flashes: {hit} cells");
            assert_eq!(letters, 0, "no letters for a hit close up");
            let flight = Effect::Flight {
                from: player(),
                to: offset(0, 3),
                item: ItemKind::Coffee,
            };
            let (thrown, letters) = changed(close_up_with(&game, flight, 1));
            assert!(thrown >= 2, "the coffee flies: {thrown} cells");
            assert_eq!(letters, 0, "no letters for a throw close up");
        }

        #[test]
        fn fire_water_and_fog_move_unless_motion_is_off() {
            use crate::fx::Motion;
            let a = fields_at(10, Motion::Full);
            let b = fields_at(510, Motion::Full);
            let moved = cells(&a)
                .iter()
                .zip(cells(&b))
                .filter(|(x, y)| x.fg != y.fg || x.bg != y.bg)
                .count();
            assert!(moved > 40, "only {moved} cells moved in half a second");
            // The same clock draws the same picture.
            assert_eq!(cells(&a), cells(&fields_at(10, Motion::Full)));
            // Reduced motion: the clock moves, the fields do not.
            assert_eq!(
                cells(&fields_at(10, Motion::Still)),
                cells(&fields_at(2600, Motion::Still))
            );
            assert_snapshot!("fields_closeup", a.backend());
        }

        #[test]
        fn a_thrown_coffee_flies_along_its_line() {
            let flight = Effect::Flight {
                from: player(),
                to: offset(6, 0),
                item: ItemKind::Coffee,
            };
            assert_eq!(flight.frames(), 3, "six tiles, two a frame");
            let (game, fx) = at_frame(flight, FrameRate::LOCAL, 1);
            assert_snapshot!(
                "effect_flight_frame_1",
                draw_with(&game, &fx, ColorMode::TrueColor).backend()
            );
        }

        #[test]
        fn a_blink_leaves_a_trail() {
            let trail = Effect::Trail {
                from: offset(-6, -3),
                to: offset(-1, 0),
            };
            let (game, fx) = at_frame(trail, FrameRate::LOCAL, 0);
            assert_snapshot!(
                "effect_trail_frame_0",
                draw_with(&game, &fx, ColorMode::TrueColor).backend()
            );
        }

        #[test]
        fn a_burst_spreads_and_fades() {
            let burst = Effect::Burst {
                at: offset(4, 2),
                tone: Tone::Bug,
                seed: 7,
            };
            for frame in [0, 2] {
                let (game, fx) = at_frame(burst, FrameRate::LOCAL, frame);
                assert_snapshot!(
                    format!("effect_burst_frame_{frame}"),
                    draw_with(&game, &fx, ColorMode::TrueColor).backend()
                );
            }
        }

        #[test]
        fn the_player_blinks_when_hit() {
            let flash = Effect::HitFlash {
                at: player(),
                player: true,
            };
            let plain = draw_with(
                &Game::sandbox(42).unwrap(),
                &Effects::default(),
                ColorMode::Ansi16,
            );
            for frame in 0..4 {
                let (game, fx) = at_frame(flash, FrameRate::LOCAL, frame);
                let lit = draw_with(&game, &fx, ColorMode::Ansi16);
                let changed = cells(&plain)
                    .iter()
                    .zip(cells(&lit))
                    .filter(|(a, b)| *a != b)
                    .count();
                assert_eq!(changed, usize::from(frame % 2 == 0), "frame {frame}");
            }
        }

        #[test]
        fn being_hurt_tints_the_map_locally_and_pulses_its_edges_over_ssh() {
            let game = Game::sandbox(42).unwrap();
            let plain = cells(&draw_with(&game, &Effects::default(), ColorMode::Ansi256));
            let tinted = |rate, mode, frame| {
                let (game, fx) = at_frame(Effect::Hurt, rate, frame);
                let lit = cells(&draw_with(&game, &fx, mode));
                let plain = cells(&draw_with(&game, &Effects::default(), mode));
                plain
                    .iter()
                    .zip(lit)
                    .filter(|(a, b)| **a != *b)
                    .map(|(_, b)| b.bg)
                    .collect::<Vec<_>>()
            };
            // Locally the whole map, for both frames.
            for frame in 0..2 {
                let changed = tinted(FrameRate::LOCAL, ColorMode::Ansi256, frame);
                assert!(changed.len() > usize::from(W) * 8, "frame {frame}");
                assert!(changed.iter().all(|bg| *bg == Color::Indexed(52)));
            }
            // Over SSH, and in 16 colors, the left and right edges once.
            let edges = usize::from(H - 1 - LOG_ROWS) * 2;
            for (rate, mode) in [
                (FrameRate::SSH, ColorMode::Ansi256),
                (FrameRate::LOCAL, ColorMode::Ansi16),
            ] {
                let pulse = tinted(rate, mode, 0);
                assert_eq!(pulse.len(), edges, "{mode:?}");
                assert!(pulse.iter().all(|bg| *bg == Palette::new(mode).danger));
                assert!(tinted(rate, mode, 1).is_empty());
            }
            assert_eq!(plain.len(), usize::from(W * H));
        }

        #[test]
        fn effects_never_paint_over_walls_or_entities() {
            // A burst against the north wall and a trail through the player.
            let burst = Effect::Burst {
                at: Pos::new(player().x, 1),
                tone: Tone::Package,
                seed: 3,
            };
            let trail = Effect::Trail {
                from: offset(-3, 0),
                to: offset(3, 0),
            };
            for effect in [burst, trail] {
                let (game, fx) = at_frame(effect, FrameRate::LOCAL, 0);
                let lit = cells(&draw_with(&game, &fx, ColorMode::TrueColor));
                let plain = cells(&draw_with(&game, &Effects::default(), ColorMode::TrueColor));
                // Bare floor is a dot, a gap or a speck of the layer's dust.
                let dust = crate::style::layer_style(game.layer()).dust;
                for (a, b) in plain.iter().zip(&lit) {
                    if a != b {
                        let s = a.symbol();
                        assert!(
                            s == "." || s == " " || dust.contains(s),
                            "{effect:?} drew on {s:?}"
                        );
                    }
                }
            }
        }
    }

    mod light {
        use super::*;
        use crate::light::to_rgb;

        /// How bright each map cell's glyph is, 0 to 9, or a space where
        /// nothing is drawn: a picture of the light.
        fn brightness(game: &Game, mode: ColorMode) -> String {
            let t = {
                let mut terminal = Terminal::new(TestBackend::new(60, 18)).unwrap();
                terminal
                    .draw(|f| {
                        f.render_widget(
                            GameView::new(game, Palette::new(mode)).with_look(Look::Letters),
                            f.area(),
                        )
                    })
                    .unwrap();
                terminal
            };
            let buf = t.backend().buffer();
            (0..15)
                .map(|y| {
                    (0..60)
                        .map(|x| {
                            let c = &buf[(x, y)];
                            match to_rgb(c.fg) {
                                _ if c.symbol() == " " => ' ',
                                Some([r, g, b]) => {
                                    let sum = u32::from(r) + u32::from(g) + u32::from(b);
                                    char::from_digit((sum * 10 / 766).min(9), 10).unwrap_or('?')
                                }
                                None => '-',
                            }
                        })
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n")
        }

        #[test]
        fn the_players_light_fades_towards_the_edge_of_sight() {
            let game = Game::sandbox(42).unwrap();
            assert_snapshot!("light_truecolor", brightness(&game, ColorMode::TrueColor));
        }

        #[test]
        fn light_changes_colors_never_glyphs_and_skips_16_colors() {
            let game = Game::sandbox(42).unwrap();
            let draw_in = |palette| {
                let mut terminal = Terminal::new(TestBackend::new(60, 18)).unwrap();
                terminal
                    .draw(|f| {
                        f.render_widget(
                            GameView::new(&game, palette).with_look(Look::Letters),
                            f.area(),
                        )
                    })
                    .unwrap();
                terminal.backend().buffer().clone()
            };
            // The plain look, so the walls are drawn alike too.
            let lit = draw_in(Palette {
                crafted: false,
                ..Palette::new(ColorMode::TrueColor)
            });
            let plain = draw_in(Palette::new(ColorMode::Ansi16));
            for (a, b) in lit.content().iter().zip(plain.content()) {
                assert_eq!(a.symbol(), b.symbol());
            }
            // In 16 colors every floor in sight keeps the palette's color.
            let p = Palette::new(ColorMode::Ansi16);
            let floors: Vec<_> = plain
                .content()
                .iter()
                .filter(|c| c.symbol() == "." && !c.modifier.contains(Modifier::DIM))
                .collect();
            assert!(!floors.is_empty());
            assert!(floors.iter().all(|c| c.fg == p.floor));
            // In 256 colors the light still shows, as xterm colors.
            let lit_256 = draw_in(Palette {
                crafted: false,
                ..Palette::new(ColorMode::Ansi256)
            });
            let mut shades: Vec<_> = lit_256
                .content()
                .iter()
                .filter(|c| c.symbol() == "#")
                .map(|c| format!("{:?}", c.fg))
                .collect();
            shades.sort();
            shades.dedup();
            assert!(shades.len() > 1, "walls fade with distance: {shades:?}");
        }
    }
}
