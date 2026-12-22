//! Naval grid squares (`notes/content/world/naval-grid.md`; `documentation/campaign/careers/flotilla-and-grids.md`,
//! "Careers"): two letters name a large square, each following digit picks one of its 3 × 3
//! parts in reading order (1 top left, 9 bottom right), so `BE47` is part 7 of part 4 of `BE`.
//!
//! The large squares' edges and the layout of the irregular ones are *reference* values; the
//! printed campaign map of the stock install shows the same rows within about 0.1° (a plate
//! carrée whose drawn coast matches the world relief) and, in its inset, the reading-order
//! numbering of the parts (`ES1`..`ES9`, `ES31`..`ES39`). Squares are 8.1° of latitude tall;
//! their width is a multiple of a third of 8.1° (8.1°, 10.8°, 13.5°, about 20.2° in the far
//! north), so that they keep a similar area. Rows beyond the grid (`AA`..`AC`, `AP`..`AS`)
//! and squares it leaves out (`CL`, `CM`) continue its rows (*ours*).
//!
//! The large squares of the northern Atlantic, the North Sea, the Baltic, France and the
//! western Mediterranean are not split regularly: their edges step, their upper rows can have
//! wider squares than their lower ones, and their blocks of nine are laid out and numbered
//! each in its own way (`41 42 43 31 32 33` along one row of `AN`, `91 92 / 93 94 / … / 99 09`
//! in a column two squares wide). Such squares are listed in [`IRREGULAR`] row by row; every
//! other square follows [`BANDS`].

mod irregular;

pub use irregular::IRREGULAR;

use opensh_core::coords::GeoPos;

/// Height of a large square in degrees of latitude (486 nm).
pub const LARGE_SQUARE_LAT_DEG: f64 = 8.1;

/// A row of contiguous large squares of equal width: first letter, the second letters of
/// the westernmost and easternmost squares, the north and south edges and the west edge of
/// the westernmost square (degrees), and the width of each square (degrees of longitude).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    /// First letter of the squares.
    pub first: char,
    /// Second letter of the westernmost square.
    pub second: char,
    /// Second letter of the easternmost square (inclusive; letter `I` skipped).
    pub last: char,
    /// North edge (latitude).
    pub north: f64,
    /// South edge (latitude).
    pub south: f64,
    /// West edge of the westernmost square (longitude).
    pub west: f64,
    /// Width of one square in degrees of longitude.
    pub width: f64,
}

const fn band(
    first: char,
    second: char,
    last: char,
    north: f64,
    south: f64,
    west: f64,
    width: f64,
) -> Band {
    Band {
        first,
        second,
        last,
        north,
        south,
        west,
        width,
    }
}

/// The rows of large squares (*reference*; the rows and squares marked *ours* continue them).
pub const BANDS: &[Band] = &[
    // Beyond the grid's north edge (ours, on top of the arctic row).
    band('A', 'P', 'S', 77.1, 69.0, -55.8, 27.97),
    // Labrador and Greenland (ours: the arctic row continued west of AD).
    band('A', 'A', 'C', 69.0, 60.9, -105.1, 20.2),
    // Iceland and Norwegian seas.
    band('A', 'E', 'G', 69.0, 60.9, -24.2, 20.2),
    // Greece and the Aegean (CL, CM ours).
    band('C', 'K', 'M', 45.6, 37.5, 17.5, 10.8),
    // Eastern Mediterranean.
    band('C', 'O', 'O', 37.5, 29.4, 17.5, 10.8),
    // Newfoundland to the Bay of Biscay.
    band('B', 'A', 'E', 51.0, 42.9, -79.0, 13.5),
    // US east coast to the Azores.
    band('C', 'A', 'E', 42.9, 34.8, -78.7, 10.8),
    // Off Portugal and Gibraltar.
    band('C', 'G', 'G', 42.9, 34.8, -15.1, 10.8),
    // Gulf of Mexico to Madeira.
    band('D', 'A', 'J', 34.8, 26.7, -99.1, 10.8),
    // Gulf of Mexico, Bahamas, mid-Atlantic to the Canaries.
    band('D', 'K', 'U', 26.7, 18.6, -100.9, 8.1),
    // Pacific off Mexico.
    band('P', 'A', 'A', 18.6, 10.5, -100.9, 8.1),
    // Caribbean, mid-Atlantic, Cape Verde.
    band('E', 'A', 'K', 18.6, 10.5, -92.8, 8.1),
    // Panama to the Gulf of Guinea, with the two Pacific squares PB and PC west of it.
    band('P', 'B', 'C', 10.5, 2.4, -100.9, 8.1),
    band('E', 'L', 'W', 10.5, 2.4, -84.7, 8.1),
    // Equator, off Brazil to the Gulf of Guinea.
    band('F', 'A', 'H', 2.4, -5.7, -52.3, 8.1),
    // Off Pernambuco to Angola.
    band('F', 'J', 'P', -5.7, -13.8, -42.4, 8.1),
    // Off Bahia to Angola.
    band('F', 'Q', 'W', -13.8, -21.9, -42.4, 8.1),
    // Off Rio to Walvis Bay.
    band('G', 'A', 'J', -21.9, -30.0, -52.3, 8.1),
    // Off the River Plate to the Cape.
    band('G', 'K', 'R', -30.0, -38.1, -64.0, 10.8),
];

/// Named sea areas that the mods' patrol pools use instead of grid squares (Indian Ocean,
/// Black Sea; German names): name, north, south, west, east (degrees; *ours*, from the
/// plain meaning of the name).
pub const NAMED_AREAS: &[(&str, f64, f64, f64, f64)] = &[
    ("ANDAMAN", 14.0, 6.0, 92.0, 98.0),
    ("ARABMEER", 20.0, 8.0, 58.0, 70.0),
    ("ARAFURA", -8.0, -12.0, 130.0, 138.0),
    ("BENGALEN", 20.0, 10.0, 82.0, 92.0),
    ("CEYLON", 10.0, 4.0, 78.0, 84.0),
    ("INDOZN", -2.0, -15.0, 65.0, 85.0),
    ("KORALSEE", -12.0, -24.0, 148.0, 158.0),
    ("MALABAR", 15.0, 8.0, 70.0, 76.0),
    ("MALIDIVN", 6.0, -2.0, 70.0, 76.0),
    ("MOSAMBIK", -12.0, -24.0, 36.0, 44.0),
    ("O.AFRIKA", 2.0, -10.0, 40.0, 52.0),
    ("S.AFRIKA", -30.0, -38.0, 18.0, 34.0),
    ("S.AUST", -34.0, -42.0, 120.0, 140.0),
    ("S.INDOZN", -20.0, -35.0, 60.0, 90.0),
    ("TASMAN", -30.0, -42.0, 152.0, 166.0),
    ("TIMORSEE", -9.0, -13.0, 123.0, 130.0),
    ("W.AUST", -20.0, -34.0, 105.0, 114.0),
    ("W.INDOZN", -2.0, -15.0, 50.0, 65.0),
    ("ASOW", 47.0, 45.5, 35.5, 38.5),
    ("OST", 44.5, 41.5, 35.5, 41.0),
    ("WEST", 45.0, 42.0, 28.5, 34.0),
];

/// One row of two-digit squares of an irregular large square: its edges and the squares'
/// width (degrees), and the squares' two-digit labels from west to east. The last square
/// ends at the row's east edge, where the next large square begins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IrregularRow {
    /// North edge (latitude).
    pub north: f64,
    /// South edge (latitude).
    pub south: f64,
    /// West edge of the first square (longitude).
    pub west: f64,
    /// Width of each square but the last (degrees of longitude).
    pub width: f64,
    /// East edge of the last square (longitude).
    pub east: f64,
    /// Two-digit labels, west to east, parted by blanks.
    pub labels: &'static str,
}

impl IrregularRow {
    /// The squares of the large square `name` in this row, west to east.
    fn cells(&self, name: &str) -> impl Iterator<Item = GridSquare> {
        let row = *self;
        let last = row.labels.split(' ').count() - 1;
        row.labels.split(' ').enumerate().map(move |(i, label)| {
            let west = row.west + i as f64 * row.width;
            GridSquare {
                name: format!("{name}{label}"),
                north: row.north,
                south: row.south,
                west,
                east: if i == last {
                    row.east
                } else {
                    west + row.width
                },
            }
        })
    }
}

/// A large square whose two-digit squares are listed one by one ([`IrregularRow`]), as the
/// in-game map draws them, instead of the regular 3 × 3 × 3 × 3 split of a [`Band`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Irregular {
    /// The two letters.
    pub name: &'static str,
    /// Where the map writes the two letters (longitude, latitude).
    pub label_at: (f64, f64),
    /// The rows of two-digit squares, north to south.
    pub rows: &'static [IrregularRow],
}

impl Irregular {
    /// The irregular square named by the first two letters of `name`.
    pub fn named(name: &str) -> Option<&'static Irregular> {
        let head = name.get(..2)?;
        IRREGULAR.iter().find(|s| s.name.eq_ignore_ascii_case(head))
    }

    /// Every two-digit square, north-west first.
    pub fn cells(&self) -> impl Iterator<Item = GridSquare> + '_ {
        self.rows.iter().flat_map(|r| r.cells(self.name))
    }

    /// The block (first digit) a two-digit label belongs to: its first digit, or for a
    /// block's tenth place (`09`) its second.
    pub fn block_of(label: &str) -> Option<char> {
        let mut c = label.chars();
        match (c.next()?, c.next()?) {
            ('0', d) => Some(d),
            (d, _) => Some(d),
        }
    }

    /// The square that bounds the cells whose two-digit labels pass `keep`, named `name`.
    fn bounds_of(&self, name: String, keep: impl Fn(&str) -> bool) -> Option<GridSquare> {
        let n = self.name.len();
        self.cells()
            .filter(|c| keep(&c.name[n..]))
            .fold(None, |acc: Option<GridSquare>, c| {
                Some(match acc {
                    None => GridSquare {
                        name: name.clone(),
                        ..c
                    },
                    Some(a) => GridSquare {
                        name: a.name,
                        north: a.north.max(c.north),
                        south: a.south.min(c.south),
                        west: a.west.min(c.west),
                        east: a.east.max(c.east),
                    },
                })
            })
    }

    /// The whole square's bounding rectangle.
    pub fn bounds(&self) -> GridSquare {
        self.bounds_of(self.name.to_string(), |_| true)
            .unwrap_or(GridSquare {
                name: self.name.to_string(),
                north: 0.0,
                south: 0.0,
                west: 0.0,
                east: 0.0,
            })
    }

    /// The square of the digits after the letters (`""`, `"4"`, `"47"`, `"4712"`, `"09"`;
    /// `0` digits end the name as "the whole square" or "the whole block", except the tenth
    /// places such as `09`).
    fn parse_digits(&self, digits: &str) -> Option<GridSquare> {
        let d: Vec<char> = digits.chars().take(4).collect();
        if d.iter().any(|c| !c.is_ascii_digit()) {
            return None;
        }
        let whole = || Some(self.bounds());
        let block = |b: char| {
            self.bounds_of(format!("{}{b}", self.name), |l| {
                Self::block_of(l) == Some(b)
            })
        };
        match d.as_slice() {
            [] => whole(),
            ['0', ..] if d.get(1).is_none_or(|&c| c == '0') => whole(),
            [b] | [b, '0', ..] => block(*b),
            [a, b, rest @ ..] => {
                let label: String = [*a, *b].iter().collect();
                let mut sq = self.cells().find(|c| c.name[self.name.len()..] == label)?;
                for c in rest {
                    let k = c.to_digit(10)?;
                    if k == 0 {
                        break;
                    }
                    sq = sq.part(k)?;
                }
                Some(sq)
            }
        }
    }

    /// The square with `digits` digits that contains `pos`, if this square does.
    fn at(&self, pos: GeoPos, digits: usize) -> Option<GridSquare> {
        let cell = self
            .rows
            .iter()
            .filter(|r| pos.lat <= r.north && pos.lat > r.south)
            .flat_map(|r| r.cells(self.name))
            .find(|c| c.contains(pos))?;
        match digits {
            0 => Some(self.bounds()),
            1 => {
                let block = Self::block_of(&cell.name[self.name.len()..])?;
                self.parse_digits(&block.to_string())
            }
            n => Some(cell.refine(pos, n - 2)),
        }
    }
}

/// The order of second letters (no `I`).
const LETTERS: &str = "ABCDEFGHJKLMNOPQRSTUVWXYZ";

fn letter_index(c: char) -> Option<usize> {
    LETTERS.find(c)
}

/// Row and column (0..3 each, from the top left) of part `digit` (1..=9) of a square:
/// reading order, as the printed map's inset numbers them.
pub fn part_cell(digit: u32) -> Option<(u32, u32)> {
    (1..=9)
        .contains(&digit)
        .then(|| ((digit - 1) / 3, (digit - 1) % 3))
}

/// The digit (1..=9) of the part at `row`, `col` (0..3 each, from the top left).
pub fn part_digit(row: u32, col: u32) -> Option<u32> {
    (row < 3 && col < 3).then_some(row * 3 + col + 1)
}

/// A grid square: its name and edges in degrees.
#[derive(Debug, Clone, PartialEq)]
pub struct GridSquare {
    /// `AN47`.
    pub name: String,
    /// North edge (latitude).
    pub north: f64,
    /// South edge.
    pub south: f64,
    /// West edge (longitude).
    pub west: f64,
    /// East edge.
    pub east: f64,
}

impl GridSquare {
    /// The square's centre.
    pub fn centre(&self) -> GeoPos {
        GeoPos::new(
            (self.west + self.east) / 2.0,
            (self.north + self.south) / 2.0,
            0.0,
        )
    }

    /// Whether `pos` lies in the square (north and west edges inclusive).
    pub fn contains(&self, pos: GeoPos) -> bool {
        pos.lat <= self.north && pos.lat > self.south && pos.lon >= self.west && pos.lon < self.east
    }

    /// The part of this square with digit `digit` (1..=9); `None` for another digit.
    pub fn part(&self, digit: u32) -> Option<GridSquare> {
        let (row, col) = part_cell(digit)?;
        let (h, w) = (
            (self.north - self.south) / 3.0,
            (self.east - self.west) / 3.0,
        );
        let north = self.north - f64::from(row) * h;
        let west = self.west + f64::from(col) * w;
        Some(GridSquare {
            name: format!("{}{digit}", self.name),
            north,
            south: north - h,
            west,
            east: west + w,
        })
    }

    /// `levels` more 3 × 3 parts of this square towards `pos` (at most four digits in all).
    fn refine(mut self, pos: GeoPos, levels: usize) -> GridSquare {
        for _ in 0..levels.min(4) {
            let (h, w) = (
                (self.north - self.south) / 3.0,
                (self.east - self.west) / 3.0,
            );
            let row = (((self.north - pos.lat) / h).floor() as i64).clamp(0, 2) as u32;
            let col = (((pos.lon - self.west) / w).floor() as i64).clamp(0, 2) as u32;
            match part_digit(row, col).and_then(|d| self.part(d)) {
                Some(p) => self = p,
                None => break,
            }
        }
        self
    }

    /// The square of `name` (`AN`, `AN4`, `AN47`, `AN4712`: two letters and up to four
    /// digits 1..9, `0` digits ending the name as "the whole square"; in an irregular
    /// square the tenth places such as `AN09` too); `None` for a name the tables cannot
    /// place (unknown letters or squares). Named sea areas ([`NAMED_AREAS`]) parse too.
    pub fn parse(name: &str) -> Option<GridSquare> {
        let n = name.trim().to_ascii_uppercase();
        if let Some(irregular) = Irregular::named(&n)
            && let Some(digits) = n.get(2..)
            && digits.chars().all(|c| c.is_ascii_digit())
        {
            return irregular.parse_digits(digits);
        }
        Self::parse_in(BANDS, &n).or_else(|| {
            NAMED_AREAS
                .iter()
                .find(|a| a.0.eq_ignore_ascii_case(&n))
                .map(|&(name, north, south, west, east)| GridSquare {
                    name: name.to_string(),
                    north,
                    south,
                    west,
                    east,
                })
        })
    }

    /// [`GridSquare::parse`] with other bands and no irregular squares (for surveys of the
    /// table).
    pub fn parse_in(bands: &[Band], name: &str) -> Option<GridSquare> {
        let name = name.trim().to_ascii_uppercase();
        let mut chars = name.chars();
        let (first, second) = (chars.next()?, chars.next()?);
        let s = letter_index(second)?;
        let band = bands.iter().find(|b| {
            b.first == first
                && matches!(
                    (letter_index(b.second), letter_index(b.last)),
                    (Some(a), Some(z)) if a <= s && s <= z
                )
        })?;
        let col = (s - letter_index(band.second)?) as f64;
        let mut sq = GridSquare {
            name: format!("{first}{second}"),
            north: band.north,
            south: band.south,
            west: band.west + col * band.width,
            east: band.west + (col + 1.0) * band.width,
        };
        for c in chars.take(4) {
            let d = c.to_digit(10)?;
            if d == 0 {
                break;
            }
            sq = sq.part(d)?;
        }
        Some(sq)
    }

    /// The square with `digits` digits (0..=4) that contains `pos`, if a large square does.
    /// The irregular squares come first.
    pub fn at(pos: GeoPos, digits: usize) -> Option<GridSquare> {
        let p = pos.normalised();
        IRREGULAR
            .iter()
            .find_map(|s| s.at(p, digits))
            .or_else(|| Self::at_in(BANDS, pos, digits))
    }

    /// [`GridSquare::at`] with other bands and no irregular squares.
    pub fn at_in(bands: &[Band], pos: GeoPos, digits: usize) -> Option<GridSquare> {
        let pos = pos.normalised();
        for b in bands {
            if !(pos.lat <= b.north && pos.lat > b.south) {
                continue;
            }
            let col = ((pos.lon - b.west) / b.width).floor();
            let (Some(a), Some(z)) = (letter_index(b.second), letter_index(b.last)) else {
                continue;
            };
            if col < 0.0 || a + col as usize > z {
                continue;
            }
            let second = LETTERS.chars().nth(a + col as usize)?;
            let sq =
                GridSquare::parse_in(std::slice::from_ref(b), &format!("{}{second}", b.first))?;
            return Some(sq.refine(pos, digits));
        }
        None
    }

    /// The name of the square with `digits` digits (0..=4) that contains `pos` (`AN47`).
    pub fn name_at(pos: GeoPos, digits: usize) -> Option<String> {
        Self::at(pos, digits).map(|sq| sq.name)
    }

    /// The two-digit squares that overlap the rectangle `sw`..`ne` (degrees), each under
    /// the name the grid gives its centre (so overlapping rows and irregular squares give
    /// each place one name), for drawing the grid.
    pub fn cells_in(sw: GeoPos, ne: GeoPos) -> Vec<GridSquare> {
        let overlaps = |s: &GridSquare| {
            s.west < ne.lon && s.east > sw.lon && s.south < ne.lat && s.north > sw.lat
        };
        let mut out: Vec<GridSquare> = IRREGULAR
            .iter()
            .flat_map(|s| s.cells())
            .filter(overlaps)
            .collect();
        for b in BANDS {
            let (Some(a), Some(z)) = (letter_index(b.second), letter_index(b.last)) else {
                continue;
            };
            for k in a..=z {
                let Some(second) = LETTERS.chars().nth(k) else {
                    continue;
                };
                let Some(sq) =
                    Self::parse_in(std::slice::from_ref(b), &format!("{}{second}", b.first))
                else {
                    continue;
                };
                if !overlaps(&sq) {
                    continue;
                }
                for d1 in 1..=9 {
                    let Some(p1) = sq.part(d1) else { continue };
                    if !overlaps(&p1) {
                        continue;
                    }
                    for d2 in 1..=9 {
                        let Some(p2) = p1.part(d2) else { continue };
                        if overlaps(&p2)
                            && Self::name_at(p2.centre(), 2).as_deref() == Some(p2.name.as_str())
                        {
                            out.push(p2);
                        }
                    }
                }
            }
        }
        out
    }

    /// The large squares that overlap `sw`..`ne` (degrees) with the place of their two
    /// letters: an irregular square's observed place, else the centre of the square.
    pub fn squares_in(sw: GeoPos, ne: GeoPos) -> Vec<(String, GeoPos)> {
        let overlaps = |s: &GridSquare| {
            s.west < ne.lon && s.east > sw.lon && s.south < ne.lat && s.north > sw.lat
        };
        let mut out: Vec<(String, GeoPos)> = IRREGULAR
            .iter()
            .filter(|s| overlaps(&s.bounds()))
            .map(|s| {
                (
                    s.name.to_string(),
                    GeoPos::new(s.label_at.0, s.label_at.1, 0.0),
                )
            })
            .collect();
        for b in BANDS {
            let (Some(a), Some(z)) = (letter_index(b.second), letter_index(b.last)) else {
                continue;
            };
            for k in a..=z {
                let Some(second) = LETTERS.chars().nth(k) else {
                    continue;
                };
                let name = format!("{}{second}", b.first);
                if out.iter().any(|(n, _)| *n == name) {
                    continue;
                }
                if let Some(sq) = Self::parse_in(std::slice::from_ref(b), &name)
                    && overlaps(&sq)
                {
                    out.push((name, sq.centre()));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
