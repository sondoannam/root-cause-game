//! Drawing and input shared by every Root Cause front end.
//!
//! The terminal, SSH and web front ends each own their event loop and
//! backend. They translate raw input into [`Key`], ask [`command_for`] what it
//! means, hand it to a [`Play`] session, and draw with [`GameView`]. Nothing
//! here touches a real terminal, so the same code runs over crossterm, an SSH
//! channel, or Ratzilla in a browser.

mod air;
mod board;
mod closeup;
mod codex;
mod emblem;
mod ending;
mod floors;
mod fx;
mod history;
mod input;
mod keymap;
mod lamps;
mod light;
mod log;
mod options;
mod palette;
pub mod passes;
pub mod pixels;
mod play;
mod portraits;
mod roots;
mod skillfx;
mod sprites;
pub mod style;
mod telemetry;
mod view;
mod walls;

pub use board::{DayBoard, Entry, NAME_MAX, NAME_MIN, Refused, check_name, daily_seed};
pub use codex::{Codex, Page};
pub use fx::{Effect, Effects, FrameRate, Motion, SSH_FRAME_BUDGET, SWEEP_FRAMES};
pub use history::{HISTORY_LEN, History, RunRecord};
pub use input::{Command, Key, Mouse, MouseKind, command_for};
pub use keymap::{Binding, Keymap, key_name};
pub use log::{LOG_CAPACITY, Message, MessageLog};
pub use options::{Look, Options, Scheme, Setting, Speed};
pub use palette::{ColorMode, Palette};
pub use play::{
    Daily, END_QUIET_MS, Flow, Goal, MenuPurpose, Mode, Play, PlaybackState, SPEEDS_MS, Seat,
    TitleItem, slot_letter,
};
pub use roots::{BEAT_MS as ROOT_BEAT_MS, SSH_BEAT_MS as ROOT_SSH_BEAT_MS};
pub use telemetry::{
    COLLECTOR, KEEP_SUMMARIES, QUESTION, Summary, append as append_summary, destination,
};
pub use view::{
    GameView, LOG_ROWS, MIN_HEIGHT, MIN_WIDTH, SIDEBAR_MIN_WIDTH, SIDEBAR_WIDTH, describe_tile,
    tile_at,
};
