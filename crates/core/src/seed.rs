//! Seeds as short codes people can read out and type: `KQ3M-7XTA`.
//!
//! A code is 8 characters of Crockford's base 32 (digits and the letters
//! but I, L, O and U), so it holds 40 bits. Typing is forgiving: case and
//! dashes do not matter, `O` reads as `0`, and `I` and `L` read as `1`, so
//! a look-alike typed by mistake still gives the same seed. Fresh seeds are
//! drawn below 2^40 so every new run has a code; a larger number given to
//! `--seed` still works and shows as that number.

use std::fmt;

/// How many bits a code holds.
pub const CODE_BITS: u32 = 40;

/// Seeds below this have a code.
pub const CODE_LIMIT: u64 = 1 << CODE_BITS;

/// The 32 characters of a code, in value order.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Characters in a code, without the dash.
const LEN: usize = 8;

/// The code for `seed`, as `XXXX-XXXX`, or `None` above [`CODE_LIMIT`].
pub fn code(seed: u64) -> Option<String> {
    if seed >= CODE_LIMIT {
        return None;
    }
    let mut out = String::with_capacity(LEN + 1);
    for i in (0..LEN).rev() {
        let digit = (seed >> (i * 5)) & 31;
        out.push(char::from(ALPHABET[digit as usize]));
        if i == LEN / 2 {
            out.push('-');
        }
    }
    Some(out)
}

/// How to show `seed` to a player: its code, or the number when it has none.
pub fn label(seed: u64) -> String {
    code(seed).unwrap_or_else(|| seed.to_string())
}

/// Why a typed seed was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeedError {
    /// Nothing was typed.
    Empty,
    /// A code with the wrong number of characters; it holds how many.
    Length(usize),
    /// A character that is in no code.
    Char(char),
    /// A number too large for 64 bits.
    TooLarge,
}

impl fmt::Display for SeedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "type a seed code like KQ3M-7XTA"),
            Self::Length(n) => write!(f, "a seed code has 8 characters, not {n}"),
            Self::Char(c) => write!(f, "'{c}' is not in any seed code"),
            Self::TooLarge => write!(f, "that number is too large for a seed"),
        }
    }
}

impl std::error::Error for SeedError {}

/// Reads a typed seed: a code (case, dashes and spaces ignored), or a plain
/// number when every character is a digit. Eight digits with no dash are
/// read as a code, because that is how a shown code like `0000-0019` comes
/// out when typed without its dash.
pub fn parse(text: &str) -> Result<u64, SeedError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(SeedError::Empty);
    }
    if text.len() != LEN && text.bytes().all(|b| b.is_ascii_digit()) {
        return text.parse().map_err(|_| SeedError::TooLarge);
    }
    let mut seed = 0u64;
    let mut len = 0;
    for c in text.chars() {
        if c == '-' || c == ' ' {
            continue;
        }
        let value = value_of(c).ok_or(SeedError::Char(c))?;
        seed = (seed << 5) | value;
        len += 1;
        if len > LEN {
            // Keep counting for the message, without overflowing.
            seed &= CODE_LIMIT - 1;
        }
    }
    if len == LEN {
        Ok(seed)
    } else {
        Err(SeedError::Length(len))
    }
}

/// The value of one typed character, look-alikes included.
fn value_of(c: char) -> Option<u64> {
    let c = match c.to_ascii_uppercase() {
        'O' => '0',
        'I' | 'L' => '1',
        c => c,
    };
    ALPHABET
        .iter()
        .position(|a| char::from(*a) == c)
        .map(|v| v as u64)
}

/// A seed with a code, from any 64 bits a front end has to hand (the
/// clock, an OS random number). The bits are mixed first, because a clock's
/// low bits change and its high bits do not.
pub const fn from_entropy(bits: u64) -> u64 {
    // SplitMix64's finaliser.
    let mut z = bits.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (z ^ (z >> 31)) & (CODE_LIMIT - 1)
}

/// Seconds in a day.
pub const DAY_SECS: u64 = 86_400;

/// The daily dungeon's seed for the UTC day `day` (days since 1970-01-01),
/// the same for everyone: the day itself, mixed, so neighbouring days give
/// unrelated dungeons.
pub const fn daily(day: u64) -> u64 {
    // A fixed salt, so the daily is not simply the seed numbered `day`.
    from_entropy(day ^ 0x5eed_da11_7000_0000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_round_trip() {
        let mut x = 1u64;
        for _ in 0..10_000 {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let seed = from_entropy(x);
            let code = code(seed).expect("fresh seeds have a code");
            assert_eq!(code.len(), 9);
            assert_eq!(code.as_bytes()[4], b'-');
            assert_eq!(parse(&code), Ok(seed), "{code}");
            assert_eq!(parse(&code.to_lowercase()), Ok(seed));
            assert_eq!(parse(&code.replace('-', "")), Ok(seed));
        }
        for seed in [0, 1, 31, 32, CODE_LIMIT - 1] {
            assert_eq!(parse(&code(seed).unwrap()), Ok(seed));
        }
    }

    #[test]
    fn edges() {
        assert_eq!(code(0).as_deref(), Some("0000-0000"));
        assert_eq!(code(CODE_LIMIT - 1).as_deref(), Some("ZZZZ-ZZZZ"));
        assert_eq!(code(CODE_LIMIT), None);
        assert_eq!(label(CODE_LIMIT), CODE_LIMIT.to_string());
        assert_eq!(label(42), "0000-001A");
    }

    #[test]
    fn look_alikes_read_the_same() {
        assert_eq!(parse("OOOO-OOOI"), parse("0000-0001"));
        assert_eq!(parse("0000-000L"), Ok(1));
        assert_eq!(parse("  kq3m 7xta "), parse("KQ3M-7XTA"));
        // A code of digits only, typed without its dash, is still the code.
        assert_eq!(parse("00000019"), parse("0000-0019"));
        assert_eq!(parse("00000019"), Ok(41));
    }

    #[test]
    fn plain_numbers_still_work() {
        assert_eq!(parse("7"), Ok(7));
        assert_eq!(parse("18446744073709551615"), Ok(u64::MAX));
        assert_eq!(parse("18446744073709551616"), Err(SeedError::TooLarge));
    }

    #[test]
    fn bad_input_says_why() {
        assert_eq!(parse(""), Err(SeedError::Empty));
        assert_eq!(parse("KQ3M"), Err(SeedError::Length(4)));
        assert_eq!(parse("KQ3M-7XTAB"), Err(SeedError::Length(9)));
        assert_eq!(parse("KQ3M-7XTU"), Err(SeedError::Char('U')));
        assert_eq!(parse("KQ3M-7X!A"), Err(SeedError::Char('!')));
        assert!(SeedError::Length(4).to_string().contains("8 characters"));
    }

    /// Feature p5-daily: one seed per UTC day, the same wherever it is
    /// asked for, and a different one the next day.
    #[test]
    fn a_seed_a_day() {
        let today = 20_809; // 2026-12-22
        assert_eq!(daily(today), daily(today));
        assert_ne!(daily(today), daily(today + 1));
        let codes: std::collections::BTreeSet<u64> = (0..365).map(|d| daily(today + d)).collect();
        assert_eq!(codes.len(), 365, "a year of different dailies");
        assert!(code(daily(today)).is_some());
        assert_ne!(daily(today), today, "not the plain day number");
    }

    #[test]
    fn entropy_spreads_clock_values() {
        // Milliseconds a second apart still give unrelated seeds.
        let a = from_entropy(1_766_000_000_000);
        let b = from_entropy(1_766_000_001_000);
        assert!(a < CODE_LIMIT && b < CODE_LIMIT);
        assert_ne!(a >> 30, b >> 30);
    }
}
