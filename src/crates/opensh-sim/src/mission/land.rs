//! A mission's land units as land sites (`documentation/simulation/missions.md`, "Land
//! units"): every unit of a land `Type` (306 and 400..=499) but air bases (406, kept as
//! air bases) and naval bases (407: no model, as in the campaign) becomes a
//! [`crate::land::LandSite`] through [`crate::land::add_sites`], as the campaign's land
//! layer does (`opensh_campaign::world::land::site_specs`).

use glam::DVec3;
use opensh_core::coords::WorldPos;

use super::mis::{MisFile, MisUnit};
use super::{AIR_BASE_TYPE, side_of};
use crate::land::LandSiteSpec;

/// Mission `Type` of a naval base (a land unit without a model in every set).
pub const NAVAL_BASE_TYPE: i64 = 407;

/// The group tag of a mission's sites ([`LandSiteSpec::group`]): they never leave.
pub const MISSION_SITES: u64 = 0;

/// Whether a mission `Type` code is a land unit's (`notes/formats/mis/sections.md`: Land
/// 306 and 403..408).
pub fn is_land_type(type_code: i64) -> bool {
    matches!(type_code, 306 | 400..=499)
}

/// Whether a land unit of `type_code` becomes a site (air and naval bases do not).
pub fn is_site_type(type_code: i64) -> bool {
    is_land_type(type_code) && !matches!(type_code, AIR_BASE_TYPE | NAVAL_BASE_TYPE)
}

/// Whether `unit` is in service on `date` (`YYYYMMDD`) at `hhmm`: the same window as the
/// ships' (`GameEntryDate` .. `GameExitDate`): it stays while the clock reads up to its exit
/// date and time, inclusive, and goes from the next minute on; no exit time reads midnight
/// (`documentation/simulation/mission-script.md`).
fn in_service(unit: &MisUnit, date: i64, hhmm: i64) -> bool {
    !((unit.entry_date > 0 && unit.entry_date > date)
        || (unit.exit_date > 0 && unit.exit_date < date)
        || (unit.exit_date == date && hhmm > unit.exit_time))
}

/// The land sites of `file` (placed by [`super::placement::scatter`]) in the mission
/// frame of `origin`, in file order.
pub fn site_specs(file: &MisFile, origin: WorldPos) -> Vec<LandSiteSpec> {
    let h = &file.header;
    let (date, hhmm) = (h.date_code(), i64::from(h.hour) * 100 + i64::from(h.minute));
    file.all_units()
        .filter(|u| is_site_type(u.type_code) && in_service(u, date, hhmm))
        .filter(|u| u.long.is_finite() && u.lat.is_finite())
        .map(|u| {
            let d = origin.delta_to(WorldPos::from_mission(u.long, u.lat, 0.0));
            LandSiteSpec {
                name: u.name.clone(),
                class: u.class.clone(),
                side: side_of(u.side),
                country: (!u.origin.is_empty()).then(|| u.origin.clone()),
                position: DVec3::new(d.x, 0.0, d.z),
                heading: u.heading_deg.to_radians().rem_euclid(std::f64::consts::TAU),
                crew_rating: u.crew_rating,
                loadout: u.loadout.clone(),
                group: MISSION_SITES,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn land_types_split_into_sites_and_bases() {
        assert!(is_site_type(403) && is_site_type(408) && is_site_type(306));
        assert!(!is_site_type(406) && !is_site_type(407));
        assert!(!is_land_type(4) && !is_land_type(500) && !is_land_type(300));
    }

    #[test]
    fn a_mission_battery_becomes_a_site() {
        let text = "[Mission]\nYear=1941\nMonth=6\nDay=1\nHour=12\nMinute=0\n\
            [Unit 1]\nName=Battery\nClass=CDBunkerSmall\nType=403\nSide=1\nCommander=0\n\
            Long=1000\nLat=2000\nHeight=0\nHeading=90\nCrewRating=2\n\
            [Unit 2]\nName=Field\nClass=NormalAirBaseGB\nType=406\nSide=1\nCommander=0\n\
            Long=0\nLat=0\nHeight=0\nHeading=0\n";
        let file = crate::mission::mis::parse(text.as_bytes()).expect("parses");
        let specs = site_specs(&file, WorldPos::ORIGIN);
        assert_eq!(specs.len(), 1);
        let s = &specs[0];
        assert_eq!((s.class.as_str(), s.crew_rating), ("CDBunkerSmall", 2));
        assert!((s.heading - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        assert!(s.position.length() > 1000.0);
    }
}
