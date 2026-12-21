//! The side of each country by date (`Roster/DefSide.cfg`), one table for missions and the
//! campaign (`documentation/simulation/missions.md`, "Sides").
//!
//! A unit fights for its country: its side on a day is its country's, the player's boat
//! included; the side its file gives it holds only where the table does not know the country
//! on that day, and in an exercise dated before the war. A mission's units take it when the
//! mission loads ([`crate::mission::load_mission_bytes`]), the campaign's when their group
//! is composed; [`update`] sets it again whenever the scenario's date changes
//! ([`DatedSides`]).

use std::sync::Arc;

use opensh_core::calendar::{civil_from_days, days_from_civil};
use opensh_formats::ini::{Comments, Ini, Section};
use opensh_vfs::Vfs;

use crate::state::{Side, SimState};
use crate::time::{TICKS_PER_SECOND, Tick};

/// The table's file.
pub const DEF_SIDE_CFG: &str = "data/Roster/DefSide.cfg";

/// Last day of an entry without an `EndDate`.
const OPEN_END: u32 = 99_999_999;

/// Minutes of a day.
const DAY_MINUTES: u64 = 24 * 60;

/// One `[SideEntry N]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideEntry {
    /// Country (a unit's `Origin`, the roster's folder name).
    pub country: String,
    /// 0 neutral, 1 Allied, 2 Axis.
    pub side: i64,
    /// First day, `YYYYMMDD`.
    pub start: u32,
    /// Last day, `YYYYMMDD`.
    pub end: u32,
}

/// The countries' sides by date.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SideTable(Vec<SideEntry>);

impl From<Vec<SideEntry>> for SideTable {
    fn from(entries: Vec<SideEntry>) -> Self {
        SideTable(entries)
    }
}

impl SideTable {
    /// The table of a data set; empty (logged) when its file does not read: every unit
    /// then keeps its file's side.
    pub fn load(vfs: &Vfs) -> Self {
        match vfs.read(DEF_SIDE_CFG) {
            Ok(bytes) => Self::parse(&bytes),
            Err(e) => {
                tracing::warn!(error = %e, "country sides not read; units keep their file's side");
                Self::default()
            }
        }
    }

    /// Parses `DefSide.cfg`.
    pub fn parse(bytes: &[u8]) -> Self {
        let ini = Ini::parse(bytes, Comments::for_extension("cfg"));
        let date = |s: &Section, key: &str| s.get_i64(key).and_then(|v| u32::try_from(v).ok());
        SideTable(
            ini.sections
                .iter()
                .filter(|s| s.name.starts_with("SideEntry"))
                .filter_map(|s| {
                    Some(SideEntry {
                        country: s.get("Country")?.trim().to_string(),
                        side: s.get_i64("Side")?,
                        start: date(s, "StartDate").unwrap_or(0),
                        end: date(s, "EndDate").unwrap_or(OPEN_END),
                    })
                })
                .collect(),
        )
    }

    /// The side code of `country` on `date` (`YYYYMMDD`; the last matching entry wins where
    /// two windows share a boundary day); `None` if the country has no entry then.
    pub fn code(&self, country: &str, date: u32) -> Option<i64> {
        self.0
            .iter()
            .rev()
            .find(|e| e.country.eq_ignore_ascii_case(country) && e.start <= date && date <= e.end)
            .map(|e| e.side)
    }
}

/// The side of a file's or the table's code.
pub fn side_of_code(code: i64) -> Side {
    match code {
        1 => Side::Allies,
        2 => Side::Axis,
        _ => Side::Neutral,
    }
}

/// The countries' sides over a running scenario: the table and the scenario's own clock.
/// Not saved: it comes with the scenario a save is rebuilt from.
#[derive(Debug, Clone)]
pub struct DatedSides {
    table: Arc<SideTable>,
    /// The day the scenario starts on (days since 1970) and the minute of that day.
    start_day: i64,
    start_minute: u64,
    /// The day the units' sides were last set for.
    day: i64,
}

impl DatedSides {
    /// The sides of a scenario that starts on `date` (`YYYYMMDD`) at `hhmm` of its own
    /// clock, its units already on their sides of that day.
    pub fn starting(table: Arc<SideTable>, date: u32, hhmm: u32) -> Self {
        let day = days_from_civil(i64::from(date / 10_000), date / 100 % 100, date % 100);
        DatedSides {
            table,
            start_day: day,
            start_minute: u64::from(hhmm / 100 * 60 + hhmm % 100),
            day,
        }
    }

    /// The scenario's day at `tick`.
    fn day_at(&self, tick: Tick) -> i64 {
        let minutes = self.start_minute + tick.0 / (60 * u64::from(TICKS_PER_SECOND));
        self.start_day + (minutes / DAY_MINUTES) as i64
    }
}

/// Sets the units' sides again when the scenario's date has changed since the last call.
pub(crate) fn update(state: &mut SimState) {
    let tick = state.tick;
    if state
        .sides
        .as_ref()
        .is_some_and(|s| s.day_at(tick) != s.day)
    {
        settle(state);
    }
}

/// Puts every unit and land site whose country the table knows on that country's side of
/// the scenario's present date; the others keep theirs.
pub(crate) fn settle(state: &mut SimState) {
    let tick = state.tick;
    let Some(sides) = state.sides.as_mut() else {
        return;
    };
    sides.day = sides.day_at(tick);
    let (y, m, d) = civil_from_days(sides.day);
    let date = u32::try_from(y).unwrap_or(0) * 10_000 + m * 100 + d;
    let table = Arc::clone(&sides.table);
    let side = |country: Option<&str>| country.and_then(|c| table.code(c, date)).map(side_of_code);
    for u in &mut state.units {
        if let Some(s) = side(u.country.as_deref()).filter(|s| *s != u.side) {
            tracing::info!(unit = %u.name, from = ?u.side, to = ?s, date, "a country changed sides");
            u.side = s;
        }
    }
    for site in &mut state.land.sites {
        if let Some(s) = side(site.country.as_deref()) {
            site.side = s;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::ShipParams;
    use crate::state::{Body, ClassParams, UnitClass, UnitKind};

    fn table() -> SideTable {
        SideTable::parse(
            b"; side 0 - neutral\r\n[SideEntry 1]\r\nCountry=American\r\nSide=0\r\n\
StartDate=19380101\r\nEndDate=19411208\r\n\r\n[SideEntry 2]\r\nCountry=American\r\nSide=1\r\n\
StartDate=19411209\r\nEndDate=19450825\r\n",
        )
    }

    #[test]
    fn a_country_has_its_side_of_the_day() {
        let t = table();
        assert_eq!(t.code("american", 19410601), Some(0));
        assert_eq!(t.code("American", 19420601), Some(1));
        assert_eq!(t.code("American", 19460101), None);
        assert_eq!(t.code("German", 19420601), None);
    }

    #[test]
    fn units_change_sides_at_midnight_of_the_scenarios_clock() {
        let mut state = SimState::new(1);
        let class = state.add_class(UnitClass {
            name: "ship".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams::default()),
        });
        for country in [Some("American"), Some("Atlantis"), None] {
            let id = state.spawn(
                "u",
                UnitKind::Ship,
                Side::Neutral,
                class,
                false,
                Body::default(),
            );
            state.units[id.index()].country = country.map(Into::into);
        }
        state.sides = Some(DatedSides::starting(Arc::new(table()), 19411208, 2358));
        let minute = 60 * u64::from(TICKS_PER_SECOND);
        let mut sides_at = |tick: u64| {
            state.tick = Tick(tick);
            update(&mut state);
            state.units.iter().map(|u| u.side).collect::<Vec<_>>()
        };
        assert_eq!(sides_at(2 * minute - 1), [Side::Neutral; 3]);
        assert_eq!(
            sides_at(2 * minute),
            [Side::Allies, Side::Neutral, Side::Neutral]
        );
    }
}
