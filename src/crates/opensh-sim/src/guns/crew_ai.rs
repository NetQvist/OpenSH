//! The boat's own gun crews' range rules (`data/Cfg/CrewAI.cfg` `[CrewAI]`, *data*;
//! `documentation/simulation/guns.md`, "Crew orders"; `notes/content/rules/sim.md`): the
//! watch officer's short / medium / long range orders of the deck gun and the flak, and the
//! range to which a crew firing at will picks a target.
//!
//! Short and medium are `range 1` and `range 2`; long is the selection range: the stock
//! manual's short and medium equal `range 1 / 2` and its long "maximum" equals the
//! selection range (8000 / 2000 m). The data's `range 3` has no known use (read, not used).
//!
//! | Key | Stock | OAE | GWX |
//! |-----|------:|----:|----:|
//! | `Cannon range 1/2/3` | 1000 / 3000 / 5000 | 2000 / 4000 / 9000 | 1500 / 5000 / 10 000 |
//! | `AA guns range 1/2/3` | 500 / 1000 / 1500 | 1000 / 2000 / 3000 | 1000 / 3000 / 4000 |
//! | `Cannon Selection Range` | 8000 | 10 000 | 15 000 |
//! | `AAGuns Selection Range` | 2000 | 4000 | 6000 |
//!
//! The file's `Recomended Torpedo Range` and `Recomended Deck Guns Range` name a range
//! "to contact" for advice the original's officers give; OpenSH has no such advice yet
//! (not read).

use opensh_vfs::Vfs;

use super::{DECK_ENGAGE_RANGES, FLAK_ENGAGE_RANGES, GunStation};

/// The data file.
pub const CREW_AI_PATH: &str = "data/Cfg/CrewAI.cfg";

/// The crews' range rules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrewGunnery {
    /// Deck gun short / medium / long range limits (m; `Cannon range 1..3`).
    pub deck_bands: [f64; 3],
    /// Flak short / medium / long range limits (m; `AA guns range 1..3`).
    pub flak_bands: [f64; 3],
    /// A deck gun firing at will picks targets this close (m; `Cannon Selection Range`).
    pub deck_selection: f64,
    /// The flak firing at will picks aircraft this close (m; `AAGuns Selection Range`).
    pub flak_selection: f64,
    /// The weapons officer recommends torpedo targets this close (m; `Recomended Torpedo
    /// Range`).
    pub torpedo_recommended: f64,
    /// The watch officer recommends deck gun targets this close (m; `Recomended Deck Guns
    /// Range`).
    pub deck_recommended: f64,
}

impl Default for CrewGunnery {
    /// Stock's values.
    fn default() -> Self {
        CrewGunnery {
            deck_bands: [1000.0, 3000.0, 5000.0],
            flak_bands: [500.0, 1000.0, 1500.0],
            deck_selection: 8000.0,
            flak_selection: 2000.0,
            torpedo_recommended: 2000.0,
            deck_recommended: 2000.0,
        }
    }
}

impl CrewGunnery {
    /// Reads [`CREW_AI_PATH`]; a missing file or key keeps stock's value (logged).
    pub fn load(vfs: &Vfs) -> Self {
        let mut g = Self::default();
        let ini = match vfs.read(CREW_AI_PATH) {
            Ok(b) => opensh_formats::ini::Ini::parse(&b, opensh_formats::ini::Comments::Inline),
            Err(e) => {
                tracing::warn!("{CREW_AI_PATH}: {e}; stock crew gunnery used");
                return g;
            }
        };
        let sec = ini.section("CrewAI");
        let read = |key: &str, field: &mut f64| match sec.and_then(|s| s.get_f64(key)) {
            Some(v) if v.is_finite() && v > 0.0 => *field = v,
            _ => tracing::warn!("[CrewAI] {key} missing; stock {field} used"),
        };
        for (i, band) in g.deck_bands.iter_mut().enumerate() {
            read(&format!("Cannon range {}", i + 1), band);
        }
        for (i, band) in g.flak_bands.iter_mut().enumerate() {
            read(&format!("AA guns range {}", i + 1), band);
        }
        read("Cannon Selection Range", &mut g.deck_selection);
        read("AAGuns Selection Range", &mut g.flak_selection);
        // The data's own spelling.
        read("Recomended Torpedo Range", &mut g.torpedo_recommended);
        read("Recomended Deck Guns Range", &mut g.deck_recommended);
        g
    }

    /// The station's selection range (m): a crew firing at will picks targets this close.
    pub fn selection(&self, station: GunStation) -> f64 {
        match station {
            GunStation::Deck => self.deck_selection,
            GunStation::Flak => self.flak_selection,
        }
    }

    /// The station's three bands (m).
    pub fn bands(&self, station: GunStation) -> [f64; 3] {
        match station {
            GunStation::Deck => self.deck_bands,
            GunStation::Flak => self.flak_bands,
        }
    }

    /// The range an engagement order sets. The interface names the officer's orders by the
    /// manual's ladder ([`DECK_ENGAGE_RANGES`], [`FLAK_ENGAGE_RANGES`]): a value on that
    /// ladder is its order, short and medium the data's `range 1 / 2`, long its selection
    /// range; any other range stands as given.
    pub fn engage_range(&self, station: GunStation, ordered: f64) -> f64 {
        let ladder = match station {
            GunStation::Deck => DECK_ENGAGE_RANGES,
            GunStation::Flak => FLAK_ENGAGE_RANGES,
        };
        ladder
            .iter()
            .position(|&l| (l - ordered).abs() < 1.0)
            .map_or(ordered, |k| match k {
                0 | 1 => self.bands(station)[k],
                _ => self.selection(station),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_come_from_the_data_by_their_step() {
        let g = CrewGunnery {
            deck_bands: [1500.0, 5000.0, 10_000.0],
            flak_bands: [1000.0, 3000.0, 4000.0],
            deck_selection: 15_000.0,
            flak_selection: 6000.0,
            ..CrewGunnery::default()
        };
        assert_eq!(
            g.engage_range(GunStation::Deck, DECK_ENGAGE_RANGES[1]),
            5000.0
        );
        assert_eq!(
            g.engage_range(GunStation::Deck, DECK_ENGAGE_RANGES[2]),
            15_000.0
        );
        assert_eq!(
            g.engage_range(GunStation::Flak, FLAK_ENGAGE_RANGES[0]),
            1000.0
        );
        assert_eq!(g.engage_range(GunStation::Deck, 2500.0), 2500.0);
        // Stock's file as the defaults: its orders are the manual's.
        let s = CrewGunnery::default();
        for k in 0..3 {
            assert_eq!(
                s.engage_range(GunStation::Deck, DECK_ENGAGE_RANGES[k]),
                DECK_ENGAGE_RANGES[k]
            );
            assert_eq!(
                s.engage_range(GunStation::Flak, FLAK_ENGAGE_RANGES[k]),
                FLAK_ENGAGE_RANGES[k]
            );
        }
        assert_eq!(s.bands(GunStation::Deck), [1000.0, 3000.0, 5000.0]);
        assert_eq!((s.deck_selection, s.flak_selection), (8000.0, 2000.0));
    }
}
