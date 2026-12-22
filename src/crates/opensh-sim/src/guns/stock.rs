//! The player's ammunition stock (`documentation/simulation/guns.md`, "Guns"): the boat's
//! `[SUBMARINE_AMMOn]` row in `data/Cfg/Basic.cfg` names the deck gun (`M01_<row>0`) and
//! the flak mounts (`A01_<row>0`, `A02_<row>0`, …, then `S01_<row>0`, …) by ammunition type, and
//! `[AMMO_TYPEn]` gives each type's rounds per kind (`AP`, `HE`, `AA`, `SS`; stock 8.8 cm:
//! 40 AP, 160 HE, 40 star; stock 2 cm: 1000 AP). These, not the guns' own magazine values,
//! stock the player's guns: observed by an agent playing the original stock game
//! (2026-12-12), the deck gun's page shows 40 rounds of the chosen kind and the flak's 1000.
//! A kind the gun's magazine has no shell for cannot be stocked; a kind the type does not
//! list gets no rounds.

use opensh_formats::ini::{Ini, Section};
use opensh_vfs::Vfs;

use super::data::AmmoKind;
use super::{GunStation, Mount};
use crate::state::{SimState, UnitId};
use crate::weapons::load::{ammo_section, find_submarine, read_basic, year_row};

/// One `[AMMO_TYPEn]`: its index and rounds per kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmmoType {
    /// `Idx`.
    pub index: i64,
    /// Rounds per kind (kinds the section lists, in slot order).
    pub rounds: Vec<(AmmoKind, u32)>,
}

impl AmmoType {
    fn of(section: &Section, index: i64) -> AmmoType {
        AmmoType {
            index,
            rounds: AmmoKind::ALL
                .into_iter()
                .filter_map(|k| {
                    let n = section.get_i64(k.slot())?;
                    Some((k, n.max(0) as u32))
                })
                .collect(),
        }
    }

    /// Rounds of a kind (0 if the type does not list it).
    pub fn rounds_of(&self, kind: AmmoKind) -> u32 {
        self.rounds
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(0, |(_, n)| *n)
    }
}

/// The ammunition types of a boat in a year.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GunStock {
    /// The deck gun's (`M01`; `None`: no deck gun that year).
    pub deck: Option<AmmoType>,
    /// The flak mounts' in order: the light ones (`A01`, `A02`, …), then the heavy ones
    /// (`S01`, …).
    pub flak: Vec<AmmoType>,
}

/// The `[AMMO_TYPEn]` with `Idx` = `index` (else the section numbered so).
pub(crate) fn ammo_type(basic: &Ini, index: i64) -> Option<AmmoType> {
    let by_idx = basic
        .sections
        .iter()
        .filter(|s| s.name.starts_with("AMMO_TYPE"))
        .find(|s| s.get_i64("Idx") == Some(index));
    let s = by_idx.or_else(|| basic.section(&format!("AMMO_TYPE{index}")))?;
    Some(AmmoType::of(s, index))
}

/// The stock of a boat class (`data/Submarine/` folder or `ClassName`) in `year`, from
/// `Basic.cfg` text; `None` if the class has no `[SUBMARINE_AMMOn]`.
pub fn gun_stock(basic: &Ini, class_name: &str, year: i32) -> Option<GunStock> {
    let ammo = ammo_section(basic, class_name)?;
    let row = year_row(ammo, year);
    let index = |key: String| ammo.get_i64(&key).filter(|&i| i >= 0);
    let deck = index(format!("M01_{row}0")).and_then(|i| ammo_type(basic, i));
    let flak = ['A', 'S']
        .into_iter()
        .flat_map(|kind| {
            (1..10)
                .map(move |n| format!("{kind}{n:02}_{row}0"))
                .map_while(|key| ammo.get(&key).map(|_| key))
        })
        .filter_map(index)
        .filter_map(|i| ammo_type(basic, i))
        .collect();
    Some(GunStock { deck, flak })
}

/// [`gun_stock`] of a boat from the data (the class's `ClassName` resolved through its
/// `.cfg`).
pub fn load_gun_stock(vfs: &Vfs, name: &str, year: i32) -> Option<GunStock> {
    let (unit, _, cfg) = find_submarine(vfs, name).ok()?;
    let class_name = cfg.get("Unit", "ClassName").unwrap_or(&unit).to_string();
    let basic = read_basic(vfs).ok()?;
    gun_stock(&basic, &class_name, year)
}

/// Stocks mounts from `stock`: the first deck mount from the deck type, the flak mounts in
/// order from the flak types (the last type for any further mounts). Slots of a kind the
/// type does not list are emptied.
pub(crate) fn apply(mounts: &mut [Mount], stock: &GunStock) {
    let mut flak = stock.flak.iter();
    let mut last: Option<&AmmoType> = None;
    let mut deck_done = false;
    for m in mounts.iter_mut() {
        let t = match m.station {
            GunStation::Deck if !deck_done => {
                deck_done = true;
                stock.deck.as_ref()
            }
            GunStation::Deck => None,
            GunStation::Flak => {
                last = flak.next().or(last);
                last
            }
        };
        if let Some(t) = t {
            for (slot, left) in m.gun.ammo.iter().zip(m.ammo.iter_mut()) {
                *left = t.rounds_of(slot.kind);
            }
        }
    }
}

/// Stocks the player's boat `id` for `date` (`YYYYMMDD`); logs and keeps the magazines'
/// values if its class has no row.
pub(crate) fn stock_player(vfs: &Vfs, state: &mut SimState, id: UnitId, date: u32) {
    let class = state.class_of(id);
    let year = (date / 10_000) as i32;
    let stock = load_gun_stock(vfs, &class.name, year).or_else(|| {
        let folder = class.model.rsplit('/').nth(1).unwrap_or("");
        load_gun_stock(vfs, folder, year)
    });
    let Some(stock) = stock else {
        tracing::debug!(class = %class.name, "no [SUBMARINE_AMMOn] row: magazine values kept");
        return;
    };
    tracing::debug!(class = %class.name, ?stock, "player's gun stock");
    if let Some(r) = state.guns.rows.get_mut(id.index()) {
        apply(&mut r.mounts, &stock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::ini::Comments;

    const BASIC: &str = "[SUBMARINE1]\nName1=VIIC\nVersion1=1\n\
        [SUBMARINE_AMMO3]\nType=1\nVersion=1\nNbYears=2\nYear0=1939\nYear1=1943\n\
        M01_00=1\nA01_00=8\nM01_10=-1\nA01_10=6\nA02_10=6\nS01_10=4\n\
        [AMMO_TYPE1];8.8\nIdx=1\nAP=40\nHE=160\nSS=40\n\
        [AMMO_TYPE4];3.7cm\nIdx=4\nAP=1000\nAA=2000\n\
        [AMMO_TYPE6];2cm twin\nIdx=6\nAP=2000\n\
        [AMMO_TYPE8];2cm\nIdx=8\nAP=1000\n";

    #[test]
    fn rows_by_year() {
        let ini = Ini::parse(BASIC.as_bytes(), Comments::Inline);
        let s = gun_stock(&ini, "SSTypeVIIC", 1941).expect("row");
        let deck = s.deck.expect("deck gun");
        assert_eq!(deck.rounds_of(AmmoKind::HighExplosive), 160);
        assert_eq!(deck.rounds_of(AmmoKind::Star), 40);
        assert_eq!(deck.rounds_of(AmmoKind::AntiAircraft), 0);
        assert_eq!(s.flak.len(), 1);
        assert_eq!(s.flak[0].rounds_of(AmmoKind::ArmourPiercing), 1000);
        let late = gun_stock(&ini, "SSTypeVIIC", 1944).expect("row");
        assert!(late.deck.is_none());
        let types: Vec<i64> = late.flak.iter().map(|t| t.index).collect();
        assert_eq!(types, [6, 6, 4], "the light positions, then the heavy");
        assert!(gun_stock(&ini, "SSTypeIX", 1941).is_none());
    }
}
