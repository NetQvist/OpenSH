//! Naval grid squares (`notes/content/naval-grid.md`; `documentation/campaign.md`, "Career
//! patrols"): two letters name a large square, each following digit picks one of its 3 × 3
//! parts in reading order (1 top left, 9 bottom right), so `AN47` is part 7 of part 4 of `AN`.
//!
//! The large squares are measured from the stock install's printed campaign map (a picture in
//! its documentation folder, `notes/manual/campaign-map.md`): the map is a plate carrée whose
//! drawn coast matches the world relief (registered on it, 91–98 % agreement) and whose grid
//! lines give each square's edges to about ±0.05°. Its inset shows the reading-order
//! numbering of the parts (`ES1`..`ES9`, `ES31`..`ES39`). The in-game navigation map
//! (`notes/observed/stations.md`) draws AN's lines near Wilhelmshaven 0.13° west of the
//! printed map and labels them `AN9x`, which puts `AK`..`AO` 1.8° further north than the
//! printed map's inner lines; the table follows the in-game map there (Medium confidence,
//! `naval-grid.md`, "The A row"). Squares are 8.1° of latitude tall; their width is a multiple of a third of
//! 8.1° (8.1°, 10.8°, 13.5°, about 20.2° in the far north), so that they keep a similar
//! area. Rows beyond the map (`AP`..`AS`) and squares the map leaves out (`CL`, `CM`, `GR`)
//! continue the measured rows (*ours*).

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
/// and `notes/content/naval-grid.md` for the measurement and the confidence of each row).
/// [`GridSquare::at`] takes the first row that contains a position, so the Mediterranean
/// rows come before the `B` row they overlap over the Alps.
pub const BANDS: &[Band] = &[
    // Beyond the map's north edge (ours: the old fitted row, on top of the arctic row).
    band('A', 'P', 'S', 77.27, 69.17, -55.8, 27.97),
    // Greenland, Iceland and Norwegian seas (AD..AG drawn; AA..AC continue the row west).
    band('A', 'A', 'G', 69.17, 61.06, -104.66, 20.16),
    // Labrador Sea and south of Greenland.
    band('A', 'H', 'J', 59.17, 51.07, -66.89, 13.49),
    // AK..AO lie 1.8° further north than the map's inner lines show, against the arctic row:
    // the in-game map labels the squares around Wilhelmshaven AN9x, and the printed map
    // draws these squares' outlines up to 61.06° (naval-grid.md, "The A row").
    // Mid-Atlantic south of Iceland.
    band('A', 'K', 'K', 60.97, 52.87, -39.92, 13.49),
    // West of Ireland (a narrower square on the map).
    band('A', 'L', 'L', 60.97, 52.87, -26.41, 10.42),
    // British Isles, North Sea and the Baltic; west edge and width from the in-game map's
    // lines (the printed map has them 0.13° further east).
    band('A', 'M', 'O', 60.97, 52.87, -15.99, 13.527),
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
    // Panama to the Gulf of Guinea.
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

    /// The square of `name` (`AN`, `AN4`, `AN47`, `AN4712`: two letters and up to four
    /// digits 1..9, `0` digits ending the name as "the whole square"); `None` for a name the
    /// table cannot place (unknown letters). Named sea areas ([`NAMED_AREAS`]) parse too.
    pub fn parse(name: &str) -> Option<GridSquare> {
        Self::parse_in(BANDS, name).or_else(|| {
            let n = name.trim();
            NAMED_AREAS
                .iter()
                .find(|a| a.0.eq_ignore_ascii_case(n))
                .map(|&(name, north, south, west, east)| GridSquare {
                    name: name.to_string(),
                    north,
                    south,
                    west,
                    east,
                })
        })
    }

    /// [`GridSquare::parse`] with other bands (for surveys of the table).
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
    pub fn at(pos: GeoPos, digits: usize) -> Option<GridSquare> {
        Self::at_in(BANDS, pos, digits)
    }

    /// [`GridSquare::at`] with other bands.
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
            let mut sq =
                GridSquare::parse_in(std::slice::from_ref(b), &format!("{}{second}", b.first))?;
            for _ in 0..digits.min(4) {
                let (h, w) = ((sq.north - sq.south) / 3.0, (sq.east - sq.west) / 3.0);
                let row = (((sq.north - pos.lat) / h).floor() as i64).clamp(0, 2) as u32;
                let col = (((pos.lon - sq.west) / w).floor() as i64).clamp(0, 2) as u32;
                sq = sq.part(part_digit(row, col)?)?;
            }
            return Some(sq);
        }
        None
    }

    /// The name of the square with `digits` digits (0..=4) that contains `pos` (`AN47`).
    pub fn name_at(pos: GeoPos, digits: usize) -> Option<String> {
        Self::at(pos, digits).map(|sq| sq.name)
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
        let an = GridSquare::parse("AN").unwrap();
        assert!((an.north - an.south - LARGE_SQUARE_LAT_DEG).abs() < 0.01);
        let a4 = GridSquare::parse("an4").unwrap();
        assert_eq!(a4.name, "AN4");
        assert!((a4.north - (an.north - (an.north - an.south) / 3.0)).abs() < 1e-9);
        assert!((a4.west - an.west).abs() < 1e-9);
        let a47 = GridSquare::parse("AN47").unwrap();
        assert!((a47.east - a47.west - (an.east - an.west) / 9.0).abs() < 1e-9);
        assert!((a47.south - (an.north - (an.north - an.south) * 6.0 / 9.0)).abs() < 1e-9);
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
        // In-game navigation map: lines at 6.554, 8.057, 9.560 E and 54.647, 53.745,
        // 52.843 N bound the two-digit squares around Wilhelmshaven.
        let an = GridSquare::parse("AN").unwrap();
        let w = (an.east - an.west) / 9.0;
        let h = (an.north - an.south) / 9.0;
        for (line, k) in [(6.554, 6.0), (8.057, 7.0), (9.560, 8.0)] {
            assert!((an.west + k * w - line).abs() < 0.05, "lon {line}");
        }
        for (line, k) in [(54.647, 7.0), (53.745, 8.0), (52.843, 9.0)] {
            assert!((an.north - k * h - line).abs() < 0.05, "lat {line}");
        }
        // Its labels: Wilhelmshaven lies in the square labelled AN98, the bottom row of
        // the view holds AN97 and AN98, and every label of the view begins with AN9.
        let at2 = |lon, lat| GridSquare::name_at(geo(lon, lat), 2).unwrap();
        assert_eq!(at2(8.164, 53.553), "AN98");
        assert_eq!(at2(7.3, 53.3), "AN97");
        for (lon, lat) in [(7.3, 55.0), (8.8, 55.0), (7.3, 54.2), (8.8, 54.2)] {
            assert!(at2(lon, lat).starts_with("AN9"), "{lon} {lat}");
        }
        // Wilhelmshaven, Hamburg, Kiel and Flensburg lie in AN.
        for (lon, lat) in [(8.16, 53.55), (9.99, 53.55), (10.13, 54.32), (9.43, 54.79)] {
            assert_eq!(GridSquare::name_at(geo(lon, lat), 0).as_deref(), Some("AN"));
        }
        // History: AN1879 east of northern Scotland, just south of Scapa Flow; CA on the
        // US east coast.
        let c = GridSquare::parse("AN1879").unwrap().centre();
        assert!(
            (57.5..59.0).contains(&c.lat) && (-3.0..1.0).contains(&c.lon),
            "{c:?}"
        );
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
