//! Doors that answer back: the API Gateway's rate-limited doors, the
//! Services layer's doors that time out and the Database's locked rooms.

/// What kind of door, which decides when it shuts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DoorKind {
    /// Lets [`RATE_LIMIT`] turns of traffic through, then shuts for
    /// [`RATE_COOLDOWN`] turns once the doorway is clear.
    RateLimit,
    /// Shuts for good [`TIMEOUT_TURNS`] turns after the player arrives on
    /// the depth, once the doorway is clear.
    Timeout,
    /// A Database transaction: shuts while the player is in its room with
    /// bugs, and opens once none is left.
    Lock,
}

/// One door's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Door {
    /// What kind it is.
    pub kind: DoorKind,
    /// Turns someone has stood in a rate-limited doorway since it last
    /// opened.
    pub requests: u8,
    /// Turns left shut; for a timed-out door, [`u8::MAX`] means for good.
    pub shut_for: u8,
}

impl Door {
    /// A new, open door.
    pub const fn new(kind: DoorKind) -> Self {
        Self {
            kind,
            requests: 0,
            shut_for: 0,
        }
    }

    /// Whether it is shut now.
    pub const fn is_shut(self) -> bool {
        self.shut_for > 0
    }

    /// Requests a rate-limited door still lets through before it shuts.
    pub const fn requests_left(self) -> u8 {
        RATE_LIMIT.saturating_sub(self.requests)
    }
}

/// Turns of traffic a rate-limited door lets through.
pub const RATE_LIMIT: u8 = 3;
/// Turns a rate-limited door stays shut.
pub const RATE_COOLDOWN: u8 = 5;
/// Turns on a Services depth before its timeout doors shut.
pub const TIMEOUT_TURNS: u32 = 150;
/// Turns before the timeout when the log warns.
pub const TIMEOUT_WARNING: u32 = 20;
