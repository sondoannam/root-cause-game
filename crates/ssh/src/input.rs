//! Bytes from an SSH channel, decoded into keys.

use root_cause_ui::Key;

/// Decodes one chunk of terminal input. A lone ESC at the end of a chunk is
/// the Esc key; unknown escape sequences are skipped whole.
pub fn decode(bytes: &[u8]) -> Vec<Key> {
    let mut keys = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            0x03 => {
                keys.push(Key::CtrlC);
                i += 1;
            }
            0x1b => {
                let (key, used) = escape(&bytes[i..]);
                keys.extend(key);
                i += used;
            }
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
                let end = (i + len).min(bytes.len());
                if let Some(c) = std::str::from_utf8(&bytes[i..end])
                    .ok()
                    .and_then(|s| s.chars().next())
                {
                    keys.push(Key::Char(c));
                }
                i = end;
            }
            _ => i += 1,
        }
    }
    keys
}

/// An escape sequence at the start of `bytes` (which starts with ESC).
/// Returns the key, if any, and how many bytes it used.
fn escape(bytes: &[u8]) -> (Option<Key>, usize) {
    match bytes.get(1) {
        None => (Some(Key::Esc), 1),
        Some(b'[' | b'O') => {
            // CSI or SS3: parameters, then one final byte in 0x40..=0x7e.
            let Some(end) = bytes[2..].iter().position(|b| (0x40..=0x7e).contains(b)) else {
                return (None, bytes.len());
            };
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
            (key, 3 + end)
        }
        // ESC followed by anything else: Esc, then handle the rest normally.
        Some(_) => (Some(Key::Esc), 1),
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
        assert_eq!(decode(b"\r\n"), vec![]);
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
    fn utf8_characters() {
        assert_eq!(decode("ơ".as_bytes()), vec![Key::Char('ơ')]);
    }
}
