//! A session: the run, its log, and what keys do when the run is over.

use root_cause_core::{Action, Dir, Game, ItemKind, Kind, Pos, Role, Severity, Tile, seed};

use crate::fx::Effects;
use crate::input::{Command, Key, Mouse, MouseKind};
use crate::keymap::{Binding, Keymap, key_name};
use crate::log::MessageLog;
use crate::options::{Options, Setting, Speed};

mod board;
mod playback;
mod share;
pub(crate) mod staging;
pub use board::Seat;
pub use playback::{PlaybackState, SPEEDS_MS};

/// What keys mean right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Moving and fighting.
    Play,
    /// Offering staging before a first run, as the role just picked:
    /// Enter plays it, `s` or Esc skips straight to depth 1.
    OfferStaging {
        /// The role picked.
        role: Role,
    },
    /// Choosing an inventory slot with a letter.
    Menu(MenuPurpose),
    /// Choosing a direction for the item in a slot.
    Aim {
        /// The slot being used.
        slot: usize,
    },
    /// The list of keys, where they can be changed.
    Help {
        /// The binding the cursor is on, an index into
        /// [`Binding::ALL`](crate::Binding::ALL).
        selected: usize,
        /// Whether the next key press becomes its key.
        rebinding: bool,
    },
    /// The options screen.
    Options {
        /// The setting the cursor is on, an index into
        /// [`Setting::ALL`](crate::Setting::ALL).
        selected: usize,
    },
    /// Moving a cursor over the map to read what is there.
    Look {
        /// The tile looked at.
        cursor: Pos,
    },
    /// The title screen and its menu.
    Title {
        /// The menu item the cursor is on, an index into
        /// [`TitleItem::menu`].
        selected: usize,
        /// Whether the menu offers Quit (not in a browser tab).
        quit: bool,
    },
    /// Choosing a role before the run starts.
    PickRole {
        /// The role the cursor is on, an index into [`Role::ALL`].
        selected: usize,
    },
    /// The codex: a page per bug and item, opened once seen.
    Codex {
        /// The page the cursor is on, an index into
        /// [`Page::all`](crate::Page::all).
        selected: usize,
    },
    /// The daily board: a day's ranking, newest day first.
    Board {
        /// The day shown, an index into [`Play::boards`], 0 being today.
        day: usize,
        /// The run the cursor is on, 0 being the best.
        selected: usize,
    },
    /// Typing a name for the daily board; the text is
    /// [`Play::name_entry`].
    EnterName,
    /// The runs finished so far, newest first.
    History {
        /// The run the cursor is on, 0 being the newest.
        selected: usize,
    },
    /// Typing a seed code in the role picker; the text is
    /// [`Play::seed_entry`].
    EnterSeed {
        /// The role the picker's cursor was on, to go back to.
        selected: usize,
    },
    /// Moving a cursor to pick the bug Hot Reload swaps with.
    Swap {
        /// The tile aimed at.
        cursor: Pos,
    },
    /// Asking, once after the first finished run, whether run summaries
    /// may be shared: `y` or `n`, then a run from `next_seed`.
    AskShare {
        /// The seed the next run starts from.
        next_seed: u64,
    },
    /// Moving a cursor to pick where to throw the item in a slot.
    Target {
        /// The slot being thrown.
        slot: usize,
        /// The tile aimed at.
        cursor: Pos,
    },
}

/// An item of the title screen's menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleItem {
    /// Start a run: pick a role, then play.
    NewRun,
    /// Today's daily dungeon, the same for everyone.
    Daily,
    /// The daily board, where the server keeps one.
    Board,
    /// The runs finished so far.
    History,
    /// What each bug and item seen does.
    Codex,
    /// Staging: the floor that teaches the basics, then a run.
    Staging,
    /// The keys, where they can be changed.
    Keys,
    /// The options screen.
    Options,
    /// Leave the game.
    Quit,
}

impl TitleItem {
    /// The menu, with Quit or without it, and with the board where the
    /// front end keeps one.
    pub const fn menu(quit: bool, board: bool) -> &'static [TitleItem] {
        match (quit, board) {
            (true, false) => &[
                Self::NewRun,
                Self::Daily,
                Self::History,
                Self::Codex,
                Self::Staging,
                Self::Keys,
                Self::Options,
                Self::Quit,
            ],
            (false, false) => &[
                Self::NewRun,
                Self::Daily,
                Self::History,
                Self::Codex,
                Self::Staging,
                Self::Keys,
                Self::Options,
            ],
            (true, true) => &[
                Self::NewRun,
                Self::Daily,
                Self::Board,
                Self::History,
                Self::Codex,
                Self::Staging,
                Self::Keys,
                Self::Options,
                Self::Quit,
            ],
            (false, true) => &[
                Self::NewRun,
                Self::Daily,
                Self::Board,
                Self::History,
                Self::Codex,
                Self::Staging,
                Self::Keys,
                Self::Options,
            ],
        }
    }

    /// What the menu calls it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::NewRun => "New run",
            Self::Staging => "Staging",
            Self::Daily => "Daily",
            Self::Board => "Board",
            Self::History => "History",
            Self::Codex => "Codex",
            Self::Keys => "Keys",
            Self::Options => "Options",
            Self::Quit => "Quit",
        }
    }

    /// The key that picks it straight away.
    pub const fn key(self) -> char {
        match self {
            Self::NewRun => 'n',
            Self::Staging => 't',
            Self::Daily => 'd',
            Self::Board => 'b',
            Self::History => 'h',
            Self::Codex => 'c',
            Self::Keys => '?',
            Self::Options => 'o',
            Self::Quit => 'q',
        }
    }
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

/// Where the player is walking on their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    /// Towards the nearest unexplored tile (`x`).
    Explore,
    /// To the stairs already seen (`>` away from them).
    Stairs,
    /// To a tile the player clicked.
    To(Pos),
}

/// A walk in progress, one step per frame.
#[derive(Clone, Debug)]
struct Travel {
    goal: Goal,
    /// When the next step is due, once the clock has ticked.
    next_at: Option<u64>,
}

/// What the player knows before a travel step, to tell what changed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Watch {
    hp: i32,
    items: Vec<Pos>,
}

/// What the player knows after a travel step.
#[derive(Clone, Debug)]
struct Seen {
    watch: Watch,
    bug: Option<Kind>,
    over: bool,
    on_stairs: bool,
    at: Pos,
}

/// Why a walk ended after a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// The run ended.
    Over,
    /// A bug came into sight.
    Bug(Kind),
    /// The player lost hit points; the log already says how.
    Hurt,
    /// An item came into sight.
    Item,
    /// The stairs were reached.
    Arrived,
    /// The clicked tile was reached.
    There,
}

impl Stop {
    fn message(self) -> Option<String> {
        match self {
            Self::Over | Self::Hurt | Self::There => None,
            Self::Bug(kind) => Some(format!("You see a {}.", kind.name())),
            Self::Item => Some("You spot something.".into()),
            Self::Arrived => Some("You reach the stairs.".into()),
        }
    }
}

/// Whether a walk towards `goal` should end, given what the player knew
/// before a step and after it. The first reason that holds wins.
fn why_stop(goal: Goal, before: &Watch, after: &Seen) -> Option<Stop> {
    if after.over {
        Some(Stop::Over)
    } else if let Some(kind) = after.bug {
        Some(Stop::Bug(kind))
    } else if after.watch.hp < before.hp {
        Some(Stop::Hurt)
    } else if after.watch.items.iter().any(|p| !before.items.contains(p)) {
        Some(Stop::Item)
    } else if goal == Goal::Stairs && after.on_stairs {
        Some(Stop::Arrived)
    } else if goal == Goal::To(after.at) {
        Some(Stop::There)
    } else {
        None
    }
}

/// What the front end should do after a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Keep drawing and reading keys.
    Continue,
    /// Close the session.
    Quit,
}

/// How long keys must be quiet at the end of a run before one starts the
/// next: longer than a keyboard's repeat delay, so a key held when the run
/// ended cannot also start a new one. No front end reports repeats (SSH
/// input is bytes), so quiet is the test; the browser also drops repeats.
pub const END_QUIET_MS: u64 = 1_000;

/// When a run ended and when the last key came since.
#[derive(Clone, Copy, Debug)]
struct EndGuard {
    /// The last key's time.
    last: u64,
    /// When the ending's effect is over, on the same clock.
    ends: u64,
}

/// One player's session. Every front end drives the game through this, so
/// they all log and restart the same way.
#[derive(Clone, Debug)]
pub struct Play {
    game: Game,
    log: MessageLog,
    mode: Mode,
    effects: Effects,
    travel: Option<Travel>,
    hover: Option<Pos>,
    /// The front end's clock in milliseconds as of the last key, when it
    /// gives one (see [`Play::set_clock_ms`]).
    clock_ms: Option<u64>,
    /// Set when the run ends: keys held from the last turn wait here.
    end_guard: Option<EndGuard>,
    /// Where the close-up was last drawn: its camera stays put between
    /// frames, and a click is read against it.
    drawn: std::cell::Cell<Option<crate::closeup::Drawn>>,
    /// Whether the player asked for the whole floor in place of the
    /// close-up.
    overview: bool,
    /// Whether the front end found the link too slow for the close-up.
    slow_link: bool,
    keymap: Keymap,
    /// The keys changed since the front end last saved them.
    keymap_changed: bool,
    /// A line for the help screen: what the last rebinding did.
    help_note: Option<String>,
    options: Options,
    /// The options changed since the front end last saved them.
    options_changed: bool,
    /// Whether each new run starts with the role picker.
    picks_role: bool,
    /// Where the help and options screens go back to when they close.
    back: Mode,
    /// The seed code being typed in the role picker.
    seed_entry: String,
    /// What the picker says about the seed: the one set, or why a typed
    /// one was refused.
    seed_note: Option<String>,
    /// A replay being watched.
    playback: Option<playback::Playback>,
    /// Whether the front end has had this run's replay.
    run_kept: bool,
    /// The runs finished so far.
    history: crate::History,
    /// The history changed since the front end last saved it.
    history_changed: bool,
    /// The wall clock as the front end last gave it, in seconds since 1970.
    now_secs: Option<u64>,
    /// The codex pages opened so far.
    codex: crate::Codex,
    /// The codex changed since the front end last saved it.
    codex_changed: bool,
    /// The severity level the next run starts at.
    severity: Severity,
    /// The daily this run is, or is about to be once a role is picked.
    daily: Option<Daily>,
    /// How the daily board knows the player, where there is a board.
    seat: Option<Seat>,
    /// The daily boards, newest day first.
    boards: Vec<crate::DayBoard>,
    /// The board name being typed.
    name_entry: String,
    /// A name typed and read, for the front end to check.
    name_wanted: Option<String>,
    /// Why the name typed was refused.
    name_note: Option<String>,
    /// Staging, while the session is in it.
    staging: Option<staging::Coach>,
    /// Whether the role picker was opened for staging, from the title.
    staging_wanted: bool,
    /// Whether the front end keeps run summaries, so the game asks about
    /// sharing them.
    keeps_summaries: bool,
    /// Whether the front end has had this run's summary.
    summary_kept: bool,
}

/// A run of the daily dungeon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Daily {
    /// The UTC day, in days since 1970.
    pub day: u64,
    /// Whether the day's daily had been started before this run: then it
    /// does not count.
    pub practice: bool,
}

impl Play {
    /// A session starting a run from `seed`.
    pub fn new(seed: u64) -> Self {
        let mut log = MessageLog::new();
        log.push(
            "You boot into the codebase. Find the stairs down.".into(),
            false,
        );
        let mut effects = Effects::default();
        effects.reseed(seed);
        Self {
            game: Game::new_run(seed),
            log,
            mode: Mode::Play,
            effects,
            travel: None,
            hover: None,
            clock_ms: None,
            end_guard: None,
            drawn: std::cell::Cell::new(None),
            overview: false,
            slow_link: false,
            keymap: Keymap::default(),
            keymap_changed: false,
            help_note: None,
            options: Options::default(),
            options_changed: false,
            picks_role: false,
            back: Mode::Play,
            seed_entry: String::new(),
            seed_note: None,
            playback: None,
            run_kept: false,
            history: crate::History::default(),
            history_changed: false,
            now_secs: None,
            daily: None,
            codex: crate::Codex::default(),
            codex_changed: false,
            severity: Severity::Sev4,
            seat: None,
            boards: Vec::new(),
            name_entry: String::new(),
            name_wanted: None,
            name_note: None,
            staging: None,
            staging_wanted: false,
            keeps_summaries: false,
            summary_kept: false,
        }
    }

    /// A session that asks for a role first, then starts a run from
    /// `seed`; every new run asks again, the last role picked first.
    pub fn choosing(seed: u64) -> Self {
        let mut play = Self::new(seed);
        play.picks_role = true;
        play.mode = Mode::PickRole { selected: 0 };
        play
    }

    /// A session that opens on the title screen; New run goes on to the
    /// role picker.
    pub fn titled(seed: u64) -> Self {
        let mut play = Self::choosing(seed);
        play.mode = Mode::Title {
            selected: 0,
            quit: true,
        };
        play
    }

    /// The same session with no Quit on the title screen, for a front end
    /// with nothing to quit to.
    #[must_use]
    pub const fn without_quit(mut self) -> Self {
        if let Mode::Title { selected, .. } = self.mode {
            self.mode = Mode::Title {
                selected,
                quit: false,
            };
        }
        self
    }

    /// Does what the title menu's `item` says.
    fn pick_title(&mut self, item: TitleItem, selected: usize, quit: bool) -> Flow {
        let title = Mode::Title { selected, quit };
        match item {
            TitleItem::NewRun => self.mode = Mode::PickRole { selected: 0 },
            TitleItem::Staging => {
                self.staging_wanted = true;
                self.mode = Mode::PickRole { selected: 0 };
            }
            TitleItem::Daily if self.seat == Some(Seat::Unnamed) => {
                self.back = title;
                self.name_entry.clear();
                self.name_note = None;
                self.mode = Mode::EnterName;
            }
            TitleItem::Daily => self.choose_daily(),
            TitleItem::Board => self.open_board(title),
            TitleItem::History => {
                self.back = title;
                self.mode = Mode::History { selected: 0 };
            }
            TitleItem::Codex => {
                self.back = title;
                self.mode = Mode::Codex { selected: 0 };
            }
            TitleItem::Keys => {
                self.help_note = None;
                self.back = title;
                self.mode = Mode::Help {
                    selected: 0,
                    rebinding: false,
                };
            }
            TitleItem::Options => {
                self.back = title;
                self.mode = Mode::Options { selected: 0 };
            }
            TitleItem::Quit => return Flow::Quit,
        }
        Flow::Continue
    }

    /// A key while typing a seed: characters go in, Backspace takes one
    /// out, Enter sets the seed if it reads, Esc goes back unchanged.
    fn seed_key(&mut self, key: Key, selected: usize) {
        match key {
            Key::Esc => {
                self.seed_note = None;
                self.mode = Mode::PickRole { selected };
            }
            Key::Backspace => {
                self.seed_entry.pop();
                self.seed_note = None;
            }
            Key::Enter => match seed::parse(&self.seed_entry) {
                Ok(value) => {
                    self.set_seed(value);
                    self.seed_note = Some(format!("Seed set: {}.", seed::label(value)));
                    self.mode = Mode::PickRole { selected };
                }
                Err(e) => self.seed_note = Some(format!("{e}.")),
            },
            // Room for a 20-digit number, the longest a seed can be typed.
            Key::Char(c) if !c.is_control() && self.seed_entry.chars().count() < 20 => {
                self.seed_entry.push(c);
                self.seed_note = None;
            }
            _ => {}
        }
    }

    /// A key on the history screen: arrows move, Enter or w watches the
    /// run, s plays its seed again, Esc goes back.
    fn history_key(&mut self, key: Key, selected: usize) {
        let len = self.history.len();
        let command = self.keymap.command(key);
        match key {
            Key::Esc | Key::Char('q' | 'h') => self.close_screen(),
            Key::Up => {
                self.mode = Mode::History {
                    selected: selected.saturating_sub(1),
                }
            }
            Key::Down => {
                self.mode = Mode::History {
                    selected: (selected + 1).min(len.saturating_sub(1)),
                };
            }
            Key::Enter | Key::Char('w') => {
                if let Some(replay) = self.history.nth_newest(selected).and_then(|r| r.replay())
                    && let Err(e) = self.start_playback(replay, false)
                {
                    self.mode = Mode::History { selected };
                    self.note(format!("Can't watch that run: {e}."));
                }
            }
            Key::Char('s') => {
                if let Some(value) = self
                    .history
                    .nth_newest(selected)
                    .and_then(|r| r.seed_value())
                {
                    self.back = Mode::Play;
                    self.set_seed(value);
                    self.seed_note = Some(format!("Seed set: {}.", seed::label(value)));
                    self.mode = Mode::PickRole { selected: 0 };
                }
            }
            _ => match command {
                Some(Command::Act(Action::Move(Dir::N))) => {
                    self.mode = Mode::History {
                        selected: selected.saturating_sub(1),
                    };
                }
                Some(Command::Act(Action::Move(Dir::S))) => {
                    self.mode = Mode::History {
                        selected: (selected + 1).min(len.saturating_sub(1)),
                    };
                }
                _ => {}
            },
        }
    }

    /// The runs finished so far.
    pub const fn history(&self) -> &crate::History {
        &self.history
    }

    /// Uses `history` from now on, as loaded by the front end.
    pub fn set_history(&mut self, history: crate::History) {
        self.history = history;
    }

    /// The history to save, once after each run that ends.
    pub fn take_history_change(&mut self) -> Option<String> {
        std::mem::take(&mut self.history_changed).then(|| self.history.to_text())
    }

    /// The seed being typed in the role picker.
    pub fn seed_entry(&self) -> &str {
        &self.seed_entry
    }

    /// What the role picker says about the seed, if anything.
    pub fn seed_note(&self) -> Option<&str> {
        self.seed_note.as_deref()
    }

    /// One level harder or easier for the next run, among the levels won
    /// open; the daily stays at SEV4.
    fn step_severity(&mut self, harder: bool) {
        if self.daily.is_some() {
            self.seed_note = Some("The daily is always SEV4.".into());
            return;
        }
        let open = self.history.unlocked();
        let levels: Vec<Severity> = Severity::ALL.into_iter().filter(|s| *s <= open).collect();
        let at = levels.iter().position(|s| *s == self.severity).unwrap_or(0);
        let next = if harder {
            (at + 1).min(levels.len() - 1)
        } else {
            at.saturating_sub(1)
        };
        if levels.len() == 1 {
            self.seed_note = Some("Win a run to open SEV3.".into());
        }
        self.severity = levels[next];
    }

    /// The severity level the next run starts at, within those open.
    pub fn severity(&self) -> Severity {
        self.severity.min(self.history.unlocked())
    }

    /// The front end's clock in milliseconds, given before each key. With
    /// it, the end of a run ignores a key held from the last turn: its
    /// repeats skip the ending once at most, and start nothing until keys
    /// have been quiet for [`END_QUIET_MS`] (the phase 8 plan). Without it
    /// every key counts, as in tests.
    pub const fn set_clock_ms(&mut self, ms: u64) {
        self.clock_ms = Some(ms);
    }

    /// The front end's wall clock, in seconds since 1970 (UTC). The daily
    /// dungeon needs the date; the core never reads a clock.
    pub fn set_now(&mut self, secs: u64) {
        self.now_secs = Some(secs);
    }

    /// Today's daily dungeon: its seed, then the role picker. The day's
    /// first attempt counts; the picker says if this one would not.
    fn choose_daily(&mut self) {
        let Some(now) = self.now_secs else {
            self.note("The daily needs today's date, and this game has no clock.".into());
            return;
        };
        let day = now / seed::DAY_SECS;
        self.set_seed(seed::daily(day));
        self.daily = Some(Daily {
            day,
            practice: self.history.daily_started(day),
        });
        self.seed_note = match &self.seat {
            Some(Seat::Guest) => Some("Connect with an SSH key to be on the daily board.".into()),
            Some(Seat::Named(name)) if !self.history.daily_started(day) => {
                Some(format!("This try counts on the board as {name}."))
            }
            _ => None,
        };
        self.mode = Mode::PickRole { selected: 0 };
    }

    /// The daily this run is, if it is one.
    pub const fn daily(&self) -> Option<Daily> {
        self.daily
    }

    /// Makes the run about to start come from `value`; only before a role
    /// is picked, when nothing has happened in it yet. It is no longer the
    /// daily, if it was.
    fn set_seed(&mut self, value: u64) {
        self.daily = None;
        self.game = Game::new_run(value);
        self.effects.reseed(value);
    }

    /// Closes the help or options screen, back to where it opened from.
    fn close_screen(&mut self) {
        self.mode = std::mem::replace(&mut self.back, Mode::Play);
    }

    /// Starts the run as `role`, from the same seed.
    fn start_as(&mut self, role: Role) {
        let seed = self.game.seed();
        // The daily is the same game for everyone: always SEV4.
        let severity = if self.daily.is_some() {
            Severity::Sev4
        } else {
            self.severity.min(self.history.unlocked())
        };
        self.game = Game::new_run_as_at(seed, role, severity);
        self.mode = Mode::Play;
        if !self.options.welcomed {
            self.options.welcomed = true;
            self.options_changed = true;
        }
        self.log.push(
            format!(
                "You are {}: {}. {} ({}): {}.",
                role.name(),
                role.kit(),
                role.skill(),
                self.keymap
                    .keys_of(Binding::Skill)
                    .first()
                    .map_or_else(|| "unbound".into(), |k| key_name(*k)),
                role.skill_description()
            ),
            false,
        );
        self.open_codex_pages();
        // A daily counts once a role is picked: started is started.
        if let Some(daily) = &mut self.daily {
            daily.practice = self.history.daily_started(daily.day);
            self.history.mark_daily(daily.day);
            self.history_changed = true;
            if daily.practice {
                self.log.push(
                    "You have played today's daily already: this run is practice.".into(),
                    false,
                );
            }
        }
    }

    /// Starts a new run from `seed`, keeping the effect settings and keys.
    fn restart(&mut self, seed: u64) {
        let mut effects = std::mem::take(&mut self.effects);
        effects.skip();
        effects.reseed(seed);
        let keymap = std::mem::take(&mut self.keymap);
        let (keys_changed, options, options_changed) =
            (self.keymap_changed, self.options, self.options_changed);
        let (picks_role, last) = (self.picks_role, self.game.role());
        let keeps_summaries = self.keeps_summaries;
        let history = std::mem::take(&mut self.history);
        let codex = std::mem::take(&mut self.codex);
        let (seat, boards) = (self.seat.take(), std::mem::take(&mut self.boards));
        let (history_changed, now_secs, codex_changed, severity) = (
            self.history_changed,
            self.now_secs,
            self.codex_changed,
            self.severity,
        );
        *self = Self::new(seed);
        self.history = history;
        self.history_changed = history_changed;
        self.now_secs = now_secs;
        self.codex = codex;
        self.codex_changed = codex_changed;
        self.severity = severity;
        self.seat = seat;
        self.boards = boards;
        self.effects = effects;
        self.keymap = keymap;
        self.keymap_changed = keys_changed;
        self.options = options;
        self.options_changed = options_changed;
        self.keeps_summaries = keeps_summaries;
        if picks_role {
            self.picks_role = true;
            let selected = last
                .and_then(|r| Role::ALL.iter().position(|x| *x == r))
                .unwrap_or(0);
            self.mode = Mode::PickRole { selected };
        }
    }

    /// The player's options.
    pub const fn options(&self) -> Options {
        self.options
    }

    /// Uses `options` from now on, as loaded by the front end.
    pub fn set_options(&mut self, options: Options) {
        self.options = options;
        self.effects.set_motion(options.motion);
        self.effects.set_speed(options.speed);
    }

    /// The options file to save, once after each change on the options
    /// screen.
    pub fn take_options_change(&mut self) -> Option<String> {
        std::mem::take(&mut self.options_changed).then(|| self.options.to_text())
    }

    /// Which keys do what.
    pub const fn keymap(&self) -> &Keymap {
        &self.keymap
    }

    /// Uses `keymap` from now on, as loaded by the front end.
    pub fn set_keymap(&mut self, keymap: Keymap) {
        self.keymap = keymap;
    }

    /// The keys file to save, once after each change on the help screen.
    pub fn take_keymap_change(&mut self) -> Option<String> {
        std::mem::take(&mut self.keymap_changed).then(|| self.keymap.to_text())
    }

    /// What the last change on the help screen did.
    pub fn help_note(&self) -> Option<&str> {
        self.help_note.as_deref()
    }

    /// Adds a line to the message log, for a front end's own news (say, a
    /// keys file it could not read).
    pub fn note(&mut self, text: String) {
        self.log.push(text, false);
    }

    /// The effects in flight.
    pub const fn effects(&self) -> &Effects {
        &self.effects
    }

    /// The effects in flight, to change their settings.
    /// Whether the player asked for the whole floor in place of the
    /// close-up.
    pub const fn overview(&self) -> bool {
        self.overview
    }

    /// Test support: the game, to set up a scene by hand.
    #[cfg(feature = "testing")]
    pub const fn game_mut(&mut self) -> &mut Game {
        &mut self.game
    }

    /// Switches to the whole floor for a link too slow for the close-up,
    /// once: says so in the log, and `z` still brings the close-up back.
    /// Returns whether it switched.
    pub fn prefer_overview(&mut self) -> bool {
        if self.overview || self.slow_link {
            return false;
        }
        self.slow_link = true;
        self.overview = true;
        let key = self
            .keymap
            .keys_of(crate::keymap::Binding::Overview)
            .first()
            .map_or_else(|| "?".to_string(), |k| crate::keymap::key_name(*k));
        self.note(format!(
            "The link is slow, so the map shows the whole floor ({key} for the close-up)."
        ));
        true
    }

    /// Where the close-up was last drawn, for the view to keep its camera.
    pub(crate) const fn drawn(&self) -> &std::cell::Cell<Option<crate::closeup::Drawn>> {
        &self.drawn
    }

    pub const fn effects_mut(&mut self) -> &mut Effects {
        &mut self.effects
    }

    /// Whether the screen changes on its own right now: an effect is
    /// playing, or fire in sight flickers. Front ends redraw every
    /// [`FrameRate::interval_ms`](crate::FrameRate::interval_ms) while it
    /// holds, and wait for input otherwise.
    pub fn is_animating(&self) -> bool {
        if self.effects.is_busy() || self.travel.is_some() || self.playback_running() {
            return true;
        }
        if self.effects.motion() == crate::fx::Motion::Still || self.game.is_over() {
            return false;
        }
        // The title's log scrolls; the Root Cause's floor moves, and
        // water in sight shimmers (in the crafted look; the view checks).
        if matches!(self.mode, Mode::Title { .. }) {
            return true;
        }
        // The role picker's portrait and skill preview move (p8-roles).
        if matches!(self.mode, Mode::PickRole { .. })
            && self.options.look == crate::options::Look::Crafted
        {
            return true;
        }
        // The Root Cause in sight glitches in the letters look; in pixels its
        // roots beat across the floor, in or out of sight.
        let boss_seen = self.game.boss().is_some_and(|(id, _)| self.game.shows(id));
        match self.options.look {
            crate::options::Look::Crafted if self.game.boss().is_some() => return true,
            crate::options::Look::Letters if boss_seen => return true,
            _ => {}
        }
        let fields = self.game.fields();
        !fields.is_calm() && {
            let map = self.game.map();
            let visible = self.game.visible();
            (0..map.height()).any(|y| {
                (0..map.width()).any(|x| {
                    let p = Pos::new(x, y);
                    visible.is_visible(p)
                        && (fields.is_burning(p)
                            || (self.options.look != crate::options::Look::Plain
                                && fields.is_flooded(p)))
                })
            })
        }
    }

    /// Moves the effect clock to `now_ms`. Front ends call this before each
    /// draw.
    pub fn tick(&mut self, now_ms: u64) {
        self.effects.tick(now_ms);
        self.playback_tick(now_ms);
        // A step a frame; slow walks every other frame, fast two a frame.
        let frame = self.effects.rate().interval_ms();
        let (interval, steps) = match self.options.speed {
            Speed::Slow => (frame * 2, 1),
            Speed::Normal => (frame, 1),
            Speed::Fast => (frame, 2),
        };
        let Some(travel) = &mut self.travel else {
            return;
        };
        match travel.next_at {
            None => travel.next_at = Some(now_ms.saturating_add(interval)),
            Some(at) if now_ms >= at => {
                travel.next_at = Some(now_ms.saturating_add(interval));
                for _ in 0..steps {
                    self.travel_step();
                }
            }
            Some(_) => {}
        }
    }

    /// A key on the options screen: up and down choose a setting, left,
    /// right or Enter change it, Esc or the options key closes.
    fn options_key(&mut self, key: Key, selected: usize) {
        let last = Setting::ALL.len() - 1;
        let setting = Setting::ALL[selected.min(last)];
        let command = self.keymap.command(key);
        let change = |play: &mut Self, back| {
            let mut options = play.options;
            options.cycle(setting, back);
            play.set_options(options);
            play.options_changed = true;
        };
        let selected =
            match (key, command) {
                (Key::Esc, _) | (_, Some(Command::Options)) => {
                    self.close_screen();
                    return;
                }
                (Key::Up, _) | (_, Some(Command::Act(Action::Move(Dir::N)))) => {
                    selected.checked_sub(1).unwrap_or(last)
                }
                (Key::Down, _) | (_, Some(Command::Act(Action::Move(Dir::S)))) => {
                    if selected >= last { 0 } else { selected + 1 }
                }
                (Key::Left, _) | (_, Some(Command::Act(Action::Move(Dir::W)))) => {
                    change(self, true);
                    selected
                }
                (Key::Right | Key::Enter, _) | (_, Some(Command::Act(Action::Move(Dir::E)))) => {
                    change(self, false);
                    selected
                }
                _ => selected,
            };
        self.mode = Mode::Options { selected };
    }

    /// A key on the help screen: arrows (or the move keys) choose a binding,
    /// Enter asks for its new key, Esc or the help key closes.
    fn help_key(&mut self, key: Key, selected: usize, rebinding: bool) {
        let last = Binding::ALL.len() - 1;
        let binding = Binding::ALL[selected.min(last)];
        if rebinding {
            self.mode = Mode::Help {
                selected,
                rebinding: false,
            };
            self.help_note = Some(match key {
                Key::Esc => "Unchanged.".into(),
                key => match self.keymap.bind(binding, key) {
                    Ok(()) => {
                        self.keymap_changed = true;
                        format!("{} is now {}.", binding.name(), key_name(key))
                    }
                    Err(why) => why,
                },
            });
            return;
        }
        let command = self.keymap.command(key);
        let selected =
            match (key, command) {
                (Key::Esc, _) | (_, Some(Command::Help)) => {
                    self.close_screen();
                    return;
                }
                (Key::Enter, _) => {
                    self.mode = Mode::Help {
                        selected,
                        rebinding: true,
                    };
                    self.help_note = Some(format!(
                        "Press the new key for {} (Esc keeps the old one).",
                        binding.name()
                    ));
                    return;
                }
                (Key::Up, _) | (_, Some(Command::Act(Action::Move(Dir::N)))) => {
                    selected.checked_sub(1).unwrap_or(last)
                }
                (Key::Down, _) | (_, Some(Command::Act(Action::Move(Dir::S)))) => {
                    if selected >= last { 0 } else { selected + 1 }
                }
                _ => selected,
            };
        self.mode = Mode::Help {
            selected,
            rebinding: false,
        };
    }

    /// The tile the mouse is over, if it is over the map.
    pub const fn hover(&self) -> Option<Pos> {
        self.hover
    }

    /// Handles a mouse event on a screen of `area`, where the game is drawn
    /// with [`GameView`](crate::GameView). Moving over the map says what is
    /// under the pointer; a click walks there, or hits a bug next to the
    /// player, and stops a walk or closes the look cursor.
    pub fn mouse(&mut self, mouse: Mouse, area: ratatui::layout::Rect) -> Flow {
        // A replay is watched, not played.
        if self.playback.is_some() {
            return Flow::Continue;
        }
        if let Mode::Title { quit, .. } = self.mode {
            let board = self.seat.is_some();
            let item = crate::view::title_item_at(area, mouse.col, mouse.row, quit, board);
            let menu = TitleItem::menu(quit, board);
            match (mouse.kind, item) {
                (MouseKind::Moved, Some(at)) => self.mode = Mode::Title { selected: at, quit },
                (MouseKind::Clicked, Some(at)) => {
                    return self.pick_title(menu[at], at, quit);
                }
                _ => {}
            }
            return Flow::Continue;
        }
        let tile = match self.drawn.get() {
            // On the close-up, the tile drawn under the pointer.
            Some(d) if d.depth == self.game.depth() && d.area == crate::view::map_area(area) => d
                .tile_at(mouse.col, mouse.row)
                .filter(|p| self.game.map().contains(*p) && !self.game.is_over()),
            _ => crate::view::tile_at(&self.game, area, mouse.col, mouse.row),
        };
        match mouse.kind {
            MouseKind::Moved => {
                self.hover = tile.filter(|p| self.game.explored().is_visible(*p));
            }
            MouseKind::Clicked => {
                self.effects.skip();
                if self.travel.take().is_some() {
                    self.log.push("You stop.".into(), false);
                    return Flow::Continue;
                }
                // The picker, the staging offer and the sharing question
                // wait for a key: a click would start a run without the
                // role picked, or skip the question.
                if matches!(
                    self.mode,
                    Mode::PickRole { .. }
                        | Mode::EnterSeed { .. }
                        | Mode::OfferStaging { .. }
                        | Mode::AskShare { .. }
                ) {
                    return Flow::Continue;
                }
                if self.mode != Mode::Play {
                    self.mode = Mode::Play;
                    return Flow::Continue;
                }
                let Some(at) = tile else {
                    return Flow::Continue;
                };
                let me = self.game.player_pos();
                if at.chebyshev(me) == 1 {
                    // Next to the player: a step, or a blow if a bug is there.
                    if let Some(dir) = Dir::ALL.iter().copied().find(|d| me.step(*d) == at) {
                        self.act(Action::Move(dir));
                    }
                } else if at != me && self.game.step_to(at).is_some() {
                    self.start_travel(Goal::To(at));
                }
            }
        }
        Flow::Continue
    }

    /// Where the player is walking on their own, if anywhere.
    pub fn travelling(&self) -> Option<Goal> {
        self.travel.as_ref().map(|t| t.goal)
    }

    /// Starts walking towards `goal`: the first step now, the rest one per
    /// frame on [`Play::tick`], or all at once when effects are still.
    fn start_travel(&mut self, goal: Goal) {
        if let Some(kind) = self.bug_in_sight() {
            self.log
                .push(format!("Not with a {} in sight.", kind.name()), false);
            return;
        }
        self.travel = Some(Travel {
            goal,
            next_at: None,
        });
        self.travel_step();
        if self.effects.motion() == crate::fx::Motion::Still {
            while self.travel.is_some() {
                self.travel_step();
            }
        }
    }

    /// A bug the player can see, other than a leaked block.
    fn bug_in_sight(&self) -> Option<Kind> {
        let game = &self.game;
        game.entities()
            .find(|(id, e)| {
                *id != game.player()
                    && e.kind != Kind::LeakedBlock
                    && e.is_present()
                    && game.shows(*id)
            })
            .map(|(_, e)| e.kind)
    }

    fn watch(&self) -> Watch {
        let visible = self.game.visible();
        Watch {
            hp: self.game.player_hp().0,
            items: self
                .game
                .items()
                .filter(|(p, _)| visible.is_visible(*p))
                .map(|(p, _)| p)
                .collect(),
        }
    }

    /// Takes one step of the walk, and ends it when something needs the
    /// player: a bug in sight, a new item in sight, a hit, the goal reached.
    fn travel_step(&mut self) {
        let Some(goal) = self.travelling() else {
            return;
        };
        let step = match goal {
            Goal::Explore => self.game.explore_step(),
            Goal::Stairs => self.game.stairs_step(),
            Goal::To(at) => self.game.step_to(at),
        };
        let Some(dir) = step else {
            self.travel = None;
            let on_stairs = self.game.map().tile(self.game.player_pos()) == Tile::StairsDown;
            let text = match goal {
                Goal::Stairs if on_stairs => "You reach the stairs.",
                Goal::Stairs => "Something is in the way to the stairs.",
                Goal::Explore if self.game.stairs_step().is_some() || on_stairs => {
                    "Nothing left to explore here. Press > to walk to the stairs."
                }
                Goal::Explore => "Nothing left to explore that you can reach.",
                Goal::To(at) if at == self.game.player_pos() => return,
                Goal::To(_) => "Something is in the way.",
            };
            self.log.push(text.into(), false);
            return;
        };
        let before = self.watch();
        self.act(Action::Move(dir));
        let after = Seen {
            watch: self.watch(),
            bug: self.bug_in_sight(),
            over: self.game.is_over(),
            on_stairs: self.game.map().tile(self.game.player_pos()) == Tile::StairsDown,
            at: self.game.player_pos(),
        };
        if let Some(stop) = why_stop(goal, &before, &after) {
            self.travel = None;
            if let Some(text) = stop.message() {
                self.log.push(text, false);
            }
        }
    }

    /// Takes the stairs down until `depth`, as [`Game::skip_to`] does. For
    /// tools such as the gallery; a run never calls it.
    pub fn skip_to(&mut self, depth: u32) {
        self.game.skip_to(depth);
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

    /// Whether a key at the end of a run only finishes the ending or is a
    /// repeat of the key held when the run ended: see
    /// [`Play::set_clock_ms`].
    fn holds_end_key(&mut self) -> bool {
        let Some(now) = self.clock_ms else {
            return false;
        };
        if !self.game.is_over() || self.mode != Mode::Play || self.playback.is_some() {
            self.end_guard = None;
            return false;
        }
        let Some(guard) = self.end_guard.as_mut() else {
            return false;
        };
        let playing = now < guard.ends;
        let quiet = now.saturating_sub(guard.last) >= END_QUIET_MS;
        guard.last = now;
        guard.ends = guard.ends.min(now);
        if playing || !quiet {
            self.effects.skip();
            return true;
        }
        self.end_guard = None;
        false
    }

    /// Handles one key press. In menus, letters pick a slot and Esc backs
    /// out; everywhere else the [`Keymap`] applies.
    pub fn key(&mut self, key: Key, fresh_seed: impl FnOnce() -> u64) -> Flow {
        if self.holds_end_key() {
            return Flow::Continue;
        }
        // Input never waits for an animation (decision 0007).
        self.effects.skip();
        if self.playback.is_some() {
            return self.playback_key(key, fresh_seed);
        }
        // A key stops a walk, and does nothing else.
        if self.travel.take().is_some() {
            self.log.push("You stop.".into(), false);
            return Flow::Continue;
        }
        match self.mode {
            // At the end of a run, r watches it again.
            Mode::Play if self.game.is_over() && key == Key::Char('r') => {
                self.watch_this_run();
                Flow::Continue
            }
            Mode::Play => match self.keymap.command(key) {
                Some(command) => self.handle(command, fresh_seed),
                None => Flow::Continue,
            },
            Mode::AskShare { next_seed } => self.share_key(key, next_seed),
            Mode::OfferStaging { role } => {
                match key {
                    Key::Enter => self.start_staging(role),
                    Key::Esc | Key::Char('s') => self.start_as(role),
                    _ => {}
                }
                Flow::Continue
            }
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
            Mode::Options { selected } => {
                self.options_key(key, selected);
                Flow::Continue
            }
            Mode::Help {
                selected,
                rebinding,
            } => {
                self.help_key(key, selected, rebinding);
                Flow::Continue
            }
            Mode::Look { cursor } => {
                match key {
                    Key::Esc | Key::Enter | Key::Char(';' | 'q') => self.mode = Mode::Play,
                    _ => {
                        if let Some(Command::Act(Action::Move(dir))) = self.keymap.command(key) {
                            let next = cursor.step(dir);
                            if self.game.map().contains(next) {
                                self.mode = Mode::Look { cursor: next };
                            }
                        }
                    }
                }
                Flow::Continue
            }
            Mode::Title { selected, quit } => {
                let menu = TitleItem::menu(quit, self.seat.is_some());
                let picked = match key {
                    Key::Enter => menu.get(selected).copied(),
                    Key::Char(c) => menu.iter().copied().find(|i| i.key() == c),
                    _ => None,
                };
                if let Some(item) = picked {
                    let at = menu.iter().position(|i| *i == item).unwrap_or(0);
                    return self.pick_title(item, at, quit);
                }
                let step = match (key, self.keymap.command(key)) {
                    (Key::Up, _) | (_, Some(Command::Act(Action::Move(Dir::N)))) => menu.len() - 1,
                    (Key::Down, _) | (_, Some(Command::Act(Action::Move(Dir::S)))) => 1,
                    _ => 0,
                };
                self.mode = Mode::Title {
                    selected: (selected + step) % menu.len(),
                    quit,
                };
                Flow::Continue
            }
            Mode::PickRole { selected } => {
                let picked = match key {
                    Key::Enter => Some(selected),
                    Key::Char(c @ '1'..='4') => Some(c as usize - '1' as usize),
                    _ => None,
                };
                if let Some(role) = picked.and_then(|i| Role::ALL.get(i)) {
                    self.choose_role(*role);
                    return Flow::Continue;
                }
                if key == Key::Char('h') {
                    self.back = Mode::PickRole { selected };
                    self.mode = Mode::History { selected: 0 };
                    return Flow::Continue;
                }
                if key == Key::Char('c') {
                    self.back = Mode::PickRole { selected };
                    self.mode = Mode::Codex { selected: 0 };
                    return Flow::Continue;
                }
                if key == Key::Char('s') {
                    self.seed_entry.clear();
                    self.seed_note = None;
                    self.mode = Mode::EnterSeed { selected };
                    return Flow::Continue;
                }
                let step = match (key, self.keymap.command(key)) {
                    (Key::Left, _) | (_, Some(Command::Act(Action::Move(Dir::W)))) => Some(false),
                    (Key::Right, _) | (_, Some(Command::Act(Action::Move(Dir::E)))) => Some(true),
                    _ => None,
                };
                if let Some(harder) = step {
                    self.step_severity(harder);
                    return Flow::Continue;
                }
                match self.keymap.command(key) {
                    Some(Command::Quit) => return Flow::Quit,
                    Some(Command::Act(Action::Move(Dir::N))) => {
                        self.mode = Mode::PickRole {
                            selected: (selected + Role::ALL.len() - 1) % Role::ALL.len(),
                        };
                    }
                    Some(Command::Act(Action::Move(Dir::S))) => {
                        self.mode = Mode::PickRole {
                            selected: (selected + 1) % Role::ALL.len(),
                        };
                    }
                    _ => {}
                }
                Flow::Continue
            }
            Mode::EnterSeed { selected } => {
                self.seed_key(key, selected);
                Flow::Continue
            }
            Mode::History { selected } => {
                self.history_key(key, selected);
                Flow::Continue
            }
            Mode::Board { day, selected } => {
                self.board_key(key, day, selected);
                Flow::Continue
            }
            Mode::EnterName => {
                self.name_key(key);
                Flow::Continue
            }
            Mode::Codex { selected } => {
                let last = crate::Page::all().len() - 1;
                let command = self.keymap.command(key);
                match (key, command) {
                    (Key::Esc | Key::Char('q' | 'c'), _) => self.close_screen(),
                    (Key::Up, _) | (_, Some(Command::Act(Action::Move(Dir::N)))) => {
                        self.mode = Mode::Codex {
                            selected: selected.saturating_sub(1),
                        };
                    }
                    (Key::Down, _) | (_, Some(Command::Act(Action::Move(Dir::S)))) => {
                        self.mode = Mode::Codex {
                            selected: (selected + 1).min(last),
                        };
                    }
                    _ => {}
                }
                Flow::Continue
            }
            Mode::Swap { cursor } => {
                // The skill's own key confirms too, whatever it is bound to.
                let command = self.keymap.command(key);
                match key {
                    Key::Esc => self.mode = Mode::Play,
                    _ if key == Key::Enter || command == Some(Command::Skill) => {
                        self.mode = Mode::Play;
                        self.act(Action::Skill { at: Some(cursor) });
                    }
                    _ => {
                        if let Some(Command::Act(Action::Move(dir))) = command {
                            let next = cursor.step(dir);
                            if self.game.map().contains(next) {
                                self.mode = Mode::Swap { cursor: next };
                            }
                        }
                    }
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
                        if let Some(Command::Act(Action::Move(dir))) = self.keymap.command(key) {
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
                if let Some(Command::Act(Action::Move(dir))) = self.keymap.command(key) {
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
                *id != self.game.player() && e.kind != Kind::LeakedBlock && self.game.shows(*id)
            })
            .map(|(_, e)| e.pos)
            .min_by_key(|p| p.chebyshev(me))
            .unwrap_or(me)
    }

    fn act(&mut self, action: Action) {
        let turn = self.game.turn();
        let was_over = self.game.is_over();
        self.effects.note_hp(self.game.player_hp().0);
        let events = self.game.apply(action);
        self.log.record(&self.game, &events);
        self.effects.record(&self.game, &events);
        if !was_over
            && self.game.is_over()
            && let Some(now) = self.clock_ms
        {
            let ends = self
                .effects
                .ending()
                .map_or(now, |e| now + self.effects.lasts_ms(e));
            self.end_guard = Some(EndGuard { last: now, ends });
        }
        self.open_codex_pages();
        if self.staging.is_some() {
            let took_a_turn = self.game.turn() != turn;
            self.staging_after(&events, took_a_turn);
        }
    }

    /// Whether this looks like the player's first time: never welcomed, and
    /// no run in the history (a player from before the greeting, or over
    /// SSH with their runs kept, is not new).
    pub fn first_time(&self) -> bool {
        !self.options.welcomed && self.history.is_empty()
    }

    /// Starts what picking `role` leads to: staging if the title asked for
    /// it, the offer of staging before a first run, or the run.
    fn choose_role(&mut self, role: Role) {
        if std::mem::take(&mut self.staging_wanted) {
            self.start_staging(role);
        } else if self.first_time() && self.daily.is_none() {
            self.mode = Mode::OfferStaging { role };
        } else {
            self.start_as(role);
        }
    }

    /// Opens the codex pages for what the player sees now, and says so in
    /// the log the first time.
    fn open_codex_pages(&mut self) {
        let before = self.codex.open_count();
        if self.codex.see(&self.game) {
            self.codex_changed = true;
            if before == 0 {
                self.log.push(
                    "A codex page opened: c reads what each bug and item does.".into(),
                    false,
                );
            }
        }
    }

    /// The codex pages opened so far.
    pub const fn codex(&self) -> &crate::Codex {
        &self.codex
    }

    /// Uses `codex` from now on, as loaded by the front end.
    pub fn set_codex(&mut self, codex: crate::Codex) {
        self.codex = codex;
    }

    /// The codex to save, once after pages open.
    pub fn take_codex_change(&mut self) -> Option<String> {
        std::mem::take(&mut self.codex_changed).then(|| self.codex.to_text())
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
                self.next_run(fresh_seed());
                Flow::Continue
            }
            // `>` away from the stairs walks to them, once they are known.
            Command::Act(Action::Descend)
                if self.game.map().tile(self.game.player_pos()) != Tile::StairsDown
                    && self.game.stairs_step().is_some() =>
            {
                self.start_travel(Goal::Stairs);
                Flow::Continue
            }
            Command::Act(action) => {
                self.act(action);
                Flow::Continue
            }
            Command::Options => {
                self.mode = Mode::Options { selected: 0 };
                Flow::Continue
            }
            Command::Overview => {
                self.overview = !self.overview;
                Flow::Continue
            }
            Command::Codex => {
                self.back = Mode::Play;
                self.mode = Mode::Codex { selected: 0 };
                Flow::Continue
            }
            Command::Help => {
                self.help_note = None;
                self.mode = Mode::Help {
                    selected: 0,
                    rebinding: false,
                };
                Flow::Continue
            }
            Command::Look if self.game.is_over() => {
                self.next_run(fresh_seed());
                Flow::Continue
            }
            Command::Look => {
                self.mode = Mode::Look {
                    cursor: self.game.player_pos(),
                };
                Flow::Continue
            }
            Command::Explore if self.game.is_over() => {
                self.next_run(fresh_seed());
                Flow::Continue
            }
            Command::Explore => {
                self.start_travel(Goal::Explore);
                Flow::Continue
            }
            Command::Skill if self.game.is_over() => {
                self.next_run(fresh_seed());
                Flow::Continue
            }
            // Hot Reload picks its bug with a cursor first.
            Command::Skill
                if self.game.role().is_some_and(Role::skill_needs_target)
                    && self.game.skill_cooldown() == 0 =>
            {
                self.mode = Mode::Swap {
                    cursor: self.first_target(),
                };
                Flow::Continue
            }
            Command::Skill => {
                self.act(Action::Skill { at: None });
                Flow::Continue
            }
            Command::OpenUse | Command::OpenDrop | Command::OpenThrow if self.game.is_over() => {
                self.next_run(fresh_seed());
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

    /// A session for a player who has played before: picking a role starts
    /// the run, with no offer of staging.
    fn choosing(seed: u64) -> Play {
        let mut play = Play::choosing(seed);
        play.options.welcomed = true;
        play
    }

    /// The same, from the title screen.
    fn titled(seed: u64) -> Play {
        let mut play = Play::titled(seed);
        play.options.welcomed = true;
        play
    }
    use crate::fx::Effect;
    use root_cause_core::{Action, Dir, Pos};

    fn screen(play: &Play, w: u16, h: u16) -> ratatui::Terminal<ratatui::backend::TestBackend> {
        let palette = crate::Palette::new(crate::ColorMode::TrueColor);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        terminal
            .draw(|f| {
                let view = crate::GameView::new(play.game(), palette)
                    .with_look(crate::options::Look::Letters)
                    .with_log(play.log());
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

    /// Walks into the path of seed 0's Infinite Loop on depth 1 and waits
    /// for it to come round: the run ends.
    fn walk_into_the_loop(play: &mut Play) {
        let mut target: Option<(root_cause_core::EntityId, Pos)> = None;
        for _ in 0..5_000 {
            if play.game().is_over() {
                break;
            }
            let game = play.game();
            if target.is_none_or(|(id, _)| game.entity(id).is_none()) {
                target = game
                    .entities()
                    .find(|(_, e)| e.kind == root_cause_core::Kind::InfiniteLoop)
                    .map(|(id, e)| (id, e.pos));
            }
            let (_, spot) = target.expect("depth 1 has a loop");
            let action = match step_towards(game, game.player_pos(), spot) {
                Some(dir) => Action::Move(dir),
                None => Action::Wait,
            };
            play.handle(Command::Act(action), || unreachable!());
        }
    }

    /// Feature p8-roles: the picker shows the chosen role's portrait and
    /// skill preview close up, moving unless motion is still, and the
    /// letters and plain looks keep the picker as it was.
    #[test]
    fn the_role_picker_shows_a_moving_portrait_in_the_crafted_look() {
        use crate::options::Look;
        let draw = |look: Look, motion: crate::fx::Motion, ms: u64| {
            let mut play = Play::choosing(7);
            play.set_options(crate::Options {
                look,
                motion,
                ..crate::Options::default()
            });
            play.tick(0);
            play.tick(ms);
            let palette = crate::Palette::new(crate::ColorMode::TrueColor);
            let mut t =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 40)).unwrap();
            t.draw(|f| f.render_widget(crate::GameView::of(&play, palette), f.area()))
                .unwrap();
            (format!("{}", t.backend()), t.backend().buffer().clone())
        };
        use crate::fx::Motion;
        let (text, a) = draw(Look::Crafted, Motion::Full, 300);
        assert!(
            text.contains("Frontend  Hot Reload"),
            "the portrait's caption"
        );
        assert!(text.contains("skill preview"));
        let (_, b) = draw(Look::Crafted, Motion::Full, 900);
        assert_ne!(a, b, "the preview plays");
        assert_eq!(
            draw(Look::Crafted, Motion::Still, 300).1,
            draw(Look::Crafted, Motion::Still, 900).1,
            "still: one frame"
        );
        for look in [Look::Letters, Look::Plain] {
            let (text, _) = draw(look, Motion::Full, 300);
            assert!(!text.contains("skill preview"), "{look:?} keeps the picker");
        }
    }

    #[test]
    fn a_held_key_at_death_skips_the_panic_once_and_starts_nothing() {
        let mut play = Play::new(0);
        play.set_clock_ms(0);
        walk_into_the_loop(&mut play);
        assert!(play.game().is_over());
        let panic = play.effects().ending().expect("the panic plays");
        assert!(matches!(panic, Effect::Panic { .. }));
        let lasts = play.effects().lasts_ms(panic);
        assert_eq!(lasts, 1200, "36 frames at 30 a second");
        // The key that ended the run is still held: it repeats every 30 ms
        // for two seconds, well past the panic.
        let mut ms = 30;
        while ms < 2_000 {
            play.set_clock_ms(ms);
            let flow = play.key(Key::Char('l'), || unreachable!("a held key starts nothing"));
            assert_eq!(flow, Flow::Continue);
            assert!(
                play.effects().ending().is_none(),
                "the first repeat skipped the panic"
            );
            ms += 30;
        }
        assert!(play.game().is_over(), "still on the panic screen");
        // Let go, then press again half a second later: a new run.
        play.set_clock_ms(ms + END_QUIET_MS);
        play.key(Key::Char('l'), || 77);
        assert!(!play.game().is_over());
        assert_eq!(play.game().seed(), 77);
    }

    #[test]
    fn a_key_during_the_panic_only_skips_it() {
        let mut play = Play::new(0);
        play.set_clock_ms(0);
        walk_into_the_loop(&mut play);
        // Long after the fatal key, during the panic: it skips to the screen.
        play.set_clock_ms(600);
        play.key(Key::Char('x'), || {
            unreachable!("the panic is still playing")
        });
        assert!(play.effects().ending().is_none());
        assert!(play.game().is_over());
        // A fresh key once the screen is up starts the next run.
        play.set_clock_ms(600 + END_QUIET_MS);
        play.key(Key::Char('x'), || 5);
        assert_eq!(play.game().seed(), 5);
    }

    #[test]
    fn the_panic_breaks_the_board_then_types_the_screen() {
        let mut play = Play::new(0);
        walk_into_the_loop(&mut play);
        let draw = |play: &Play| {
            let palette = crate::Palette::new(crate::ColorMode::TrueColor);
            let mut t =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 40)).unwrap();
            t.draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
                .unwrap();
            format!("{}", t.backend())
        };
        let at = |play: &mut Play, frame: u64| {
            play.tick(0);
            play.tick(frame * 1000 / 30 + 10);
        };
        at(&mut play, 2);
        let frozen = draw(&play);
        assert!(!frozen.contains("panicked"), "the board shows first");
        assert!(frozen.contains('\u{2580}'), "as pixels");
        let mut glitching = play.clone();
        glitching.effects_mut().skip();
        glitching
            .effects_mut()
            .push(play.effects().ending().unwrap());
        at(&mut glitching, 8);
        let text = draw(&glitching);
        assert!(
            [
                "0xDEADBEEF",
                "SIGSEGV",
                "0x7ffe3a10",
                "core dumped",
                "0000",
                "FFFF",
                "0xBAD",
                "segfault"
            ]
            .iter()
            .any(|w| text.contains(w)),
            "memory garbage while it glitches"
        );
        let mut typing = play.clone();
        typing.effects_mut().skip();
        typing.effects_mut().push(play.effects().ending().unwrap());
        at(&mut typing, crate::fx::PANIC_BREAK + 3);
        let typed = draw(&typing);
        assert!(
            typed.contains("panicked at depth"),
            "the first lines are typed"
        );
        assert!(typed.contains('\u{2588}'), "a cursor where the typing is");
        assert!(
            !typed.contains("watches it again"),
            "the last line is not typed yet"
        );
        let mut done = play.clone();
        done.effects_mut().skip();
        let screen = draw(&done);
        assert!(screen.contains("watches it again") && !screen.contains('\u{2588}'));
        // Still motion goes straight to the screen.
        let mut still = play.clone();
        still.effects_mut().set_motion(crate::fx::Motion::Still);
        assert!(draw(&still).contains("panicked at depth"));
    }

    #[test]
    fn a_dead_run_restarts_on_the_next_key() {
        // Seed 0 starts with an Infinite Loop on depth 1.
        let mut play = Play::new(0);
        // Stand on a tile the loop walks over and wait for it to come round.
        walk_into_the_loop(&mut play);
        assert!(play.game().is_over(), "waiting in a loop's path is fatal");
        assert!(play.log().recent(1)[0].text.starts_with("You crash."));
        insta::assert_snapshot!("death_screen", screen(&play, 80, 24).backend());
        let status = last_row(&play);
        assert!(
            status.contains("HP 0/20") && status.contains("r: replay  any key: new run"),
            "{status:?}"
        );
        // The options and help screens open over the end screen too.
        let text = |play: &Play| {
            let palette = crate::Palette::new(crate::ColorMode::TrueColor);
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
            terminal
                .draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
                .unwrap();
            format!("{}", terminal.backend())
        };
        play.key(Key::Char('o'), || unreachable!());
        assert!(text(&play).contains("colors"), "options are drawn");
        play.key(Key::Esc, || unreachable!());
        play.key(Key::Char('?'), || unreachable!());
        assert!(
            text(&play).contains("motion, speed and colors"),
            "help is drawn"
        );
        play.key(Key::Esc, || unreachable!());
        assert!(play.game().is_over(), "neither screen started a run");
        let flow = play.handle(Command::Act(Action::Wait), || 99);
        assert_eq!(flow, Flow::Continue);
        assert_eq!(play.game().seed(), 99);
        assert!(!play.game().is_over());
        assert_eq!(play.game().turn(), 0);
    }

    /// A run some seed wins, for a player who starts at the bottom and hits
    /// the nearest symptom, or the Root Cause once none is left.
    fn a_won_run() -> Play {
        let walk = |seed: u64| {
            let mut play = Play::new(seed);
            play.game.skip_to(root_cause_core::MAX_DEPTH);
            for _ in 0..5_000 {
                if play.game().is_over() {
                    break;
                }
                let game = play.game();
                let me = game.player_pos();
                let map = game.map();
                let stairs = (0..map.height())
                    .flat_map(|y| (0..map.width()).map(move |x| Pos::new(x, y)))
                    .find(|p| map.tile(*p) == root_cause_core::Tile::StairsDown);
                let goal = stairs.or_else(|| {
                    let bugs: Vec<_> = game.entities().filter(|(_, e)| e.pos != me).collect();
                    let symptom = bugs
                        .iter()
                        .filter(|(_, e)| e.kind != root_cause_core::Kind::RootCause)
                        .min_by_key(|(_, e)| e.pos.chebyshev(me));
                    symptom.or_else(|| bugs.first()).map(|(_, e)| e.pos)
                });
                let action = match goal {
                    Some(at) if at == me => Action::Descend,
                    Some(at) => step_towards(game, me, at).map_or(Action::Wait, Action::Move),
                    None => Action::Wait,
                };
                play.handle(Command::Act(action), || unreachable!());
            }
            play
        };
        (0..100)
            .map(walk)
            .find(|p| p.game().outcome() == Some(root_cause_core::Outcome::Won))
            .expect("some seed is a win for a player who knows the way")
    }

    #[test]
    fn a_win_builds_green_then_shows_exit_zero() {
        let play = a_won_run();
        let build = play.effects().ending().expect("the build plays");
        assert!(matches!(build, Effect::Build { still: false, .. }));
        assert_eq!(play.effects().lasts_ms(build), 2_000);
        let draw = |play: &Play| {
            let palette = crate::Palette::new(crate::ColorMode::TrueColor);
            let mut t =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 40)).unwrap();
            t.draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
                .unwrap();
            format!("{}", t.backend())
        };
        let at = |effect: Effect, frame: u64, motion: crate::fx::Motion| {
            let mut p = play.clone();
            p.effects_mut().set_motion(motion);
            p.effects_mut().push(effect);
            p.tick(0);
            p.tick(frame * 1000 / 30 + 10);
            p
        };
        let full = crate::fx::Motion::Full;
        let rising = draw(&at(build, 4, full));
        assert!(!rising.contains("process exited"), "the board shows first");
        assert!(rising.contains('\u{2580}'));
        let ticking = draw(&at(build, 50, full));
        assert!(ticking.contains("build \u{2713}"), "the pipeline ticks");
        assert!(!ticking.contains("process exited"));
        let mut done = play.clone();
        done.effects_mut().skip();
        assert!(draw(&done).contains("process exited with code 0"));
        // Still: the green floor for a moment, no pipeline, then the screen.
        let still = at(build, 0, crate::fx::Motion::Still);
        let shown = still.effects().ending().expect("the still form");
        assert!(matches!(shown, Effect::Build { still: true, .. }));
        assert_eq!(shown.frames(), crate::fx::BUILD_STILL_FRAMES);
        let text = draw(&still);
        assert!(!text.contains("process exited") && !text.contains("deploy"));
    }

    #[test]
    fn a_won_run_shows_exit_code_zero_and_the_stack_it_unwound() {
        let mut play = a_won_run();
        // The build plays first; a key skips it to the screen.
        play.effects_mut().skip();
        let text: String = {
            let terminal = screen(&play, 80, 24);
            let buf = terminal.backend().buffer();
            buf.content
                .iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect()
        };
        assert!(text.contains("process exited with code 0"), "{text}");
        assert!(text.contains("root cause fixed at depth 8"), "{text}");
        assert!(text.contains("you::fix(RootCause)"), "{text}");
        insta::assert_snapshot!("win_screen", screen(&play, 80, 24).backend());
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
        // A character a tile (below the close-up's 80x24).
        let text: String = {
            let terminal = screen(&play, 79, 24);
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
        // A character a tile (below the close-up's 80x24).
        let terminal = screen(&play, 79, 24);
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

    mod travel {
        use super::super::{Goal, Seen, Stop, Watch, why_stop};
        use super::*;

        /// The first seed whose run starts with no bug in sight.
        fn quiet_start() -> Play {
            (0..100)
                .map(Play::new)
                .find(|p| p.bug_in_sight().is_none())
                .expect("a quiet start")
        }

        /// Ticks the clock until the walk ends, at most `frames` frames.
        fn walk_on(play: &mut Play, frames: u64) {
            let interval = play.effects().rate().interval_ms();
            for i in 1..=frames {
                if play.travelling().is_none() {
                    return;
                }
                play.tick(i * interval);
            }
        }

        fn last_message(play: &Play) -> String {
            play.log()
                .recent(1)
                .last()
                .map(|m| m.text.clone())
                .unwrap_or_default()
        }

        #[test]
        fn x_walks_one_step_per_frame_until_something_needs_the_player() {
            let mut play = quiet_start();
            let start = play.game().player_pos();
            play.key(Key::Char('x'), || unreachable!());
            assert_eq!(play.travelling(), Some(Goal::Explore));
            assert!(play.is_animating());
            assert_ne!(play.game().player_pos(), start, "the first step is at once");
            // One tick starts the clock; the next step waits a frame.
            let turn = play.game().turn();
            play.tick(1_000);
            assert_eq!(play.game().turn(), turn);
            play.tick(1_000 + play.effects().rate().interval_ms());
            assert!(play.game().turn() > turn || play.travelling().is_none());
            walk_on(&mut play, 2_000);
            assert_eq!(play.travelling(), None, "it stopped");
            let text = last_message(&play);
            assert!(
                text.starts_with("You see a")
                    || text == "You spot something."
                    || text.starts_with("Nothing left")
                    || play.game().is_over(),
                "{text}"
            );
        }

        #[test]
        fn a_bug_in_sight_ends_a_walk_and_refuses_a_new_one() {
            let mut play = (0..100)
                .find_map(|seed| {
                    let mut play = Play::new(seed);
                    if play.bug_in_sight().is_some() {
                        return None;
                    }
                    play.key(Key::Char('x'), || unreachable!());
                    walk_on(&mut play, 2_000);
                    last_message(&play).starts_with("You see a").then_some(play)
                })
                .expect("some walk meets a bug");
            assert!(play.bug_in_sight().is_some());
            let turn = play.game().turn();
            play.key(Key::Char('x'), || unreachable!());
            assert_eq!(play.travelling(), None);
            assert_eq!(play.game().turn(), turn, "no step taken");
            assert!(last_message(&play).starts_with("Not with a"));
        }

        #[test]
        fn any_key_stops_a_walk_and_does_nothing_else() {
            let mut play = quiet_start();
            play.key(Key::Char('x'), || unreachable!());
            assert!(play.travelling().is_some());
            let (pos, turn) = (play.game().player_pos(), play.game().turn());
            play.key(Key::Char('l'), || unreachable!());
            assert_eq!(play.travelling(), None);
            assert_eq!((play.game().player_pos(), play.game().turn()), (pos, turn));
            assert_eq!(last_message(&play), "You stop.");
        }

        #[test]
        fn still_motion_walks_the_whole_way_in_one_key() {
            let mut play = quiet_start();
            play.effects_mut().set_motion(crate::fx::Motion::Still);
            play.key(Key::Char('x'), || unreachable!());
            assert_eq!(play.travelling(), None);
            assert!(play.game().turn() > 1);
        }

        #[test]
        fn greater_than_walks_to_known_stairs_and_stops_on_them() {
            // Explore with nothing in the way until the stairs are known.
            let mut play = (0..200)
                .find_map(|seed| {
                    let mut play = Play::new(seed);
                    play.effects_mut().set_motion(crate::fx::Motion::Still);
                    for _ in 0..20 {
                        if play.game().stairs_step().is_some() {
                            break;
                        }
                        if play.bug_in_sight().is_some() {
                            return None;
                        }
                        play.key(Key::Char('x'), || unreachable!());
                    }
                    (play.game().stairs_step().is_some() && play.bug_in_sight().is_none())
                        .then_some(play)
                })
                .expect("some seed finds its stairs in peace");
            let depth = play.game().depth();
            play.key(Key::Char('>'), || unreachable!());
            if last_message(&play) == "You reach the stairs." {
                assert_eq!(
                    play.game().map().tile(play.game().player_pos()),
                    Tile::StairsDown
                );
                assert_eq!(play.game().depth(), depth, "walking there does not descend");
                play.key(Key::Char('>'), || unreachable!());
                assert_eq!(play.game().depth(), depth + 1, "on them, > descends");
            } else {
                // Interrupted on the way: that is a stop rule, not a failure.
                assert!(play.travelling().is_none());
            }
        }

        #[test]
        fn each_stop_rule() {
            let watch = |hp, items: &[(i32, i32)]| Watch {
                hp,
                items: items.iter().map(|&(x, y)| Pos::new(x, y)).collect(),
            };
            let seen = |w: Watch| Seen {
                watch: w,
                bug: None,
                over: false,
                on_stairs: false,
                at: Pos::new(0, 0),
            };
            let before = watch(10, &[(1, 1)]);
            assert_eq!(
                why_stop(Goal::Explore, &before, &seen(watch(10, &[(1, 1)]))),
                None
            );
            assert_eq!(
                why_stop(Goal::Explore, &before, &seen(watch(9, &[(1, 1)]))),
                Some(Stop::Hurt)
            );
            assert_eq!(
                why_stop(Goal::Explore, &before, &seen(watch(10, &[(1, 1), (2, 2)]))),
                Some(Stop::Item)
            );
            assert_eq!(
                why_stop(Goal::Explore, &before, &seen(watch(10, &[]))),
                None,
                "an item going out of sight is no reason"
            );
            let bug = Seen {
                bug: Some(Kind::NullPointer),
                ..seen(watch(9, &[]))
            };
            assert_eq!(
                why_stop(Goal::Explore, &before, &bug),
                Some(Stop::Bug(Kind::NullPointer)),
                "a bug outranks a hit"
            );
            let stairs = Seen {
                on_stairs: true,
                ..seen(watch(10, &[(1, 1)]))
            };
            assert_eq!(why_stop(Goal::Explore, &before, &stairs), None);
            assert_eq!(
                why_stop(Goal::Stairs, &before, &stairs),
                Some(Stop::Arrived)
            );
            let over = Seen {
                over: true,
                ..stairs
            };
            assert_eq!(why_stop(Goal::Stairs, &before, &over), Some(Stop::Over));
        }
    }

    mod look_and_mouse {
        use super::*;
        use crate::input::{Mouse, MouseKind};
        use crate::view::{describe_tile, tile_at};
        use ratatui::layout::Rect;

        const AREA: Rect = Rect::new(0, 0, 80, 24);

        /// The screen cell where `at` is drawn.
        fn cell_of(play: &Play, at: Pos) -> (u16, u16) {
            (0..AREA.height)
                .flat_map(|row| (0..AREA.width).map(move |col| (col, row)))
                .find(|&(col, row)| tile_at(play.game(), AREA, col, row) == Some(at))
                .expect("drawn on screen")
        }

        fn mouse(play: &mut Play, at: Pos, kind: MouseKind) {
            let (col, row) = cell_of(play, at);
            play.mouse(Mouse { col, row, kind }, AREA);
        }

        /// Feature p7-overview: `z` shows the whole floor and back; screens
        /// below 80x24 start there; the pointer and look work in both.
        #[test]
        fn z_shows_the_whole_floor_and_small_screens_start_there() {
            use crate::closeup::{CLOSE, WHOLE};
            use crate::{ColorMode, GameView, Palette};
            let draw = |play: &Play, w: u16, h: u16| {
                let mut terminal =
                    ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
                terminal
                    .draw(|f| {
                        f.render_widget(
                            GameView::of(play, Palette::new(ColorMode::TrueColor)),
                            f.area(),
                        );
                    })
                    .unwrap();
                terminal
            };
            let mut play = Play::new(42);
            draw(&play, 100, 30);
            assert_eq!(play.drawn().get().unwrap().scale, CLOSE);
            play.key(Key::Char('z'), || 0);
            assert!(play.overview());
            let screen = draw(&play, 80, 24);
            insta::assert_snapshot!("overview_80x24", screen.backend());
            let drawn = play.drawn().get().unwrap();
            assert_eq!(drawn.scale, WHOLE);
            // The pointer reads the whole floor's tiles.
            let me = play.game().player_pos();
            let (col, row) = drawn.cell_of(me).unwrap();
            let area = Rect::new(0, 0, 80, 24);
            play.mouse(
                Mouse {
                    col: col + 1,
                    row,
                    kind: MouseKind::Moved,
                },
                area,
            );
            assert_eq!(play.hover(), Some(me));
            // Look outlines the tile under its cursor and names it.
            play.key(Key::Char(';'), || 0);
            let text: String = draw(&play, 80, 24)
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect();
            assert!(text.contains('»'), "look names the tile");
            play.key(Key::Esc, || 0);
            play.key(Key::Char('z'), || 0);
            draw(&play, 100, 30);
            assert_eq!(play.drawn().get().unwrap().scale, CLOSE);
            // A small screen starts on the whole floor, `z` or not.
            let fresh = Play::new(42);
            let small = draw(&fresh, 40, 10);
            insta::assert_snapshot!("overview_40x10", small.backend());
            assert_eq!(fresh.drawn().get().unwrap().scale, WHOLE);
            draw(&fresh, 79, 24);
            assert_eq!(fresh.drawn().get().unwrap().scale, WHOLE);
        }

        /// Feature p7-closeup-map: on the close-up the pointer finds the
        /// tile drawn under it, and the camera stays put inside its dead
        /// zone.
        #[test]
        fn the_close_up_reads_clicks_and_holds_its_camera() {
            use crate::{ColorMode, GameView, Palette};
            let area = Rect::new(0, 0, 100, 30);
            let draw = |play: &Play| {
                let mut terminal =
                    ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
                terminal
                    .draw(|f| {
                        f.render_widget(
                            GameView::of(play, Palette::new(ColorMode::TrueColor)),
                            f.area(),
                        )
                    })
                    .unwrap();
            };
            let mut play = Play::new(42);
            draw(&play);
            let drawn = play.drawn().get().expect("drawn close up");
            let me = play.game().player_pos();
            let (dir, target) = [Dir::E, Dir::W, Dir::S, Dir::N]
                .into_iter()
                .map(|d| (d, me.step(d)))
                .find(|(_, p)| play.game().map().tile(*p).is_walkable())
                .unwrap();
            let (col, row) = drawn.cell_of(target).unwrap();
            for (dc, dr) in [(0, 0), (3, 1)] {
                play.mouse(
                    Mouse {
                        col: col + dc,
                        row: row + dr,
                        kind: MouseKind::Moved,
                    },
                    area,
                );
                assert_eq!(play.hover(), Some(target));
            }
            // A step inside the dead zone leaves the view where it was.
            play.handle(Command::Act(root_cause_core::Action::Move(dir)), || 0);
            play.effects_mut().skip();
            draw(&play);
            assert_eq!(play.game().player_pos(), target);
            assert_eq!(play.drawn().get().unwrap().origin, drawn.origin);
        }

        fn bottom_log_row(play: &Play) -> String {
            let t = {
                let palette = crate::Palette::new(crate::ColorMode::TrueColor);
                let mut terminal =
                    ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
                terminal
                    .draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
                    .unwrap();
                terminal
            };
            let buf = t.backend().buffer();
            let y = 24 - 2;
            (0..80)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        }

        /// An open floor tile in sight, `dist` steps from the player.
        fn floor_at(play: &Play, dist: i32) -> Pos {
            let game = play.game();
            let me = game.player_pos();
            game.visible()
                .iter()
                .filter(|p| p.chebyshev(me) == dist && game.map().tile(*p) == Tile::Floor)
                .find(|p| {
                    game.entities().all(|(_, e)| e.pos != *p) && game.items().all(|(q, _)| q != *p)
                })
                .expect("open floor")
        }

        #[test]
        fn describing_tiles() {
            let game = Game::sandbox(42).unwrap();
            let me = game.player_pos();
            assert_eq!(describe_tile(&game, me), "You on floor.");
            assert_eq!(describe_tile(&game, Pos::new(me.x, 0)), "A wall.");
            assert_eq!(
                describe_tile(&game, Pos::new(1, 13)),
                "You haven't seen that."
            );
            assert_eq!(
                describe_tile(&game, Pos::new(-1, -1)),
                "You haven't seen that."
            );
            assert_eq!(describe_tile(&game, Pos::new(me.x + 1, me.y)), "Floor.");
            // A bug in sight says what it is and what it will do.
            let play = (0..100)
                .find_map(|seed| {
                    let mut play = Play::new(seed);
                    play.effects_mut().set_motion(crate::fx::Motion::Still);
                    play.key(Key::Char('x'), || unreachable!());
                    play.bug_in_sight().is_some().then_some(play)
                })
                .expect("exploring meets a bug");
            let game = play.game();
            let (_, bug) = game
                .entities()
                .find(|(id, e)| *id != game.player() && game.visible().is_visible(e.pos))
                .unwrap();
            let text = describe_tile(game, bug.pos);
            assert!(
                text.starts_with(&format!("A {} (", bug.kind.name())) && text.contains(" HP), "),
                "{text}"
            );
        }

        #[test]
        fn look_mode_moves_a_cursor_and_costs_no_turn() {
            let mut play = Play::new(1);
            let turn = play.game().turn();
            play.key(Key::Char(';'), || unreachable!());
            let me = play.game().player_pos();
            assert_eq!(play.mode(), Mode::Look { cursor: me });
            assert_eq!(bottom_log_row(&play), " » You on floor.");
            play.key(Key::Char('l'), || unreachable!());
            assert_eq!(
                play.mode(),
                Mode::Look {
                    cursor: me.step(Dir::E)
                }
            );
            assert!(bottom_log_row(&play).starts_with(" » "));
            play.key(Key::Esc, || unreachable!());
            assert_eq!(play.mode(), Mode::Play);
            assert_eq!(play.game().turn(), turn);
            assert!(!bottom_log_row(&play).starts_with(" » "));
        }

        #[test]
        fn the_mouse_says_what_it_is_over() {
            let mut play = Play::new(1);
            let me = play.game().player_pos();
            mouse(&mut play, me, MouseKind::Moved);
            assert_eq!(play.hover(), Some(me));
            assert_eq!(bottom_log_row(&play), " » You on floor.");
            // Off the map, nothing.
            play.mouse(
                Mouse {
                    col: 79,
                    row: 23,
                    kind: MouseKind::Moved,
                },
                AREA,
            );
            assert_eq!(play.hover(), None);
        }

        #[test]
        fn a_click_walks_there_and_a_click_stops_the_walk() {
            let mut play = (0..100)
                .map(Play::new)
                .find(|p| p.bug_in_sight().is_none())
                .unwrap();
            let target = floor_at(&play, 3);
            mouse(&mut play, target, MouseKind::Clicked);
            assert_eq!(play.travelling(), Some(Goal::To(target)));
            for i in 1..20 {
                play.tick(i * 40);
            }
            assert_eq!(play.travelling(), None);
            assert_eq!(play.game().player_pos(), target, "arrived");
            // A click next to the player is one step, at once.
            let next = floor_at(&play, 1);
            mouse(&mut play, next, MouseKind::Clicked);
            assert_eq!(play.game().player_pos(), next);
            // Clicking during a walk stops it, and does nothing else.
            let far = floor_at(&play, 3);
            mouse(&mut play, far, MouseKind::Clicked);
            let here = play.game().player_pos();
            mouse(&mut play, far, MouseKind::Clicked);
            assert_eq!(play.travelling(), None);
            assert_eq!(play.game().player_pos(), here);
        }
    }

    mod options_screen {
        use super::*;
        use crate::fx::Motion;
        use crate::options::Scheme;
        use crate::{ColorMode, Palette};

        fn screen(
            play: &Play,
            mode: ColorMode,
        ) -> ratatui::Terminal<ratatui::backend::TestBackend> {
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
            terminal
                .draw(|f| f.render_widget(crate::GameView::of(play, Palette::new(mode)), f.area()))
                .unwrap();
            terminal
        }

        #[test]
        fn o_opens_the_options_and_esc_closes_them() {
            let mut play = Play::new(1);
            play.key(Key::Char('o'), || unreachable!());
            assert_eq!(play.mode(), Mode::Options { selected: 0 });
            insta::assert_snapshot!(
                "options_screen",
                format!("{}", screen(&play, ColorMode::TrueColor).backend())
            );
            play.key(Key::Char('o'), || unreachable!());
            assert_eq!(play.mode(), Mode::Play);
            play.key(Key::Char('o'), || unreachable!());
            play.key(Key::Esc, || unreachable!());
            assert_eq!(play.mode(), Mode::Play);
            assert!(play.take_options_change().is_none(), "nothing changed");
        }

        #[test]
        fn every_choice_shows_whole_on_the_narrowest_screen() {
            let mut play = Play::new(1);
            play.set_options(Options {
                colors: Scheme::HighContrast,
                ..Options::default()
            });
            play.key(Key::Char('o'), || unreachable!());
            let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(
                crate::view::MIN_WIDTH,
                crate::view::MIN_HEIGHT,
            ))
            .unwrap();
            let palette = Palette::new(ColorMode::TrueColor);
            terminal
                .draw(|f| f.render_widget(crate::GameView::of(&play, palette), f.area()))
                .unwrap();
            let text = format!("{}", terminal.backend());
            assert!(text.contains("[high-contrast]"), "{text}");
            assert!(text.contains("left/right change, Esc"), "{text}");
        }

        #[test]
        fn a_change_takes_effect_at_once_and_is_saved_once() {
            let mut play = Play::new(1);
            play.key(Key::Char('o'), || unreachable!());
            // Motion: full -> reduced.
            play.key(Key::Right, || unreachable!());
            assert_eq!(play.options().motion, Motion::Still);
            assert_eq!(play.effects().motion(), Motion::Still);
            // Down to colors, left wraps to the last scheme.
            play.key(Key::Down, || unreachable!());
            play.key(Key::Down, || unreachable!());
            play.key(Key::Left, || unreachable!());
            assert_eq!(play.options().colors, Scheme::HighContrast);
            assert_eq!(play.mode(), Mode::Options { selected: 2 });
            let text = play.take_options_change().expect("changed");
            assert_eq!(Options::parse(&text), Ok(play.options()));
            assert!(play.take_options_change().is_none(), "saved once");
            // A new run keeps them.
            play.restart(2);
            assert_eq!(play.options().colors, Scheme::HighContrast);
            assert_eq!(play.effects().motion(), Motion::Still);
        }

        #[test]
        fn reduced_motion_draws_no_effects_and_walks_at_once() {
            let mut play = Play::new(1);
            play.set_options(Options {
                motion: Motion::Still,
                ..Options::default()
            });
            play.effects_mut().push(crate::Effect::Hurt);
            assert!(!play.effects().is_busy(), "no effect is kept");
            assert!(!play.is_animating());
            let before = play.game().turn();
            play.key(Key::Char('x'), || unreachable!());
            assert!(play.travelling().is_none(), "explored in one go");
            assert!(play.game().turn() > before);
        }

        #[test]
        fn fast_walks_two_steps_a_frame_and_slow_one_every_other() {
            let walked = |speed: Speed| {
                let mut play = Play::new(1);
                play.set_options(Options {
                    speed,
                    ..Options::default()
                });
                play.key(Key::Char('x'), || unreachable!());
                let start = play.game().turn();
                let frame = play.effects().rate().interval_ms();
                for i in 0..=4 {
                    play.tick(i * frame);
                }
                play.game().turn() - start
            };
            assert!(walked(Speed::Fast) > walked(Speed::Normal));
            assert!(walked(Speed::Normal) > walked(Speed::Slow));
        }

        /// Each scheme's colors for each kind of terminal, so a change to a
        /// palette shows up in review.
        #[test]
        fn every_scheme_has_a_palette_snapshot() {
            for scheme in [Scheme::Standard, Scheme::Deuteranopia, Scheme::HighContrast] {
                for mode in [ColorMode::TrueColor, ColorMode::Ansi256, ColorMode::Ansi16] {
                    let p = Palette::scheme(mode, scheme);
                    let roles = format!(
                        "player {:?}\nwall {:?}\nfloor {:?}\nstairs {:?}\nbug {:?}\ndanger {:?}\nitem {:?}\nfire {:?}\nflood {:?}\nstatus {:?}\ndim {:?}\nhurt_tint {:?}",
                        p.player,
                        p.wall,
                        p.floor,
                        p.stairs,
                        p.bug,
                        p.danger,
                        p.item,
                        p.fire,
                        p.flood,
                        p.status,
                        p.dim,
                        p.hurt_tint
                    );
                    insta::assert_snapshot!(format!("palette_{scheme:?}_{mode:?}"), roles);
                }
            }
        }

        #[test]
        fn the_view_uses_the_chosen_scheme() {
            let mut play = Play::new(1);
            let colors = |play: &Play| {
                let term = screen(play, ColorMode::TrueColor);
                let buf = term.backend().buffer();
                buf.content()
                    .iter()
                    .map(|c| (c.fg, c.bg))
                    .collect::<Vec<_>>()
            };
            let standard = colors(&play);
            play.set_options(Options {
                colors: Scheme::HighContrast,
                ..Options::default()
            });
            assert_ne!(colors(&play), standard);
        }
    }

    mod keys {
        use super::*;
        use crate::keymap::{Binding, Keymap};

        fn press(play: &mut Play, keys: &[Key]) {
            for k in keys {
                play.key(*k, || 9);
            }
        }

        fn help_screen(play: &Play) -> String {
            let palette = crate::Palette::new(crate::ColorMode::TrueColor);
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
            terminal
                .draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
                .unwrap();
            format!("{}", terminal.backend())
        }

        #[test]
        fn question_mark_lists_every_key() {
            let mut play = Play::new(1);
            play.key(Key::Char('?'), || unreachable!());
            assert_eq!(
                play.mode(),
                Mode::Help {
                    selected: 0,
                    rebinding: false
                }
            );
            insta::assert_snapshot!("help_screen", help_screen(&play));
            play.key(Key::Esc, || unreachable!());
            assert_eq!(play.mode(), Mode::Play);
        }

        #[test]
        fn a_key_is_changed_on_the_help_screen_and_saved_once() {
            let mut play = Play::new(1);
            // Down to `explore` (the eleventh binding), Enter, then `v`.
            let explore = Binding::ALL
                .iter()
                .position(|b| *b == Binding::Explore)
                .unwrap();
            press(&mut play, &[Key::Char('?')]);
            press(&mut play, &vec![Key::Down; explore]);
            press(&mut play, &[Key::Enter, Key::Char('v')]);
            assert_eq!(play.help_note(), Some("explore is now v."));
            assert!(help_screen(&play).contains("explore is now v."));
            press(&mut play, &[Key::Esc]);
            assert_eq!(
                play.keymap().command(Key::Char('v')),
                Some(Command::Explore)
            );
            assert_eq!(play.keymap().command(Key::Char('x')), None);
            let saved = play.take_keymap_change().expect("a change to save");
            assert_eq!(Keymap::parse(&saved).as_ref(), Ok(play.keymap()));
            assert_eq!(play.take_keymap_change(), None, "only once");
            // The new keys outlive the run.
            play.restart(5);
            assert_eq!(
                play.keymap().command(Key::Char('v')),
                Some(Command::Explore)
            );
        }

        #[test]
        fn a_clashing_key_is_refused_with_a_message() {
            let mut play = Play::new(1);
            press(&mut play, &[Key::Char('?'), Key::Enter, Key::Char('x')]);
            assert_eq!(
                play.help_note(),
                Some("x is already explore; free it first.")
            );
            assert_eq!(play.keymap(), &Keymap::default());
            assert_eq!(play.take_keymap_change(), None);
            // Esc while asked for a key keeps the old one.
            press(&mut play, &[Key::Enter, Key::Esc]);
            assert_eq!(play.help_note(), Some("Unchanged."));
            assert!(matches!(play.mode(), Mode::Help { .. }));
        }

        #[test]
        fn moves_follow_the_keymap_everywhere() {
            let mut play = Play::new(1);
            let mut keys = Keymap::default();
            keys.bind(Binding::Move(root_cause_core::Dir::E), Key::Char('w'))
                .unwrap();
            play.set_keymap(keys);
            let me = play.game().player_pos();
            press(&mut play, &[Key::Char(';'), Key::Char('w')]);
            assert_eq!(
                play.mode(),
                Mode::Look {
                    cursor: me.step(root_cause_core::Dir::E)
                }
            );
            press(&mut play, &[Key::Esc, Key::Char('l')]);
            assert_eq!(play.game().player_pos(), me, "l moves no more");
        }
    }

    /// Feature p45-title.
    mod severity {
        use super::*;

        /// Feature p5-severity: winning opens the next level; the picker
        /// moves between open levels with left and right, and the run starts
        /// there; the daily is always SEV4.
        #[test]
        fn wins_open_harder_levels() {
            let mut play = choosing(3);
            play.key(Key::Right, || unreachable!());
            assert_eq!(play.severity(), Severity::Sev4, "nothing won yet");
            assert!(play.seed_note().unwrap().contains("SEV3"));
            play.history.mark_won(Severity::Sev4);
            play.key(Key::Right, || unreachable!());
            play.key(Key::Right, || unreachable!());
            assert_eq!(play.severity(), Severity::Sev3, "only one level open");
            play.key(Key::Char('2'), || unreachable!());
            assert_eq!(play.game().severity(), Severity::Sev3);
            // Kept for the next run; left goes back.
            play.restart(4);
            assert_eq!(play.severity(), Severity::Sev3);
            play.key(Key::Left, || unreachable!());
            assert_eq!(play.severity(), Severity::Sev4);
            play.key(Key::Right, || unreachable!());
            // The daily is SEV4 whatever the picker says.
            play.set_now(20_809 * 86_400);
            play.choose_daily();
            play.key(Key::Right, || unreachable!());
            assert_eq!(play.seed_note(), Some("The daily is always SEV4."));
            play.key(Key::Char('1'), || unreachable!());
            assert_eq!(play.game().severity(), Severity::Sev4);
        }

        /// Everything on a screen of `w` x `h`, row after row.
        fn all_text(play: &Play, w: u16, h: u16) -> String {
            let palette = crate::Palette::new(crate::ColorMode::TrueColor);
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
            terminal
                .draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
                .unwrap();
            let buf = terminal.backend().buffer().clone();
            (0..h)
                .map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
                .collect()
        }

        /// The picker's status line shows the level picked for the next
        /// run, and a harder run's end screen keeps its footer.
        #[test]
        fn the_level_shows_where_it_should() {
            let mut play = choosing(3);
            play.history.mark_won(Severity::Sev4);
            play.key(Key::Right, || unreachable!());
            let status = all_text(&play, 100, 24);
            let last = status.lines().last().unwrap();
            assert!(last.contains("SEV3 seed"), "{last}");
            // A SEV3 death, with a long trace, at 80x24.
            let golden = include_str!("../../sim/golden/0000-0007-none.rcr");
            let mut replay = root_cause_core::Replay::parse(golden).unwrap();
            replay.severity = Severity::Sev3;
            play.game = replay.play_out().unwrap();
            while !play.game.is_over() {
                play.game.apply(Action::Wait);
            }
            play.mode = Mode::Play;
            let text = all_text(&play, 80, 24);
            assert!(text.contains("SEV3:"), "{text}");
            assert!(text.contains("seed 0000-0007"), "{text}");
        }
    }

    mod codex {
        use super::*;
        use crate::Page;

        fn screen(play: &Play, w: u16, h: u16) -> ratatui::Terminal<ratatui::backend::TestBackend> {
            let palette = crate::Palette::new(crate::ColorMode::TrueColor);
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
            terminal
                .draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
                .unwrap();
            terminal
        }

        /// Feature p5-codex: pages open as things come into sight (a role's
        /// kit at once); `c` on the title, in the picker and in a run shows
        /// them, `???` for the rest; the front end saves the pages once.
        #[test]
        fn the_codex_opens_as_you_see() {
            let mut play = titled(4);
            play.key(Key::Char('c'), || unreachable!());
            assert_eq!(play.mode(), Mode::Codex { selected: 0 });
            let text = format!("{:?}", screen(&play, 80, 24).backend());
            assert!(
                text.contains("0/57 pages") && text.contains("???"),
                "{text}"
            );
            play.key(Key::Esc, || unreachable!());
            assert!(matches!(play.mode(), Mode::Title { .. }));
            play.key(Key::Char('n'), || unreachable!());
            play.key(Key::Char('c'), || unreachable!());
            play.key(Key::Esc, || unreachable!());
            assert_eq!(play.mode(), Mode::PickRole { selected: 0 });
            assert_eq!(play.take_codex_change(), None, "nothing seen yet");
            play.key(Key::Char('3'), || unreachable!());
            assert!(play.codex().is_open(Page::Item(ItemKind::FireExtinguisher)));
            let saved = play.take_codex_change().expect("the kit opened pages");
            assert!(saved.contains("item:fire extinguisher"), "{saved}");
            assert_eq!(play.take_codex_change(), None, "once");
            // In a run, c opens it too; the fire extinguisher's page reads.
            play.key(Key::Char('c'), || unreachable!());
            let at = Page::all()
                .iter()
                .position(|p| *p == Page::Item(ItemKind::FireExtinguisher))
                .unwrap();
            for _ in 0..at {
                play.key(Key::Down, || unreachable!());
            }
            assert_eq!(play.mode(), Mode::Codex { selected: at });
            insta::assert_snapshot!("codex_page", screen(&play, 80, 24).backend());
            play.key(Key::Esc, || unreachable!());
            assert_eq!(play.mode(), Mode::Play);
            // Kept across runs.
            play.restart(5);
            assert!(play.codex().is_open(Page::Item(ItemKind::FireExtinguisher)));
            let narrow = format!(
                "{:?}",
                {
                    play.key(Key::Char('c'), || unreachable!());
                    screen(&play, 40, 10)
                }
                .backend()
            );
            assert!(narrow.contains("pages"), "{narrow}");
        }
    }

    mod daily {
        use super::*;

        const DAY: u64 = 20_809; // 2026-12-22

        fn status(play: &Play) -> String {
            let palette = crate::Palette::new(crate::ColorMode::TrueColor);
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
            terminal
                .draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
                .unwrap();
            let buf = terminal.backend().buffer();
            (0..100).map(|x| buf[(x, 19)].symbol()).collect()
        }

        /// A daily's end screen keeps its footer: the daily's line takes
        /// a row from the trace, not from the seed and the keys under it.
        #[test]
        fn a_daily_end_screen_keeps_its_footer() {
            let golden = include_str!("../../sim/golden/0000-0007-none.rcr");
            let mut play = Play::new(7);
            play.game = root_cause_core::Replay::parse(golden)
                .unwrap()
                .play_out()
                .unwrap();
            play.daily = Some(Daily {
                day: DAY,
                practice: false,
            });
            let palette = crate::Palette::new(crate::ColorMode::TrueColor);
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
            terminal
                .draw(|f| f.render_widget(crate::GameView::of(&play, palette), f.area()))
                .unwrap();
            let buf = terminal.backend().buffer();
            let text: String = (0..24)
                .flat_map(|y| (0..80).map(move |x| (x, y)))
                .map(|(x, y)| buf[(x, y)].symbol().to_string())
                .collect();
            assert!(text.contains("the day's attempt that counts"), "{text}");
            assert!(text.contains("seed 0000-0007"), "{text}");
        }

        /// Feature p5-daily: Daily on the title starts the day's seed; the
        /// first attempt counts and the next ones that day are practice,
        /// marked once a role is picked; the next day is a new dungeon.
        #[test]
        fn one_attempt_a_day_counts() {
            let mut play = titled(1);
            play.key(Key::Char('d'), || unreachable!());
            assert!(
                matches!(play.mode(), Mode::Title { .. }),
                "no clock, no daily"
            );

            play.set_now(DAY * 86_400 + 3_600);
            play.key(Key::Char('d'), || unreachable!());
            assert_eq!(play.mode(), Mode::PickRole { selected: 0 });
            assert_eq!(play.game().seed(), seed::daily(DAY));
            assert_eq!(
                play.daily(),
                Some(Daily {
                    day: DAY,
                    practice: false
                })
            );
            assert!(!play.history().daily_started(DAY), "not until it starts");
            play.key(Key::Char('2'), || unreachable!());
            assert!(play.history().daily_started(DAY));
            assert!(play.take_history_change().is_some(), "saved at once");
            assert!(
                status(&play).contains("daily 2026-12-22 "),
                "{}",
                status(&play)
            );

            // The run ends: its record says it was the daily that counted.
            let golden = include_str!("../../sim/golden/0000-0007-none.rcr");
            play.game = root_cause_core::Replay::parse(golden)
                .unwrap()
                .play_out()
                .unwrap();
            play.take_finished_run(DAY * 86_400 + 7_200).unwrap();
            let run = play.history().nth_newest(0).unwrap();
            assert!(run.daily && !run.practice);

            // Again the same day: practice, and it says so.
            play.restart(4);
            play.choose_daily();
            assert_eq!(play.game().seed(), seed::daily(DAY));
            assert_eq!(
                play.daily(),
                Some(Daily {
                    day: DAY,
                    practice: true
                })
            );
            play.key(Key::Char('1'), || unreachable!());
            assert!(status(&play).contains("daily 2026-12-22 practice"));
            assert!(play.log().recent(1)[0].text.contains("practice"));

            // A typed seed is not the daily any more.
            play.restart(4);
            play.choose_daily();
            play.key(Key::Char('s'), || unreachable!());
            for c in "2222-2222".chars() {
                play.key(Key::Char(c), || unreachable!());
            }
            play.key(Key::Enter, || unreachable!());
            assert_eq!(play.daily(), None);

            // The next day counts again, from another dungeon.
            play.set_now((DAY + 1) * 86_400);
            play.choose_daily();
            assert_eq!(
                play.daily(),
                Some(Daily {
                    day: DAY + 1,
                    practice: false
                })
            );
            assert_ne!(play.game().seed(), seed::daily(DAY));
        }
    }

    mod history {
        use super::*;

        fn screen(play: &Play) -> ratatui::Terminal<ratatui::backend::TestBackend> {
            let palette = crate::Palette::new(crate::ColorMode::TrueColor);
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 16)).unwrap();
            terminal
                .draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
                .unwrap();
            terminal
        }

        /// A session with two finished runs in its history: the golden SRE
        /// run on seed 3, then the one with no role on seed 7.
        fn two_runs() -> Play {
            let mut play = titled(5);
            let golden = [
                include_str!("../../sim/golden/0000-0003-sre.rcr"),
                include_str!("../../sim/golden/0000-0007-none.rcr"),
            ];
            for (n, text) in (0_u64..).zip(golden) {
                let replay = root_cause_core::Replay::parse(text).unwrap();
                play.restart(replay.seed);
                play.game = replay.play_out().unwrap();
                assert!(play.take_finished_run(1_766_400_000 + n * 86_400).is_some());
            }
            play
        }

        /// Feature p5-history: every finished run is kept, newest first,
        /// with its replay; the front end gets the text to save once.
        #[test]
        fn finished_runs_are_kept() {
            let mut play = two_runs();
            assert_eq!(play.history().len(), 2);
            let newest = play.history().nth_newest(0).unwrap();
            assert_eq!(
                (
                    newest.seed.as_str(),
                    newest.role.as_deref(),
                    newest.day().as_str()
                ),
                ("0000-0007", None, "2025-12-23")
            );
            let text = play.take_history_change().unwrap();
            assert_eq!(text.lines().count(), 2);
            assert_eq!(play.take_history_change(), None, "once");
            assert_eq!(crate::History::parse(&text).0, *play.history());
        }

        /// Feature p5-history: `h` on the title or in the picker lists the
        /// runs; Enter watches one, `s` plays its seed again, Esc goes back.
        #[test]
        fn the_history_screen() {
            let mut fresh = titled(1);
            fresh.key(Key::Char('h'), || unreachable!());
            assert_eq!(fresh.mode(), Mode::History { selected: 0 });
            let text: String = screen(&fresh)
                .backend()
                .buffer()
                .content()
                .iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect();
            assert!(text.contains("No finished runs yet."));
            fresh.key(Key::Esc, || unreachable!());
            assert!(matches!(fresh.mode(), Mode::Title { .. }));

            let mut play = two_runs();
            play.restart(9);
            assert_eq!(play.mode(), Mode::PickRole { selected: 0 });
            play.key(Key::Char('h'), || unreachable!());
            play.key(Key::Down, || unreachable!());
            play.key(Key::Down, || unreachable!());
            assert_eq!(
                play.mode(),
                Mode::History { selected: 1 },
                "stops at the oldest"
            );
            insta::assert_snapshot!("history_screen", screen(&play).backend());
            play.key(Key::Esc, || unreachable!());
            assert_eq!(play.mode(), Mode::PickRole { selected: 0 });
            // s: the oldest run's seed, back in the picker.
            play.key(Key::Char('h'), || unreachable!());
            play.key(Key::Down, || unreachable!());
            play.key(Key::Char('s'), || unreachable!());
            assert!(matches!(play.mode(), Mode::PickRole { .. }));
            assert_eq!(play.game().seed(), 3);
            // Enter: the newest run, watched from the start.
            play.key(Key::Char('h'), || unreachable!());
            play.key(Key::Enter, || unreachable!());
            assert_eq!(play.game().seed(), 7);
            assert_eq!(play.game().turn(), 0);
            assert_eq!(play.playback().unwrap().played, 0);
            assert_eq!(play.history().len(), 2, "the history stays");
        }
    }

    mod title {
        use super::*;
        use crate::input::{Mouse, MouseKind};
        use ratatui::layout::Rect;

        fn screen(play: &Play, w: u16, h: u16) -> ratatui::Terminal<ratatui::backend::TestBackend> {
            let palette = crate::Palette::new(crate::ColorMode::TrueColor);
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
            terminal
                .draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
                .unwrap();
            terminal
        }

        #[test]
        fn the_title_screen_at_80x24_and_40x10() {
            let play = titled(7);
            insta::assert_snapshot!("title_80x24", screen(&play, 80, 24).backend());
            insta::assert_snapshot!("title_40x10", screen(&play, 40, 10).backend());
        }

        #[test]
        fn a_first_time_player_is_greeted_until_their_first_run() {
            let status = |play: &Play| {
                let terminal = screen(play, 80, 24);
                let buffer = terminal.backend().buffer();
                (0..80)
                    .map(|x| buffer[(x, 23)].symbol())
                    .collect::<String>()
            };
            let mut play = Play::titled(7);
            assert_eq!(TitleItem::menu(true, false)[0], TitleItem::NewRun);
            assert!(matches!(play.mode(), Mode::Title { selected: 0, .. }));
            assert!(status(&play).contains("new here? Enter starts a run"));
            assert!(play.take_options_change().is_none(), "nothing to save yet");
            play.key(Key::Enter, || unreachable!());
            play.key(Key::Enter, || unreachable!());
            assert!(matches!(play.mode(), Mode::OfferStaging { .. }));
            play.key(Key::Esc, || unreachable!());
            assert_eq!(play.mode(), Mode::Play);
            assert!(play.options().welcomed);
            let saved = play.take_options_change().expect("the greeting is saved");
            assert!(saved.contains("welcomed = yes"));
            // Back on the title, a returning player sees the usual line.
            let mut again = Play::titled(8);
            again.set_options(Options::parse(&saved).unwrap());
            assert!(status(&again).contains("arrows and Enter"));
            assert!(!status(&again).contains("new here"));
        }

        #[test]
        fn the_menu_works_by_key() {
            let mut play = titled(7);
            assert_eq!(
                play.mode(),
                Mode::Title {
                    selected: 0,
                    quit: true
                }
            );
            play.key(Key::Up, || unreachable!());
            assert_eq!(
                play.mode(),
                Mode::Title {
                    selected: 7,
                    quit: true
                }
            );
            assert_eq!(play.key(Key::Enter, || unreachable!()), Flow::Quit);
            // The options open from the title and close back to it.
            let mut play = titled(7);
            play.key(Key::Char('o'), || unreachable!());
            assert_eq!(play.mode(), Mode::Options { selected: 0 });
            play.key(Key::Esc, || unreachable!());
            assert_eq!(
                play.mode(),
                Mode::Title {
                    selected: 6,
                    quit: true
                }
            );
            // So do the keys.
            play.key(Key::Down, || unreachable!());
            assert_eq!(
                play.mode(),
                Mode::Title {
                    selected: 7,
                    quit: true
                }
            );
            play.key(Key::Char('?'), || unreachable!());
            assert!(matches!(play.mode(), Mode::Help { .. }));
            play.key(Key::Esc, || unreachable!());
            assert_eq!(
                play.mode(),
                Mode::Title {
                    selected: 5,
                    quit: true
                }
            );
            // New run goes on to the role picker, and in game the options
            // close back to play.
            play.key(Key::Char('n'), || unreachable!());
            assert_eq!(play.mode(), Mode::PickRole { selected: 0 });
            play.key(Key::Char('1'), || unreachable!());
            assert_eq!(play.mode(), Mode::Play);
            play.key(Key::Char('o'), || unreachable!());
            play.key(Key::Esc, || unreachable!());
            assert_eq!(play.mode(), Mode::Play);
        }

        #[test]
        fn the_menu_works_by_mouse() {
            let area = Rect::new(0, 0, 80, 24);
            let mut play = titled(7);
            let (rows, left, _) = crate::view::title_menu_rows(area);
            let at = |i: usize, kind| Mouse {
                col: left + 4,
                row: rows[i],
                kind,
            };
            play.mouse(at(2, MouseKind::Moved), area);
            assert_eq!(
                play.mode(),
                Mode::Title {
                    selected: 2,
                    quit: true
                }
            );
            play.mouse(at(0, MouseKind::Clicked), area);
            assert_eq!(play.mode(), Mode::PickRole { selected: 0 });
            // Off the menu, nothing happens.
            let mut play = titled(7);
            play.mouse(
                Mouse {
                    col: 0,
                    row: 0,
                    kind: MouseKind::Clicked,
                },
                area,
            );
            assert_eq!(
                play.mode(),
                Mode::Title {
                    selected: 0,
                    quit: true
                }
            );
        }

        /// Where "New run" is drawn is where a click picks it, at any size,
        /// with Quit or without.
        #[test]
        fn a_click_where_new_run_is_drawn_picks_it() {
            for quit in [true, false] {
                for (w, h) in [(40, 10), (80, 24), (114, 30), (114, 41), (200, 60)] {
                    let play = if quit {
                        titled(9)
                    } else {
                        titled(9).without_quit()
                    };
                    let term = screen(&play, w, h);
                    let buf = term.backend().buffer();
                    let at = (0..h).find_map(|y| {
                        let row: String = (0..w).map(|x| buf[(x, y)].symbol()).collect();
                        row.find("New run")
                            .map(|i| (u16::try_from(row[..i].chars().count()).unwrap(), y))
                    });
                    let (col, row) = at.expect("New run drawn");
                    let mut play = play;
                    let click = Mouse {
                        col: col + 2,
                        row,
                        kind: MouseKind::Clicked,
                    };
                    play.mouse(click, Rect::new(0, 0, w, h));
                    assert_eq!(
                        play.mode(),
                        Mode::PickRole { selected: 0 },
                        "{w}x{h} quit {quit}"
                    );
                }
            }
        }

        #[test]
        fn a_browser_tab_has_no_quit() {
            let mut play = titled(7).without_quit();
            assert_eq!(
                play.mode(),
                Mode::Title {
                    selected: 0,
                    quit: false
                }
            );
            assert_eq!(TitleItem::menu(false, false).len(), 7);
            play.key(Key::Up, || unreachable!());
            assert_eq!(
                play.mode(),
                Mode::Title {
                    selected: 6,
                    quit: false
                }
            );
            assert_eq!(play.key(Key::Char('q'), || unreachable!()), Flow::Continue);
            let text = format!("{:?}", screen(&play, 80, 24).backend());
            assert!(!text.contains("Quit"), "{text}");
        }
    }

    /// Feature p45-screens: a card names each new layer, and any key takes
    /// it away at once.
    mod depth_card {
        use super::*;

        fn screen(play: &Play) -> ratatui::Terminal<ratatui::backend::TestBackend> {
            let palette = crate::Palette::new(crate::ColorMode::TrueColor);
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
            terminal
                .draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
                .unwrap();
            terminal
        }

        /// A run on depth 2, as if it had just taken the stairs.
        fn descended(motion: crate::Motion) -> Play {
            let mut play = Play::new(3);
            play.set_options(Options {
                motion,
                ..Options::default()
            });
            play.skip_to(2);
            let game = play.game().clone();
            play.effects_mut()
                .record(&game, &[root_cause_core::Event::Descended { depth: 2 }]);
            play.effects_mut().tick(0);
            play
        }

        #[test]
        fn reaching_a_depth_shows_its_card_until_a_key() {
            let mut play = descended(crate::Motion::Full);
            assert!(
                play.effects()
                    .active()
                    .any(|(e, _)| e == crate::Effect::DepthCard { depth: 2 })
            );
            insta::assert_snapshot!("depth_card", screen(&play).backend());
            // A key takes the card away and still acts.
            let turn = play.game().turn();
            play.key(Key::Char('.'), || unreachable!());
            assert!(play.effects().active().next().is_none());
            assert_eq!(play.game().turn(), turn + 1);
        }

        /// The screen's rows at 80x24 (close up) after `ms` on the clock.
        fn rows_at(play: &mut Play, ms: u64) -> Vec<String> {
            play.effects_mut().tick(ms);
            let term = screen(play);
            let buf = term.backend().buffer();
            (0..24)
                .map(|y| (0..80).map(|x| buf[(x, y)].symbol()).collect())
                .collect()
        }

        #[test]
        fn close_up_the_old_floor_melts_away_as_a_diff() {
            use crate::fx::MELT_FRAMES;
            let mut play = descended(crate::Motion::Full);
            let step = play.effects().rate().interval_ms();
            let first = rows_at(&mut play, step / 2);
            assert!(first[0].contains("@@ -1,1 +2,1 @@"), "{}", first[0]);
            assert!(first[1..20].iter().all(|r| r.starts_with('-')));
            assert!(
                !first.iter().any(|r| r.contains("API GATEWAY")),
                "no card yet"
            );
            // Halfway, the card is up over the melt; the top is the new floor.
            let half = rows_at(&mut play, step * (MELT_FRAMES / 2) + step / 2);
            assert!(half.iter().any(|r| r.contains("API GATEWAY")));
            assert!(half[1].starts_with('+'));
            // Once it has melted, the margin goes and the card stays.
            let done = rows_at(&mut play, step * MELT_FRAMES + step / 2);
            assert!(!done[0].contains("@@"));
            assert!(done.iter().any(|r| r.contains("API GATEWAY")));
        }

        #[test]
        fn over_ssh_the_card_shows_without_a_melt() {
            let mut play = descended(crate::Motion::Full);
            play.effects_mut().set_rate(crate::FrameRate::SSH);
            let rows = rows_at(&mut play, 10);
            assert!(!rows[0].contains("@@"));
            assert!(rows.iter().any(|r| r.contains("API GATEWAY")));
        }

        #[test]
        fn close_up_a_dying_bug_comes_apart_in_pixels() {
            use crate::fx::DISSOLVE_FRAMES;
            let mut play = Play::new(3);
            let at = play.game().player_pos().step(Dir::E);
            let cells = |play: &Play| screen(play).backend().buffer().content().to_vec();
            play.effects_mut().tick(0);
            let before = cells(&play);
            play.effects_mut().push(crate::Effect::Dissolve {
                at,
                kind: root_cause_core::Kind::NullPointer,
                seed: 3,
            });
            play.effects_mut().tick(1);
            let flash = cells(&play);
            let changed = |a: &[ratatui::buffer::Cell], b: &[ratatui::buffer::Cell]| {
                a.iter().zip(b).filter(|(x, y)| x != y).count()
            };
            assert!(changed(&before, &flash) >= 2, "the sprite flashes");
            let step = play.effects().rate().interval_ms();
            play.effects_mut().tick(step * (DISSOLVE_FRAMES + 1));
            assert_eq!(cells(&play), before, "gone once it has come apart");
        }

        #[test]
        fn still_motion_shows_no_card() {
            let play = descended(crate::Motion::Still);
            assert!(play.effects().active().next().is_none());
        }
    }

    /// Feature p45-motion: each motion plays on a fixed clock, and still
    /// motion shows none of it.
    mod motion {
        use super::*;
        use crate::{Effect, Motion, SWEEP_FRAMES};

        fn rows(play: &Play) -> Vec<String> {
            rows_sized(play, 80)
        }

        /// The screen's rows at `width` by 24.
        fn rows_sized(play: &Play, width: u16) -> Vec<String> {
            let palette = crate::Palette::new(crate::ColorMode::TrueColor);
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, 24)).unwrap();
            terminal
                .draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
                .unwrap();
            let buf = terminal.backend().buffer();
            (0..24)
                .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect())
                .collect()
        }

        fn with_motion(mut play: Play, motion: Motion) -> Play {
            play.set_options(Options {
                motion,
                ..Options::default()
            });
            play
        }

        #[test]
        fn the_title_log_scrolls_unless_still() {
            let mut play = with_motion(titled(5), Motion::Full);
            assert!(play.is_animating());
            play.tick(0);
            let first = rows(&play)[0].clone();
            play.tick(1600);
            assert_ne!(rows(&play)[0], first, "a line on after 1.6 s");
            let mut still = with_motion(titled(5), Motion::Still);
            assert!(!still.is_animating());
            still.tick(0);
            let before = rows(&still);
            still.tick(5000);
            assert_eq!(rows(&still), before);
        }

        #[test]
        fn a_new_depth_sweeps_in_from_the_left() {
            let mut play = Play::new(3);
            // A character a tile, in the crafted letters look.
            play.set_options(crate::options::Options {
                look: crate::options::Look::Letters,
                ..play.options()
            });
            play.skip_to(2);
            play.effects_mut().push(Effect::DepthCard { depth: 2 });
            play.tick(0);
            let swept = |row: &str| row.chars().skip(46).take(7).all(|c| c == ' ');
            // Frame 0: only the first tenth of the map is there; the rest
            // (between the card and the panel, here) is blank.
            // A character a tile (below the close-up's 80x24).
            let frame0 = rows_sized(&play, 79);
            assert!(frame0.iter().take(20).all(|r| swept(r)), "{frame0:#?}");
            assert!(frame0.iter().any(|r| r.contains('▐')));
            // Past the sweep, the map is whole again under the card.
            let ms = play.effects().rate().interval_ms() * (SWEEP_FRAMES + 1);
            play.tick(ms);
            assert!(rows_sized(&play, 79).iter().all(|r| !r.contains('▐')));
        }

        #[test]
        fn a_dying_bug_dissolves_where_it_stood() {
            let mut play = Play::new(3);
            // A character a tile, in the crafted letters look.
            play.set_options(crate::options::Options {
                look: crate::options::Look::Letters,
                ..play.options()
            });
            let at = play.game().player_pos().step(Dir::E);
            play.effects_mut().push(Effect::Burst {
                at,
                tone: crate::fx::Tone::Bug,
                seed: 1,
            });
            play.tick(0);
            let text = rows(&play).join("\n");
            assert!(text.contains('▓'), "{text}");
        }

        #[test]
        fn glitches_and_phases_hold_still_when_motion_is_off() {
            let mut fx = crate::Effects::default();
            fx.reseed(9);
            fx.tick(1234);
            let at = Pos::new(4, 4);
            let glitched = (0..200)
                .filter(|i| fx.glitch(Pos::new(*i, 3)).is_some())
                .count();
            assert!(
                (10..50).contains(&glitched),
                "about one in eight: {glitched}"
            );
            assert_eq!(
                fx.glitch(at),
                fx.glitch(at),
                "the same clock, the same glitch"
            );
            assert!(fx.phase(10) > 0);
            fx.set_motion(Motion::Still);
            assert_eq!(fx.phase(10), 0);
            assert!((0..200).all(|i| fx.glitch(Pos::new(i, 3)).is_none()));
        }
    }

    mod roles {
        use super::*;

        fn picker_screen(play: &Play) -> ratatui::Terminal<ratatui::backend::TestBackend> {
            let palette = crate::Palette::new(crate::ColorMode::TrueColor);
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
            terminal
                .draw(|f| f.render_widget(crate::GameView::of(play, palette), f.area()))
                .unwrap();
            terminal
        }

        /// Feature p4-roles: a session asks for a role before the run, and
        /// again after it, with the last pick first.
        #[test]
        fn the_picker_starts_the_run_as_the_chosen_role() {
            let mut play = choosing(7);
            assert_eq!(play.mode(), Mode::PickRole { selected: 0 });
            insta::assert_snapshot!("role_picker", picker_screen(&play).backend());
            play.key(Key::Down, || unreachable!());
            play.key(Key::Down, || unreachable!());
            assert_eq!(play.mode(), Mode::PickRole { selected: 2 });
            play.key(Key::Enter, || unreachable!());
            assert_eq!(play.mode(), Mode::Play);
            assert_eq!(play.game().role(), Some(Role::Sre));
            assert_eq!(play.game().seed(), 7);
            assert_eq!(play.game().tool(), Some(ItemKind::FireExtinguisher));
            // After the run, the picker comes back on the SRE.
            play.restart(8);
            assert_eq!(play.mode(), Mode::PickRole { selected: 2 });
            play.key(Key::Char('4'), || unreachable!());
            assert_eq!(play.game().role(), Some(Role::Data));
            assert_eq!(play.game().seed(), 8);
        }

        /// Feature p4-roles: `s` uses the skill; Hot Reload asks for its bug
        /// with a cursor first.
        #[test]
        fn the_skill_key_uses_the_skill() {
            let mut play = choosing(7);
            play.key(Key::Char('2'), || unreachable!());
            play.key(Key::Char('s'), || unreachable!());
            assert!(play.game().retry_armed());
            assert!(last_row(&play).contains("Retry 29"), "{}", last_row(&play));

            let mut play = choosing(7);
            play.key(Key::Char('1'), || unreachable!());
            play.key(Key::Char('s'), || unreachable!());
            assert!(matches!(play.mode(), Mode::Swap { .. }));
            play.key(Key::Esc, || unreachable!());
            assert_eq!(play.mode(), Mode::Play);
            assert_eq!(play.game().skill_cooldown(), 0, "cancelled");
        }

        /// A click on the picker leaves it open: only a role starts the run.
        #[test]
        fn a_click_on_the_picker_picks_nothing() {
            let mut play = choosing(7);
            play.mouse(
                crate::input::Mouse {
                    col: 10,
                    row: 5,
                    kind: crate::input::MouseKind::Clicked,
                },
                ratatui::layout::Rect::new(0, 0, 80, 24),
            );
            assert_eq!(play.mode(), Mode::PickRole { selected: 0 });
            assert_eq!(play.game().role(), None);
        }

        /// Feature p5-seeds: `s` in the picker takes a seed code, and the
        /// run starts from it; a code that does not read says why and
        /// changes nothing.
        #[test]
        fn a_typed_seed_code_starts_that_dungeon() {
            let typed = |play: &mut Play, text: &str| {
                for c in text.chars() {
                    play.key(Key::Char(c), || unreachable!());
                }
            };
            let mut play = choosing(7);
            assert!(
                last_row(&play).contains("seed 0000-0007"),
                "{}",
                last_row(&play)
            );
            play.key(Key::Down, || unreachable!());
            play.key(Key::Char('s'), || unreachable!());
            assert_eq!(play.mode(), Mode::EnterSeed { selected: 1 });
            typed(&mut play, "kq3m-7xtu");
            play.key(Key::Enter, || unreachable!());
            assert_eq!(
                play.mode(),
                Mode::EnterSeed { selected: 1 },
                "U is in no code"
            );
            assert_eq!(play.game().seed(), 7);
            assert!(play.seed_note().unwrap().contains("'u'"));
            insta::assert_snapshot!("seed_refused", picker_screen(&play).backend());
            play.key(Key::Backspace, || unreachable!());
            assert_eq!(play.seed_note(), None, "an edit clears the note");
            typed(&mut play, "a");
            assert_eq!(play.seed_entry(), "kq3m-7xta");
            play.key(Key::Enter, || unreachable!());
            let want = seed::parse("KQ3M-7XTA").unwrap();
            assert_eq!(play.mode(), Mode::PickRole { selected: 1 });
            assert_eq!(play.game().seed(), want);
            assert_eq!(play.seed_note(), Some("Seed set: KQ3M-7XTA."));
            // Esc leaves the seed as it was.
            play.key(Key::Char('s'), || unreachable!());
            typed(&mut play, "2222-2222");
            play.key(Key::Esc, || unreachable!());
            assert_eq!(play.game().seed(), want);
            play.key(Key::Enter, || unreachable!());
            assert_eq!(play.game().role(), Some(Role::ALL[1]));
            assert_eq!(play.game().seed(), want);
            // The same dungeon as a session started from that seed: what a
            // terminal, SSH and the web each do with `--seed` or the picker.
            let mut direct = choosing(want);
            direct.key(Key::Char('2'), || unreachable!());
            assert_eq!(direct.game().player_pos(), play.game().player_pos());
            let map = |p: &Play| {
                let m = p.game().map();
                (0..m.height())
                    .flat_map(|y| (0..m.width()).map(move |x| Pos::new(x, y)))
                    .map(|at| m.tile(at))
                    .collect::<Vec<_>>()
            };
            assert_eq!(map(&direct), map(&play));
            assert!(
                last_row(&play).contains("seed KQ3M-7XTA"),
                "{}",
                last_row(&play)
            );
        }

        /// On the smallest screen, every role and its skill can still be
        /// read by moving the selection.
        #[test]
        fn the_picker_fits_the_smallest_screen() {
            let mut play = choosing(7);
            for (i, role) in Role::ALL.iter().enumerate() {
                assert_eq!(play.mode(), Mode::PickRole { selected: i });
                let palette = crate::Palette::new(crate::ColorMode::TrueColor);
                let mut terminal =
                    ratatui::Terminal::new(ratatui::backend::TestBackend::new(40, 10)).unwrap();
                terminal
                    .draw(|f| f.render_widget(crate::GameView::of(&play, palette), f.area()))
                    .unwrap();
                let screen = format!("{}", terminal.backend());
                assert!(screen.contains(role.name()), "{screen}");
                assert!(screen.contains(role.skill()), "{screen}");
                let last = role.skill_description().rsplit(' ').next().unwrap();
                assert!(screen.contains(last), "{screen}");
                play.key(Key::Down, || unreachable!());
            }
        }

        /// The skill's own key confirms Hot Reload, wherever it is bound;
        /// a letter bound to a move moves the cursor.
        #[test]
        fn swap_confirms_with_the_skill_key_as_bound() {
            use crate::keymap::{Binding, Keymap};
            let mut keymap = Keymap::default();
            keymap.bind(Binding::Skill, Key::Char('v')).unwrap();
            keymap
                .bind(Binding::Move(root_cause_core::Dir::E), Key::Char('s'))
                .unwrap();
            let mut play = choosing(7);
            play.set_keymap(keymap);
            play.key(Key::Char('1'), || unreachable!());
            play.key(Key::Char('v'), || unreachable!());
            let Mode::Swap { cursor } = play.mode() else {
                panic!("z asks for a bug");
            };
            play.key(Key::Char('s'), || unreachable!());
            assert_eq!(
                play.mode(),
                Mode::Swap {
                    cursor: cursor.step(root_cause_core::Dir::E)
                }
            );
            play.key(Key::Char('v'), || unreachable!());
            assert_eq!(play.mode(), Mode::Play);
        }

        /// A plain session, as tests and the sandbox use, has no picker and
        /// no role.
        #[test]
        fn a_plain_session_has_no_role() {
            let play = Play::new(7);
            assert_eq!(play.mode(), Mode::Play);
            assert_eq!(play.game().role(), None);
        }
    }
}
