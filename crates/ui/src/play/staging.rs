//! Staging in a session: offered before a first run, or picked on the
//! title; a coach that watches which lesson the player is on and, once they
//! have spent a few turns on one, puts one line about it on the status bar.
//! A death starts staging again at once; its stairs start the run.

use root_cause_core::{Event, Game, ItemKind, Kind, PackageKind, Role, staging};

use super::{Mode, Play};
use crate::keymap::{Binding, key_name};

/// Turns without progress on a lesson before its hint shows.
pub const STALL_TURNS: u32 = 5;

/// What staging is teaching now, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lesson {
    /// Walk the corridor to the first room.
    Walk,
    /// Read the NullPointer's telegraph, step aside, and hit it.
    Fight,
    /// Pick up the Hotfix and use it.
    Package,
    /// Throw the Malware at the sleeping bug.
    Throw,
    /// Take the stairs.
    Stairs,
}

impl Lesson {
    /// Every lesson, in order.
    pub const ALL: [Lesson; 5] = [
        Lesson::Walk,
        Lesson::Fight,
        Lesson::Package,
        Lesson::Throw,
        Lesson::Stairs,
    ];

    const fn index(self) -> usize {
        self as usize
    }

    /// How far along this lesson `game` is, higher being further: a turn
    /// that raises it is a useful one.
    fn progress(self, game: &Game) -> i32 {
        let me = game.player_pos();
        let held = |package| game.inventory().contains(&ItemKind::Package(package));
        match self {
            Lesson::Walk => me.x,
            Lesson::Fight => -game
                .entities()
                .filter(|(_, e)| e.kind == Kind::NullPointer && !e.asleep)
                .map(|(_, e)| e.hp)
                .sum::<i32>(),
            Lesson::Package if held(PackageKind::Hotfix) => 100,
            Lesson::Package => -me.chebyshev(staging::HOTFIX),
            Lesson::Throw if held(PackageKind::Malware) => 100 + me.x.min(staging::SLEEPER.x),
            Lesson::Throw => -me.chebyshev(staging::MALWARE),
            Lesson::Stairs => -me.chebyshev(staging::STAIRS),
        }
    }

    /// The lesson `game` is on: the first one not done yet.
    pub fn of(game: &Game) -> Self {
        let pointers = game
            .entities()
            .filter(|(_, e)| e.kind == Kind::NullPointer)
            .count();
        let holds = |package| {
            let item = ItemKind::Package(package);
            game.inventory().contains(&item) || game.items().any(|(_, i)| i == item)
        };
        if game.player_pos().x < staging::ROOM.x {
            Lesson::Walk
        } else if pointers >= 2 && game.player_pos().x <= staging::HOTFIX.x - 4 {
            Lesson::Fight
        } else if holds(PackageKind::Hotfix) {
            Lesson::Package
        } else if holds(PackageKind::Malware) && pointers > 0 {
            Lesson::Throw
        } else {
            Lesson::Stairs
        }
    }
}

/// Where a session is in staging.
#[derive(Clone, Debug)]
pub struct Coach {
    /// The role staging is played as, and the run after it.
    role: Role,
    /// The seed of the run the stairs start.
    seed: u64,
    /// The lesson now.
    lesson: Lesson,
    /// Turns since the last useful one.
    turns: u32,
    /// The furthest the lesson has got.
    best: i32,
    /// Lessons whose hint has shown: never twice, even after a restart.
    hinted: [bool; Lesson::ALL.len()],
}

impl Coach {
    fn new(role: Role, seed: u64) -> Self {
        Self {
            role,
            seed,
            lesson: Lesson::Walk,
            turns: 0,
            best: i32::MIN,
            hinted: [false; Lesson::ALL.len()],
        }
    }

    /// Counts a turn on the lesson `game` is on now: a useful one starts
    /// the count again.
    fn after_turn(&mut self, game: &Game) {
        let now = Lesson::of(game);
        if now != self.lesson {
            // A hint that showed for the lesson just finished stays spent.
            if self.hinting() {
                self.hinted[self.lesson.index()] = true;
            }
            self.lesson = now;
            self.turns = 0;
            self.best = now.progress(game);
            return;
        }
        let progress = now.progress(game);
        if progress > self.best {
            self.best = progress;
            // Once shown, a hint stays until its lesson is done.
            if !self.hinting() {
                self.turns = 0;
            }
        } else {
            self.turns += 1;
        }
    }

    /// Whether the hint for the lesson now is showing.
    const fn hinting(&self) -> bool {
        self.turns >= STALL_TURNS && !self.hinted[self.lesson.index()]
    }
}

impl Play {
    /// Whether this session is in staging.
    pub const fn in_staging(&self) -> bool {
        self.staging.is_some()
    }

    /// The lesson staging is on, while in staging.
    pub fn staging_lesson(&self) -> Option<Lesson> {
        self.staging.as_ref().map(|c| c.lesson)
    }

    /// Starts staging as `role`: the first time from the run about to
    /// start, whose seed the stairs then start; again after a death.
    pub(super) fn start_staging(&mut self, role: Role) {
        let seed = self.game.seed();
        let mut coach = self
            .staging
            .take()
            .unwrap_or_else(|| Coach::new(role, seed));
        // A hint showing when the player went down has been seen.
        if coach.hinting() {
            coach.hinted[coach.lesson.index()] = true;
        }
        self.game = Game::staging(role);
        self.mode = Mode::Play;
        self.staging = Some(Coach {
            lesson: Lesson::Walk,
            turns: 0,
            best: Lesson::Walk.progress(&self.game),
            ..coach
        });
        self.log.push(
            "Staging: a quiet floor before the incident. The stairs at the far end start the run."
                .into(),
            false,
        );
        self.open_codex_pages();
    }

    /// After an action in staging: the stairs start the run, a death
    /// starts staging again, and only an action that `took_a_turn` counts
    /// toward a hint (bumping a wall takes none).
    pub(super) fn staging_after(&mut self, events: &[Event], took_a_turn: bool) {
        let Some(coach) = &mut self.staging else {
            return;
        };
        let (role, seed) = (coach.role, coach.seed);
        if events.contains(&Event::LeftStaging) {
            self.staging = None;
            // The run the player was about to start, from its own seed.
            self.game = Game::new_run(seed);
            self.effects.reseed(seed);
            self.start_as(role);
            return;
        }
        if self.game.is_over() {
            self.start_staging(role);
            self.log.push(
                "You went down in staging. It starts again: nothing is lost.".into(),
                false,
            );
            return;
        }
        if took_a_turn {
            coach.after_turn(&self.game);
        }
    }

    /// The staging hint to show now: one line, once the player has spent a
    /// few turns on a lesson, and never twice.
    pub fn staging_hint(&self) -> Option<String> {
        let coach = self.staging.as_ref().filter(|c| c.hinting())?;
        let key = |b| {
            self.keymap
                .keys_of(b)
                .first()
                .map_or_else(|| "(unbound)".to_string(), |k| key_name(*k))
        };
        let letter = |package| {
            self.game
                .inventory()
                .iter()
                .position(|i| *i == ItemKind::Package(package))
                .map(super::slot_letter)
        };
        Some(match coach.lesson {
            Lesson::Walk => format!(
                "{} or \u{2192} walks east",
                key(Binding::Move(root_cause_core::Dir::E))
            ),
            Lesson::Fight => {
                let me = self.game.player_pos();
                let next_to_one = self.game.entities().any(|(_, e)| {
                    e.kind == Kind::NullPointer && !e.asleep && e.pos.chebyshev(me) == 1
                });
                if next_to_one {
                    "walk into the bug to hit it".into()
                } else {
                    "step off its mark, then hit".into()
                }
            }
            Lesson::Package => match letter(PackageKind::Hotfix) {
                Some(l) => format!("{} then {l} uses the hotfix", key(Binding::Use)),
                None => format!("{} on the hotfix picks it up", key(Binding::PickUp)),
            },
            Lesson::Throw => match letter(PackageKind::Malware) {
                Some(l) => format!("{}, {l}, Enter throws it", key(Binding::Throw)),
                None => format!("{} on malware picks it up", key(Binding::PickUp)),
            },
            Lesson::Stairs => format!("{} twice to leave", key(Binding::Descend)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Flow, Key};
    use root_cause_core::{Dir, Pos};

    fn screen(play: &Play) -> ratatui::Terminal<ratatui::backend::TestBackend> {
        let palette = crate::Palette::new(crate::ColorMode::TrueColor);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
            .unwrap();
        terminal
    }

    /// The bottom line of a 40x10 screen.
    fn narrow_screen(play: &Play) -> String {
        let palette = crate::Palette::new(crate::ColorMode::TrueColor);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(40, 10)).unwrap();
        terminal
            .draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..40).map(|x| buffer[(x, 9)].symbol()).collect()
    }

    fn press(play: &mut Play, key: Key) {
        assert_eq!(play.key(key, || 99), Flow::Continue);
    }

    /// A first-time player at the offer, as the Frontend.
    fn offered() -> Play {
        let mut play = Play::titled(7);
        press(&mut play, Key::Enter);
        press(&mut play, Key::Enter);
        play
    }

    #[test]
    fn a_first_run_offers_staging_and_one_key_skips_straight_to_depth_1() {
        let mut play = offered();
        assert_eq!(
            play.mode(),
            Mode::OfferStaging {
                role: Role::Frontend
            }
        );
        insta::assert_snapshot!("offer", screen(&play).backend());
        press(&mut play, Key::Esc);
        assert_eq!(play.mode(), Mode::Play);
        assert!(!play.in_staging());
        assert_eq!(play.game().depth(), 1);
        assert_eq!(play.game().seed(), 7, "the run the title set up");
        // s skips too: one key that is never held back over SSH.
        let mut other = offered();
        press(&mut other, Key::Char('s'));
        assert_eq!(other.mode(), Mode::Play);
        assert_eq!(other.game().depth(), 1);
        assert!(play.options().welcomed, "offered once");
        // Next time, picking a role starts the run.
        let mut again = Play::titled(8);
        again.set_options(play.options());
        press(&mut again, Key::Enter);
        press(&mut again, Key::Enter);
        assert_eq!(again.mode(), Mode::Play);
        assert_eq!(again.game().depth(), 1);
    }

    #[test]
    fn staging_is_on_the_title_for_anyone_and_never_offered_for_a_daily() {
        let mut play = Play::titled(7);
        play.options.welcomed = true;
        press(&mut play, Key::Char('t'));
        assert_eq!(play.mode(), Mode::PickRole { selected: 0 });
        press(&mut play, Key::Char('2'));
        assert!(play.in_staging());
        assert!(play.game().is_staging());
        assert_eq!(play.game().role(), Some(Role::Backend));
        // A daily goes straight in, even on a first run.
        let mut daily = Play::titled(7);
        daily.set_now(1_766_390_400);
        press(&mut daily, Key::Char('d'));
        press(&mut daily, Key::Enter);
        assert_eq!(daily.mode(), Mode::Play);
        assert!(!daily.in_staging());
        assert_eq!(daily.game().depth(), 1);
    }

    #[test]
    fn a_death_in_staging_starts_it_again_with_no_death_screen_or_history() {
        let mut play = offered();
        press(&mut play, Key::Enter);
        assert!(play.in_staging());
        // Stand still in the first room until the NullPointer wins.
        for _ in 0..9 {
            press(&mut play, Key::Char('l'));
        }
        let mut fight_hint = false;
        for _ in 0..200 {
            press(&mut play, Key::Char('.'));
            if !fight_hint && play.staging_hint().is_some() {
                fight_hint = true;
                assert_eq!(play.staging_lesson(), Some(Lesson::Fight));
                insta::assert_snapshot!("hint_fight", screen(&play).backend());
            }
            if play.game().player_pos() == Pos::new(1, 4) {
                break;
            }
        }
        assert!(fight_hint, "standing still in a fight brings its hint");
        assert!(play.in_staging(), "still staging");
        assert!(!play.game().is_over(), "no death screen");
        assert_eq!(
            play.game().player_pos(),
            Pos::new(1, 4),
            "back at the start"
        );
        assert!(
            play.log()
                .recent(10)
                .iter()
                .any(|m| m.text.contains("It starts again")),
            "said so"
        );
        assert!(play.take_finished_run(1).is_none());
        assert_eq!(play.history().len(), 0);
    }

    #[test]
    fn a_hint_shows_after_a_few_idle_turns_and_never_twice() {
        let mut play = offered();
        press(&mut play, Key::Enter);
        assert_eq!(play.staging_hint(), None, "not straight away");
        // Walking on is useful: no hint while the player makes headway.
        for _ in 0..STALL_TURNS + 2 {
            press(&mut play, Key::Char('l'));
        }
        assert_eq!(play.staging_hint(), None, "walking is progress");
        for _ in 0..STALL_TURNS + 2 {
            press(&mut play, Key::Char('h'));
        }
        for _ in 0..STALL_TURNS {
            press(&mut play, Key::Char('.'));
        }
        let hint = play.staging_hint().expect("after a few idle turns");
        assert_eq!(hint, "l or \u{2192} walks east");
        insta::assert_snapshot!("hint_walk", screen(&play).backend());
        assert!(narrow_screen(&play).contains(&hint), "fits at 40 columns");
        // Walking on clears it, and a restart does not bring it back.
        press(&mut play, Key::Char('l'));
        for _ in 0..9 {
            press(&mut play, Key::Char('l'));
        }
        assert_ne!(play.staging_lesson(), Some(Lesson::Walk), "walked on");
        let role = play.game().role().unwrap();
        play.start_staging(role);
        for _ in 0..STALL_TURNS + 2 {
            press(&mut play, Key::Char('.'));
        }
        assert_eq!(play.staging_lesson(), Some(Lesson::Walk));
        assert_eq!(play.staging_hint(), None, "never twice");
    }

    /// Bumping a wall takes no turn and brings no hint; a click on the
    /// offer picks nothing; the hint showing at a death has been seen; the
    /// stairs start the run the title set up, from its seed.
    #[test]
    fn staging_keeps_the_run_and_counts_only_real_turns() {
        let mut play = offered();
        let area = ratatui::layout::Rect::new(0, 0, 80, 24);
        let click = crate::Mouse {
            col: 10,
            row: 10,
            kind: crate::MouseKind::Clicked,
        };
        play.mouse(click, area);
        assert!(
            matches!(play.mode(), Mode::OfferStaging { .. }),
            "a click waits"
        );
        press(&mut play, Key::Enter);
        for _ in 0..STALL_TURNS * 3 {
            press(&mut play, Key::Char('k'));
        }
        assert_eq!(play.game().turn(), 0, "the wall took no turn");
        assert_eq!(play.staging_hint(), None, "and brought no hint");
        // A hint showing when the player goes down is spent.
        for _ in 0..STALL_TURNS {
            press(&mut play, Key::Char('.'));
        }
        assert!(play.staging_hint().is_some());
        play.start_staging(Role::Frontend);
        for _ in 0..STALL_TURNS + 2 {
            press(&mut play, Key::Char('.'));
        }
        assert_eq!(play.staging_hint(), None, "seen once already");
        // Staging's game has a seed of its own; the run keeps the title's.
        play.staging_after(&[Event::LeftStaging], true);
        assert!(!play.in_staging());
        assert_eq!((play.game().seed(), play.game().depth()), (7, 1));
        assert_eq!(play.game().role(), Some(Role::Frontend));
    }

    /// The key for the first step of a shortest walk from `from` to `to` on
    /// staging's floor, as a new player would find it with the keys the
    /// offer named: hjkl and the arrows, so never a diagonal.
    fn toward(from: Pos, to: Pos) -> Key {
        let (map, _) = root_cause_core::Map::parse(staging::MAP).unwrap();
        let mut came = std::collections::BTreeMap::new();
        let mut queue = std::collections::VecDeque::from([to]);
        came.insert(to, to);
        while let Some(p) = queue.pop_front() {
            if p == from {
                break;
            }
            for d in Dir::ORTHOGONAL {
                let n = p.step(d);
                if map.contains(n) && map.tile(n).is_walkable() && !came.contains_key(&n) {
                    came.insert(n, p);
                    queue.push_back(n);
                }
            }
        }
        let next = came.get(&from).copied().unwrap_or(to);
        step_key(from, next)
    }

    fn step_key(from: Pos, to: Pos) -> Key {
        let (dx, dy) = ((to.x - from.x).signum(), (to.y - from.y).signum());
        let dir = Dir::ALL
            .into_iter()
            .find(|d| {
                let s = Pos::new(0, 0).step(*d);
                (s.x, s.y) == (dx, dy)
            })
            .unwrap_or(Dir::E);
        Key::Char(match dir {
            Dir::N => 'k',
            Dir::S => 'j',
            Dir::E => 'l',
            Dir::W => 'h',
            Dir::NE => 'u',
            Dir::NW => 'y',
            Dir::SE => 'n',
            Dir::SW => 'b',
        })
    }

    #[test]
    fn a_long_key_name_still_fits_the_hint_on_a_narrow_screen() {
        let mut map = crate::keymap::Keymap::default();
        map.bind(Binding::Descend, Key::Backspace).unwrap();
        let mut play = offered();
        play.set_keymap(map);
        press(&mut play, Key::Enter);
        let coach = play.staging.as_mut().unwrap();
        coach.lesson = Lesson::Stairs;
        coach.turns = STALL_TURNS;
        let hint = play.staging_hint().unwrap();
        assert_eq!(hint, "backspace twice to leave");
        assert!(narrow_screen(&play).contains(&hint), "fits beside health");
        // Too long to sit beside health: health gives way to it.
        let mut map = crate::keymap::Keymap::default();
        map.bind(Binding::PickUp, Key::Backspace).unwrap();
        play.set_keymap(map);
        play.staging.as_mut().unwrap().lesson = Lesson::Package;
        let hint = play.staging_hint().unwrap();
        assert_eq!(hint, "backspace on the hotfix picks it up");
        let narrow = narrow_screen(&play);
        assert!(narrow.contains(&hint), "the whole hint: {narrow:?}");
        assert!(!narrow.contains("HP"), "{narrow:?}");
    }

    /// Feature p6-staging: a new player who presses only the keys the offer
    /// and the hints name gets through staging into depth 1, and each hint
    /// on the way is a snapshot.
    #[test]
    fn a_new_player_pressing_only_hinted_keys_reaches_depth_1() {
        let mut play = offered();
        let offer = format!("{:?}", screen(&play).backend());
        press(&mut play, Key::Enter);
        let mut said = offer.clone();
        let mut pressed: Vec<char> = Vec::new();
        let mut snapped = Vec::new();
        let mut hints: Vec<String> = Vec::new();
        // Keys only once a hint (or the offer) has named them; meanwhile,
        // pace with the move keys the offer named.
        for step in 0..2_000 {
            if !play.in_staging() {
                break;
            }
            if let Some(hint) = play.staging_hint()
                && !said.contains(&hint)
            {
                said.push_str(&hint);
                // The whole hint fits beside HP on the narrowest screen.
                let narrow = narrow_screen(&play);
                assert!(
                    narrow.contains(&hint),
                    "{hint:?} cut at 40 columns:\n{narrow}"
                );
                hints.push(hint.clone());
                let lesson = play.staging_lesson().unwrap();
                snapped.push(lesson);
                insta::assert_snapshot!(
                    format!("hint_{}_{lesson:?}", snapped.len()).to_lowercase(),
                    screen(&play).backend()
                );
            }
            let me = play.game().player_pos();
            let game = play.game();
            let slot = |p| {
                game.inventory()
                    .iter()
                    .position(|i| *i == ItemKind::Package(p))
                    .map(crate::slot_letter)
            };
            let hinting = play.staging_hint().is_some();
            let keys: Vec<Key> = match play.staging_lesson().unwrap() {
                Lesson::Walk => vec![Key::Char('l')],
                Lesson::Fight => {
                    let target = game
                        .entities()
                        .filter(|(_, e)| e.kind == Kind::NullPointer && !e.asleep)
                        .map(|(_, e)| e.pos)
                        .min_by_key(|p| p.chebyshev(me))
                        .unwrap_or(staging::HOTFIX);
                    vec![toward(me, target)]
                }
                Lesson::Package => match slot(PackageKind::Hotfix) {
                    Some(l) if hinting => vec![Key::Char('i'), Key::Char(l)],
                    Some(_) => vec![toward(me, Pos::new(me.x - 1, me.y)), Key::Char('l')],
                    None if me == staging::HOTFIX && hinting => vec![Key::Char('g')],
                    None if me == staging::HOTFIX => vec![Key::Char('j'), Key::Char('k')],
                    None => vec![toward(me, staging::HOTFIX)],
                },
                Lesson::Throw => match slot(PackageKind::Malware) {
                    Some(l) if hinting && me.x >= 35 => {
                        vec![Key::Char('t'), Key::Char(l), Key::Enter]
                    }
                    Some(_) if me.x < 35 => vec![toward(me, Pos::new(36, 3))],
                    Some(_) => vec![Key::Char('h'), Key::Char('l')],
                    None if me == staging::MALWARE && hinting => vec![Key::Char('g')],
                    None if me == staging::MALWARE => vec![Key::Char('k'), Key::Char('j')],
                    None => vec![toward(me, staging::MALWARE)],
                },
                Lesson::Stairs if hinting => vec![Key::Char('>')],
                Lesson::Stairs => vec![toward(me, Pos::new(43, 4))],
            };
            for key in keys {
                if let Key::Char(c) = key {
                    pressed.push(c);
                }
                press(&mut play, key);
                // Walking to the stairs plays out over a few frames.
                for t in 0..40 {
                    play.tick(u64::try_from(step * 1000 + t * 25).unwrap());
                }
            }
        }
        assert!(
            !play.in_staging(),
            "left staging: stuck on {:?} at {:?}, mode {:?}, hint {:?}, inventory {:?}, hp {:?}",
            play.staging_lesson(),
            play.game().player_pos(),
            play.mode(),
            play.staging_hint(),
            play.game().inventory(),
            play.game().player_hp()
        );
        assert_eq!(play.game().depth(), 1);
        assert_eq!(play.game().role(), Some(Role::Frontend));
        assert!(play.options().welcomed);
        for c in pressed {
            let named = "hjkl".contains(c)
                || hints.iter().any(|h| {
                    h.starts_with(&format!("{c} "))
                        || h.starts_with(&format!("{c},"))
                        || h.contains(&format!(" {c} "))
                        || h.contains(&format!(" {c},"))
                });
            assert!(named, "pressed {c:?}, which no hint named");
        }
        assert!(snapped.len() >= 3, "hints showed on the way: {snapped:?}");
    }
}
