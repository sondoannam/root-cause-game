//! Keys, independent of where they came from.

use root_cause_core::Action;

/// A key press, already decoded by the front end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A printable character.
    Char(char),
    /// Arrow up.
    Up,
    /// Arrow down.
    Down,
    /// Arrow left.
    Left,
    /// Arrow right.
    Right,
    /// Escape.
    Esc,
    /// Ctrl+C.
    CtrlC,
    /// Enter or Return.
    Enter,
    /// Backspace, to take back a typed character.
    Backspace,
}

/// What the mouse did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseKind {
    /// It moved over a cell.
    Moved,
    /// The main button went down on a cell.
    Clicked,
}

/// A mouse event on a cell of the screen, the same on every front end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mouse {
    /// The cell's column, from 0 at the left.
    pub col: u16,
    /// The cell's row, from 0 at the top.
    pub row: u16,
    /// What happened there.
    pub kind: MouseKind,
}

/// What a key asks the front end to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Hand this action to the game.
    Act(Action),
    /// Open the inventory to use an item.
    OpenUse,
    /// Open the inventory to drop an item.
    OpenDrop,
    /// Open the inventory to throw an item.
    OpenThrow,
    /// Walk on alone towards whatever is still unexplored.
    Explore,
    /// Move a cursor over the map to read what is there.
    Look,
    /// Use the role's skill.
    Skill,
    /// Show every key, and change them.
    Help,
    /// Show the options: motion, speed, colors.
    Options,
    /// Show the codex.
    Codex,
    /// Switch between the close-up and the whole floor.
    Overview,
    /// Leave the game.
    Quit,
}

/// What `key` does in the default keymap; see [`Keymap`](crate::Keymap)
/// for the keys and for changing them.
pub fn command_for(key: Key) -> Option<Command> {
    crate::keymap::Keymap::default().command(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use root_cause_core::Dir;

    #[test]
    fn vi_keys_and_arrows_agree() {
        assert_eq!(command_for(Key::Char('k')), command_for(Key::Up));
        assert_eq!(command_for(Key::Char('j')), command_for(Key::Down));
        assert_eq!(command_for(Key::Char('h')), command_for(Key::Left));
        assert_eq!(command_for(Key::Char('l')), command_for(Key::Right));
    }

    #[test]
    fn every_direction_has_a_vi_key() {
        let mut dirs: Vec<Dir> = "hjklyubn"
            .chars()
            .filter_map(|c| match command_for(Key::Char(c)) {
                Some(Command::Act(Action::Move(d))) => Some(d),
                _ => None,
            })
            .collect();
        dirs.sort();
        let mut all = Dir::ALL.to_vec();
        all.sort();
        assert_eq!(dirs, all);
    }

    #[test]
    fn quit_and_unknown() {
        assert_eq!(command_for(Key::Char('q')), Some(Command::Quit));
        assert_eq!(command_for(Key::CtrlC), Some(Command::Quit));
        assert_eq!(command_for(Key::Char('z')), Some(Command::Overview));
        assert_eq!(command_for(Key::Char('v')), None);
    }
}
