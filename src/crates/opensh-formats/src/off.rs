//! Bitmap-font glyph tables, `.off` files (`notes/formats/off.md`).
//!
//! A font is a glyph table plus a same-stem `.tga` atlas (decoded with [`crate::tga`]).
//! The header carries the glyph count, the letter spacing and the line gap; each glyph
//! record one rectangle per character code (its width is the glyph's advance).

use crate::FormatError;
use crate::reader::Reader;

const HEADER_SIZE: usize = 12;
const GLYPH_SIZE: usize = 17;

/// A parsed glyph table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Font {
    /// Letter spacing in pixels, added after every glyph (header word 2; 0 or 1 in the
    /// data).
    pub spacing: u32,
    /// Extra line gap in pixels, added to the tallest glyph's height (header word 3; 0 in
    /// every file of the data).
    pub line_gap: u32,
    /// Glyphs in file order (atlas packing order, not sorted by code).
    pub glyphs: Vec<Glyph>,
}

/// One glyph rectangle in the atlas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyph {
    /// Character code (Windows Western layout).
    pub code: u8,
    /// Left edge in atlas pixels.
    pub x: u32,
    /// Top edge in atlas pixels, measured from the top of the displayed image.
    pub y: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl Font {
    /// Parses a glyph table. The file size must be exactly `12 + 17 * count`.
    pub fn parse(bytes: &[u8]) -> Result<Font, FormatError> {
        let mut r = Reader::new(bytes, 0);
        let count = r.u32()? as usize;
        let spacing = r.u32()?;
        let line_gap = r.u32()?;
        let body = r.array(count, GLYPH_SIZE)?;
        if !r.is_empty() {
            return Err(FormatError::invalid(
                HEADER_SIZE + body.len(),
                format!(
                    "{} trailing bytes after {count} glyph records",
                    r.remaining()
                ),
            ));
        }
        let mut glyphs = Vec::with_capacity(count);
        let mut g = Reader::new(body, HEADER_SIZE);
        for _ in 0..count {
            glyphs.push(Glyph {
                code: g.u8()?,
                x: g.u32()?,
                y: g.u32()?,
                width: g.u32()?,
                height: g.u32()?,
            });
        }
        Ok(Font {
            spacing,
            line_gap,
            glyphs,
        })
    }

    /// The glyph for a character code (first match; codes are unique in the data).
    pub fn glyph(&self, code: u8) -> Option<&Glyph> {
        self.glyphs.iter().find(|g| g.code == code)
    }

    /// The tallest glyph's height (0 for an empty font).
    pub fn tallest(&self) -> u32 {
        self.glyphs.iter().map(|g| g.height).max().unwrap_or(0)
    }

    /// Line height: the tallest glyph plus the header's line gap.
    pub fn line_height(&self) -> u32 {
        self.tallest().saturating_add(self.line_gap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(spacing: u32, gap: u32, glyphs: &[(u8, u32, u32, u32, u32)]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend((glyphs.len() as u32).to_le_bytes());
        v.extend(spacing.to_le_bytes());
        v.extend(gap.to_le_bytes());
        for &(c, x, y, w, h) in glyphs {
            v.push(c);
            for n in [x, y, w, h] {
                v.extend(n.to_le_bytes());
            }
        }
        v
    }

    #[test]
    fn parses_glyphs() {
        let f = Font::parse(&table(1, 0, &[(b'A', 1, 2, 7, 9), (b'b', 10, 0, 5, 12)])).unwrap();
        assert_eq!((f.spacing, f.line_gap), (1, 0));
        assert_eq!(f.glyphs.len(), 2);
        assert_eq!(
            f.glyph(b'b'),
            Some(&Glyph {
                code: b'b',
                x: 10,
                y: 0,
                width: 5,
                height: 12
            })
        );
        assert_eq!(f.glyph(b'z'), None);
        assert_eq!(f.line_height(), 12);
    }

    #[test]
    fn empty_font_and_line_gap() {
        let f = Font::parse(&table(0, 5, &[])).unwrap();
        assert!(f.glyphs.is_empty());
        assert_eq!(f.line_gap, 5);
        assert_eq!(f.line_height(), 5);
        let f = Font::parse(&table(2, 3, &[(b'A', 0, 0, 4, 9), (b'g', 4, 0, 4, 11)])).unwrap();
        assert_eq!((f.spacing, f.tallest(), f.line_height()), (2, 11, 14));
    }

    #[test]
    fn rejects_wrong_sizes() {
        let good = table(0, 0, &[(b'A', 0, 0, 1, 1)]);
        assert!(Font::parse(&good[..good.len() - 1]).is_err());
        let mut long = good.clone();
        long.push(0);
        assert!(Font::parse(&long).is_err());
        assert!(Font::parse(&good[..11]).is_err());
        assert!(Font::parse(&[]).is_err());
        let mut huge = good;
        huge[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Font::parse(&huge).is_err());
    }
}
