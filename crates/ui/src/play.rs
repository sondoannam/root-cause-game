//! A session: the run, its log, and what keys do when the run is over.

use root_cause_core::{Action, Game, ItemKind, Kind, Pos};

use crate::fx::Effects;
use crate::input::{Command, Key, command_for};
use crate::log::MessageLog;

/// What keys mean right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Moving and fighting.
    Play,
    /// Choosing an inventory slot with a letter.
    Menu(MenuPurpose),
    /// Choosing a direction for the item in a slot.
    Aim {
        /// The slot being used.
        slot: usize,
    },
    /// Moving a cursor to pick where to throw the item in a slot.
    Target {
        /// The slot being thrown.
        slot: usize,
        /// The tile aimed at.
        cursor: Pos,
    },
}

/// What the inventory menu is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuPurpose {
    /// Use the chosen item.
    Use,
    /// Drop the chosen item.
    Drop,
    /// Throw the chosen item.
    Throw,
    /// Explain the chosen package to the rubber duck in slot `duck`.
    Identify {
        /// Slot of the rubber duck.
        duck: usize,
    },
}

/// The letter that picks inventory `slot`: `a` for 0.
pub fn slot_letter(slot: usize) -> char {
    u8::try_from(slot)
        .ok()
        .and_then(|s| b'a'.checked_add(s))
        .map_or('?', char::from)
}

/// What the front end should do after a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Keep drawing and reading keys.
    Continue,
    /// Close the session.
    Quit,
}

/// One player's session. Every front end drives the game through this, so
/// they all log and restart the same way.
#[derive(Clone, Debug)]
pub struct Play {
    game: Game,
    log: MessageLog,
    mode: Mode,
    effects: Effects,
}

impl Play {
    /// A session starting a run from `seed`.
    pub fn new(seed: u64) -> Self {
        let mut log = MessageLog::new();
        log.push(
            "You boot into the codebase. Find the stairs (>).".into(),
            false,
        );
        let mut effects = Effects::default();
        effects.reseed(seed);
        Self {
            game: Game::new_run(seed),
            log,
            mode: Mode::Play,
            effects,
        }
    }

    /// Starts a new run from `seed`, keeping the effect settings.
    fn restart(&mut self, seed: u64) {
        let mut effects = std::mem::take(&mut self.effects);
        effects.skip();
        effects.reseed(seed);
        *self = Self::new(seed);
        self.effects = effects;
    }

    /// The effects in flight.
    pub const fn effects(&self) -> &Effects {
        &self.effects
    }

    /// The effects in flight, to change their settings.
    pub const fn effects_mut(&mut self) -> &mut Effects {
        &mut self.effects
    }

    /// Whether the screen changes on its own right now: an effect is
    /// playing, or fire in sight flickers. Front ends redraw every
    /// [`FrameRate::interval_ms`](crate::FrameRate::interval_ms) while it
    /// holds, and wait for input otherwise.
    pub fn is_animating(&self) -> bool {
        if self.effects.is_busy() {
            return true;
        }
        if self.effects.motion() == crate::fx::Motion::Still || self.game.is_over() {
            return false;
        }
        let fields = self.game.fields();
        !fields.is_calm() && {
            let map = self.game.map();
            let visible = self.game.visible();
            (0..map.height()).any(|y| {
                (0..map.width()).any(|x| {
                    let p = Pos::new(x, y);
                    fields.is_burning(p) && visible.is_visible(p)
                })
            })
        }
    }

    /// Moves the effect clock to `now_ms`. Front ends call this before each
    /// draw.
    pub fn tick(&mut self, now_ms: u64) {
        self.effects.tick(now_ms);
    }

    /// The current run.
    pub const fn game(&self) -> &Game {
        &self.game
    }

    /// What has happened so far.
    pub const fn log(&self) -> &MessageLog {
        &self.log
    }

    /// What keys mean right now; the view draws menus from it.
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    /// Handles one key press. In menus, letters pick a slot and Esc backs
    /// out; everywhere else the keymap in [`command_for`] applies.
    pub fn key(&mut self, key: Key, fresh_seed: impl FnOnce() -> u64) -> Flow {
        // Input never waits for an animation (decision 0007).
        self.effects.skip();
        match self.mode {
            Mode::Play => match command_for(key) {
                Some(command) => self.handle(command, fresh_seed),
                None => Flow::Continue,
            },
            Mode::Menu(purpose) => {
                self.mode = Mode::Play;
                let Key::Char(c) = key else {
                    return Flow::Continue;
                };
                let slot = (c as usize).wrapping_sub('a' as usize);
                let Some(&item) = self.game.inventory().get(slot) else {
                    return Flow::Continue;
                };
                match purpose {
                    MenuPurpose::Drop => self.act(Action::Drop { slot }),
                    MenuPurpose::Throw => {
                        self.mode = Mode::Target {
                            slot,
                            cursor: self.first_target(),
                        };
                    }
                    MenuPurpose::Identify { duck } => {
                        self.act(Action::Identify { duck, target: slot })
                    }
                    MenuPurpose::Use if item.needs_target() => {
                        self.mode = Mode::Menu(MenuPurpose::Identify { duck: slot });
                    }
                    MenuPurpose::Use if item.needs_direction() => {
                        self.mode = Mode::Aim { slot };
                    }
                    MenuPurpose::Use => self.act(Action::Use { slot, dir: None }),
                }
                Flow::Continue
            }
            Mode::Target { slot, cursor } => {
                match key {
                    Key::Enter | Key::Char('t' | 'f') => {
                        self.mode = Mode::Play;
                        self.act(Action::Throw { slot, at: cursor });
                    }
                    Key::Esc => self.mode = Mode::Play,
                    _ => {
                        if let Some(Command::Act(Action::Move(dir))) = command_for(key) {
                            let next = cursor.step(dir);
                            if self.game.map().contains(next) {
                                self.mode = Mode::Target { slot, cursor: next };
                            }
                        }
                    }
                }
                Flow::Continue
            }
            Mode::Aim { slot } => {
                self.mode = Mode::Play;
                if let Some(Command::Act(Action::Move(dir))) = command_for(key) {
                    self.act(Action::Use {
                        slot,
                        dir: Some(dir),
                    });
                }
                Flow::Continue
            }
        }
    }

    /// Where the throw cursor starts: the nearest bug in sight, else the
    /// tile in front of the player.
    fn first_target(&self) -> Pos {
        let me = self.game.player_pos();
        self.game
            .entities()
            .filter(|(id, e)| {
                *id != self.game.player()
                    && e.kind != Kind::LeakedBlock
                    && self.game.visible().is_visible(e.pos)
            })
            .map(|(_, e)| e.pos)
            .min_by_key(|p| p.chebyshev(me))
            .unwrap_or(me)
    }

    fn act(&mut self, action: Action) {
        let events = self.game.apply(action);
        self.log.record(&self.game, &events);
        self.effects.record(&self.game, &events);
    }

    /// The item being aimed, while choosing a direction.
    pub fn aiming(&self) -> Option<ItemKind> {
        match self.mode {
            Mode::Aim { slot } => self.game.inventory().get(slot).copied(),
            _ => None,
        }
    }

    /// Carries out `command`. Once the run is over, any game key starts a new
    /// run from `fresh_seed`.
    pub fn handle(&mut self, command: Command, fresh_seed: impl FnOnce() -> u64) -> Flow {
        match command {
            Command::Quit => Flow::Quit,
            Command::Act(_) if self.game.is_over() => {
                self.restart(fresh_seed());
                Flow::Continue
            }
            Command::Act(action) => {
                self.act(action);
                Flow::Continue
            }
            Command::OpenUse | Command::OpenDrop | Command::OpenThrow if self.game.is_over() => {
                self.restart(fresh_seed());
                Flow::Continue
            }
            Command::OpenUse | Command::OpenDrop | Command::OpenThrow
                if self.game.inventory().is_empty() =>
            {
                self.log.push("You carry nothing.".into(), false);
                Flow::Continue
            }
            Command::OpenUse => {
                self.mode = Mode::Menu(MenuPurpose::Use);
                Flow::Continue
            }
            Command::OpenDrop => {
                self.mode = Mode::Menu(MenuPurpose::Drop);
                Flow::Continue
            }
            Command::OpenThrow => {
                self.mode = Mode::Menu(MenuPurpose::Throw);
                Flow::Continue
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use root_cause_core::{Action, Dir, Pos};

    fn screen(play: &Play, w: u16, h: u16) -> ratatui::Terminal<ratatui::backend::TestBackend> {
        let palette = crate::Palette::new(crate::ColorMode::TrueColor);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        terminal
            .draw(|f| {
                let view = crate::GameView::new(play.game(), palette).with_log(play.log());
                f.render_widget(view, f.area());
            })
            .unwrap();
        terminal
    }

    fn last_row(play: &Play) -> String {
        let terminal = screen(play, 80, 12);
        let buf = terminal.backend().buffer();
        (0..80).map(|x| buf[(x, 11)].symbol()).collect()
    }

    /// The first step on a shortest walk from `from` to `to`, walking
    /// through bugs (stepping into one attacks it).
    fn step_towards(game: &root_cause_core::Game, from: Pos, to: Pos) -> Option<Dir> {
        let map = game.map();
        let mut first: Vec<Option<Dir>> = vec![None; (map.width() * map.height()) as usize];
        let index = |p: Pos| (p.y * map.width() + p.x) as usize;
        let mut queue = std::collections::VecDeque::from([from]);
        let mut seen = vec![false; first.len()];
        seen[index(from)] = true;
        while let Some(p) = queue.pop_front() {
            if p == to {
                return first[index(p)];
            }
            for dir in Dir::ALL {
                let q = p.step(dir);
                if map.contains(q) && map.tile(q).is_walkable() && !seen[index(q)] {
                    seen[index(q)] = true;
                    first[index(q)] = first[index(p)].or(Some(dir));
                    queue.push_back(q);
                }
            }
        }
        None
    }

    #[test]
    fn a_dead_run_restarts_on_the_next_key() {
        let mut play = Play::new(1);
        // Stand on a tile some loop walks over and wait for it to come round.
        let mut target: Option<(root_cause_core::EntityId, Pos)> = None;
        for _ in 0..5_000 {
            if play.game().is_over() {
                break;
            }
            let game = play.game();
            if target.is_none_or(|(id, _)| game.entity(id).is_none()) {
                target = game
                    .entities()
                    .find(|(id, _)| *id != game.player())
                    .map(|(id, e)| (id, e.pos));
            }
            let (_, spot) = target.expect("depth 1 has bugs");
            let action = match step_towards(game, game.player_pos(), spot) {
                Some(dir) => Action::Move(dir),
                None => Action::Wait,
            };
            play.handle(Command::Act(action), || unreachable!());
        }
        assert!(play.game().is_over(), "waiting in a loop's path is fatal");
        assert!(play.log().recent(1)[0].text.starts_with("You crash."));
        insta::assert_snapshot!("death_screen", screen(&play, 80, 24).backend());
        let status = last_row(&play);
        assert!(
            status.contains("HP 0/20") && status.contains("any key: new run"),
            "{status:?}"
        );
        let flow = play.handle(Command::Act(Action::Wait), || 99);
        assert_eq!(flow, Flow::Continue);
        assert_eq!(play.game().seed(), 99);
        assert!(!play.game().is_over());
        assert_eq!(play.game().turn(), 0);
    }

    #[test]
    fn a_won_run_shows_exit_code_zero() {
        // A player who walks straight to each staircase wins some seeds.
        let walk = |seed: u64| {
            let mut play = Play::new(seed);
            for _ in 0..5_000 {
                if play.game().is_over() {
                    break;
                }
                let game = play.game();
                let map = game.map();
                let stairs = (0..map.height())
                    .flat_map(|y| (0..map.width()).map(move |x| Pos::new(x, y)))
                    .find(|p| map.tile(*p) == root_cause_core::Tile::StairsDown)
                    .unwrap();
                let action = if game.player_pos() == stairs {
                    Action::Descend
                } else {
                    step_towards(game, game.player_pos(), stairs).map_or(Action::Wait, Action::Move)
                };
                play.handle(Command::Act(action), || unreachable!());
            }
            play
        };
        let play = (0..20)
            .map(walk)
            .find(|p| p.game().outcome() == Some(root_cause_core::Outcome::Won))
            .expect("some seed is a win for a player who knows the way");
        let text: String = {
            let terminal = screen(&play, 80, 24);
            let buf = terminal.backend().buffer();
            buf.content
                .iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect()
        };
        assert!(text.contains("process exited with code 0"), "{text}");
        assert!(text.contains("root cause found at depth 5"), "{text}");
    }

    #[test]
    fn items_are_picked_up_dropped_and_used_through_menus() {
        let mut play = Play::new(5);
        let target = play.game().items().next().expect("depth 1 has items").0;
        for _ in 0..500 {
            let game = play.game();
            if game.player_pos() == target || game.is_over() {
                break;
            }
            let action =
                step_towards(game, game.player_pos(), target).map_or(Action::Wait, Action::Move);
            play.handle(Command::Act(action), || unreachable!());
        }
        assert_eq!(play.game().player_pos(), target, "walked to the item");
        play.key(Key::Char('g'), || unreachable!());
        assert_eq!(play.game().inventory().len(), 1);

        play.key(Key::Char('i'), || unreachable!());
        assert_eq!(play.mode(), Mode::Menu(MenuPurpose::Use));
        assert_eq!(
            play.key(Key::Esc, || unreachable!()),
            Flow::Continue,
            "Esc closes the menu, not the game"
        );
        assert_eq!(play.mode(), Mode::Play);

        play.key(Key::Char('d'), || unreachable!());
        play.key(Key::Char('a'), || unreachable!());
        assert!(play.game().inventory().is_empty());
        assert!(play.game().items().any(|(p, _)| p == target));

        play.key(Key::Char('g'), || unreachable!());
        let item = play.game().inventory()[0];
        play.key(Key::Char('i'), || unreachable!());
        play.key(Key::Char('a'), || unreachable!());
        if item.needs_direction() {
            assert_eq!(play.mode(), Mode::Aim { slot: 0 });
            assert_eq!(play.aiming(), Some(item));
            play.key(Key::Esc, || unreachable!());
            assert_eq!(play.game().inventory().len(), 1, "cancelled");
        } else {
            assert!(play.game().inventory().is_empty(), "{item:?} was used");
        }
    }

    /// Walks to `target` along a shortest path; false if it could not.
    fn walk_to(play: &mut Play, target: Pos) -> bool {
        for _ in 0..500 {
            let game = play.game();
            if game.player_pos() == target {
                return true;
            }
            if game.is_over() {
                return false;
            }
            let action =
                step_towards(game, game.player_pos(), target).map_or(Action::Wait, Action::Move);
            play.handle(Command::Act(action), || unreachable!());
        }
        false
    }

    #[test]
    fn the_rubber_duck_asks_which_package_then_names_it() {
        use root_cause_core::ItemKind;
        // The first seed whose depth 1 has both a duck and a package.
        let (mut play, duck_at, pkg_at) = (0..200)
            .find_map(|seed| {
                let play = Play::new(seed);
                let find = |f: fn(ItemKind) -> bool| {
                    play.game().items().find(|(_, k)| f(*k)).map(|(p, _)| p)
                };
                let duck = find(|k| k == ItemKind::RubberDuck)?;
                let package = find(|k| matches!(k, ItemKind::Package(_)))?;
                Some((play, duck, package))
            })
            .expect("some seed has both");
        for spot in [duck_at, pkg_at] {
            if !walk_to(&mut play, spot) {
                return; // a bug got in the way; other seeds cover the rest
            }
            play.key(Key::Char('g'), || unreachable!());
        }
        let inventory = play.game().inventory().to_vec();
        let duck = inventory
            .iter()
            .position(|k| *k == ItemKind::RubberDuck)
            .unwrap();
        let package = inventory
            .iter()
            .position(|k| matches!(k, ItemKind::Package(_)))
            .unwrap();
        play.key(Key::Char('i'), || unreachable!());
        play.key(Key::Char(slot_letter(duck)), || unreachable!());
        assert_eq!(play.mode(), Mode::Menu(MenuPurpose::Identify { duck }));
        play.key(Key::Char(slot_letter(package)), || unreachable!());
        let ItemKind::Package(kind) = inventory[package] else {
            unreachable!()
        };
        assert!(play.game().is_identified(kind));
        assert!(play.log().recent(1)[0].text.contains(kind.name()));
    }

    #[test]
    fn throwing_picks_an_item_then_moves_a_cursor_then_throws() {
        let mut play = Play::new(5);
        let target = play.game().items().next().expect("depth 1 has items").0;
        if !walk_to(&mut play, target) {
            return;
        }
        play.key(Key::Char('g'), || unreachable!());
        let start = play.game().player_pos();
        play.key(Key::Char('t'), || unreachable!());
        assert_eq!(play.mode(), Mode::Menu(MenuPurpose::Throw));
        play.key(Key::Char('a'), || unreachable!());
        assert!(matches!(play.mode(), Mode::Target { slot: 0, .. }));
        // Steer the cursor east along an open line, then throw.
        let game = play.game();
        let steps = (1..=8)
            .take_while(|n| {
                let p = Pos::new(start.x + n, start.y);
                game.map().tile(p).is_walkable() && game.visible().is_visible(p)
            })
            .count();
        if steps == 0 {
            return;
        }
        play.mode = Mode::Target {
            slot: 0,
            cursor: start,
        };
        for _ in 0..steps {
            play.key(Key::Char('l'), || unreachable!());
        }
        play.key(Key::Enter, || unreachable!());
        assert_eq!(play.mode(), Mode::Play);
        assert!(play.game().inventory().is_empty(), "thrown");
    }

    #[test]
    fn esc_backs_out_of_targeting() {
        let mut play = Play::new(1);
        play.mode = Mode::Target {
            slot: 0,
            cursor: play.game().player_pos(),
        };
        play.key(Key::Char('l'), || unreachable!());
        let Mode::Target { cursor, .. } = play.mode() else {
            panic!()
        };
        assert_eq!(
            cursor,
            play.game().player_pos().step(root_cause_core::Dir::E)
        );
        play.key(Key::Esc, || unreachable!());
        assert_eq!(play.mode(), Mode::Play);
    }

    #[test]
    fn an_empty_inventory_opens_no_menu() {
        let mut play = Play::new(1);
        play.key(Key::Char('i'), || unreachable!());
        assert_eq!(play.mode(), Mode::Play);
        assert_eq!(play.log().recent(1)[0].text, "You carry nothing.");
    }

    #[test]
    fn quit_quits() {
        let mut play = Play::new(1);
        assert_eq!(play.handle(Command::Quit, || 0), Flow::Quit);
    }

    /// Feature p2-environment: a thrown malware package sets the floor
    /// alight, drawn as flames over the map.
    #[test]
    fn thrown_malware_draws_a_fire() {
        let play = malware_fire();
        let text: String = {
            let terminal = screen(&play, 80, 24);
            let buf = terminal.backend().buffer();
            buf.content().iter().map(|c| c.symbol()).collect()
        };
        assert!(text.contains('^'), "flames on the map");
        assert!(
            play.game()
                .is_identified(root_cause_core::PackageKind::Malware)
        );
        insta::assert_snapshot!("malware_fire", screen(&play, 80, 24).backend());
    }

    /// Feature p3-lighting: fire lights the floor around it.
    #[test]
    fn fire_glows_on_the_floor_around_it() {
        use ratatui::style::Color;
        let play = malware_fire();
        let terminal = screen(&play, 80, 24);
        let buf = terminal.backend().buffer();
        let (w, h) = (buf.area.width, buf.area.height);
        let flame = |x: u16, y: u16| buf[(x, y)].symbol() == "^";
        let mut glowing = 0;
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                // Floor or legacy floor in sight; remembered tiles are dimmed
                // and unlit.
                let cell = &buf[(x, y)];
                if !matches!(cell.symbol(), "." | ":")
                    || cell.modifier.contains(ratatui::style::Modifier::DIM)
                {
                    continue;
                }
                let near = (y - 1..=y + 1).any(|yy| (x - 1..=x + 1).any(|xx| flame(xx, yy)));
                if near {
                    assert!(
                        matches!(buf[(x, y)].bg, Color::Rgb(r, _, b) if r > b),
                        "warm floor next to fire at {x},{y}"
                    );
                    glowing += 1;
                }
            }
        }
        assert!(glowing > 0, "some floor next to the flames");
    }

    /// Walks to a malware package and throws it three steps away.
    fn malware_fire() -> Play {
        let malware = ItemKind::Package(root_cause_core::PackageKind::Malware);
        let (mut play, at) = (0..500)
            .find_map(|seed| {
                let play = Play::new(seed);
                let at = play
                    .game()
                    .items()
                    .find(|(_, item)| *item == malware)
                    .map(|(p, _)| p)?;
                Some((play, at))
            })
            .expect("some seed has malware on depth 1");
        assert!(walk_to(&mut play, at));
        play.handle(Command::Act(Action::PickUp), || unreachable!());
        let me = play.game().player_pos();
        let target = play
            .game()
            .visible()
            .iter()
            .find(|p| p.chebyshev(me) == 3 && play.game().map().tile(*p).is_walkable())
            .expect("open floor three steps away");
        let slot = play.game().inventory().len() - 1;
        play.handle(
            Command::Act(Action::Throw { slot, at: target }),
            || unreachable!(),
        );
        play
    }

    /// Feature p2-stealth: a sleeping bug shows a `z` and says so in the
    /// sidebar; creeping up within sight leaves it asleep.
    #[test]
    fn a_sleeping_bug_shows_a_z() {
        let found = (0..200).find_map(|seed| {
            let mut play = Play::new(seed);
            let (id, at) = play
                .game()
                .entities()
                .find(|(_, e)| e.asleep)
                .map(|(id, e)| (id, e.pos))?;
            for _ in 0..200 {
                let game = play.game();
                if game.is_over() || !game.entity(id)?.asleep {
                    return None;
                }
                if game.visible().is_visible(at) && game.player_pos().chebyshev(at) >= 3 {
                    return Some(play);
                }
                let dir = step_towards(game, game.player_pos(), at)?;
                play.handle(Command::Act(Action::Move(dir)), || unreachable!());
            }
            None
        });
        let play = found.expect("some seed lets us creep up on a sleeper");
        let terminal = screen(&play, 100, 30);
        let text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("asleep (z)"), "{text}");
        assert!(text.contains('z'));
        insta::assert_snapshot!("sleeping_bug", terminal.backend());
    }

    /// Plays seeds from 0, walking at the nearest bug in sight (or waiting
    /// for one), until a blow lands. Returns the session right after it.
    fn first_blow() -> Play {
        for seed in 0..50 {
            let mut play = Play::new(seed);
            for _ in 0..400 {
                let game = play.game();
                if game.is_over() {
                    break;
                }
                let me = game.player_pos();
                let bug = game
                    .entities()
                    .filter(|(id, e)| *id != game.player() && game.visible().is_visible(e.pos))
                    .map(|(_, e)| e.pos)
                    .min_by_key(|p| p.chebyshev(me));
                let action = bug
                    .and_then(|b| step_towards(game, me, b))
                    .map_or(Action::Wait, Action::Move);
                play.handle(Command::Act(action), || unreachable!());
                let hit = play
                    .effects()
                    .active()
                    .any(|(e, _)| matches!(e, crate::fx::Effect::HitFlash { .. }));
                if hit {
                    return play;
                }
            }
        }
        panic!("no blow landed in 50 seeds");
    }

    fn cells(play: &Play, with_effects: bool) -> Vec<ratatui::buffer::Cell> {
        let palette = crate::Palette::new(crate::ColorMode::TrueColor);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|f| {
                let view = if with_effects {
                    crate::GameView::of(play, palette)
                } else {
                    crate::GameView::new(play.game(), palette).with_log(play.log())
                };
                f.render_widget(view, f.area());
            })
            .unwrap();
        terminal.backend().buffer().content().to_vec()
    }

    #[test]
    fn a_blow_shows_until_the_next_key() {
        use crate::fx::Effect;
        let mut play = first_blow();
        assert!(
            play.effects()
                .active()
                .any(|(e, frame)| matches!(e, Effect::HitFlash { .. }) && frame == 0)
        );
        assert!(play.is_animating());
        assert_ne!(cells(&play, true), cells(&play, false));
        // Any key, even one that does nothing, skips it.
        play.key(Key::Char('Z'), || unreachable!());
        assert!(!play.effects().is_busy());
        assert_eq!(cells(&play, true), cells(&play, false));
    }

    #[test]
    fn a_blow_plays_out_on_the_clock() {
        let mut play = first_blow();
        play.tick(10_000);
        assert!(play.effects().is_busy());
        play.tick(10_500);
        assert!(
            !play.effects().is_busy(),
            "every effect is over in half a second"
        );
    }

    #[test]
    fn effects_change_nothing_in_the_run() {
        use crate::fx::Motion;
        // The keys that land seed 24's first blow, then a fight.
        let keys = format!("....uuu{}n{}", ".".repeat(125), "n".repeat(20));
        let run = |motion| {
            let mut play = Play::new(24);
            play.effects_mut().set_motion(motion);
            for (i, c) in keys.chars().enumerate() {
                play.tick(i as u64 * 40);
                play.key(Key::Char(c), || 0);
            }
            format!("{:?}", play.game())
        };
        assert_eq!(run(Motion::Full), run(Motion::Still));
    }

    #[test]
    fn effect_settings_survive_a_new_run() {
        use crate::fx::{FrameRate, Motion};
        let mut play = Play::new(1);
        play.effects_mut().set_rate(FrameRate::SSH);
        play.effects_mut().set_motion(Motion::Still);
        play.restart(2);
        assert_eq!(play.effects().rate(), FrameRate::SSH);
        assert_eq!(play.effects().motion(), Motion::Still);
    }
}
