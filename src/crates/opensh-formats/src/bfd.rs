//! Tiled world terrain archive, `.BFI` index + `.BFD` data (`notes/formats/bfd.md`).
//!
//! The index lists entries (`CELL/CELLxx.ext` name + `u32` size); the data file is the plain
//! concatenation of the entries in index order, so offsets are running sums. Each of the
//! 360 × 180 one-degree cells has a land mask (`MK.RL2`, 601 × 601, [`crate::rl`] `.RL2`
//! codec) and a relief grid (`RS.RL`, 126 × 126, `.RL` codec).
//!
//! [`BfdIndex::parse`] reads only the small index; cells are then decoded on demand from
//! the byte range of their entries ([`BfdIndex::cell`], [`decode_mask`], [`decode_relief`]),
//! so the ~250 MB data file never needs to be loaded whole.

use std::ops::Range;

use crate::FormatError;
use crate::reader::Reader;
use crate::rl::{decode_rl, decode_rl2};

/// Cells around the globe (one per degree of longitude).
pub const CELL_COLUMNS: usize = 360;
/// Cells from pole to pole (one per degree of latitude).
pub const CELL_ROWS: usize = 180;
/// Side of a decoded land mask: 600 pixels per degree + 1 shared with the east/south
/// neighbour.
pub const MASK_SIDE: usize = 601;
/// Side of a decoded relief grid: 120 samples per degree + 1 shared, with a 2-sample apron
/// before and a 3-sample apron after (Likely; `bfd.md`).
pub const RELIEF_SIDE: usize = 126;

/// A one-degree cell, named by its west and north edges in whole degrees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellId {
    /// West edge, -180..=179 degrees (east positive).
    pub west: i16,
    /// North edge, -89..=90 degrees (north positive).
    pub north: i16,
}

impl CellId {
    /// A cell from its west and north edges, `None` outside the globe.
    pub fn new(west: i16, north: i16) -> Option<CellId> {
        ((-180..180).contains(&west) && (-89..=90).contains(&north))
            .then_some(CellId { west, north })
    }

    /// The cell containing a position in degrees. Longitude wraps, latitude is clamped
    /// (a point on a cell's west or north edge belongs to that cell; the south pole belongs
    /// to the southernmost row). NaN maps to the cell at 0 E / 0 N.
    pub fn containing(lon: f64, lat: f64) -> CellId {
        let lon = if lon.is_nan() { 0.0 } else { lon };
        let lat = if lat.is_nan() { 0.0 } else { lat };
        // Saturating float-to-int casts cannot panic.
        let west = (lon.floor() as i64 + 180).rem_euclid(360) - 180;
        let north = (lat.ceil() as i64).clamp(-89, 90);
        CellId {
            west: west as i16,
            north: north as i16,
        }
    }

    /// Parses the index name form `E001N000` / `W180S089` (case-insensitive; a directory
    /// part and a suffix after the eight characters are ignored when given a full entry
    /// name's file part).
    pub fn parse(label: &str) -> Option<CellId> {
        let b = label.as_bytes();
        if b.len() < 8 {
            return None;
        }
        let digits = |s: &[u8]| -> Option<i16> {
            s.iter().try_fold(0i16, |acc, &c| {
                c.is_ascii_digit().then(|| acc * 10 + i16::from(c - b'0'))
            })
        };
        let lon = digits(&b[1..4])?;
        let lat = digits(&b[5..8])?;
        let west = match b[0].to_ascii_uppercase() {
            b'E' => lon,
            b'W' => -lon,
            _ => return None,
        };
        let north = match b[4].to_ascii_uppercase() {
            b'N' => lat,
            b'S' => -lat,
            _ => return None,
        };
        CellId::new(west, north)
    }

    /// The index name form, e.g. `W005N049` (`E` for west edges >= 1, `W` otherwise, as
    /// in the data: there is no `E000`).
    pub fn label(&self) -> String {
        let (ew, lon) = if self.west >= 1 {
            ('E', self.west)
        } else {
            ('W', -self.west)
        };
        let (ns, lat) = if self.north >= 0 {
            ('N', self.north)
        } else {
            ('S', -self.north)
        };
        format!("{ew}{lon:03}{ns}{lat:03}")
    }

    /// Column in a 360-wide grid, 0 = the cell starting at -180.
    pub fn column(&self) -> usize {
        (i32::from(self.west) + 180) as usize
    }

    /// Row in a 180-high grid, 0 = the cell ending at the north pole.
    pub fn row(&self) -> usize {
        (90 - i32::from(self.north)) as usize
    }

    /// The cell at `column`, `row` of the 360 × 180 grid.
    pub fn from_grid(column: usize, row: usize) -> Option<CellId> {
        (column < CELL_COLUMNS && row < CELL_ROWS)
            .then(|| CellId::new(column as i16 - 180, 90 - row as i16))
            .flatten()
    }

    /// The east neighbour (wrapping across the date line).
    pub fn east(&self) -> CellId {
        CellId {
            west: if self.west == 179 {
                -180
            } else {
                self.west + 1
            },
            north: self.north,
        }
    }
}

/// Byte range of one entry in the `.BFD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryRange {
    /// Offset of the entry from the start of the `.BFD`.
    pub offset: u64,
    /// Size in bytes.
    pub size: u32,
}

impl EntryRange {
    /// As a `usize` range for slicing an in-memory `.BFD` (`None` if it does not fit).
    pub fn range(&self) -> Option<Range<usize>> {
        let start = usize::try_from(self.offset).ok()?;
        start.checked_add(self.size as usize).map(|end| start..end)
    }
}

/// The two entries of one cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellEntries {
    /// The land mask (`MK.RL2`).
    pub mask: EntryRange,
    /// The relief grid (`RS.RL`).
    pub relief: EntryRange,
}

/// The parsed `.BFI`: per-cell entry ranges in the `.BFD`.
#[derive(Debug, Clone)]
pub struct BfdIndex {
    /// Row-major `CELL_ROWS × CELL_COLUMNS`, north row first; `None` for cells missing
    /// either entry.
    cells: Vec<Option<CellEntries>>,
    /// Entry count from the header.
    entry_count: u32,
    /// Sum of all entry sizes = expected `.BFD` size.
    data_len: u64,
    /// Entries whose name is not a cell mask/relief (kept out of `cells`).
    other_entries: u32,
}

#[derive(Clone, Copy)]
enum Kind {
    Mask,
    Relief,
}

impl BfdIndex {
    /// Parses a `.BFI`. Errors on truncation, bad names (no NUL, non-ASCII), a cell entry
    /// listed twice, or a count that does not match the entries present.
    pub fn parse(bfi: &[u8]) -> Result<BfdIndex, FormatError> {
        let mut r = Reader::new(bfi, 0);
        let entry_count = r.u32()?;
        let mut half: Vec<[Option<EntryRange>; 2]> = vec![[None, None]; CELL_COLUMNS * CELL_ROWS];
        let mut offset = 0u64;
        let mut other_entries = 0u32;
        let mut seen = 0u32;
        while !r.is_empty() {
            let at = r.offset();
            let rest = r.rest();
            let Some(nul) = rest.iter().position(|&b| b == 0) else {
                return Err(FormatError::invalid(at, "entry name without NUL"));
            };
            let name = &rest[..nul];
            if !name.is_ascii() {
                return Err(FormatError::invalid(at, "non-ASCII entry name"));
            }
            let mut r2 = Reader::new(&rest[nul + 1..], at + nul + 1);
            let size = r2.u32()?;
            r = r2;
            seen = seen
                .checked_add(1)
                .ok_or_else(|| FormatError::invalid(at, "entry count overflows"))?;
            let range = EntryRange { offset, size };
            offset += u64::from(size);
            // Name: `CELL/CELLxx.ext`; the file part decides the cell and kind.
            let name = std::str::from_utf8(name).unwrap_or_default();
            let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
            let upper = file.to_ascii_uppercase();
            let kind = match upper.get(8..) {
                Some("MK.RL2") => Some(Kind::Mask),
                Some("RS.RL") => Some(Kind::Relief),
                _ => None,
            };
            let (Some(kind), Some(cell)) = (kind, CellId::parse(&upper)) else {
                tracing::debug!("bfi: unrecognised entry {name:?} at {at}");
                other_entries += 1;
                continue;
            };
            let slot = &mut half[cell.row() * CELL_COLUMNS + cell.column()][kind as usize];
            if slot.is_some() {
                return Err(FormatError::invalid(at, format!("duplicate entry {name}")));
            }
            *slot = Some(range);
        }
        if seen != entry_count {
            return Err(FormatError::invalid(
                0,
                format!("header says {entry_count} entries, found {seen}"),
            ));
        }
        let cells = half
            .into_iter()
            .map(|[mask, relief]| {
                Some(CellEntries {
                    mask: mask?,
                    relief: relief?,
                })
            })
            .collect();
        Ok(BfdIndex {
            cells,
            entry_count,
            data_len: offset,
            other_entries,
        })
    }

    /// The entries of a cell, `None` if the archive lacks it.
    pub fn cell(&self, id: CellId) -> Option<CellEntries> {
        self.cells
            .get(id.row() * CELL_COLUMNS + id.column())
            .copied()
            .flatten()
    }

    /// All cells present, north row first, west to east.
    pub fn cells(&self) -> impl Iterator<Item = (CellId, CellEntries)> + '_ {
        self.cells.iter().enumerate().filter_map(|(i, c)| {
            let id = CellId::from_grid(i % CELL_COLUMNS, i / CELL_COLUMNS)?;
            Some((id, (*c)?))
        })
    }

    /// Number of entries in the index header.
    pub fn entry_count(&self) -> u32 {
        self.entry_count
    }

    /// Sum of all entry sizes: the size the `.BFD` must have.
    pub fn data_len(&self) -> u64 {
        self.data_len
    }

    /// Entries that are not a cell mask or relief (0 in all known data).
    pub fn other_entries(&self) -> u32 {
        self.other_entries
    }
}

/// Decodes a `MK.RL2` land mask entry to 601 × 601 bytes, row-major, north row first
/// (0 = sea, 1 = land in all known data; other values are passed through).
pub fn decode_mask(entry: &[u8]) -> Result<Vec<u8>, FormatError> {
    decode_square(decode_rl2(entry)?, MASK_SIDE, "mask")
}

/// Decodes an `RS.RL` relief entry to 126 × 126 relief bytes, row-major, north row first
/// (46 = sea level; `bfd.md` "Relief byte").
pub fn decode_relief(entry: &[u8]) -> Result<Vec<u8>, FormatError> {
    decode_square(decode_rl(entry)?, RELIEF_SIDE, "relief")
}

fn decode_square(data: Vec<u8>, side: usize, what: &str) -> Result<Vec<u8>, FormatError> {
    if data.len() != side * side {
        return Err(FormatError::invalid(
            0,
            format!(
                "{what} has {} samples, expected {side} x {side}",
                data.len()
            ),
        ));
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, size: u32) -> Vec<u8> {
        let mut v = name.as_bytes().to_vec();
        v.push(0);
        v.extend(size.to_le_bytes());
        v
    }

    fn bfi(entries: &[(&str, u32)]) -> Vec<u8> {
        let mut v = (entries.len() as u32).to_le_bytes().to_vec();
        for (n, s) in entries {
            v.extend(entry(n, *s));
        }
        v
    }

    #[test]
    fn cell_names() {
        let c = CellId::parse("W005N049").unwrap();
        assert_eq!((c.west, c.north), (-5, 49));
        assert_eq!(c.label(), "W005N049");
        assert_eq!(
            CellId::parse("E001N000").unwrap(),
            CellId::new(1, 0).unwrap()
        );
        assert_eq!(
            CellId::parse("W000S089").unwrap(),
            CellId::new(0, -89).unwrap()
        );
        assert_eq!(CellId::parse("W180N090").unwrap().column(), 0);
        assert_eq!(CellId::parse("W180N090").unwrap().row(), 0);
        assert_eq!(CellId::parse("E179S089").unwrap().column(), 359);
        assert_eq!(CellId::parse("E179S089").unwrap().row(), 179);
        assert_eq!(CellId::new(0, 5).unwrap().label(), "W000N005");
        assert_eq!(CellId::new(0, -1).unwrap().label(), "W000S001");
        for bad in [
            "E180N000", "W181N000", "E001N091", "E001S090", "X001N000", "E0a1N000", "E01N0",
        ] {
            assert!(CellId::parse(bad).is_none(), "{bad}");
        }
        for (col, row) in [(0, 0), (359, 179), (185, 41)] {
            let c = CellId::from_grid(col, row).unwrap();
            assert_eq!((c.column(), c.row()), (col, row));
            assert_eq!(CellId::parse(&c.label()), Some(c));
        }
        assert!(CellId::from_grid(360, 0).is_none());
        assert_eq!(CellId::new(179, 3).unwrap().east().west, -180);
    }

    #[test]
    fn containing() {
        // Brest, Kiel.
        assert_eq!(CellId::containing(-4.49, 48.38).label(), "W005N049");
        assert_eq!(CellId::containing(10.15, 54.34).label(), "E010N055");
        assert_eq!(CellId::containing(0.5, 0.5).label(), "W000N001");
        assert_eq!(CellId::containing(-0.5, -0.5).label(), "W001N000");
        assert_eq!(CellId::containing(180.0, 90.0).label(), "W180N090");
        assert_eq!(CellId::containing(-180.0, -90.0).label(), "W180S089");
        assert_eq!(CellId::containing(2.0, 3.0), CellId::new(2, 3).unwrap());
        assert_eq!(CellId::containing(f64::NAN, f64::INFINITY).north, 90);
    }

    #[test]
    fn index_parse() {
        let data = bfi(&[
            ("E001N000/E001N000MK.RL2", 40),
            ("E001N000/E001N000RS.RL", 256),
            ("W005N049/W005N049MK.RL2", 100),
            ("W005N049/W005N049RS.RL", 7),
            ("README", 3),
        ]);
        let idx = BfdIndex::parse(&data).unwrap();
        assert_eq!(idx.entry_count(), 5);
        assert_eq!(idx.data_len(), 406);
        assert_eq!(idx.other_entries(), 1);
        let c = idx.cell(CellId::parse("W005N049").unwrap()).unwrap();
        assert_eq!(
            c.mask,
            EntryRange {
                offset: 296,
                size: 100
            }
        );
        assert_eq!(c.relief.range(), Some(396..403));
        assert_eq!(idx.cells().count(), 2);
        assert!(idx.cell(CellId::new(2, 0).unwrap()).is_none());
        // A cell with only one entry is not listed.
        let half = bfi(&[("E002N000/E002N000MK.RL2", 4)]);
        assert_eq!(BfdIndex::parse(&half).unwrap().cells().count(), 0);
    }

    #[test]
    fn index_errors() {
        assert!(BfdIndex::parse(&[1, 0]).is_err());
        let mut no_nul = 1u32.to_le_bytes().to_vec();
        no_nul.extend(b"E001N000/E001N000RS.RL");
        assert!(BfdIndex::parse(&no_nul).is_err());
        let mut short = bfi(&[("E001N000/E001N000RS.RL", 5)]);
        short.truncate(short.len() - 1);
        assert!(BfdIndex::parse(&short).is_err());
        let dup = bfi(&[("E001N000/E001N000RS.RL", 5), ("E001N000/E001N000RS.RL", 5)]);
        assert!(BfdIndex::parse(&dup).is_err());
        let mut count = bfi(&[("E001N000/E001N000RS.RL", 5)]);
        count[0] = 2;
        assert!(BfdIndex::parse(&count).is_err());
        let mut latin = bfi(&[("E001N000/E001N000RS.RL", 5)]);
        latin[5] = 0xe9;
        assert!(BfdIndex::parse(&latin).is_err());
        assert_eq!(
            BfdIndex::parse(&0u32.to_le_bytes())
                .unwrap()
                .cells()
                .count(),
            0
        );
    }

    #[test]
    fn decode_entries() {
        // Relief: 126 x 126 = 15,876 = 125 runs of 127 + 1 literal.
        let mut rs = 15_876u32.to_le_bytes().to_vec();
        for _ in 0..125 {
            rs.extend([127, 46]);
        }
        rs.extend([0xff, 9]);
        let relief = decode_relief(&rs).unwrap();
        assert_eq!(relief.len(), RELIEF_SIDE * RELIEF_SIDE);
        assert_eq!(relief[0], 46);
        assert_eq!(relief[15_875], 9);
        // Mask: 601 x 601 = 361,201 = 11 x 32,767 + 764.
        let mut mk = 361_201u32.to_le_bytes().to_vec();
        for _ in 0..11 {
            mk.extend(32_767i16.to_le_bytes());
            mk.push(1);
        }
        mk.extend(764i16.to_le_bytes());
        mk.push(0);
        let mask = decode_mask(&mk).unwrap();
        assert_eq!(mask.len(), MASK_SIDE * MASK_SIDE);
        assert_eq!((mask[0], mask[361_200]), (1, 0));
        // Wrong declared size: decodes, but is not a mask/relief.
        let mut small = 4u32.to_le_bytes().to_vec();
        small.extend([4, 0]);
        assert!(decode_relief(&small).is_err());
        assert!(decode_mask(&[1, 2, 3]).is_err());
    }
}
