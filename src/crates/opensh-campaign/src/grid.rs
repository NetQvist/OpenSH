//! Naval grid squares (`notes/content/world/naval-grid.md`; `documentation/campaign/README.md`, "Career
//! patrols"): two letters name a large square, each following digit picks one of its 3 × 3
//! parts in reading order (1 top left, 9 bottom right), so `BE47` is part 7 of part 4 of `BE`.
//!
//! The large squares are measured from the stock install's printed campaign map (a picture in
//! its documentation folder, `notes/manual/campaign-map.md`): the map is a plate carrée whose
//! drawn coast matches the world relief (registered on it, 91–98 % agreement) and whose grid
//! lines give each square's edges to about ±0.05°. Its inset shows the reading-order
//! numbering of the parts (`ES1`..`ES9`, `ES31`..`ES39`). Squares are 8.1° of latitude tall;
//! their width is a multiple of a third of 8.1° (8.1°, 10.8°, 13.5°, about 20.2° in the far
//! north), so that they keep a similar area. Rows beyond the map (`AP`..`AS`) and squares the
//! map leaves out (`CL`, `CM`, `GR`) continue the measured rows (*ours*).
//!
//! The in-game navigation map (observed by an agent playing the original stock game,
//! 2026-12-12; `notes/observed/ui/navigation-map.md`) shows that the large squares of the North
//! Sea row are not split regularly: `AN` is eleven rows of two-digit squares tall (60.9° to
//! 51.0° N), its upper rows have wider squares than its lower ones, its edges step, and its
//! blocks of nine are laid out and numbered as drawn there (`41 42 43 31 32 33` along one
//! row, `91 92 / 93 94 / … / 99 09` in a column two squares wide). Such squares are listed in
//! [`IRREGULAR`] row by row; every other square follows [`BANDS`].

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

/// The rows of large squares, measured from the printed campaign map (see the module docs
/// and `notes/content/world/naval-grid.md` for the measurement and the confidence of each row).
/// [`GridSquare::at`] takes the first row that contains a position, so the Mediterranean
/// rows come before the `B` row they overlap over the Alps.
pub const BANDS: &[Band] = &[
    // Beyond the map's north edge (ours: the old fitted row, on top of the arctic row).
    band('A', 'P', 'S', 77.27, 69.17, -55.8, 27.97),
    // Greenland, Iceland and Norwegian seas (AD..AG drawn; AA..AC continue the row west).
    band('A', 'A', 'G', 69.17, 61.06, -104.66, 20.16),
    // Labrador Sea and south of Greenland.
    band('A', 'H', 'J', 59.17, 51.07, -66.89, 13.49),
    // AK..AO reach up to the arctic row: the printed map draws these squares' outlines up
    // to 61.06°, the in-game map AN's and AO's top at 60.9° (notes/content/world/naval-grid.md, "The A row").
    // Mid-Atlantic south of Iceland.
    band('A', 'K', 'K', 60.97, 52.87, -39.92, 13.49),
    // West of Ireland (a narrower square on the map).
    band('A', 'L', 'L', 60.97, 52.87, -26.41, 10.42),
    // British Isles: the in-game map's lines of 1.5° squares from 16.0° W to AN's west edge
    // at 2.5° W, top at 60.9° (its lower rows reach 51.0° there: ours keep 8.1°).
    band('A', 'M', 'M', 60.9, 52.8, -16.0, 13.5),
    // AN: an irregular square ([`IRREGULAR`]).
    // The Baltic: the in-game map's lines of 1.5° squares east of AN (9.5° E), 60.9° to
    // 52.8° N (its upper rows have wider squares and reach 24.0° E: ours keep 13.5°).
    band('A', 'O', 'O', 60.9, 52.8, 9.5, 13.5),
    // Gulf of Lion, Tyrrhenian Sea and Adriatic to the Black Sea (CL, CM ours).
    band('C', 'J', 'M', 45.67, 37.56, 6.6, 10.8),
    // Central and eastern Mediterranean.
    band('C', 'N', 'O', 37.56, 29.47, 6.6, 10.8),
    // Newfoundland to the Bay of Biscay, France and Germany.
    band('B', 'A', 'H', 51.07, 42.97, -78.86, 13.48),
    // US east coast to the Azores.
    band('C', 'A', 'E', 42.97, 34.86, -78.56, 10.8),
    // East of the Azores (a narrower square on the map).
    band('C', 'F', 'F', 42.97, 34.86, -24.56, 9.62),
    // Off Portugal, Gibraltar and the western Mediterranean.
    band('C', 'G', 'H', 42.97, 34.86, -14.94, 10.75),
    // Gulf of Mexico to Madeira.
    band('D', 'A', 'J', 34.86, 26.76, -98.93, 10.8),
    // Gulf of Mexico, Bahamas, mid-Atlantic to the Canaries.
    band('D', 'K', 'U', 26.76, 18.66, -100.73, 8.1),
    // Pacific off Mexico (one square on the map).
    band('P', 'A', 'A', 18.66, 10.56, -100.73, 8.1),
    // Caribbean, mid-Atlantic, Cape Verde.
    band('E', 'A', 'K', 18.66, 10.56, -92.63, 8.1),
    // Panama to the Gulf of Guinea, with the two Pacific squares PB and PC west of it
    // (seen on the in-game world map, labels only; the row is the Pacific side of EL).
    band('P', 'B', 'C', 10.56, 2.45, -100.73, 8.1),
    band('E', 'L', 'W', 10.56, 2.45, -84.54, 8.1),
    // Equator, off Brazil to the Gulf of Guinea.
    band('F', 'A', 'H', 2.45, -5.65, -52.15, 8.1),
    // Off Pernambuco to Angola.
    band('F', 'J', 'P', -5.65, -13.75, -42.27, 8.1),
    // Off Bahia to Angola.
    band('F', 'Q', 'W', -13.75, -21.85, -42.27, 8.1),
    // Off Rio to Walvis Bay.
    band('G', 'A', 'J', -21.85, -29.95, -52.15, 8.1),
    // Off the River Plate to the Cape (GR ours).
    band('G', 'K', 'R', -29.95, -38.06, -63.82, 10.8),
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

/// One row of two-digit squares of an irregular large square: its north and south edges,
/// the west edge of its first square and the squares' width (degrees), and the squares'
/// two-digit labels from west to east.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IrregularRow {
    /// North edge (latitude).
    pub north: f64,
    /// South edge (latitude).
    pub south: f64,
    /// West edge of the first square (longitude).
    pub west: f64,
    /// Width of each square (degrees of longitude).
    pub width: f64,
    /// Two-digit labels, west to east.
    pub labels: &'static [&'static str],
}

/// A large square whose two-digit squares are listed one by one ([`IrregularRow`]), as the
/// in-game map draws them, instead of the regular 3 × 3 × 3 × 3 split of a [`Band`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Irregular {
    /// The two letters.
    pub name: &'static str,
    /// Where the in-game map writes the two letters (longitude, latitude).
    pub label_at: (f64, f64),
    /// The rows of two-digit squares, north to south.
    pub rows: &'static [IrregularRow],
}

const fn row(
    north: f64,
    south: f64,
    west: f64,
    width: f64,
    labels: &'static [&'static str],
) -> IrregularRow {
    IrregularRow {
        north,
        south,
        west,
        width,
        labels,
    }
}

/// Width of `AN`'s upper squares: eight across its 14.5° from 5.0° W to 9.5° E.
const AN_UPPER: f64 = 14.5 / 8.0;

/// The irregular large squares.
///
/// `AN` (North Sea), observed on the in-game navigation map (an agent playing the original
/// stock game, 2026-12-12; `notes/observed/ui/navigation-map.md`, `notes/content/world/naval-grid.md` "The A
/// row"): eleven rows of 0.9° from 60.9° down to 51.0° N; the upper five rows have squares
/// of 1.8125° from 5.0° W (seven to 7.69° E in the top two rows, eight to 9.5° E below),
/// the lower six 1.5° squares from 2.5° W (the sixth row from 4.0° W, the last row only six
/// squares). Labels seen: rows three to five from 1.375° W (`41`..`39`), rows six to ten
/// from 1.0° W, the bottom row's `78`, `87`, `88`, `89`. *Ours* (unseen, Low): the
/// squares west of them (`51`, `54`, `57`, `71`, `74`, `77`, `79`; the block of `1x` two
/// squares wide and five rows deep, the `2x` block five wide and two deep, numbered in
/// reading order like the observed `9x` block, the tenth place of a block written `0` and
/// the block's digit like the observed `09`; the extra square at 4.0° W written `05`). The
/// unseen numbering fits the patrol pools: the squares they never use (`AN17`, `AN19`,
/// `AN25`, `AN32`, `AN33`, `AN57`, `AN71`, `AN72`, `AN85`) lie on land.
pub const IRREGULAR: &[Irregular] = &[Irregular {
    name: "AN",
    label_at: (3.1, 56.2),
    rows: &[
        row(
            60.9,
            60.0,
            -5.0,
            AN_UPPER,
            &["11", "12", "21", "22", "23", "24", "25"],
        ),
        row(
            60.0,
            59.1,
            -5.0,
            AN_UPPER,
            &["13", "14", "26", "27", "28", "29", "02"],
        ),
        row(
            59.1,
            58.2,
            -5.0,
            AN_UPPER,
            &["15", "16", "41", "42", "43", "31", "32", "33"],
        ),
        row(
            58.2,
            57.3,
            -5.0,
            AN_UPPER,
            &["17", "18", "44", "45", "46", "34", "35", "36"],
        ),
        row(
            57.3,
            56.4,
            -5.0,
            AN_UPPER,
            &["19", "01", "47", "48", "49", "37", "38", "39"],
        ),
        row(
            56.4,
            55.5,
            -4.0,
            1.5,
            &["05", "51", "52", "53", "61", "62", "63", "91", "92"],
        ),
        row(
            55.5,
            54.6,
            -2.5,
            1.5,
            &["54", "55", "56", "64", "65", "66", "93", "94"],
        ),
        row(
            54.6,
            53.7,
            -2.5,
            1.5,
            &["57", "58", "59", "67", "68", "69", "95", "96"],
        ),
        row(
            53.7,
            52.8,
            -2.5,
            1.5,
            &["71", "72", "73", "81", "82", "83", "97", "98"],
        ),
        row(
            52.8,
            51.9,
            -2.5,
            1.5,
            &["74", "75", "76", "84", "85", "86", "99", "09"],
        ),
        row(51.9, 51.0, -2.5, 1.5, &["77", "78", "79", "87", "88", "89"]),
    ],
}];

impl Irregular {
    /// The irregular square named by the first two letters of `name`.
    pub fn named(name: &str) -> Option<&'static Irregular> {
        let head = name.get(..2)?;
        IRREGULAR.iter().find(|s| s.name.eq_ignore_ascii_case(head))
    }

    /// Every two-digit square, north-west first.
    pub fn cells(&self) -> impl Iterator<Item = GridSquare> + '_ {
        self.rows.iter().flat_map(move |r| {
            r.labels.iter().enumerate().map(move |(i, label)| {
                let west = r.west + i as f64 * r.width;
                GridSquare {
                    name: format!("{}{label}", self.name),
                    north: r.north,
                    south: r.south,
                    west,
                    east: west + r.width,
                }
            })
        })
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
        let r = self
            .rows
            .iter()
            .find(|r| pos.lat <= r.north && pos.lat > r.south)?;
        let i = ((pos.lon - r.west) / r.width).floor();
        if i < 0.0 {
            return None;
        }
        let label = *r.labels.get(i as usize)?;
        let west = r.west + i * r.width;
        let cell = GridSquare {
            name: format!("{}{label}", self.name),
            north: r.north,
            south: r.south,
            west,
            east: west + r.width,
        };
        match digits {
            0 => Some(self.bounds()),
            1 => self.parse_digits(&Self::block_of(label)?.to_string()),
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
mod tests {
    use super::*;

    fn geo(lon: f64, lat: f64) -> GeoPos {
        GeoPos::new(lon, lat, 0.0)
    }

    #[test]
    fn parts_are_numbered_in_reading_order() {
        assert_eq!(part_cell(1), Some((0, 0)));
        assert_eq!(part_cell(3), Some((0, 2)));
        assert_eq!(part_cell(4), Some((1, 0)));
        assert_eq!(part_cell(9), Some((2, 2)));
        assert_eq!(part_cell(0), None);
        assert_eq!(part_cell(10), None);
        for d in 1..=9 {
            let (r, c) = part_cell(d).unwrap();
            assert_eq!(part_digit(r, c), Some(d));
        }
        assert_eq!(part_digit(3, 0), None);
    }

    #[test]
    fn names_divide_in_reading_order() {
        let be = GridSquare::parse("BE").unwrap();
        assert!((be.north - be.south - LARGE_SQUARE_LAT_DEG).abs() < 0.01);
        let b4 = GridSquare::parse("be4").unwrap();
        assert_eq!(b4.name, "BE4");
        assert!((b4.north - (be.north - (be.north - be.south) / 3.0)).abs() < 1e-9);
        assert!((b4.west - be.west).abs() < 1e-9);
        let b47 = GridSquare::parse("BE47").unwrap();
        assert!((b47.east - b47.west - (be.east - be.west) / 9.0).abs() < 1e-9);
        assert!((b47.south - (be.north - (be.north - be.south) * 6.0 / 9.0)).abs() < 1e-9);
        // The inset of the printed map: ES3 is the top right part, ES31..ES39 split it.
        let es = GridSquare::parse("ES").unwrap();
        let es3 = GridSquare::parse("ES3").unwrap();
        assert!((es3.east - es.east).abs() < 1e-9 && (es3.north - es.north).abs() < 1e-9);
        let es39 = GridSquare::parse("ES39").unwrap();
        assert!((es39.east - es.east).abs() < 1e-9);
        assert!((es39.south - (es.north - (es.north - es.south) / 3.0)).abs() < 1e-9);
        assert_eq!(GridSquare::parse("AN00").unwrap().name, "AN");
        assert!(GridSquare::parse("ZZ12").is_none());
        assert!(GridSquare::parse("AZ").is_none());
        assert_eq!(GridSquare::parse("ost").unwrap().name, "OST");
        assert!(GridSquare::parse("NOWHERE").is_none());
        assert!(GridSquare::parse("A").is_none());
    }

    #[test]
    fn rows_are_contiguous_and_squares_fit_their_rows() {
        for b in BANDS {
            assert!(
                (b.north - b.south - LARGE_SQUARE_LAT_DEG).abs() < 0.02,
                "{b:?}"
            );
            assert!(b.width > 8.0 && b.width < 28.5, "{b:?}");
        }
        // Neighbouring squares share their edges.
        for (a, b) in [("AK", "AL"), ("AL", "AM"), ("CE", "CF"), ("CF", "CG")] {
            let (a, b) = (GridSquare::parse(a).unwrap(), GridSquare::parse(b).unwrap());
            assert!((a.east - b.west).abs() < 0.02, "{a:?} {b:?}");
        }
        for (a, b) in [("AJ", "BC"), ("BD", "CD"), ("DD", "DQ"), ("FA", "FJ")] {
            let (a, b) = (GridSquare::parse(a).unwrap(), GridSquare::parse(b).unwrap());
            assert!((a.south - b.north).abs() < 0.02, "{a:?} {b:?}");
        }
        // AK..AO meet the arctic row (within the two maps' disagreement).
        let (ae, al) = (
            GridSquare::parse("AE").unwrap(),
            GridSquare::parse("AL").unwrap(),
        );
        assert!((ae.south - al.north).abs() < 0.1);
    }

    #[test]
    fn anchors_from_the_maps_and_history() {
        // In-game navigation map (2026-12-12): around Wilhelmshaven the two-digit squares
        // are 1.5° x 0.9° with lines at 6.5, 8.0, 9.5 E and 54.6, 53.7, 52.8 N.
        let w = GridSquare::parse("AN98").unwrap();
        assert!(
            (w.west - 8.0).abs() < 1e-9 && (w.east - 9.5).abs() < 1e-9,
            "{w:?}"
        );
        assert!(
            (w.north - 53.7).abs() < 1e-9 && (w.south - 52.8).abs() < 1e-9,
            "{w:?}"
        );
        let at2 = |lon, lat| GridSquare::name_at(geo(lon, lat), 2).unwrap();
        assert_eq!(at2(8.107, 53.510), "AN98", "Wilhelmshaven");
        assert_eq!(at2(7.325, 54.096), "AN95", "the observed boat");
        // Wilhelmshaven and Flensburg lie in AN, Hamburg and Kiel east of it in AO.
        let at0 = |lon, lat| GridSquare::name_at(geo(lon, lat), 0);
        for (lon, lat) in [(8.16, 53.55), (9.43, 54.79)] {
            assert_eq!(at0(lon, lat).as_deref(), Some("AN"));
        }
        for (lon, lat) in [(9.99, 53.55), (10.13, 54.32)] {
            assert_eq!(at0(lon, lat).as_deref(), Some("AO"));
        }
        // The patrol pools: AN16 holds Scapa Flow, AN47 and AN81 (a first career patrol)
        // lie at sea off Scotland and Holland.
        assert!(GridSquare::parse("AN16").unwrap().contains(geo(-3.1, 58.9)));
        assert!(GridSquare::parse("AN81").unwrap().contains(geo(3.0, 53.3)));
        // History: CA on the US east coast.
        assert!(GridSquare::parse("CA").unwrap().contains(geo(-74.0, 40.7)));
        // Printed map: Gibraltar in CG, the Azores in CE, Freetown in ET, Halifax in BB,
        // Reykjavik in AE, Cape Town in GQ/GR.
        let at = |lon, lat| GridSquare::name_at(geo(lon, lat), 0).unwrap();
        assert_eq!(at(-5.35, 36.14), "CG");
        assert_eq!(at(-28.0, 38.5), "CE");
        assert_eq!(at(-13.23, 8.48), "ET");
        assert_eq!(at(-63.6, 44.65), "BB");
        assert_eq!(at(-21.9, 64.15), "AE");
        assert!(matches!(at(18.42, -33.92).as_str(), "GQ" | "GR"));
    }

    /// The labels of the in-game navigation map (observed by an agent playing the original
    /// stock game, 2026-12-12), at their screen places converted with each shot's scale.
    #[test]
    fn labels_match_the_observed_navigation_map() {
        // 500 km scale: 60 px per degree, x 461 = 6.5 E, y 349 = 53.7 N.
        let z2: &[(f64, f64, &str)] = &[
            (40.0, 49.0, "41"),
            (149.0, 49.0, "42"),
            (257.0, 49.0, "43"),
            (364.0, 49.0, "31"),
            (473.0, 49.0, "32"),
            (581.0, 49.0, "33"),
            (40.0, 103.0, "44"),
            (149.0, 103.0, "45"),
            (257.0, 103.0, "46"),
            (364.0, 103.0, "34"),
            (473.0, 103.0, "35"),
            (581.0, 103.0, "36"),
            (40.0, 157.0, "47"),
            (149.0, 157.0, "48"),
            (257.0, 157.0, "49"),
            (364.0, 157.0, "37"),
            (473.0, 157.0, "38"),
            (581.0, 157.0, "39"),
            (56.0, 211.0, "52"),
            (146.0, 211.0, "53"),
            (235.0, 211.0, "61"),
            (326.0, 211.0, "62"),
            (416.0, 211.0, "63"),
            (505.0, 211.0, "91"),
            (596.0, 211.0, "92"),
            (56.0, 265.0, "55"),
            (146.0, 265.0, "56"),
            (235.0, 265.0, "64"),
            (326.0, 265.0, "65"),
            (416.0, 265.0, "66"),
            (505.0, 265.0, "93"),
            (596.0, 265.0, "94"),
            (56.0, 319.0, "58"),
            (146.0, 319.0, "59"),
            (235.0, 319.0, "67"),
            (326.0, 319.0, "68"),
            (416.0, 319.0, "69"),
            (505.0, 319.0, "95"),
            (596.0, 319.0, "96"),
            (56.0, 373.0, "72"),
            (146.0, 373.0, "73"),
            (235.0, 373.0, "81"),
            (326.0, 373.0, "82"),
            (416.0, 373.0, "83"),
            (505.0, 373.0, "97"),
            (596.0, 373.0, "98"),
            (56.0, 427.0, "75"),
            (146.0, 427.0, "76"),
            (235.0, 427.0, "84"),
            (326.0, 427.0, "85"),
            (416.0, 427.0, "86"),
            (505.0, 427.0, "99"),
            (596.0, 427.0, "09"),
            (56.0, 481.0, "78"),
            (235.0, 481.0, "87"),
            (326.0, 481.0, "88"),
            (416.0, 481.0, "89"),
        ];
        for &(x, y, label) in z2 {
            let g = geo(6.5 + (x - 461.0) / 60.0, 53.7 - (y - 349.0) / 60.0);
            assert_eq!(
                GridSquare::name_at(g, 2).as_deref(),
                Some(format!("AN{label}").as_str()),
                "500 km shot at ({x}, {y})"
            );
        }
        // 125 km scale: 240 px per degree, x 313 = 6.5 E, y 207 = 54.6 N.
        let z3: &[(f64, f64, &str)] = &[
            (138.0, 94.0, "AN66"),
            (498.0, 94.0, "AN93"),
            (858.0, 94.0, "AN94"),
            (138.0, 310.0, "AN69"),
            (498.0, 310.0, "AN95"),
            (858.0, 310.0, "AN96"),
            (138.0, 526.0, "AN83"),
            (498.0, 526.0, "AN97"),
            (858.0, 526.0, "AN98"),
        ];
        for &(x, y, label) in z3 {
            let g = geo(6.5 + (x - 313.0) / 240.0, 54.6 - (y - 207.0) / 240.0);
            assert_eq!(
                GridSquare::name_at(g, 2).as_deref(),
                Some(label),
                "125 km ({x}, {y})"
            );
        }
        // The career start at Wilhelmshaven: x 486 = 8.0 E, y 281 = 53.7 N.
        let career: &[(f64, f64, &str)] = &[
            (310.0, 169.0, "AN95"),
            (670.0, 169.0, "AN96"),
            (310.0, 385.0, "AN97"),
            (670.0, 385.0, "AN98"),
            (310.0, 601.0, "AN99"),
            (670.0, 601.0, "AN09"),
        ];
        for &(x, y, label) in career {
            let g = geo(8.0 + (x - 486.25) / 240.0, 53.7 - (y - 281.25) / 240.0);
            assert_eq!(
                GridSquare::name_at(g, 2).as_deref(),
                Some(label),
                "career ({x}, {y})"
            );
        }
    }

    #[test]
    fn irregular_names_parse_and_cover_their_square() {
        let an = Irregular::named("AN").unwrap();
        // 85 places: nine blocks of nine and four tenth places.
        assert_eq!(an.cells().count(), 85);
        let mut names: Vec<String> = an.cells().map(|c| c.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 85, "every label once");
        for c in an.cells() {
            assert_eq!(GridSquare::parse(&c.name).as_ref(), Some(&c));
            assert_eq!(GridSquare::name_at(c.centre(), 2), Some(c.name.clone()));
        }
        assert_eq!(GridSquare::parse("an09").unwrap().name, "AN09");
        assert_eq!(GridSquare::parse("AN00").unwrap().name, "AN");
        assert_eq!(GridSquare::parse("AN0").unwrap().name, "AN");
        let whole = GridSquare::parse("AN").unwrap();
        assert_eq!(
            (whole.north, whole.south, whole.west, whole.east),
            (60.9, 51.0, -5.0, 9.5)
        );
        let block = GridSquare::parse("AN9").unwrap();
        assert!((block.west - 6.5).abs() < 1e-9 && (block.south - 51.9).abs() < 1e-9);
        assert_eq!(GridSquare::parse("AN40").unwrap().name, "AN4");
        let fine = GridSquare::parse("AN9512").unwrap();
        assert_eq!(
            GridSquare::name_at(fine.centre(), 4).as_deref(),
            Some("AN9512")
        );
        assert_eq!(
            GridSquare::name_at(fine.centre(), 1).as_deref(),
            Some("AN9")
        );
        assert!(GridSquare::parse("AN10").is_some(), "block 1, ended by 0");
        assert!(GridSquare::parse("AN03").is_none(), "no such tenth place");
        assert_eq!(GridSquare::parse("ANDAMAN").unwrap().name, "ANDAMAN");
        // The view lists each place once.
        let cells = GridSquare::cells_in(geo(5.0, 52.0), geo(11.0, 56.0));
        assert!(cells.iter().any(|c| c.name == "AN95"));
        assert!(cells.iter().any(|c| c.name.starts_with("AO")));
        let squares = GridSquare::squares_in(geo(5.0, 52.0), geo(11.0, 56.0));
        assert!(squares.iter().any(|(n, _)| n == "AN"));
    }

    #[test]
    fn at_inverts_parse() {
        for n in [
            "AN47", "AM1234", "BF55", "CJ19", "DT62", "GR99", "AE5", "CN74", "AL11", "FW99", "AS13",
        ] {
            let sq = GridSquare::parse(n).unwrap();
            assert_eq!(GridSquare::name_at(sq.centre(), n.len() - 2).unwrap(), n);
        }
        assert!(GridSquare::at(geo(120.0, -60.0), 2).is_none());
        assert_eq!(
            GridSquare::name_at(geo(-30.0, 40.0), 0).as_deref(),
            Some("CE")
        );
    }
}
