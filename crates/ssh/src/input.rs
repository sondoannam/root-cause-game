//! Bytes from an SSH channel, decoded into keys and mouse events.

use root_cause_ui::{Key, Mouse, MouseKind};

/// One thing the player did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// A key press.
    Key(Key),
    /// The mouse moved or clicked (SGR mouse reports, which the server asks
    /// for when the shell starts).
    Mouse(Mouse),
}

/// Asks the client's terminal to report every mouse movement and click, in
/// the SGR format.
pub const MOUSE_ON: &[u8] = b"\x1b[?1003h\x1b[?1006h";
/// Stops the mouse reports again.
pub const MOUSE_OFF: &[u8] = b"\x1b[?1006l\x1b[?1003l";

/// Longest incomplete sequence kept between chunks. A client that sends more
/// without finishing it loses the bytes instead of growing our buffer.
const MAX_PENDING: usize = 32;

/// Turns the byte stream of one SSH channel into keys and mouse events.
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
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<Input> {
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
pub fn decode(bytes: &[u8]) -> Vec<Input> {
    let (mut keys, used) = decode_complete(bytes);
    if bytes[used..] == [0x1b] {
        keys.push(Input::Key(Key::Esc));
    }
    keys
}

/// Decodes every complete key at the start of `bytes`. Returns the keys and
/// how many bytes they used; the rest may be the start of an unfinished
/// sequence.
fn decode_complete(bytes: &[u8]) -> (Vec<Input>, usize) {
    let mut keys = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            0x03 => {
                keys.push(Input::Key(Key::CtrlC));
                i += 1;
            }
            // Terminals send DEL or BS for Backspace.
            0x7f | 0x08 => {
                keys.push(Input::Key(Key::Backspace));
                i += 1;
            }
            b'\r' | b'\n' => {
                // Some clients send CR LF for one press of Enter.
                keys.push(Input::Key(Key::Enter));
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
                keys.push(Input::Key(Key::Char(char::from(b))));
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
                    keys.push(Input::Key(Key::Char(c)));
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
fn escape(bytes: &[u8]) -> Option<(Option<Input>, usize)> {
    match bytes.get(1) {
        None => None,
        Some(b'[' | b'O') => {
            // CSI or SS3: parameters, then one final byte in 0x40..=0x7e.
            let end = bytes[2..].iter().position(|b| (0x40..=0x7e).contains(b))?;
            let final_byte = bytes[2 + end];
            let params = &bytes[2..2 + end];
            if bytes[1] == b'[' && params.first() == Some(&b'<') {
                return Some((mouse(&params[1..], final_byte).map(Input::Mouse), 3 + end));
            }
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
            Some((key.map(Input::Key), 3 + end))
        }
        // ESC followed by anything else: Esc, then handle the rest normally.
        Some(_) => Some((Some(Input::Key(Key::Esc)), 1)),
    }
}

/// An SGR mouse report, `ESC [ < button ; column ; row M` (or `m` for a
/// release), from its parameters after the `<` and its final byte. Columns
/// and rows count from 1. Only movement and the left button going down
/// matter; the rest (releases, wheel, other buttons) are dropped.
fn mouse(params: &[u8], final_byte: u8) -> Option<Mouse> {
    let text = std::str::from_utf8(params).ok()?;
    let mut fields = text.split(';').map(|f| f.parse::<u16>().ok());
    let (button, col, row) = (fields.next()??, fields.next()??, fields.next()??);
    if fields.next().is_some() || final_byte != b'M' {
        return None;
    }
    let kind = if button & 32 != 0 {
        MouseKind::Moved
    } else if button & 0b1100_0011 == 0 {
        MouseKind::Clicked
    } else {
        return None;
    };
    Some(Mouse {
        col: col.checked_sub(1)?,
        row: row.checked_sub(1)?,
        kind,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(list: &[Key]) -> Vec<Input> {
        list.iter().copied().map(Input::Key).collect()
    }

    #[test]
    fn printable_and_control() {
        assert_eq!(
            decode(b"hjk"),
            keys(&[Key::Char('h'), Key::Char('j'), Key::Char('k')])
        );
        assert_eq!(decode(&[0x03]), keys(&[Key::CtrlC]));
        assert_eq!(decode(b"\r"), keys(&[Key::Enter]));
        assert_eq!(decode(b"\x7f\x08"), keys(&[Key::Backspace, Key::Backspace]));
        assert_eq!(decode(b"\r\n"), keys(&[Key::Enter]), "CR LF is one press");
    }

    #[test]
    fn arrows_in_both_modes() {
        assert_eq!(
            decode(b"\x1b[A\x1b[B\x1b[C\x1b[D"),
            keys(&[Key::Up, Key::Down, Key::Right, Key::Left])
        );
        assert_eq!(decode(b"\x1bOA\x1bOD"), keys(&[Key::Up, Key::Left]));
    }

    #[test]
    fn lone_escape_and_unknown_sequences() {
        assert_eq!(decode(b"\x1b"), keys(&[Key::Esc]));
        // F5 (ESC [ 1 5 ~) is skipped whole; the following key survives.
        assert_eq!(decode(b"\x1b[15~l"), keys(&[Key::Char('l')]));
        // Shift+Up (ESC [ 1 ; 2 A) is not plain Up.
        assert_eq!(decode(b"\x1b[1;2A"), keys(&[]));
        assert_eq!(decode(b"\x1bq"), keys(&[Key::Esc, Key::Char('q')]));
    }

    #[test]
    fn sequences_split_across_chunks() {
        let mut d = Decoder::default();
        assert_eq!(d.feed(b"\x1b"), keys(&[]));
        assert_eq!(d.feed(b"[A"), keys(&[Key::Up]));
        assert_eq!(d.feed(b"\x1b["), keys(&[]));
        assert_eq!(d.feed(b"D"), keys(&[Key::Left]));
        assert_eq!(d.feed(&"ơ".as_bytes()[..1]), keys(&[]));
        assert_eq!(d.feed(&"ơ".as_bytes()[1..]), keys(&[Key::Char('ơ')]));
    }

    #[test]
    fn lone_escape_is_reported_with_the_next_key() {
        let mut d = Decoder::default();
        assert_eq!(d.feed(b"\x1b"), keys(&[]));
        assert_eq!(d.feed(b"l"), keys(&[Key::Esc, Key::Char('l')]));
    }

    #[test]
    fn unfinished_sequences_do_not_grow_without_bound() {
        let mut d = Decoder::default();
        d.feed(b"\x1b[");
        for _ in 0..100 {
            d.feed(b"1;");
        }
        assert!(d.pending.len() <= MAX_PENDING);
        assert_eq!(d.feed(b"l"), keys(&[Key::Char('l')]));
    }

    #[test]
    fn utf8_characters() {
        assert_eq!(decode("ơ".as_bytes()), keys(&[Key::Char('ơ')]));
    }

    #[test]
    fn sgr_mouse_reports() {
        let m = |col, row, kind| Input::Mouse(Mouse { col, row, kind });
        // Left button down at column 10, row 5 (1-based on the wire).
        assert_eq!(decode(b"\x1b[<0;10;5M"), vec![m(9, 4, MouseKind::Clicked)]);
        // Movement with no button, and with the button held.
        assert_eq!(decode(b"\x1b[<35;1;1M"), vec![m(0, 0, MouseKind::Moved)]);
        assert_eq!(decode(b"\x1b[<32;3;2M"), vec![m(2, 1, MouseKind::Moved)]);
        // Releases, the right button and the wheel are dropped; keys after
        // them survive.
        assert_eq!(decode(b"\x1b[<0;10;5ml"), keys(&[Key::Char('l')]));
        assert_eq!(decode(b"\x1b[<2;10;5M"), keys(&[]));
        assert_eq!(decode(b"\x1b[<64;10;5M"), keys(&[]));
        // Junk in the report is dropped whole.
        assert_eq!(decode(b"\x1b[<0;5M"), keys(&[]), "two fields");
        assert_eq!(decode(b"\x1b[<0;0;5M"), keys(&[]));
    }

    #[test]
    fn a_mouse_report_split_across_chunks() {
        let mut d = Decoder::default();
        assert_eq!(d.feed(b"\x1b[<35;12"), keys(&[]));
        assert_eq!(
            d.feed(b";7M"),
            vec![Input::Mouse(Mouse {
                col: 11,
                row: 6,
                kind: MouseKind::Moved
            })]
        );
    }
}
