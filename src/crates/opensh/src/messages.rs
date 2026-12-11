//! The officers' message text: the original's own English strings (`Menu/en_menu.txt`, ids
//! below) and the contact range classes (`Cfg/Contacts.cfg` `[ContactRange]`), read at load.
//! Where the data has no string the callers pass an English fallback (marked at each use in
//! `events.rs`).

use std::collections::HashMap;

use opensh_vfs::Vfs;

/// Range class limits when `Contacts.cfg` is missing (metres: short, medium, long).
pub const DEFAULT_RANGES: [f64; 3] = [1000.0, 3000.0, 20000.0];

/// String ids in the English string table.
pub mod id {
    /// "Torpedo Impact!"
    pub const TORPEDO_IMPACT: u32 = 597;
    /// "Torpedo is a dud, sir!"
    pub const TORPEDO_DUD: u32 = 710;
    /// "Torpedo missed, sir!"
    pub const TORPEDO_MISSED: u32 = 711;
    /// "Firing tube %d, sir!"
    pub const FIRING_TUBE: u32 = 650;
    /// "Hull damaged, sir!"
    pub const HULL_DAMAGED: u32 = 595;
    /// "U-Boat destroyed."
    pub const BOAT_DESTROYED: u32 = 560;
    /// Range words: Short, Medium, Long (+0, +1, +2).
    pub const RANGE_WORDS: u32 = 801;
    /// "Ship spotted, sir! Bearing %03d! %s range!"
    pub const SHIP_SPOTTED: u32 = 810;
    /// "Submarine spotted, sir! Bearing %03d! %s range!"
    pub const SUBMARINE_SPOTTED: u32 = 812;
    /// "All stop" (the telegraph names follow: 1011 slow ... 1015 flank).
    pub const ALL_STOP: u32 = 1010;
    /// "Back slow", "Back standard", "Back full" (+0, +1, +2).
    pub const BACK_SLOW: u32 = 1016;
    /// "Current depth %.0f meters"
    pub const CURRENT_DEPTH: u32 = 1029;
    /// "Surface the boat"
    pub const SURFACE: u32 = 1031;
    /// "Periscope depth"
    pub const PERISCOPE_DEPTH: u32 = 1032;
    /// "Crash dive"
    pub const CRASH_DIVE: u32 = 1035;
}

/// Loaded message text and range classes.
#[derive(Debug, Clone)]
pub struct Messages {
    strings: HashMap<u32, String>,
    ranges: [f64; 3],
}

impl Default for Messages {
    /// No data: every lookup returns its fallback; default range classes.
    fn default() -> Self {
        Self {
            strings: HashMap::new(),
            ranges: DEFAULT_RANGES,
        }
    }
}

/// `id=text` lines of a `[STRINGS]` file (whole-line `;` comments, cp1252 text).
fn parse_strings(bytes: &[u8]) -> HashMap<u32, String> {
    let text: String = bytes.iter().map(|&b| char::from(b)).collect();
    let mut map = HashMap::new();
    for line in text.lines() {
        if line.starts_with(';') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=')
            && let Ok(id) = key.trim().parse::<u32>()
        {
            map.insert(id, value.trim_end().to_string());
        }
    }
    map
}

/// `[ContactRange]` Short/Medium/Long of a `Contacts.cfg`.
fn parse_ranges(bytes: &[u8]) -> Option<[f64; 3]> {
    let text: String = bytes.iter().map(|&b| char::from(b)).collect();
    let mut in_section = false;
    let mut out = DEFAULT_RANGES;
    let mut found = false;
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("").trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_section = name.trim().eq_ignore_ascii_case("ContactRange");
        } else if in_section && let Some((key, value)) = line.split_once('=') {
            let slot = ["short", "medium", "long"]
                .iter()
                .position(|k| key.trim().eq_ignore_ascii_case(k));
            if let (Some(slot), Ok(v)) = (slot, value.trim().parse::<f64>()) {
                out[slot] = v;
                found = true;
            }
        }
    }
    found.then_some(out)
}

impl Messages {
    /// Reads the string table and `Contacts.cfg` from the data roots (missing files give
    /// fallbacks and default ranges).
    pub fn load(vfs: &Vfs) -> Self {
        let strings = match vfs.read("data/Menu/en_menu.txt") {
            Ok(b) => parse_strings(&b),
            Err(e) => {
                tracing::warn!("English string table not read: {e}");
                HashMap::new()
            }
        };
        let ranges = vfs
            .read("data/Cfg/Contacts.cfg")
            .ok()
            .and_then(|b| parse_ranges(&b))
            .unwrap_or(DEFAULT_RANGES);
        Self { strings, ranges }
    }

    /// The string `id`, or `fallback`.
    pub fn text<'a>(&'a self, id: u32, fallback: &'a str) -> &'a str {
        self.strings.get(&id).map_or(fallback, String::as_str)
    }

    /// The string `id` (or `fallback`) with its format specifiers filled from `args`.
    pub fn line(&self, id: u32, fallback: &str, args: &[&str]) -> String {
        fill(self.text(id, fallback), args)
    }

    /// The range word ("Short", "Medium", "Long") for a range in metres.
    pub fn range_word(&self, metres: f64) -> &str {
        let (slot, fallback) = if metres < self.ranges[0] {
            (0, "Short")
        } else if metres < self.ranges[1] {
            (1, "Medium")
        } else {
            (2, "Long")
        };
        self.text(id::RANGE_WORDS + slot, fallback)
    }
}

/// Replaces `%d`, `%03d`, `%s`, `%.0f`-style specifiers with `args` in order.
pub fn fill(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut chars = template.chars().peekable();
    let mut next = args.iter();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut spec = String::new();
        while let Some(&n) = chars.peek() {
            chars.next();
            if n.is_ascii_alphabetic() {
                let arg = next.next().copied().unwrap_or("");
                let width = spec
                    .strip_prefix('0')
                    .and_then(|w| w.parse::<usize>().ok())
                    .unwrap_or(0);
                for _ in arg.len()..width {
                    out.push('0');
                }
                out.push_str(arg);
                break;
            }
            if n == '%' {
                out.push('%');
                break;
            }
            spec.push(n);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_specifiers() {
        assert_eq!(
            fill(
                "Ship spotted, sir! Bearing %03d! %s range!",
                &["5", "Short"]
            ),
            "Ship spotted, sir! Bearing 005! Short range!"
        );
        assert_eq!(
            fill("Current depth %.0f meters", &["10"]),
            "Current depth 10 meters"
        );
    }

    #[test]
    fn parses_tables() {
        let m = parse_strings(b"[STRINGS]\r\nMaxStrings=5\r\n;c\r\n7=Hi there \r\n8=\r\n");
        assert_eq!(m.get(&7).map(String::as_str), Some("Hi there"));
        let r = parse_ranges(b"[ContactRange]\nShort=500 ;x\nMedium=2000\nLong=9000\n").unwrap();
        assert_eq!(r, [500.0, 2000.0, 9000.0]);
        let msgs = Messages {
            strings: HashMap::new(),
            ranges: r,
        };
        assert_eq!(msgs.range_word(1500.0), "Medium");
        assert_eq!(Messages::default().range_word(25000.0), "Long");
    }
}
