//! Text decoding. The original's text files are single-byte Windows-1252 (cp1252); they
//! must not be decoded as UTF-8 (`notes/formats/cfg.md`, "Encoding").

/// Unicode code points for cp1252 bytes 0x80–0x9F (public Windows-1252 code page). The five
/// unassigned bytes map to the C1 control with the same value, so decoding never fails.
const HIGH: [char; 32] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
];

/// Decodes cp1252 bytes to a `String`. Total: every byte maps to one character.
pub fn decode_cp1252(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9F => HIGH[(b - 0x80) as usize],
            _ => char::from(b),
        })
        .collect()
}

/// Encodes one character back to its cp1252 byte (the inverse of [`decode_cp1252`]);
/// `None` for characters outside the code page.
pub fn encode_cp1252_char(c: char) -> Option<u8> {
    let v = u32::from(c);
    if v < 0x80 || (0xA0..=0xFF).contains(&v) {
        return Some(v as u8);
    }
    HIGH.iter().position(|&h| h == c).map(|i| 0x80 + i as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_ascii_latin1_and_high_range() {
        assert_eq!(decode_cp1252(b"Abc"), "Abc");
        assert_eq!(decode_cp1252(&[0xE4, 0xDF]), "äß");
        assert_eq!(
            decode_cp1252(&[0x80, 0x93, 0x94, 0x81]),
            "\u{20AC}\u{201C}\u{201D}\u{0081}"
        );
    }

    #[test]
    fn encodes_back() {
        for b in 0..=255u8 {
            let c = decode_cp1252(&[b]).chars().next().unwrap();
            assert_eq!(encode_cp1252_char(c), Some(b));
        }
        assert_eq!(encode_cp1252_char('\u{4E00}'), None);
    }
}
