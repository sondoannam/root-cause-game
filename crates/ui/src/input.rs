//! Keys, independent of where they came from.

use root_cause_core::{Action, Dir};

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
    /// Leave the game.
    Quit,
}

/// The default keymap: vi-keys (`hjkl` plus `yubn` for diagonals), arrows,
/// the number row as a numpad, `.` or `5` to wait, `>` to descend (or walk to
/// known stairs), `x` to explore, `;` to look, `g` to pick up, `i` or `a` to use an item,
/// `d` to drop one, `t` to throw one, `q`, Esc or Ctrl+C to quit.
pub fn command_for(key: Key) -> Option<Command> {
    use Command::{Act, Quit};
    let dir = |d| Some(Act(Action::Move(d)));
    match key {
        Key::Up | Key::Char('k' | '8') => dir(Dir::N),
        Key::Down | Key::Char('j' | '2') => dir(Dir::S),
        Key::Left | Key::Char('h' | '4') => dir(Dir::W),
        Key::Right | Key::Char('l' | '6') => dir(Dir::E),
        Key::Char('y' | '7') => dir(Dir::NW),
        Key::Char('u' | '9') => dir(Dir::NE),
        Key::Char('b' | '1') => dir(Dir::SW),
        Key::Char('n' | '3') => dir(Dir::SE),
        Key::Char('.' | '5') => Some(Act(Action::Wait)),
        Key::Char('>') => Some(Act(Action::Descend)),
        Key::Char('g' | ',') => Some(Act(Action::PickUp)),
        Key::Char('r') => Some(Act(Action::Reap)),
        Key::Char('i' | 'a') => Some(Command::OpenUse),
        Key::Char('d') => Some(Command::OpenDrop),
        Key::Char('t') => Some(Command::OpenThrow),
        Key::Char('x') => Some(Command::Explore),
        Key::Char(';') => Some(Command::Look),
        Key::Char('q') | Key::Esc | Key::CtrlC => Some(Quit),
        Key::Char(_) | Key::Enter => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(command_for(Key::Char('z')), None);
    }
}
