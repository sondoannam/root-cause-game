//! Player options: how much moves, how fast, and which colors.
//!
//! Chosen on the options screen (`o`) and kept like the keys: the terminal
//! in a small text file, the browser in its storage, in the format
//! [`Options::to_text`] writes and [`Options::parse`] reads:
//!
//! ```text
//! motion = reduced
//! speed = normal
//! colors = deuteranopia
//! look = plain
//! share = off
//! ```

use crate::fx::Motion;

/// How fast effects and walks play.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Speed {
    /// Twice as long.
    Slow,
    /// As designed.
    #[default]
    Normal,
    /// Twice as quick.
    Fast,
}

impl Speed {
    /// Milliseconds of effect time that `ms` of real time is worth.
    pub const fn scale(self, ms: u64) -> u64 {
        match self {
            Speed::Slow => ms / 2,
            Speed::Normal => ms,
            Speed::Fast => ms.saturating_mul(2),
        }
    }
}

/// Which colors the game uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Scheme {
    /// The usual colors, as many as the terminal shows.
    #[default]
    Standard,
    /// Colors told apart without red and green (Okabe and Ito's palette),
    /// for deuteranopia and protanopia.
    Deuteranopia,
    /// Bright, strongly separated colors on dark.
    HighContrast,
}

/// How much craft goes into the map and panels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Look {
    /// Each layer in its own style, drawn in pixels: close up, or the whole
    /// floor.
    #[default]
    Crafted,
    /// Each layer in its own style, a character a tile: joined walls,
    /// textures and light.
    Letters,
    /// The plain look: `#` walls and `.` floors in the palette's colors, for
    /// slow links, fonts that draw box characters with gaps, and taste.
    Plain,
}

/// Everything on the options screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Options {
    /// Whether effects move; still also makes walks instant.
    pub motion: Motion,
    /// How fast effects and walks play.
    pub speed: Speed,
    /// Which colors.
    pub colors: Scheme,
    /// How much craft goes into the look.
    pub look: Look,
    /// Whether finished runs' summaries may leave the machine (see
    /// [`crate::Summary`]). Off unless the player says yes.
    pub share: bool,
    /// Whether the player has started a run before. Not on the screen: the
    /// title greets a first-time player until their first run starts.
    pub welcomed: bool,
    /// Whether the game has asked about sharing. Not on the screen: it asks
    /// once, after the first finished run.
    pub asked: bool,
}

/// One line of the options screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// [`Options::motion`].
    Motion,
    /// [`Options::speed`].
    Speed,
    /// [`Options::colors`].
    Colors,
    /// [`Options::look`].
    Look,
    /// [`Options::share`].
    Share,
}

impl Setting {
    /// Every setting, in screen order.
    pub const ALL: [Setting; 5] = [
        Setting::Motion,
        Setting::Speed,
        Setting::Colors,
        Setting::Look,
        Setting::Share,
    ];

    /// Its name on screen and in the file.
    pub const fn name(self) -> &'static str {
        match self {
            Setting::Motion => "motion",
            Setting::Speed => "speed",
            Setting::Colors => "colors",
            Setting::Look => "look",
            Setting::Share => "share",
        }
    }

    /// Its choices, in the order the screen cycles through them.
    pub const fn choices(self) -> &'static [&'static str] {
        match self {
            Setting::Motion => &["full", "reduced"],
            Setting::Speed => &["slow", "normal", "fast"],
            Setting::Colors => &["standard", "deuteranopia", "high-contrast"],
            Setting::Look => &["crafted", "letters", "plain"],
            Setting::Share => &["off", "on"],
        }
    }
}

impl Options {
    /// The chosen value of `setting`, as its name.
    pub const fn value(&self, setting: Setting) -> &'static str {
        match setting {
            Setting::Motion => match self.motion {
                Motion::Full => "full",
                Motion::Still => "reduced",
            },
            Setting::Speed => match self.speed {
                Speed::Slow => "slow",
                Speed::Normal => "normal",
                Speed::Fast => "fast",
            },
            Setting::Colors => match self.colors {
                Scheme::Standard => "standard",
                Scheme::Deuteranopia => "deuteranopia",
                Scheme::HighContrast => "high-contrast",
            },
            Setting::Look => match self.look {
                Look::Crafted => "crafted",
                Look::Letters => "letters",
                Look::Plain => "plain",
            },
            Setting::Share => {
                if self.share {
                    "on"
                } else {
                    "off"
                }
            }
        }
    }

    /// Sets `setting` to the choice called `value`; false if it has none.
    pub fn set(&mut self, setting: Setting, value: &str) -> bool {
        match (setting, value) {
            (Setting::Motion, "full") => self.motion = Motion::Full,
            (Setting::Motion, "reduced") => self.motion = Motion::Still,
            (Setting::Speed, "slow") => self.speed = Speed::Slow,
            (Setting::Speed, "normal") => self.speed = Speed::Normal,
            (Setting::Speed, "fast") => self.speed = Speed::Fast,
            (Setting::Colors, "standard") => self.colors = Scheme::Standard,
            (Setting::Colors, "deuteranopia") => self.colors = Scheme::Deuteranopia,
            (Setting::Colors, "high-contrast") => self.colors = Scheme::HighContrast,
            (Setting::Look, "crafted") => self.look = Look::Crafted,
            (Setting::Look, "letters") => self.look = Look::Letters,
            (Setting::Look, "plain") => self.look = Look::Plain,
            (Setting::Share, "off") => self.share = false,
            (Setting::Share, "on") => self.share = true,
            _ => return false,
        }
        true
    }

    /// Moves `setting` to its next choice (or previous, `back`), wrapping.
    pub fn cycle(&mut self, setting: Setting, back: bool) {
        let choices = setting.choices();
        let now = choices
            .iter()
            .position(|c| *c == self.value(setting))
            .unwrap_or(0);
        let next = if back {
            now.checked_sub(1).unwrap_or(choices.len() - 1)
        } else {
            (now + 1) % choices.len()
        };
        self.set(setting, choices[next]);
    }

    /// The options file.
    pub fn to_text(&self) -> String {
        let mut text = String::from("# Root Cause options\n");
        for s in Setting::ALL {
            text.push_str(&format!("{} = {}\n", s.name(), self.value(s)));
        }
        for (name, on) in [("welcomed", self.welcomed), ("asked", self.asked)] {
            if on {
                text.push_str(&format!("{name} = yes\n"));
            }
        }
        text
    }

    /// Reads an options file; settings it leaves out keep their defaults.
    /// Anything it does not know is refused with a message naming the line.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut options = Self::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let at = |what: String| format!("line {}: {what}", n + 1);
            let (name, value) = line
                .split_once('=')
                .ok_or_else(|| at("expected `setting = choice`".into()))?;
            let (name, value) = (name.trim(), value.trim());
            let flag = match name {
                "welcomed" => Some(&mut options.welcomed),
                "asked" => Some(&mut options.asked),
                _ => None,
            };
            if let Some(flag) = flag {
                *flag = match value {
                    "yes" => true,
                    "no" => false,
                    _ => return Err(at(format!("{name} is yes or no"))),
                };
                continue;
            }
            let setting = Setting::ALL
                .into_iter()
                .find(|s| s.name() == name)
                .ok_or_else(|| at(format!("no setting called `{name}`")))?;
            if !options.set(setting, value) {
                return Err(at(format!(
                    "{name} is one of {}",
                    setting.choices().join(", ")
                )));
            }
        }
        Ok(options)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_round_trip() {
        let mut o = Options::default();
        assert_eq!(Options::parse(&o.to_text()), Ok(o));
        o.motion = Motion::Still;
        o.speed = Speed::Fast;
        o.colors = Scheme::HighContrast;
        o.look = Look::Plain;
        assert_eq!(Options::parse(&o.to_text()), Ok(o));
        assert_eq!(Options::parse(""), Ok(Options::default()));
        o.welcomed = true;
        assert!(o.to_text().contains("welcomed = yes"));
        assert_eq!(Options::parse(&o.to_text()), Ok(o));
        assert!(!Options::default().to_text().contains("welcomed"));
        assert!(Options::parse("welcomed = maybe").is_err());
        o.share = true;
        o.asked = true;
        assert!(
            o.to_text()
                .contains("share = on\nwelcomed = yes\nasked = yes")
        );
        assert_eq!(Options::parse(&o.to_text()), Ok(o));
        assert!(Options::default().to_text().contains("share = off"));
    }

    #[test]
    fn cycling_wraps_both_ways() {
        let mut o = Options::default();
        o.cycle(Setting::Speed, false);
        assert_eq!(o.speed, Speed::Fast);
        o.cycle(Setting::Speed, false);
        assert_eq!(o.speed, Speed::Slow);
        o.cycle(Setting::Speed, true);
        assert_eq!(o.speed, Speed::Fast);
        o.cycle(Setting::Motion, false);
        assert_eq!(o.motion, Motion::Still);
    }

    #[test]
    fn bad_files_say_where() {
        assert_eq!(
            Options::parse("speed = warp"),
            Err("line 1: speed is one of slow, normal, fast".into())
        );
        assert_eq!(
            Options::parse("# hi\nvolume = 11"),
            Err("line 2: no setting called `volume`".into())
        );
    }

    #[test]
    fn speed_scales_time() {
        assert_eq!(Speed::Slow.scale(100), 50);
        assert_eq!(Speed::Normal.scale(100), 100);
        assert_eq!(Speed::Fast.scale(100), 200);
    }
}
