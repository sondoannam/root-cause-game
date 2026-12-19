//! Bytes from an SSH channel, decoded into keys.

use root_cause_ui::Key;

/// Longest incomplete sequence kept between chunks. A client that sends more
/// without finishing it loses the bytes instead of growing our buffer.
const MAX_PENDING: usize = 32;

/// Turns the byte stream of one SSH channel into keys.
///
/// SSH delivers input in arbitrary chunks, so an arrow key (`ESC [ A`) can
/// arrive split across two of them. Bytes that may still be the start of a
/// sequence are kept until the next chunk. A lone ESC is therefore reported
/// when the next byte shows it was not the start of a sequence; `q` is the
/// immediate way to quit.
#[derive(Debug, Default)]
pub struct Decoder {
    pending: Vec<u8>,
}

impl Decoder {
    /// Decodes `chunk`, together with anything held from earlier chunks.
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<Key> {
        let mut bytes = std::mem::take(&mut self.pending);
        bytes.extend_from_slice(chunk);
        let (keys, used) = decode_complete(&bytes);
        let rest = &bytes[used..];
        if rest.len() <= MAX_PENDING {
            self.pending = rest.to_vec();
        }
        keys
    }
}

/// Decodes one chunk on its own, treating a trailing ESC as the Esc key.
pub fn decode(bytes: &[u8]) -> Vec<Key> {
    let (mut keys, used) = decode_complete(bytes);
    if bytes[used..] == [0x1b] {
        keys.push(Key::Esc);
    }
    keys
}

/// Decodes every complete key at the start of `bytes`. Returns the keys and
/// how many bytes they used; the rest may be the start of an unfinished
/// sequence.
fn decode_complete(bytes: &[u8]) -> (Vec<Key>, usize) {
    let mut keys = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            0x03 => {
                keys.push(Key::CtrlC);
                i += 1;
            }
            b'\r' | b'\n' => {
                // Some clients send CR LF for one press of Enter.
                keys.push(Key::Enter);
                i += if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                    2
                } else {
                    1
                };
            }
            0x1b => match escape(&bytes[i..]) {
                Some((key, used)) => {
                    keys.extend(key);
                    i += used;
                }
                None => break,
            },
            b @ 0x20..=0x7e => {
                keys.push(Key::Char(char::from(b)));
                i += 1;
            }
            b if b >= 0xc0 => {
                let len = match b {
                    0xc0..=0xdf => 2,
                    0xe0..=0xef => 3,
                    _ => 4,
                };
                if i + len > bytes.len() {
                    break;
                }
                if let Some(c) = std::str::from_utf8(&bytes[i..i + len])
                    .ok()
                    .and_then(|s| s.chars().next())
                {
                    keys.push(Key::Char(c));
                }
                i += len;
            }
            _ => i += 1,
        }
    }
    (keys, i)
}

/// An escape sequence at the start of `bytes` (which starts with ESC): the
/// key, if any, and how many bytes it used. `None` when the bytes end before
/// the sequence does.
fn escape(bytes: &[u8]) -> Option<(Option<Key>, usize)> {
    match bytes.get(1) {
        None => None,
        Some(b'[' | b'O') => {
            // CSI or SS3: parameters, then one final byte in 0x40..=0x7e.
            let end = bytes[2..].iter().position(|b| (0x40..=0x7e).contains(b))?;
            let final_byte = bytes[2 + end];
            let params = &bytes[2..2 + end];
            let key = if params.is_empty() || params == b"1" {
                match final_byte {
                    b'A' => Some(Key::Up),
                    b'B' => Some(Key::Down),
                    b'C' => Some(Key::Right),
                    b'D' => Some(Key::Left),
                    _ => None,
                }
            } else {
                None
            };
            Some((key, 3 + end))
        }
        // ESC followed by anything else: Esc, then handle the rest normally.
        Some(_) => Some((Some(Key::Esc), 1)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printable_and_control() {
        assert_eq!(
            decode(b"hjk"),
            vec![Key::Char('h'), Key::Char('j'), Key::Char('k')]
        );
        assert_eq!(decode(&[0x03]), vec![Key::CtrlC]);
        assert_eq!(decode(b"\r"), vec![Key::Enter]);
        assert_eq!(decode(b"\r\n"), vec![Key::Enter], "CR LF is one press");
    }

    #[test]
    fn arrows_in_both_modes() {
        assert_eq!(
            decode(b"\x1b[A\x1b[B\x1b[C\x1b[D"),
            vec![Key::Up, Key::Down, Key::Right, Key::Left]
        );
        assert_eq!(decode(b"\x1bOA\x1bOD"), vec![Key::Up, Key::Left]);
    }

    #[test]
    fn lone_escape_and_unknown_sequences() {
        assert_eq!(decode(b"\x1b"), vec![Key::Esc]);
        // F5 (ESC [ 1 5 ~) is skipped whole; the following key survives.
        assert_eq!(decode(b"\x1b[15~l"), vec![Key::Char('l')]);
        // Shift+Up (ESC [ 1 ; 2 A) is not plain Up.
        assert_eq!(decode(b"\x1b[1;2A"), vec![]);
        assert_eq!(decode(b"\x1bq"), vec![Key::Esc, Key::Char('q')]);
    }

    #[test]
    fn sequences_split_across_chunks() {
        let mut d = Decoder::default();
        assert_eq!(d.feed(b"\x1b"), vec![]);
        assert_eq!(d.feed(b"[A"), vec![Key::Up]);
        assert_eq!(d.feed(b"\x1b["), vec![]);
        assert_eq!(d.feed(b"D"), vec![Key::Left]);
        assert_eq!(d.feed(&"ơ".as_bytes()[..1]), vec![]);
        assert_eq!(d.feed(&"ơ".as_bytes()[1..]), vec![Key::Char('ơ')]);
    }

    #[test]
    fn lone_escape_is_reported_with_the_next_key() {
        let mut d = Decoder::default();
        assert_eq!(d.feed(b"\x1b"), vec![]);
        assert_eq!(d.feed(b"l"), vec![Key::Esc, Key::Char('l')]);
    }

    #[test]
    fn unfinished_sequences_do_not_grow_without_bound() {
        let mut d = Decoder::default();
        d.feed(b"\x1b[");
        for _ in 0..100 {
            d.feed(b"1;");
        }
        assert!(d.pending.len() <= MAX_PENDING);
        assert_eq!(d.feed(b"l"), vec![Key::Char('l')]);
    }

    #[test]
    fn utf8_characters() {
        assert_eq!(decode("ơ".as_bytes()), vec![Key::Char('ơ')]);
    }
}
