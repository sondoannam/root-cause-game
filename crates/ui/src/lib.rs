//! Drawing and input shared by every Root Cause front end.
//!
//! The terminal, SSH and web front ends each own their event loop and
//! backend. They translate raw input into [`Key`], ask [`command_for`] what it
//! means, and draw with [`GameView`]. Nothing here touches a real terminal, so
//! the same code runs over crossterm, an SSH channel, or Ratzilla in a browser.

mod input;
mod palette;
mod view;

pub use input::{Command, Key, command_for};
pub use palette::{ColorMode, Palette};
pub use view::{GameView, MIN_HEIGHT, MIN_WIDTH};
