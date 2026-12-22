//! Staging: depth 0, a hand-built floor that teaches by situation before a
//! first run. A corridor to walk; a NullPointer that charges, shows where
//! it will land, then strikes; a Hotfix to pick up and use; a Malware
//! package to throw at a sleeping bug; the stairs. It is never scored,
//! replayed or kept: its stairs end it, and the front end starts the run.

use crate::geom::Pos;

/// The floor. `@` is the start, `>` the stairs out.
pub const MAP: &str = "\
##############################################
##########........##############.............#
##########........####.......###.............#
##########........####.......###.............#
#@.........................................>.#
##########........####.......###.............#
##########........####.......###.............#
##########........##############.............#
##############################################";

/// Where the NullPointer waits, awake, in the first room.
pub const POINTER: Pos = Pos::new(16, 6);
/// Where the Hotfix lies, in the second room.
pub const HOTFIX: Pos = Pos::new(25, 3);
/// Where the Malware lies, beside it.
pub const MALWARE: Pos = Pos::new(25, 5);
/// Where a second NullPointer sleeps, in the last room, off the path.
pub const SLEEPER: Pos = Pos::new(40, 1);
/// The stairs out.
pub const STAIRS: Pos = Pos::new(43, 4);
/// The first tile of the first room: walking the corridor ends here.
pub const ROOM: Pos = Pos::new(10, 4);
