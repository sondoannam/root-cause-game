//! Effects: short animations of what just happened, drawn over the map.
//!
//! A [`Play`](crate::Play) session turns the events of each action into
//! effects and keeps them here. The front end owns the clock: it calls
//! [`Effects::tick`] with the time before each draw and redraws every
//! [`FrameRate::interval_ms`] while [`Effects::is_busy`]. Nothing here reads
//! a clock or the game's random streams, so a run plays the same with
//! effects on or off (decision 0004), and a key press never waits for an
//! effect: the session skips whatever is in flight before it acts
//! (decision 0007).

use crate::options::Speed;
use root_cause_core::rng::{GameRng, Stream};
use root_cause_core::{Dir, Event, Game, ItemKind, Kind, Pos, Role};

/// How often a surface may draw a new animation frame (decision 0007).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameRate {
    fps: u32,
}

impl FrameRate {
    /// The local terminal and the browser: 30 frames per second.
    pub const LOCAL: Self = Self { fps: 30 };
    /// SSH, where every byte crosses the network: 20 frames per second.
    pub const SSH: Self = Self { fps: 20 };

    /// Frames per second.
    pub const fn fps(self) -> u32 {
        self.fps
    }

    /// Milliseconds between two frames, rounded up so the cap holds.
    pub const fn interval_ms(self) -> u64 {
        1000_u64.div_ceil(self.fps as u64)
    }

    /// The frame, counted from 0, that `elapsed_ms` after an effect started
    /// falls in.
    const fn frame(self, elapsed_ms: u64) -> u64 {
        elapsed_ms * self.fps as u64 / 1000
    }
}

/// Most bytes one animation frame may send over SSH (decision 0007). An
/// effect whose frame costs more is cut short.
pub const SSH_FRAME_BUDGET: usize = 8 * 1024;

/// Whether effects move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Motion {
    /// Effects play.
    #[default]
    Full,
    /// Every effect takes its still form: none at all, and fire burns
    /// steadily. The message log already says what happened.
    Still,
}

/// What a burst of particles is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// A bug coming apart.
    Bug,
    /// A package breaking.
    Package,
}

/// Particles in a [`Effect::Burst`].
pub const BURST_PARTICLES: u32 = 6;

/// How many frames a depth card stays up: under two seconds at either
/// frame rate.
pub const DEPTH_CARD_FRAMES: u64 = 36;

/// How many of a depth card's first frames sweep the new map in, left to
/// right.
pub const SWEEP_FRAMES: u64 = 10;

/// How many of a depth card's first frames the close-up spends melting the
/// old floor away as a diff: under a second at either frame rate.
pub const MELT_FRAMES: u64 = 18;

/// How many frames a dying bug takes to come apart close up.
pub const DISSOLVE_FRAMES: u64 = 6;

/// How many frames the kernel panic of a death takes close up: about 1.2 s
/// locally (feature `p8-death`).
pub const PANIC_FRAMES: u64 = 36;

/// The panic's frame by which the board has fallen apart and the panic
/// screen starts typing its stack trace.
pub const PANIC_BREAK: u64 = 27;

/// How many frames the green build of a win takes: 2 s locally (feature
/// `p8-win`).
pub const BUILD_FRAMES: u64 = 60;

/// How long the still form of a win, the floor green and unmoving, stays
/// before the exit screen.
pub const BUILD_STILL_FRAMES: u64 = 15;

/// One effect, in map coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Someone was hit on this tile. The player's tile blinks twice.
    HitFlash {
        /// The tile.
        at: Pos,
        /// Whether it was the player.
        player: bool,
    },
    /// The player was hurt: the map tints red for a moment, or its edges
    /// pulse where a full tint costs too much (SSH, 16 colors).
    Hurt,
    /// Something thrown flies from `from` to `to`.
    Flight {
        /// Where it left.
        from: Pos,
        /// Where it lands.
        to: Pos,
        /// What it is.
        item: ItemKind,
    },
    /// A NullPointer's jump leaves a fading line behind it.
    Trail {
        /// Where it jumped from.
        from: Pos,
        /// Where it landed.
        to: Pos,
    },
    /// Particles fly out of a tile: a bug dying, a package breaking.
    Burst {
        /// The tile.
        at: Pos,
        /// What they look like.
        tone: Tone,
        /// Picks each particle's direction; drawn from the cosmetic stream.
        seed: u32,
    },
    /// A dying bug's sprite coming apart into pixels that drift up and
    /// fade (close up; a character a tile, the [`Effect::Burst`] shows it).
    Dissolve {
        /// The tile.
        at: Pos,
        /// What it was.
        kind: Kind,
        /// Picks where each pixel goes; drawn from the cosmetic stream.
        seed: u32,
    },
    /// The player's death as a kernel panic, close up: the board freezes
    /// and splits its colors, slips while memory garbage flickers, falls
    /// apart, then the panic screen types its stack trace. Never over SSH
    /// (decision 0008); a still screen goes straight to the panic screen.
    Panic {
        /// Picks the glitches and how the board falls; from the cosmetic
        /// stream.
        seed: u32,
    },
    /// A win as a green build: the Root Cause rises apart in green pixels,
    /// a green wave sweeps the floor, a pipeline ticks green while checks
    /// fall, then the exit screen. Over SSH only the pipeline ticks; under
    /// still motion the floor shows green for a moment, unmoving.
    Build {
        /// Where the Root Cause was.
        at: Pos,
        /// Picks where its pixels go and where checks fall; from the
        /// cosmetic stream.
        seed: u32,
        /// The still form.
        still: bool,
    },
    /// Rollback: the player rewound from `from` to `to`, back to the HP they
    /// had then; the board turns to tape, ghosts slide back and the HP
    /// counts back from `hp`, what the player had before.
    Rewind {
        /// Where the player stood.
        from: Pos,
        /// Where the rewind put them.
        to: Pos,
        /// Their HP before the rewind.
        hp: i32,
    },
    /// Query: a ring runs out from `at` through the walls and outlines
    /// every bug on the depth.
    Scan {
        /// Where it starts: the player.
        at: Pos,
    },
    /// Hot Reload: the player at `from` and the `bug` at `to` swap places,
    /// their pixels flying across.
    Swap {
        /// Where the player stood.
        from: Pos,
        /// Where the bug stood, where the player is now.
        to: Pos,
        /// The bug.
        bug: Kind,
    },
    /// Retry: the player's blow on `at` lands a second time, an echo from
    /// `from`.
    Echo {
        /// Where the player stands.
        from: Pos,
        /// The target's tile.
        at: Pos,
    },
    /// A card naming the layer the player just reached, over the map for a
    /// moment. Any key takes it away, like every effect.
    DepthCard {
        /// The depth reached.
        depth: u32,
    },
}

impl Effect {
    /// How many frames the effect lasts.
    pub fn frames(self) -> u64 {
        match self {
            Self::HitFlash { player: false, .. } | Self::Hurt => 2,
            Self::HitFlash { player: true, .. } => 4,
            Self::Trail { .. } => 3,
            Self::Burst { .. } => 4,
            Self::Dissolve { .. } => DISSOLVE_FRAMES,
            Self::DepthCard { .. } => DEPTH_CARD_FRAMES,
            Self::Panic { .. } => PANIC_FRAMES,
            Self::Rewind { .. } => crate::skillfx::REWIND_FRAMES,
            Self::Scan { .. } => crate::skillfx::SCAN_FRAMES,
            Self::Swap { .. } => crate::skillfx::SWAP_FRAMES,
            Self::Echo { .. } => crate::skillfx::ECHO_FRAMES,
            Self::Build { still: false, .. } => BUILD_FRAMES,
            Self::Build { still: true, .. } => BUILD_STILL_FRAMES,
            Self::Flight { from, to, .. } => {
                let (len, step) = flight_steps(from, to);
                len.div_ceil(step).max(1)
            }
        }
    }

    /// Where a flight is on `frame`.
    pub fn flight_at(from: Pos, to: Pos, frame: u64) -> Pos {
        let (len, step) = flight_steps(from, to);
        let path = from.line_to(to);
        let index = (frame + 1).saturating_mul(step).min(len);
        usize::try_from(index)
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| path.get(i))
            .copied()
            .unwrap_or(to)
    }

    /// The particles of a burst seeded `seed`, on `frame`: each one's tile
    /// and whether it is still bright.
    pub fn particles(at: Pos, seed: u32, frame: u64) -> impl Iterator<Item = (Pos, bool)> {
        let reach = if frame < 2 { 1 } else { 2 };
        // Six of the eight directions, each once: a random start, then
        // steps of three, which visit all eight before repeating.
        let start = mix(u64::from(seed), 0) % 8;
        (0..BURST_PARTICLES).map(move |i| {
            let dir = Dir::ALL[((start + 3 * u64::from(i)) % 8) as usize];
            let mut p = at;
            for _ in 0..reach {
                p = p.step(dir);
            }
            (p, frame < 2)
        })
    }
}

/// A flight's length in tiles and how many tiles it covers a frame: never
/// more than five frames, so a throw lands within a sixth of a second.
fn flight_steps(from: Pos, to: Pos) -> (u64, u64) {
    let len = u64::try_from(from.chebyshev(to)).unwrap_or(0);
    (len, len.div_ceil(5).max(1))
}

/// A well-mixed 64-bit hash of two values (SplitMix64's finalizer), for
/// cosmetic choices that must be the same every time they are drawn.
const fn mix(a: u64, b: u64) -> u64 {
    let mut z = a ^ b.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[derive(Clone, Copy, Debug)]
struct Running {
    effect: Effect,
    /// When the first frame showed, or `None` until the next tick.
    started: Option<u64>,
    /// Frames to wait before showing, so what a throw does shows when it
    /// lands.
    delay: u64,
}

/// The effects in flight for one session.
#[derive(Clone, Debug)]
pub struct Effects {
    rate: FrameRate,
    motion: Motion,
    now: u64,
    running: Vec<Running>,
    /// Under still motion, the hit marks of the last action: they stay,
    /// unmoving, until the next key.
    held: Vec<Effect>,
    cut: u32,
    cosmetic: GameRng,
    seed: u64,
    speed: Speed,
    /// The player's HP before the action being recorded, for Rollback's
    /// count back.
    hp_before: i32,
}

impl Default for Effects {
    fn default() -> Self {
        Self::new(FrameRate::LOCAL)
    }
}

impl Effects {
    /// No effects yet, animated at `rate`.
    pub fn new(rate: FrameRate) -> Self {
        Self {
            rate,
            motion: Motion::Full,
            now: 0,
            running: Vec::new(),
            held: Vec::new(),
            cut: 0,
            cosmetic: GameRng::new(0, Stream::Cosmetic),
            seed: 0,
            speed: Speed::Normal,
            hp_before: 0,
        }
    }

    /// Draws cosmetic choices from the run's cosmetic stream, which no rule
    /// reads (decision 0004).
    pub fn reseed(&mut self, seed: u64) {
        self.seed = seed;
        self.cosmetic = GameRng::new(seed, Stream::Cosmetic);
    }

    /// The frame rate this surface animates at.
    pub const fn rate(&self) -> FrameRate {
        self.rate
    }

    /// Changes the frame rate.
    pub const fn set_rate(&mut self, rate: FrameRate) {
        self.rate = rate;
    }

    /// How fast effects play.
    pub const fn speed(&self) -> Speed {
        self.speed
    }

    /// Plays effects slower or faster. The frame rate stays the same; an
    /// effect just takes more or fewer frames.
    pub const fn set_speed(&mut self, speed: Speed) {
        self.speed = speed;
    }

    /// Whether effects move.
    pub const fn motion(&self) -> Motion {
        self.motion
    }

    /// Sets whether effects move. Going still drops what is in flight.
    pub fn set_motion(&mut self, motion: Motion) {
        self.motion = motion;
        self.running.clear();
        self.held.clear();
    }

    /// Starts `effect` at the next tick.
    pub fn push(&mut self, effect: Effect) {
        self.push_after(effect, 0);
    }

    /// Starts `effect` `delay` frames after the next tick.
    /// The same effect asked for twice before the next tick (two bugs
    /// hitting the player in one turn) plays once.
    pub fn push_after(&mut self, effect: Effect, delay: u64) {
        let queued = self
            .running
            .iter()
            .any(|r| r.started.is_none() && r.effect == effect && r.delay == delay);
        match self.motion {
            Motion::Full if queued => {}
            Motion::Full => self.running.push(Running {
                effect,
                started: None,
                delay,
            }),
            // The static form of a hit: its mark, held still. Everything
            // else either leaves its result on the map (a landed item, a
            // gone bug) or is only movement.
            // A win still gets its green floor, unmoving, before the exit
            // screen: the one still form that is not a mark.
            Motion::Still if matches!(effect, Effect::Build { .. }) => {
                if let Effect::Build { at, seed, .. } = effect {
                    self.running.push(Running {
                        effect: Effect::Build {
                            at,
                            seed,
                            still: true,
                        },
                        started: None,
                        delay,
                    });
                }
            }
            // Rollback's ring, Hot Reload's flash and Retry's "x2" stay,
            // still, until the next key, like a hit's mark.
            Motion::Still
                if matches!(
                    effect,
                    Effect::Rewind { .. } | Effect::Swap { .. } | Effect::Echo { .. }
                ) =>
            {
                if !self.held.contains(&effect) {
                    self.held.push(effect);
                }
            }
            Motion::Still => {
                if let Effect::HitFlash { at, .. } = effect {
                    let mark = Effect::HitFlash { at, player: false };
                    if !self.held.contains(&mark) {
                        self.held.push(mark);
                    }
                }
            }
        }
    }

    /// Drops every effect in flight and every held mark: a key was pressed.
    pub fn skip(&mut self) {
        self.running.clear();
        self.held.clear();
    }

    /// Drops every effect in flight because its frame was too costly to
    /// send (see [`SSH_FRAME_BUDGET`]), and counts it.
    pub fn cut_short(&mut self) {
        if !self.running.is_empty() {
            self.cut = self.cut.saturating_add(1);
        }
        self.running.clear();
    }

    /// How many times effects were cut short for cost.
    pub const fn times_cut(&self) -> u32 {
        self.cut
    }

    /// Moves the clock to `now_ms`: new effects start, finished ones go.
    pub fn tick(&mut self, now_ms: u64) {
        self.now = now_ms;
        let (rate, speed) = (self.rate, self.speed);
        self.running.retain_mut(|r| {
            let started = *r.started.get_or_insert(now_ms);
            rate.frame(speed.scale(now_ms.saturating_sub(started))) < r.delay + r.effect.frames()
        });
    }

    /// How long `effect` plays in real time at this rate and speed, in
    /// milliseconds.
    pub fn lasts_ms(&self, effect: Effect) -> u64 {
        let ms = effect.frames() * 1000 / u64::from(self.rate.fps);
        match self.speed {
            Speed::Slow => ms * 2,
            Speed::Normal => ms,
            Speed::Fast => ms / 2,
        }
    }

    /// The effect that ends a run, if one is waiting or playing.
    pub fn ending(&self) -> Option<Effect> {
        self.running
            .iter()
            .map(|r| r.effect)
            .find(|e| matches!(e, Effect::Panic { .. } | Effect::Build { .. }))
    }

    /// Whether anything is still animating, so the front end should draw
    /// again after [`FrameRate::interval_ms`].
    pub fn is_busy(&self) -> bool {
        !self.running.is_empty()
    }

    /// The effects to draw now, each with the frame it is on. An effect
    /// pushed since the last tick is on frame 0; one still waiting out its
    /// delay is left out.
    /// Held marks are always on frame 0.
    pub fn active(&self) -> impl Iterator<Item = (Effect, u64)> + '_ {
        let held = self.held.iter().map(|e| (*e, 0));
        held.chain(self.running.iter().filter_map(|r| {
            let elapsed = r.started.map_or(0, |s| {
                self.rate
                    .frame(self.speed.scale(self.now.saturating_sub(s)))
            });
            elapsed.checked_sub(r.delay).map(|frame| (r.effect, frame))
        }))
    }

    /// How many times `per_second` steps have passed on the effect clock;
    /// always 0 on a still screen, so nothing that reads it moves.
    pub fn phase(&self, per_second: u64) -> u64 {
        if self.motion == Motion::Still {
            return 0;
        }
        self.rate.frame(self.speed.scale(self.now)) * per_second / u64::from(self.rate.fps)
    }

    /// The glyph a glitch puts on `at` now, if any: about one cell in
    /// eight, changing eight times a second. None on a still screen.
    pub fn glitch(&self, at: Pos) -> Option<char> {
        if self.motion == Motion::Still {
            return None;
        }
        let tile = (u64::from(at.x.unsigned_abs()) << 32) | u64::from(at.y.unsigned_abs());
        let h = mix(self.seed ^ self.phase(8).rotate_left(17), tile);
        h.is_multiple_of(8).then(|| {
            let glyphs = ['▓', '▒', '░', '#', '%', '&', '¿'];
            glyphs[usize::try_from((h >> 8) % 7).unwrap_or(0)]
        })
    }

    /// Whether the fire on `at` shows its other flame now. Flames change
    /// ten times a second; a still screen never flickers.
    pub fn flicker(&self, at: Pos) -> bool {
        if self.motion == Motion::Still {
            return false;
        }
        let phase = self.rate.frame(self.speed.scale(self.now)) * 10 / u64::from(self.rate.fps);
        let tile = (u64::from(at.x.unsigned_abs()) << 32) | u64::from(at.y.unsigned_abs());
        mix(self.seed ^ phase, tile).is_multiple_of(4)
    }

    /// The effects of a role's skill in `events`, and Retry's second blow.
    fn record_skill(&mut self, game: &Game, events: &[Event], delay: u64) {
        let player = game.player();
        let me = game.player_pos();
        let moved = events.iter().find_map(|e| match *e {
            Event::Moved { entity, from, to } if entity == player => Some((from, to)),
            _ => None,
        });
        for event in events {
            let Event::Skilled { role } = *event else {
                continue;
            };
            match (role, moved) {
                (Role::Sre, Some((from, to))) => self.push_after(
                    Effect::Rewind {
                        from,
                        to,
                        hp: self.hp_before,
                    },
                    delay,
                ),
                (Role::Data, _) => self.push_after(Effect::Scan { at: me }, delay),
                (Role::Frontend, Some((from, to))) => {
                    // The bug is the one moved the other way (it may have
                    // walked on since).
                    let bug = events.iter().find_map(|e| match *e {
                        Event::Moved {
                            entity,
                            from: f,
                            to: t,
                        } if entity != player && f == to && t == from => {
                            game.entity(entity).map(|e| e.kind)
                        }
                        _ => None,
                    });
                    if let Some(bug) = bug {
                        self.push_after(Effect::Swap { from, to, bug }, delay);
                    }
                }
                _ => {}
            }
        }
        // Retry: the same target hit twice by the player in one action.
        let hits: Vec<Pos> = events
            .iter()
            .filter_map(|e| match *e {
                Event::Attacked { attacker, at, .. } if attacker == player => Some(at),
                _ => None,
            })
            .collect();
        if let Some(at) = hits
            .iter()
            .enumerate()
            .find_map(|(i, a)| hits[i + 1..].contains(a).then_some(*a))
        {
            self.push_after(Effect::Echo { from: me, at }, delay);
        }
    }

    /// The player's HP before the next action, so Rollback can count back
    /// from it.
    pub const fn note_hp(&mut self, hp: i32) {
        self.hp_before = hp;
    }

    /// Turns what an action did into effects. Only what the player could
    /// see gets one. When the player threw something, the rest waits until
    /// it lands.
    pub fn record(&mut self, game: &Game, events: &[Event]) {
        let player = game.player();
        let me = game.player_pos();
        let seen = |p: Pos| game.visible().is_visible(p);
        let flight = events.iter().find_map(|e| match *e {
            Event::Thrown { item, to } => Some((item, to)),
            Event::Shattered { package, at } => Some((ItemKind::Package(package), at)),
            _ => None,
        });
        // Thrown from where the player stood before a conveyor carried them.
        let thrown_from = events
            .iter()
            .find_map(|e| match *e {
                Event::Conveyed { entity, from, .. } if entity == player => Some(from),
                _ => None,
            })
            .unwrap_or(me);
        let delay = flight.map_or(0, |(item, to)| {
            let effect = Effect::Flight {
                from: thrown_from,
                to,
                item,
            };
            self.push(effect);
            effect.frames()
        });
        self.record_skill(game, events, delay);
        for event in events {
            match *event {
                Event::Attacked { target, at, .. } => {
                    let is_player = target == player;
                    if is_player || seen(at) {
                        self.push_after(
                            Effect::HitFlash {
                                at,
                                player: is_player,
                            },
                            delay,
                        );
                    }
                    if is_player {
                        self.push_after(Effect::Hurt, delay);
                    }
                }
                Event::Burned { entity, .. } | Event::Denied { entity, .. } if entity == player => {
                    self.push_after(Effect::Hurt, delay);
                }
                Event::Died {
                    entity, at, kind, ..
                } if entity != player && seen(at) => {
                    let seed = self.cosmetic.next_u32();
                    self.push_after(
                        Effect::Burst {
                            at,
                            tone: Tone::Bug,
                            seed,
                        },
                        delay,
                    );
                    self.push_after(Effect::Dissolve { at, kind, seed }, delay);
                }
                Event::Shattered { at, .. } if seen(at) => {
                    let seed = self.cosmetic.next_u32();
                    self.push_after(
                        Effect::Burst {
                            at,
                            tone: Tone::Package,
                            seed,
                        },
                        delay,
                    );
                }
                Event::Blinked { from, to, .. } if seen(from) || seen(to) => {
                    self.push_after(Effect::Trail { from, to }, delay);
                }
                Event::Descended { depth } => self.push(Effect::DepthCard { depth }),
                // The run ends in a kernel panic, locally and in the browser
                // (decision 0008 keeps whole-board effects off SSH).
                Event::Died {
                    entity,
                    kind: Kind::Player,
                    ..
                } if entity == player && self.rate != FrameRate::SSH => {
                    let seed = self.cosmetic.next_u32();
                    self.push_after(Effect::Panic { seed }, delay);
                }
                // The run ends in a green build, from where the Root Cause
                // fell.
                Event::Won => {
                    let at = events
                        .iter()
                        .find_map(|e| match *e {
                            Event::Died {
                                kind: Kind::RootCause,
                                at,
                                ..
                            } => Some(at),
                            _ => None,
                        })
                        .unwrap_or(me);
                    let seed = self.cosmetic.next_u32();
                    self.push_after(
                        Effect::Build {
                            at,
                            seed,
                            still: false,
                        },
                        delay,
                    );
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLASH: Effect = Effect::HitFlash {
        at: Pos::new(1, 1),
        player: false,
    };

    #[test]
    fn a_death_panics_locally_but_not_over_ssh_or_when_still() {
        let game = Game::sandbox(42).unwrap();
        let died = [Event::Died {
            entity: game.player(),
            kind: Kind::Player,
            killer: root_cause_core::Cause::Fire,
            at: game.player_pos(),
        }];
        let ended = |rate: FrameRate, motion: Motion| {
            let mut fx = Effects::new(rate);
            fx.set_motion(motion);
            fx.record(&game, &died);
            fx.ending()
        };
        assert!(matches!(
            ended(FrameRate::LOCAL, Motion::Full),
            Some(Effect::Panic { .. })
        ));
        assert_eq!(ended(FrameRate::SSH, Motion::Full), None, "decision 0008");
        assert_eq!(
            ended(FrameRate::LOCAL, Motion::Still),
            None,
            "straight to the screen"
        );
    }

    #[test]
    fn a_win_builds_everywhere_still_when_motion_is_off() {
        let game = Game::sandbox(42).unwrap();
        let boss = Pos::new(9, 4);
        let won = [
            Event::Died {
                entity: game.player(),
                kind: Kind::RootCause,
                killer: root_cause_core::Cause::Fire,
                at: boss,
            },
            Event::Won,
        ];
        let ended = |rate: FrameRate, motion: Motion| {
            let mut fx = Effects::new(rate);
            fx.set_motion(motion);
            fx.record(&game, &won[1..]);
            let mut with_boss = Effects::new(rate);
            with_boss.set_motion(motion);
            with_boss.record(&game, &won);
            (fx.ending(), with_boss.ending())
        };
        let (_, local) = ended(FrameRate::LOCAL, Motion::Full);
        assert!(matches!(local, Some(Effect::Build { at, still: false, .. }) if at == boss));
        let (alone, _) = ended(FrameRate::LOCAL, Motion::Full);
        assert!(
            matches!(alone, Some(Effect::Build { at, .. }) if at == game.player_pos()),
            "from the player when the fall is not in the events"
        );
        let (_, ssh) = ended(FrameRate::SSH, Motion::Full);
        assert!(
            matches!(ssh, Some(Effect::Build { still: false, .. })),
            "the strip ticks over SSH"
        );
        let (_, still) = ended(FrameRate::LOCAL, Motion::Still);
        assert!(matches!(still, Some(Effect::Build { still: true, .. })));
    }

    /// Feature p8-skills: each skill's events start its effect, on a fixed
    /// clock, and each has a still form.
    #[test]
    fn each_skill_starts_its_effect() {
        // A bug in sight a few tiles off, swapped with by Hot Reload.
        let (game, events, me, bug, kind) = (0..50)
            .find_map(|seed| {
                let mut game = Game::new_run_as(seed, Role::Frontend);
                let me = game.player_pos();
                let at = [Pos::new(me.x + 3, me.y), Pos::new(me.x - 3, me.y)]
                    .into_iter()
                    .find(|p| game.map().tile(*p).is_walkable() && game.visible().is_visible(*p))?;
                game.put_bug(Kind::Heisenbug, at, false);
                let events = game.apply(root_cause_core::Action::Skill { at: Some(at) });
                events
                    .contains(&Event::Skilled {
                        role: Role::Frontend,
                    })
                    .then_some((game, events, me, at, Kind::Heisenbug))
            })
            .expect("a run with room for a bug in sight");
        let recorded = |game: &Game, events: &[Event], motion: Motion| {
            let mut fx = Effects::new(FrameRate::LOCAL);
            fx.set_motion(motion);
            fx.note_hp(3);
            fx.record(game, events);
            fx.tick(0);
            fx.tick(100);
            fx.active().collect::<Vec<_>>()
        };
        // Hot Reload: the player and the bug trade places.
        assert_eq!(
            recorded(&game, &events, Motion::Full),
            vec![(
                Effect::Swap {
                    from: me,
                    to: bug,
                    bug: kind
                },
                3
            )]
        );
        assert_eq!(
            recorded(&game, &events, Motion::Still),
            vec![(
                Effect::Swap {
                    from: me,
                    to: bug,
                    bug: kind
                },
                0
            )],
            "still: the flash, held"
        );
        let now = game.player_pos();
        let back = Pos::new(now.x - 3, now.y);
        let sre = [
            Event::Moved {
                entity: game.player(),
                from: back,
                to: now,
            },
            Event::Skilled { role: Role::Sre },
        ];
        assert_eq!(
            recorded(&game, &sre, Motion::Full),
            vec![(
                Effect::Rewind {
                    from: back,
                    to: now,
                    hp: 3
                },
                3
            )],
            "from the HP before the action"
        );
        let data = [Event::Skilled { role: Role::Data }];
        assert_eq!(
            recorded(&game, &data, Motion::Full),
            vec![(Effect::Scan { at: now }, 3)]
        );
        assert_eq!(
            recorded(&game, &data, Motion::Still),
            vec![],
            "still: the outlines alone"
        );
        // Retry: the same tile hit twice by the player in one action.
        let blow = Event::Attacked {
            attacker: game.player(),
            attacker_kind: Kind::Player,
            target: game.player(),
            target_kind: Kind::NullPointer,
            damage: 1,
            at: bug,
        };
        let once = recorded(&game, &[blow], Motion::Full);
        assert!(once.iter().all(|(e, _)| !matches!(e, Effect::Echo { .. })));
        let twice = recorded(&game, &[blow, blow], Motion::Full);
        assert!(twice.contains(&(Effect::Echo { from: now, at: bug }, 3)));
        let still = recorded(&game, &[blow, blow], Motion::Still);
        assert!(
            still.contains(&(Effect::Echo { from: now, at: bug }, 0)),
            "the x2, held"
        );
    }

    #[test]
    fn frame_rates_follow_decision_0007() {
        assert_eq!(FrameRate::LOCAL.interval_ms(), 34);
        assert_eq!(FrameRate::SSH.interval_ms(), 50);
        // Never more frames per second than the cap.
        for rate in [FrameRate::LOCAL, FrameRate::SSH] {
            assert!(1000 / rate.interval_ms() <= u64::from(rate.fps()));
        }
    }

    #[test]
    fn an_effect_starts_at_the_next_tick_and_expires() {
        let mut fx = Effects::new(FrameRate::SSH);
        fx.push(FLASH);
        assert_eq!(fx.active().collect::<Vec<_>>(), vec![(FLASH, 0)]);
        fx.tick(1_000);
        assert_eq!(fx.active().next(), Some((FLASH, 0)));
        fx.tick(1_049);
        assert_eq!(fx.active().next(), Some((FLASH, 0)), "still frame 0");
        fx.tick(1_050);
        assert_eq!(fx.active().next(), Some((FLASH, 1)));
        assert!(fx.is_busy());
        fx.tick(1_100);
        assert!(!fx.is_busy(), "two frames at 20 fps last 100 ms");
    }

    #[test]
    fn a_late_tick_skips_frames_rather_than_slowing_down() {
        let mut fx = Effects::new(FrameRate::LOCAL);
        fx.push(FLASH);
        fx.tick(0);
        fx.tick(5_000);
        assert!(!fx.is_busy());
    }

    #[test]
    fn skipping_drops_everything_in_flight() {
        let mut fx = Effects::default();
        fx.push(FLASH);
        fx.tick(0);
        fx.skip();
        assert!(!fx.is_busy());
        assert_eq!(fx.times_cut(), 0, "a key press is not a cut");
    }

    #[test]
    fn cutting_short_counts() {
        let mut fx = Effects::new(FrameRate::SSH);
        fx.cut_short();
        assert_eq!(fx.times_cut(), 0, "nothing in flight, nothing cut");
        fx.push(FLASH);
        fx.cut_short();
        assert_eq!(fx.times_cut(), 1);
        assert!(!fx.is_busy());
    }

    #[test]
    fn the_same_effect_twice_in_one_action_plays_once() {
        let mut fx = Effects::default();
        fx.push(Effect::Hurt);
        fx.push(Effect::Hurt);
        fx.push(FLASH);
        fx.push(FLASH);
        assert_eq!(fx.active().count(), 2);
        // Once it has started, a new one is a new blow.
        fx.tick(0);
        fx.push(Effect::Hurt);
        assert_eq!(fx.active().count(), 3);
    }

    #[test]
    fn still_motion_plays_nothing() {
        let mut fx = Effects::default();
        fx.push(FLASH);
        fx.set_motion(Motion::Still);
        assert!(!fx.is_busy(), "going still drops what is in flight");
        fx.push(FLASH);
        assert!(!fx.is_busy());
    }

    #[test]
    fn still_motion_holds_a_hit_mark_until_the_next_key() {
        let mut fx = Effects::default();
        fx.set_motion(Motion::Still);
        let at = Pos::new(2, 3);
        fx.push(Effect::HitFlash { at, player: true });
        fx.push(Effect::Hurt);
        fx.push(Effect::Trail {
            from: Pos::new(0, 0),
            to: at,
        });
        let still = Effect::HitFlash { at, player: false };
        for now in [0, 1_000, 60_000] {
            fx.tick(now);
            assert_eq!(fx.active().collect::<Vec<_>>(), vec![(still, 0)]);
            assert!(!fx.is_busy(), "nothing to redraw for");
        }
        fx.skip();
        assert_eq!(fx.active().count(), 0);
    }

    #[test]
    fn a_clock_that_goes_back_does_not_panic() {
        let mut fx = Effects::default();
        fx.push(FLASH);
        fx.tick(500);
        fx.tick(10);
        assert_eq!(fx.active().next(), Some((FLASH, 0)));
    }

    #[test]
    fn a_delayed_effect_waits_its_turn() {
        let mut fx = Effects::new(FrameRate::SSH);
        fx.push_after(FLASH, 2);
        fx.tick(0);
        assert_eq!(fx.active().count(), 0);
        assert!(fx.is_busy(), "waiting still counts as animating");
        fx.tick(100);
        assert_eq!(fx.active().next(), Some((FLASH, 0)));
        fx.tick(200);
        assert!(!fx.is_busy());
    }

    #[test]
    fn a_flight_lands_within_five_frames() {
        let from = Pos::new(0, 0);
        for len in 0..=12 {
            let to = Pos::new(len, len / 2);
            let flight = Effect::Flight {
                from,
                to,
                item: ItemKind::Coffee,
            };
            let frames = flight.frames();
            assert!((1..=5).contains(&frames), "{len}: {frames}");
            assert_eq!(Effect::flight_at(from, to, frames - 1), to);
            if len > 0 {
                assert_ne!(Effect::flight_at(from, to, 0), from, "it leaves at once");
            }
        }
    }

    #[test]
    fn burst_particles_go_six_ways_and_spread() {
        let at = Pos::new(10, 10);
        let near: Vec<_> = Effect::particles(at, 99, 0).collect();
        let far: Vec<_> = Effect::particles(at, 99, 2).collect();
        let mut tiles: Vec<_> = near.iter().map(|(p, _)| *p).collect();
        tiles.sort_by_key(|p| (p.x, p.y));
        tiles.dedup();
        assert_eq!(tiles.len(), 6);
        assert!(
            near.iter()
                .all(|(p, bright)| p.chebyshev(at) == 1 && *bright)
        );
        assert!(
            far.iter()
                .all(|(p, bright)| p.chebyshev(at) == 2 && !bright)
        );
    }

    #[test]
    fn fire_flickers_the_same_way_every_time_and_not_when_still() {
        let mut fx = Effects::default();
        fx.reseed(5);
        let sample = |fx: &mut Effects| {
            (0..60)
                .map(|t| {
                    fx.tick(t * 34);
                    fx.flicker(Pos::new(3, 4))
                })
                .collect::<Vec<_>>()
        };
        let a = sample(&mut fx);
        assert!(a.contains(&true) && a.contains(&false));
        assert_eq!(a, sample(&mut fx));
        fx.set_motion(Motion::Still);
        assert!(!sample(&mut fx).contains(&true));
    }

    #[test]
    fn what_a_throw_does_shows_when_it_lands() {
        use root_cause_core::Kind;
        let game = Game::sandbox(1).unwrap();
        let me = game.player_pos();
        let to = Pos::new(me.x + 4, me.y);
        let events = [
            Event::Thrown {
                item: ItemKind::Coffee,
                to,
            },
            Event::Attacked {
                attacker: game.player(),
                attacker_kind: Kind::Player,
                target: game.player(),
                target_kind: Kind::Player,
                damage: 1,
                at: me,
            },
        ];
        let mut fx = Effects::default();
        fx.record(&game, &events);
        fx.tick(0);
        let now: Vec<_> = fx.active().map(|(e, _)| e).collect();
        assert_eq!(
            now,
            vec![Effect::Flight {
                from: me,
                to,
                item: ItemKind::Coffee
            }]
        );
        // Four tiles fly in four frames at 30 fps; then the hit shows.
        fx.tick(4 * 34);
        let later: Vec<_> = fx.active().map(|(e, _)| e).collect();
        assert!(later.contains(&Effect::Hurt));
        assert!(later.contains(&Effect::HitFlash {
            at: me,
            player: true
        }));
    }

    #[test]
    fn speed_stretches_and_squeezes_effects() {
        let lasts = |speed| {
            let mut fx = Effects::new(FrameRate::SSH);
            fx.set_speed(speed);
            fx.push(FLASH);
            fx.tick(0);
            (0..1_000).step_by(10).find(|t| {
                fx.tick(*t);
                !fx.is_busy()
            })
        };
        assert_eq!(lasts(Speed::Normal), Some(100));
        assert_eq!(lasts(Speed::Slow), Some(200));
        assert_eq!(lasts(Speed::Fast), Some(50));
    }
}
