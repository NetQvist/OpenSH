//! Help text files (`data/Menu/<lang>_help.txt`, `notes/formats/txt.md`, "Help text"): the
//! in-game help page's sections.
//!
//! The first line is a header: a separator character, then the tab length in pixels
//! (`#120 ...` stock, `#210` OAE, `#250` GWX), then a comment. Every later line that starts
//! with the separator opens a section and names it (`# NAVIGATION CONTROLS`); the lines up
//! to the next one are the section's text, kept as written: a TAB between a key and what it
//! does, colour tags `` `C0xRRGGBBAA` `` … `` `C0x0` `` (drawn by `opensh_ui::draw`).

use crate::text::decode_cp1252;

/// The data's help file of a language (`en`, `de`, `fr`).
pub fn help_path(lang: &str) -> String {
    format!(
        "data/Menu/{}_help.txt",
        crate::language::code(lang).unwrap_or(crate::language::ENGLISH)
    )
}

/// One section of the help file: its title line and its text lines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HelpSection {
    /// The title after the separator (trimmed).
    pub title: String,
    /// The lines up to the next section, trailing blank lines dropped.
    pub lines: Vec<String>,
}

/// A parsed help file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HelpText {
    /// The tab length in pixels of the 1024x768 canvas (the header's number; 0 when the
    /// header gives none).
    pub tab: f32,
    /// The sections in file order (the page's buttons choose them by number, from 1).
    pub sections: Vec<HelpSection>,
}

impl HelpText {
    /// Parses a help file (cp1252). Total: text without a header gives no sections.
    pub fn parse(bytes: &[u8]) -> HelpText {
        let text = decode_cp1252(bytes);
        let mut lines = text.lines().map(|l| l.trim_end_matches('\r'));
        let Some(header) = lines.next() else {
            return HelpText::default();
        };
        let mut chars = header.chars();
        let Some(sep) = chars.next() else {
            return HelpText::default();
        };
        let digits: String = chars.take_while(char::is_ascii_digit).collect();
        let tab = digits.parse::<f32>().unwrap_or(0.0);
        let mut sections: Vec<HelpSection> = Vec::new();
        for line in lines {
            if let Some(title) = line.strip_prefix(sep) {
                sections.push(HelpSection {
                    title: title.trim().to_string(),
                    lines: Vec::new(),
                });
            } else if let Some(s) = sections.last_mut() {
                s.lines.push(line.to_string());
            }
        }
        for s in &mut sections {
            while s.lines.last().is_some_and(|l| l.trim().is_empty()) {
                s.lines.pop();
            }
        }
        HelpText { tab, sections }
    }

    /// Section `n` (1 = the first), if the file has it.
    pub fn section(&self, n: usize) -> Option<&HelpSection> {
        n.checked_sub(1).and_then(|i| self.sections.get(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_sections_and_lines() {
        let src = b"#120 comment\r\n\r\n# FIRST\r\n `C0xFFFFAAFF`HEAD`C0x0`\r\n\r\n1\tOne\r\n\r\n\r\n# SECOND\r\nX\t\tTwo\r\n";
        let h = HelpText::parse(src);
        assert_eq!(h.tab, 120.0);
        assert_eq!(h.sections.len(), 2);
        assert_eq!(h.sections[0].title, "FIRST");
        assert_eq!(
            h.sections[0].lines,
            vec![" `C0xFFFFAAFF`HEAD`C0x0`", "", "1\tOne"]
        );
        assert_eq!(
            h.section(2).map(|s| s.lines.clone()),
            Some(vec!["X\t\tTwo".to_string()])
        );
        assert!(h.section(0).is_none() && h.section(3).is_none());
    }

    #[test]
    fn empty_and_headerless() {
        assert_eq!(HelpText::parse(b""), HelpText::default());
        let h = HelpText::parse(b"no number\nline\n");
        assert_eq!(h.tab, 0.0);
        assert!(h.sections.is_empty());
        assert_eq!(help_path("ge"), "data/Menu/de_help.txt");
        assert_eq!(help_path("xx"), "data/Menu/en_help.txt");
    }
}
