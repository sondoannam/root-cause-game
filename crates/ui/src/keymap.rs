//! Which keys do what, and how players change that.
//!
//! A [`Keymap`] lists every binding with its keys, in the order the help
//! screen shows them. Players rebind keys on that screen, and the terminal
//! keeps the result in a small text file (the browser in its storage), in
//! the format [`Keymap::to_text`] writes and [`Keymap::parse`] reads:
//!
//! ```text
//! # Root Cause keys: one binding a line, then its keys.
//! north = k 8 up
//! explore = x
//! ```
//!
//! A key may do one thing only: a binding that would give a key a second
//! meaning is refused, with a message naming both.

use root_cause_core::{Action, Dir};

use crate::input::{Command, Key};

/// Something a key can be bound to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    /// Step (or attack) in a direction.
    Move(Dir),
    /// Wait a turn.
    Wait,
    /// Take the stairs, or walk to known ones.
    Descend,
    /// Walk on alone until something needs the player.
    Explore,
    /// Pick up what lies underfoot.
    PickUp,
    /// Use an item.
    Use,
    /// Throw an item.
    Throw,
    /// Drop an item.
    Drop,
    /// Reap a defunct Zombie Process.
    Reap,
    /// Use the role's skill.
    Skill,
    /// Look around with a cursor.
    Look,
    /// Show the keys.
    Help,
    /// Motion, speed and colors.
    Options,
    /// The codex: a page per bug and item seen.
    Codex,
    /// The whole floor, or close up.
    Overview,
    /// Leave the game.
    Quit,
}

impl Binding {
    /// Every binding, in the order the help screen lists them.
    pub const ALL: [Binding; 23] = [
        Binding::Move(Dir::N),
        Binding::Move(Dir::S),
        Binding::Move(Dir::W),
        Binding::Move(Dir::E),
        Binding::Move(Dir::NW),
        Binding::Move(Dir::NE),
        Binding::Move(Dir::SW),
        Binding::Move(Dir::SE),
        Binding::Wait,
        Binding::Descend,
        Binding::Explore,
        Binding::PickUp,
        Binding::Use,
        Binding::Throw,
        Binding::Drop,
        Binding::Reap,
        Binding::Skill,
        Binding::Look,
        Binding::Overview,
        Binding::Help,
        Binding::Options,
        Binding::Codex,
        Binding::Quit,
    ];

    /// The name in the keys file.
    pub const fn name(self) -> &'static str {
        match self {
            Binding::Move(Dir::N) => "north",
            Binding::Move(Dir::S) => "south",
            Binding::Move(Dir::W) => "west",
            Binding::Move(Dir::E) => "east",
            Binding::Move(Dir::NW) => "northwest",
            Binding::Move(Dir::NE) => "northeast",
            Binding::Move(Dir::SW) => "southwest",
            Binding::Move(Dir::SE) => "southeast",
            Binding::Wait => "wait",
            Binding::Descend => "descend",
            Binding::Explore => "explore",
            Binding::PickUp => "pick-up",
            Binding::Use => "use",
            Binding::Throw => "throw",
            Binding::Drop => "drop",
            Binding::Reap => "reap",
            Binding::Skill => "skill",
            Binding::Look => "look",
            Binding::Help => "help",
            Binding::Options => "options",
            Binding::Codex => "codex",
            Binding::Overview => "overview",
            Binding::Quit => "quit",
        }
    }

    /// What it does, for the help screen.
    pub const fn description(self) -> &'static str {
        match self {
            Binding::Move(_) => "move, or hit a bug there",
            Binding::Wait => "wait a turn",
            Binding::Descend => "take the stairs, or walk to seen ones",
            Binding::Explore => "explore until something needs you",
            Binding::PickUp => "pick up",
            Binding::Use => "use an item",
            Binding::Throw => "throw an item",
            Binding::Drop => "drop an item",
            Binding::Reap => "reap a defunct Zombie Process",
            Binding::Skill => "your role's skill",
            Binding::Look => "look around",
            Binding::Help => "this list",
            Binding::Options => "motion, speed and colors",
            Binding::Codex => "the codex: what each bug and item does",
            Binding::Overview => "the whole floor, or close up",
            Binding::Quit => "quit",
        }
    }

    /// What pressing a key bound to it asks for.
    pub const fn command(self) -> Command {
        match self {
            Binding::Move(dir) => Command::Act(Action::Move(dir)),
            Binding::Wait => Command::Act(Action::Wait),
            Binding::Descend => Command::Act(Action::Descend),
            Binding::PickUp => Command::Act(Action::PickUp),
            Binding::Reap => Command::Act(Action::Reap),
            Binding::Explore => Command::Explore,
            Binding::Use => Command::OpenUse,
            Binding::Throw => Command::OpenThrow,
            Binding::Drop => Command::OpenDrop,
            Binding::Skill => Command::Skill,
            Binding::Look => Command::Look,
            Binding::Help => Command::Help,
            Binding::Options => Command::Options,
            Binding::Codex => Command::Codex,
            Binding::Overview => Command::Overview,
            Binding::Quit => Command::Quit,
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.name() == name)
    }
}

/// A key as the keys file writes it: the character itself, or a name for
/// the keys that have none.
pub fn key_name(key: Key) -> String {
    match key {
        Key::Char(' ') => "space".into(),
        Key::Char(c) => c.to_string(),
        Key::Up => "up".into(),
        Key::Down => "down".into(),
        Key::Left => "left".into(),
        Key::Right => "right".into(),
        Key::Esc => "esc".into(),
        Key::Enter => "enter".into(),
        Key::CtrlC => "ctrl-c".into(),
        Key::Backspace => "backspace".into(),
    }
}

fn parse_key(word: &str) -> Option<Key> {
    Some(match word {
        "space" => Key::Char(' '),
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "esc" => Key::Esc,
        "enter" => Key::Enter,
        "ctrl-c" => Key::CtrlC,
        "backspace" => Key::Backspace,
        _ => {
            let mut chars = word.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Key::Char(c),
                _ => return None,
            }
        }
    })
}

/// Keys that keep their meaning in every screen, so they cannot be given
/// another: Esc backs out of menus, Enter confirms.
const RESERVED: [Key; 2] = [Key::Esc, Key::Enter];

/// Which keys do what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keymap {
    keys: Vec<(Binding, Vec<Key>)>,
}

impl Default for Keymap {
    /// vi-keys (`hjkl`, `yubn`), arrows and the number row to move; `.` or
    /// `5` waits, `>` descends, `x` explores, `g` or `,` picks up, `i` or `a`
    /// uses, `t` throws, `d` drops, `r` reaps, `s` uses the skill, `;` looks, `z` shows
    /// the whole floor, `?` shows the
    /// keys, `o` the options, `q`, Esc or Ctrl+C quit.
    fn default() -> Self {
        use Key::{Char as C, CtrlC, Down, Esc, Left, Right, Up};
        let keys = Binding::ALL
            .into_iter()
            .map(|b| {
                let keys = match b {
                    Binding::Move(Dir::N) => vec![C('k'), C('8'), Up],
                    Binding::Move(Dir::S) => vec![C('j'), C('2'), Down],
                    Binding::Move(Dir::W) => vec![C('h'), C('4'), Left],
                    Binding::Move(Dir::E) => vec![C('l'), C('6'), Right],
                    Binding::Move(Dir::NW) => vec![C('y'), C('7')],
                    Binding::Move(Dir::NE) => vec![C('u'), C('9')],
                    Binding::Move(Dir::SW) => vec![C('b'), C('1')],
                    Binding::Move(Dir::SE) => vec![C('n'), C('3')],
                    Binding::Wait => vec![C('.'), C('5')],
                    Binding::Descend => vec![C('>')],
                    Binding::Explore => vec![C('x')],
                    Binding::PickUp => vec![C('g'), C(',')],
                    Binding::Use => vec![C('i'), C('a')],
                    Binding::Throw => vec![C('t')],
                    Binding::Drop => vec![C('d')],
                    Binding::Reap => vec![C('r')],
                    Binding::Skill => vec![C('s')],
                    Binding::Look => vec![C(';')],
                    Binding::Help => vec![C('?')],
                    Binding::Options => vec![C('o')],
                    Binding::Codex => vec![C('c')],
                    Binding::Overview => vec![C('z')],
                    Binding::Quit => vec![C('q'), Esc, CtrlC],
                };
                (b, keys)
            })
            .collect();
        Self { keys }
    }
}

impl Keymap {
    /// What `key` asks for, if it is bound.
    pub fn command(&self, key: Key) -> Option<Command> {
        self.binding_of(key).map(Binding::command)
    }

    /// What `key` is bound to.
    pub fn binding_of(&self, key: Key) -> Option<Binding> {
        self.keys
            .iter()
            .find(|(_, keys)| keys.contains(&key))
            .map(|(b, _)| *b)
    }

    /// The keys bound to `binding`, first the one to show.
    pub fn keys_of(&self, binding: Binding) -> &[Key] {
        self.keys
            .iter()
            .find(|(b, _)| *b == binding)
            .map_or(&[], |(_, keys)| keys.as_slice())
    }

    /// Makes `key` the key for `binding`, in place of its letter and symbol
    /// keys; arrows and other named keys it had stay. Refused, changing
    /// nothing, when the key already does something else or keeps a fixed
    /// meaning.
    pub fn bind(&mut self, binding: Binding, key: Key) -> Result<(), String> {
        if let Some(other) = self.binding_of(key).filter(|b| *b != binding) {
            return Err(format!(
                "{} is already {}; free it first.",
                key_name(key),
                other.name()
            ));
        }
        if RESERVED.contains(&key) && binding != Binding::Quit {
            return Err(format!(
                "{} backs out of menus; pick another.",
                key_name(key)
            ));
        }
        if let Some((_, keys)) = self.keys.iter_mut().find(|(b, _)| *b == binding) {
            let named = keys
                .iter()
                .copied()
                .filter(|k| !matches!(k, Key::Char(_)) && *k != key);
            *keys = std::iter::once(key).chain(named).collect();
        }
        Ok(())
    }

    /// The keys file for this keymap: every binding on its own line.
    pub fn to_text(&self) -> String {
        let mut text = String::from("# Root Cause keys: one binding a line, then its keys.\n");
        for (binding, keys) in &self.keys {
            let names: Vec<String> = keys.iter().map(|k| key_name(*k)).collect();
            text.push_str(&format!("{} = {}\n", binding.name(), names.join(" ")));
        }
        text
    }

    /// Reads a keys file. Bindings it leaves out keep their default keys;
    /// a binding listed with no keys has none. An unknown binding, an
    /// unknown key or one key given two meanings is refused with a message
    /// naming the line.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut map = Self::default();
        let mut listed: Vec<Binding> = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let at = |what: String| format!("line {}: {what}", n + 1);
            let (name, keys) = line
                .split_once('=')
                .ok_or_else(|| at("expected `binding = keys`".into()))?;
            let binding = Binding::from_name(name.trim())
                .ok_or_else(|| at(format!("no binding called `{}`", name.trim())))?;
            if listed.contains(&binding) {
                return Err(at(format!("`{}` is listed twice", binding.name())));
            }
            listed.push(binding);
            let keys = keys
                .split_whitespace()
                .map(|w| parse_key(w).ok_or_else(|| at(format!("no key called `{w}`"))))
                .collect::<Result<Vec<_>, _>>()?;
            if let Some((_, slot)) = map.keys.iter_mut().find(|(b, _)| *b == binding) {
                *slot = keys;
            }
        }
        // Defaults left in place may clash with keys moved elsewhere: a
        // binding the file did not list gives up a key the file took.
        let taken: Vec<Key> = map
            .keys
            .iter()
            .filter(|(b, _)| listed.contains(b))
            .flat_map(|(_, keys)| keys.iter().copied())
            .collect();
        for (binding, keys) in &mut map.keys {
            if !listed.contains(binding) {
                keys.retain(|k| !taken.contains(k));
            }
        }
        for (i, (binding, keys)) in map.keys.iter().enumerate() {
            for key in keys {
                if let Some((other, _)) = map.keys[i + 1..].iter().find(|(_, ks)| ks.contains(key))
                {
                    return Err(format!(
                        "{} is bound to both {} and {}",
                        key_name(*key),
                        binding.name(),
                        other.name()
                    ));
                }
                if RESERVED.contains(key) && *binding != Binding::Quit {
                    return Err(format!(
                        "{} backs out of menus and cannot be {}",
                        key_name(*key),
                        binding.name()
                    ));
                }
            }
        }
        Ok(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_keymap_round_trips_through_text() {
        let map = Keymap::default();
        assert_eq!(Keymap::parse(&map.to_text()), Ok(map));
        assert_eq!(Keymap::parse(""), Ok(Keymap::default()));
    }

    #[test]
    fn a_changed_keymap_round_trips_too() {
        let mut map = Keymap::default();
        map.bind(Binding::Explore, Key::Char('v')).unwrap();
        map.bind(Binding::Move(Dir::N), Key::Char('w')).unwrap();
        let back = Keymap::parse(&map.to_text()).unwrap();
        assert_eq!(back, map);
        assert_eq!(back.command(Key::Char('v')), Some(Command::Explore));
        assert_eq!(back.command(Key::Char('x')), None);
        assert_eq!(
            back.keys_of(Binding::Move(Dir::N)),
            &[Key::Char('w'), Key::Up],
            "the arrow stays"
        );
    }

    #[test]
    fn a_key_cannot_mean_two_things() {
        let mut map = Keymap::default();
        assert_eq!(
            map.bind(Binding::Explore, Key::Char('k')),
            Err("k is already north; free it first.".into())
        );
        assert_eq!(map, Keymap::default(), "nothing changed");
        assert!(map.bind(Binding::Explore, Key::Esc).is_err());
        // Rebinding a key to what it already does is fine.
        assert_eq!(map.bind(Binding::Explore, Key::Char('x')), Ok(()));
        assert_eq!(
            Keymap::parse("explore = x\nwait = x\n"),
            Err("x is bound to both wait and explore".into())
        );
        assert!(Keymap::parse("look = enter").is_err());
    }

    #[test]
    fn a_file_takes_keys_from_defaults_it_leaves_alone() {
        // `w` was nobody's; `k` was north's, and north keeps its others.
        let map = Keymap::parse("explore = w k\n").unwrap();
        assert_eq!(map.command(Key::Char('k')), Some(Command::Explore));
        assert_eq!(
            map.keys_of(Binding::Move(Dir::N)),
            &[Key::Char('8'), Key::Up]
        );
    }

    #[test]
    fn bad_files_say_where() {
        assert_eq!(
            Keymap::parse("# keys\nexplor = x"),
            Err("line 2: no binding called `explor`".into())
        );
        assert_eq!(
            Keymap::parse("explore = xx"),
            Err("line 1: no key called `xx`".into())
        );
        assert_eq!(
            Keymap::parse("explore"),
            Err("line 1: expected `binding = keys`".into())
        );
        assert_eq!(
            Keymap::parse("look = l\nlook = m"),
            Err("line 2: `look` is listed twice".into())
        );
    }

    #[test]
    fn the_defaults_match_the_old_keymap() {
        let map = Keymap::default();
        for c in "hjklyubn.5>xg,iatdr;?oq12346789".chars() {
            assert!(map.command(Key::Char(c)).is_some(), "{c}");
        }
        assert_eq!(
            map.command(Key::Up),
            Some(Command::Act(Action::Move(Dir::N)))
        );
        assert_eq!(map.command(Key::Esc), Some(Command::Quit));
        assert_eq!(map.command(Key::Char('z')), Some(Command::Overview));
        assert_eq!(map.command(Key::Char('v')), None);
    }

    /// Feature p7-overview: a keys file saved before `z` was the overview's
    /// still loads; the new default steps aside.
    #[test]
    fn an_old_keys_file_that_uses_z_keeps_it() {
        let map = Keymap::parse("explore = z\n").unwrap();
        assert_eq!(map.command(Key::Char('z')), Some(Command::Explore));
        assert!(map.keys_of(Binding::Overview).is_empty());
    }
}
