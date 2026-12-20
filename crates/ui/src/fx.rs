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

use root_cause_core::{Event, Game, Pos};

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
    /// Every effect takes its still form: today, none at all. The message
    /// log already says what happened.
    Still,
}

/// One effect, in map coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Someone was hit on this tile.
    HitFlash {
        /// The tile.
        at: Pos,
        /// Whether it was the player.
        player: bool,
    },
}

impl Effect {
    /// How many frames the effect lasts.
    const fn frames(self) -> u64 {
        match self {
            Self::HitFlash { .. } => 2,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Running {
    effect: Effect,
    /// When the first frame showed, or `None` until the next tick.
    started: Option<u64>,
}

/// The effects in flight for one session.
#[derive(Clone, Debug)]
pub struct Effects {
    rate: FrameRate,
    motion: Motion,
    now: u64,
    running: Vec<Running>,
    cut: u32,
}

impl Default for Effects {
    fn default() -> Self {
        Self::new(FrameRate::LOCAL)
    }
}

impl Effects {
    /// No effects yet, animated at `rate`.
    pub const fn new(rate: FrameRate) -> Self {
        Self {
            rate,
            motion: Motion::Full,
            now: 0,
            running: Vec::new(),
            cut: 0,
        }
    }

    /// The frame rate this surface animates at.
    pub const fn rate(&self) -> FrameRate {
        self.rate
    }

    /// Changes the frame rate.
    pub const fn set_rate(&mut self, rate: FrameRate) {
        self.rate = rate;
    }

    /// Whether effects move.
    pub const fn motion(&self) -> Motion {
        self.motion
    }

    /// Sets whether effects move. Going still drops what is in flight.
    pub fn set_motion(&mut self, motion: Motion) {
        self.motion = motion;
        if motion == Motion::Still {
            self.running.clear();
        }
    }

    /// Starts `effect` at the next tick.
    pub fn push(&mut self, effect: Effect) {
        if self.motion == Motion::Full {
            self.running.push(Running {
                effect,
                started: None,
            });
        }
    }

    /// Drops every effect in flight: a key was pressed.
    pub fn skip(&mut self) {
        self.running.clear();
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
        let rate = self.rate;
        self.running.retain_mut(|r| {
            let started = *r.started.get_or_insert(now_ms);
            rate.frame(now_ms.saturating_sub(started)) < r.effect.frames()
        });
    }

    /// Whether anything is still animating, so the front end should draw
    /// again after [`FrameRate::interval_ms`].
    pub fn is_busy(&self) -> bool {
        !self.running.is_empty()
    }

    /// The effects to draw now, each with the frame it is on. An effect
    /// pushed since the last tick is on frame 0.
    pub fn active(&self) -> impl Iterator<Item = (Effect, u64)> + '_ {
        self.running.iter().map(|r| {
            let frame = r
                .started
                .map_or(0, |s| self.rate.frame(self.now.saturating_sub(s)));
            (r.effect, frame)
        })
    }

    /// Turns what an action did into effects. Only what the player could
    /// see gets one.
    pub fn record(&mut self, game: &Game, events: &[Event]) {
        let player = game.player();
        for event in events {
            if let Event::Attacked { target, at, .. } = *event {
                let is_player = target == player;
                if is_player || game.visible().is_visible(at) {
                    self.push(Effect::HitFlash {
                        at,
                        player: is_player,
                    });
                }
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
    fn still_motion_plays_nothing() {
        let mut fx = Effects::default();
        fx.push(FLASH);
        fx.set_motion(Motion::Still);
        assert!(!fx.is_busy(), "going still drops what is in flight");
        fx.push(FLASH);
        assert!(!fx.is_busy());
    }

    #[test]
    fn a_clock_that_goes_back_does_not_panic() {
        let mut fx = Effects::default();
        fx.push(FLASH);
        fx.tick(500);
        fx.tick(10);
        assert_eq!(fx.active().next(), Some((FLASH, 0)));
    }
}
