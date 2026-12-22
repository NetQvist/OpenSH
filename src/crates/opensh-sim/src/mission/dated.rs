//! What a mission's start date decides about its units: their sides and the date of the
//! fit they carry (`documentation/simulation/missions.md`, "Sides" and "Fit date").

use opensh_core::calendar::{civil_from_days, days_from_civil};
use opensh_core::rng::{splitmix64, unit_f64};

use super::mis::{MisFile, MisHeader, MisUnit};
use crate::sides::SideTable;

/// How far before the mission's start a unit's fit may date at most: 180 days, in minutes
/// (*reference*).
const FIT_AGE_MIN: f64 = 180.0 * 24.0 * 60.0;

/// No fit dates before this day (`YYYYMMDD`; *reference*).
const FIRST_FIT_DATE: u32 = 19380101;

/// Puts `file`'s units, the player's included, on their countries' sides of the start date
/// (`sides`; a country without an entry leaves the file's `Side`) and brings their fit
/// dates up to it ([`fit_date`]). Deterministic for `seed` and a unit's place in the file.
/// In an exercise ([`exercise`]) every unit keeps the file's side, for as long as it runs:
/// false then, true when the sides follow the calendar.
pub(super) fn settle(file: &mut MisFile, sides: &SideTable, seed: u64) -> bool {
    let date = u32::try_from(file.header.date_code()).unwrap_or(0);
    let start = start_minute(&file.header);
    let dated = !exercise(file, sides, date);
    let set = |unit: &mut MisUnit, group: usize, index: usize| {
        if let Some(side) = sides.code(&unit.origin, date).filter(|_| dated) {
            unit.side = side;
        }
        unit.cfg_date = Some(fit_date(unit.cfg_date, start, age(seed, group, index)));
    };
    for (g, group) in file.groups.iter_mut().enumerate() {
        for (u, unit) in group.units.iter_mut().enumerate() {
            set(unit, g + 1, u + 1);
        }
    }
    for (u, unit) in file.units.iter_mut().enumerate() {
        set(unit, 0, u + 1);
    }
    dated
}

/// Whether `file` is an exercise before the war: the player's country is still neutral on
/// `date`, yet the file gives the boat a side of the war, and with it her enemies (the
/// academy's courses).
fn exercise(file: &MisFile, sides: &SideTable, date: u32) -> bool {
    file.all_units()
        .find(|u| u.commander)
        .is_some_and(|u| u.side != 0 && sides.code(&u.origin, date) == Some(0))
}

/// Minutes since 1970 of the mission's start, on its own clock.
fn start_minute(h: &MisHeader) -> i64 {
    days_from_civil(i64::from(h.year), h.month, h.day) * 24 * 60 + i64::from(h.hour * 60 + h.minute)
}

/// Unit `index` of group `group`'s random age of its fit at the start, minutes.
fn age(seed: u64, group: usize, index: usize) -> i64 {
    let mut h = splitmix64(seed ^ crate::rng::seed_key::FIT_DATE);
    for id in [group, index] {
        h = splitmix64(h ^ id as u64);
    }
    (unit_f64(h) * FIT_AGE_MIN) as i64
}

/// The date of the fit a unit carries: its file's `CfgDate`, but no older than `age` minutes
/// before the start and never before [`FIRST_FIT_DATE`]. Without a date in the file it is
/// that oldest one.
fn fit_date(file: Option<u32>, start: i64, age: i64) -> u32 {
    let (y, m, d) = civil_from_days((start - age).div_euclid(24 * 60));
    let oldest = u32::try_from(y).unwrap_or(0) * 10_000 + m * 100 + d;
    file.unwrap_or(0).max(oldest).max(FIRST_FIT_DATE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::mis::MisGroup;

    fn unit(origin: &str, side: i64, cfg_date: Option<u32>) -> MisUnit {
        MisUnit {
            origin: origin.into(),
            side,
            cfg_date,
            // Has no say in the fit.
            evolve: true,
            ..MisUnit::default()
        }
    }

    fn file(year: i32, month: u32) -> MisFile {
        MisFile {
            header: MisHeader {
                year,
                month,
                day: 10,
                hour: 12,
                ..MisHeader::default()
            },
            units: vec![MisUnit {
                commander: true,
                ..unit("German", 0, None)
            }],
            groups: vec![MisGroup {
                units: vec![
                    unit("British", 0, Some(19380101)),
                    unit("British", 1, Some(19411231)),
                    unit("Atlantis", 1, None),
                ],
                ..MisGroup::default()
            }],
            ..MisFile::default()
        }
    }

    fn table() -> SideTable {
        SideTable::parse(
            b"[SideEntry 1]\nCountry=British\nSide=0\nStartDate=19380101\nEndDate=19390902\n\
[SideEntry 2]\nCountry=British\nSide=1\nStartDate=19390903\nEndDate=19451231\n\
[SideEntry 3]\nCountry=German\nSide=0\nStartDate=19380101\nEndDate=19390831\n\
[SideEntry 4]\nCountry=German\nSide=2\nStartDate=19390901\nEndDate=19450508\n",
        )
    }

    #[test]
    fn units_take_their_countrys_side_of_the_start_date() {
        let sides = |mut f: MisFile| {
            settle(&mut f, &table(), 1);
            f.all_units().map(|u| u.side).collect::<Vec<_>>()
        };
        // At war: the player and both British; the unknown country keeps the file's side.
        assert_eq!(sides(file(1941, 6)), [1, 1, 1, 2]);
        // Before the war every known country is neutral.
        assert_eq!(sides(file(1939, 6)), [0, 0, 1, 0]);
    }

    #[test]
    fn an_exercise_before_the_war_keeps_the_sides_of_its_file() {
        let mut f = file(1939, 6);
        f.units[0].side = 2;
        assert!(!settle(&mut f, &table(), 1));
        let sides: Vec<_> = f.all_units().map(|u| u.side).collect();
        assert_eq!(sides, [0, 1, 1, 2]);
        // The same file in the war follows the countries.
        let mut f = file(1941, 6);
        f.units[0].side = 2;
        assert!(settle(&mut f, &table(), 1));
    }

    #[test]
    fn an_old_fit_comes_up_to_half_a_year_before_the_start() {
        let fits = |f: &MisFile, seed| {
            let mut f = f.clone();
            settle(&mut f, &table(), seed);
            f.groups[0]
                .units
                .iter()
                .map(|u| u.cfg_date.unwrap())
                .collect::<Vec<_>>()
        };
        let f = file(1941, 6);
        let mut drawn = std::collections::BTreeSet::new();
        for seed in 0..200 {
            let [old, late, none] = fits(&f, seed)[..] else {
                panic!("three units");
            };
            assert_eq!(late, 19411231, "a later date stays");
            for d in [old, none] {
                assert!((19401212..=19410610).contains(&d), "{d}");
                drawn.insert(d);
            }
        }
        assert!(drawn.len() > 100, "{} different dates", drawn.len());
        assert_eq!(fits(&f, 7), fits(&f, 7));
        // Never before 1938.
        for seed in 0..50 {
            assert!((19380101..=19380110).contains(&fits(&file(1938, 1), seed)[0]));
        }
    }
}
