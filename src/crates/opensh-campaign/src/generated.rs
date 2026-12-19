//! Generated battles for multiplayer (`documentation/campaign/generated.md`): a complete
//! mission file built from the host's choices on the Mission Settings page, the data's
//! roster and the campaign's random-group templates, with one seat per player.
//!
//! [`generate`] is a pure function of the choices (with their seed), the seat count, the
//! boat class and the data: the same arguments give the same text on every machine.

mod compose;
mod write;

use opensh_vfs::Vfs;

use crate::air::AirCover;
use crate::campaign::{Campaign, CampaignError};

use compose::{Draw, Kind, TargetWish};
use write::{GroupOut, Header};

/// First start year of the menu's year list (the list has [`OptionCounts::years`] years).
pub const FIRST_YEAR: u32 = 1939;
/// Most seats a battle has.
pub const MAX_SEATS: usize = 8;

/// How many values each choice has: the lists of the data's Mission Settings page
/// (`data/Menu/menu_1024_768.ini`, the page "Page Net Mission Settings": the number of
/// items of each list box).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionCounts {
    /// Start years, from [`FIRST_YEAR`].
    pub years: u8,
    /// Start months.
    pub months: u8,
    /// Time of day: 5am-9am, 9am-6pm, 6pm-10pm, 10pm-9am.
    pub time_of_day: u8,
    /// Sea: calm, moderate, heavy.
    pub sea_state: u8,
    /// Precipitation: none, rain, heavy rain.
    pub precipitation: u8,
    /// Target type: convoy, task force, random.
    pub target_type: u8,
    /// Target size.
    pub target_size: u8,
    /// Escort size, the first value none.
    pub escort_size: u8,
    /// Escort experience: low, average, high.
    pub escort_experience: u8,
    /// Air cover: none or present.
    pub air_cover: u8,
    /// Range to the enemy: close, medium, long.
    pub range: u8,
}

/// The counts of the menu's lists.
pub const fn option_counts() -> OptionCounts {
    OptionCounts {
        years: 6,
        months: 12,
        time_of_day: 4,
        sea_state: 3,
        precipitation: 3,
        target_type: 3,
        target_size: 4,
        escort_size: 5,
        escort_experience: 3,
        air_cover: 2,
        range: 3,
    }
}

/// What the host picked. Every index counts from 0 in the order of the menu's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BattleChoices {
    /// Start of the six-month window, `YYYYMM` (year from [`FIRST_YEAR`]).
    pub year_month: u32,
    /// 0: 05-09, 1: 09-18, 2: 18-22, 3: 22-09.
    pub time_of_day: u8,
    /// Sea: 0 calm, 1 moderate, 2 heavy.
    pub sea_state: u8,
    /// Precipitation: 0 none, 1 rain, 2 heavy rain.
    pub precipitation: u8,
    /// Target type: 0 convoy, 1 task force, 2 random (one of the two, by the seed).
    pub target_type: u8,
    /// Target size, 0 smallest.
    pub target_size: u8,
    /// Escort size, 0 none.
    pub escort_size: u8,
    /// Escort experience: 0 low, 1 average, 2 high.
    pub escort_experience: u8,
    /// Air cover: 0 none, 1 present.
    pub air_cover: u8,
    /// Range to the enemy: 0 close, 1 medium, 2 long.
    pub range: u8,
    /// Seed for every random draw.
    pub seed: u64,
}

impl Default for BattleChoices {
    fn default() -> Self {
        BattleChoices {
            year_month: 194_206,
            time_of_day: 1,
            sea_state: 1,
            precipitation: 0,
            target_type: 0,
            target_size: 1,
            escort_size: 2,
            escort_experience: 1,
            air_cover: 0,
            range: 1,
            seed: 0,
        }
    }
}

/// A generated battle.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedBattle {
    /// A complete mission file the sim's loader reads.
    pub mis_text: String,
    /// Mission title.
    pub title: String,
    /// Date of the battle, `YYYYMMDD`.
    pub date: u32,
    /// Start hour and minute (the mission's local clock).
    pub time: (u32, u32),
    /// Whether the target is a convoy (false: a task force).
    pub convoy: bool,
    /// AI ships in the target group, escorts included.
    pub target_units: usize,
    /// Escorts among them.
    pub escort_units: usize,
    /// Aircraft of the air cover.
    pub air_units: usize,
    /// Name of the air base the air cover flies from and returns to (`None`: no air cover,
    /// or no Allied base of the data in reach).
    pub air_base: Option<String>,
    /// Player seats written (`[Unit 1]`..).
    pub seats: usize,
}

/// Why a battle could not be generated.
#[derive(Debug, thiserror::Error)]
pub enum GeneratedError {
    /// The campaign data did not load.
    #[error("campaign data: {0}")]
    Campaign(#[from] CampaignError),
    /// A choice is outside its list.
    #[error("{what} is {value}; the menu list has {count} values")]
    OutOfRange {
        /// Which choice.
        what: &'static str,
        /// Its value.
        value: u32,
        /// Number of values of the list.
        count: u32,
    },
    /// The seat count is not 1..=[`MAX_SEATS`].
    #[error("{0} seats; a battle has 1 to {MAX_SEATS}")]
    Seats(usize),
    /// The boat class is not in the roster.
    #[error("boat class {0} is not in the roster")]
    UnknownBoat(String),
    /// No unit of the data fits the target at that date.
    #[error("no unit class of the data fits the target on {0}")]
    NoTargets(u32),
}

fn check(what: &'static str, value: u8, count: u8) -> Result<usize, GeneratedError> {
    if value < count {
        Ok(usize::from(value))
    } else {
        Err(GeneratedError::OutOfRange {
            what,
            value: u32::from(value),
            count: u32::from(count),
        })
    }
}

/// A label of the menu text (`data/Menu/en_menu.txt`, `<id>=<text>`), first letter in
/// capitals.
fn menu_label(vfs: &Vfs, id: u32) -> Option<String> {
    let bytes = vfs.read("data/Menu/en_menu.txt").ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let prefix = format!("{id}=");
    let line = text.lines().find_map(|l| l.trim().strip_prefix(&prefix))?;
    let line = line.trim();
    let mut chars = line.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

/// Text ids of the target-type labels in the menu text: convoy, task force.
const LABEL_IDS: [u32; 2] = [3210, 3211];
/// Wind speed by sea state, m/s (*our choice* inside the data's 0..15).
const WIND_SPEEDS: [f64; 3] = [2.0, 7.0, 13.0];

/// Generates the battle: loads the campaign data of `vfs` and calls [`generate_with`].
pub fn generate(
    vfs: &Vfs,
    choices: &BattleChoices,
    seats: usize,
    boat_class: &str,
) -> Result<GeneratedBattle, GeneratedError> {
    let campaign = Campaign::load(vfs)?;
    generate_with(vfs, &campaign, choices, seats, boat_class)
}

/// [`generate`] with the campaign loaded by the caller (to generate several battles).
pub fn generate_with(
    vfs: &Vfs,
    campaign: &Campaign,
    choices: &BattleChoices,
    seats: usize,
    boat_class: &str,
) -> Result<GeneratedBattle, GeneratedError> {
    generate_core(vfs, campaign, None, choices, seats, boat_class)
}

/// [`generate_with`] with the air cover's data (`AirCover::load` when `None`).
fn generate_core(
    vfs: &Vfs,
    campaign: &Campaign,
    cover: Option<&AirCover>,
    choices: &BattleChoices,
    seats: usize,
    boat_class: &str,
) -> Result<GeneratedBattle, GeneratedError> {
    let n = option_counts();
    if !(1..=MAX_SEATS).contains(&seats) {
        return Err(GeneratedError::Seats(seats));
    }
    let (start_year, start_month) = (choices.year_month / 100, choices.year_month % 100);
    let year_index = start_year.wrapping_sub(FIRST_YEAR);
    if year_index >= u32::from(n.years) {
        return Err(GeneratedError::OutOfRange {
            what: "year",
            value: start_year,
            count: u32::from(n.years),
        });
    }
    if !(1..=u32::from(n.months)).contains(&start_month) {
        return Err(GeneratedError::OutOfRange {
            what: "month",
            value: start_month,
            count: u32::from(n.months),
        });
    }
    let time_of_day = check("time of day", choices.time_of_day, n.time_of_day)?;
    let sea = check("sea state", choices.sea_state, n.sea_state)?;
    let precip = check("precipitation", choices.precipitation, n.precipitation)?;
    let target_type = check("target type", choices.target_type, n.target_type)?;
    let size = check("target size", choices.target_size, n.target_size)?;
    let escort_size = check("escort size", choices.escort_size, n.escort_size)?;
    let experience = check(
        "escort experience",
        choices.escort_experience,
        n.escort_experience,
    )?;
    let air = check("air cover", choices.air_cover, n.air_cover)?;
    let range = check("range", choices.range, n.range)?;
    let roster = campaign.roster();
    let boat = roster
        .class("German", boat_class)
        .or_else(|| roster.class("", boat_class))
        .ok_or_else(|| GeneratedError::UnknownBoat(boat_class.to_string()))?;

    let mut d = Draw::new(choices.seed);
    // The date: a month of the six from the chosen one, any day up to the 28th.
    let month_index = start_month - 1 + d.below(6) as u32;
    let (year, month) = (start_year + month_index / 12, month_index % 12 + 1);
    let day = 1 + d.below(28) as u32;
    let date = year * 10_000 + month * 100 + day;
    // The time: inside the chosen window (the last one wraps over midnight).
    let (first_hour, hours) = [(5, 4), (9, 9), (18, 4), (22, 11)][time_of_day];
    let hour = (first_hour + d.below(hours) as u32) % 24;
    let minute = d.below(60) as u32;
    let wind_heading_deg = d.below(360) as f64;

    let kind = match target_type {
        0 => Kind::Convoy,
        1 => Kind::TaskForce,
        _ => {
            if d.below(2) == 0 {
                Kind::Convoy
            } else {
                Kind::TaskForce
            }
        }
    };
    let sides = compose::side_date(campaign, date);
    let place = compose::choose_place(campaign, kind, date, sides, &mut d).unwrap_or_else(|| {
        compose::fallback_place(kind, &mut d, &fallback_origin(campaign, sides))
    });
    let main = match kind {
        Kind::Convoy => compose::CONVOY_SIZES[size],
        Kind::TaskForce => compose::TASK_FORCE_SIZES[size],
    };
    let rating = compose::EXPERIENCE_RATINGS[experience];
    let wish = TargetWish {
        main,
        escorts: compose::ESCORT_COUNTS[escort_size],
        escort_rating: rating,
        date,
        sides,
    };
    let mut used = Vec::new();
    let target = compose::build_target(campaign, &place, &wish, &mut used, &mut d)
        .ok_or(GeneratedError::NoTargets(date))?;
    let target_units = target.units.len();
    let escort_units = target.escorts;
    let kind_label = menu_label(vfs, LABEL_IDS[usize::from(kind == Kind::TaskForce)])
        .unwrap_or_else(|| match kind {
            Kind::Convoy => "Convoy".to_string(),
            Kind::TaskForce => "Task force".to_string(),
        });
    let group_name = if place.area.is_empty() {
        kind_label.clone()
    } else {
        place.area.clone()
    };
    let mut groups = vec![GroupOut {
        name: group_name,
        category: 0,
        leaves: true,
        units: target.units,
    }];
    let mut air_units = 0;
    let mut air_base = None;
    let mut base_units = Vec::new();
    if air > 0 {
        let loaded;
        let cover = match cover {
            Some(c) => c,
            None => {
                loaded = AirCover::load(vfs, campaign);
                &loaded
            }
        };
        let flight = compose::build_air(
            campaign,
            cover,
            &place,
            compose::AIR_COUNTS[size],
            &wish,
            &mut used,
            &mut d,
        );
        air_units = flight.units.len();
        if !flight.units.is_empty() {
            air_base = flight.base.as_ref().map(|b| b.name.clone());
            base_units.extend(flight.base);
            groups.push(GroupOut {
                name: "Air cover".to_string(),
                category: opensh_sim::mission::mis::AIR_CATEGORY,
                leaves: false,
                units: flight.units,
            });
        }
    }
    let seat_units = compose::build_seats(
        roster,
        &place,
        compose::RANGES_M[range],
        seats,
        boat,
        date,
        sides,
    );
    let title = format!("{kind_label} {year:04}-{month:02}-{day:02}");
    let header = Header {
        title: title.clone(),
        year,
        month,
        day,
        hour,
        minute,
        clouds: sea.max(if precip > 0 { 2 } else { 0 }) as u8,
        precip: precip as u8,
        wind_heading_deg,
        wind_speed: WIND_SPEEDS[sea],
    };
    Ok(GeneratedBattle {
        mis_text: write::render(&header, &groups, &seat_units, &base_units),
        title,
        date,
        time: (hour, minute),
        convoy: kind == Kind::Convoy,
        target_units,
        escort_units,
        air_units,
        air_base,
        seats: seat_units.len(),
    })
}

/// The country a fallback group is taken from: the first allied one of the data's random
/// groups at `date`.
fn fallback_origin(campaign: &Campaign, date: u32) -> String {
    campaign
        .random_groups()
        .flat_map(|g| g.units.iter())
        .map(|u| u.origin.as_str())
        .filter(|o| campaign.roster().side_of(o, date) == Some(1))
        .min()
        .unwrap_or_default()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::{Layer, parse_layer};
    use crate::roster::{RosterClass, SideEntry};

    #[test]
    fn counts_match_the_menu_lists() {
        let n = option_counts();
        assert_eq!(
            (n.time_of_day, n.sea_state, n.target_type, n.range),
            (4, 3, 3, 3)
        );
        assert_eq!((n.years, n.months, n.escort_size), (6, 12, 5));
    }

    #[test]
    fn out_of_range_choices_are_errors() {
        let e = check("range", 3, 3).unwrap_err();
        assert!(matches!(
            e,
            GeneratedError::OutOfRange { what: "range", .. }
        ));
        assert_eq!(check("range", 2, 3).unwrap(), 2);
    }

    /// A small synthetic campaign: one random convoy template of two entries and a
    /// roster with the classes it needs.
    fn tiny() -> Campaign {
        let mut roster = crate::roster::Roster::default();
        let class = |name: &str, origin: &str, t: i64, cat: &str| RosterClass {
            class_name: name.into(),
            origin: origin.into(),
            category: cat.into(),
            type_code: t,
            appearance: 0,
            disappearance: 99_999_999,
            display_name: name.into(),
            hulls: Vec::new(),
        };
        roster.add(class("Cargo1", "British", 102, "Sea"));
        roster.add(class("Destr1", "British", 4, "Sea"));
        roster.add(class("Plane1", "British", 304, "Air"));
        roster.add(class("SSTest", "German", 200, "Submarine"));
        roster.set_sides(vec![
            SideEntry {
                country: "British".into(),
                side: 1,
                start: 0,
                end: 99_999_999,
            },
            SideEntry {
                country: "German".into(),
                side: 2,
                start: 0,
                end: 99_999_999,
            },
        ]);
        let layer = parse_layer(
            "[Mission]\nTitle=\n\n[RndGroup 1]\nGroupName=Test convoy\nCategory=0\nCommandEntry=0\nLong=0\nLat=0\n\
             Heading=90\nSpeed=8\nColumnsNo=3\nSpacing=500\nDelayMin=60\nDelayMinInterv=1000\n\
             SpawnProbability=100\nRandStartRadius=0\nGameEntryDate=19380101\nGameEntryTime=0\n\
             GameExitDate=19451231\nGameExitTime=0\n\n\
             [RndGroup 1.RndUnit 1]\nType=102\nOrigin=British\nSide=1\nNo=3\nEscort=false\nCrewRating=2\n\
             SpawnProbability=100\n\n\
             [RndGroup 1.RndUnit 2]\nType=4\nOrigin=British\nSide=1\nNo=2\nEscort=true\n\
             SpawnProbability=100\n\n\
             [RndGroup 1.Waypoint 1]\nSpeed=8\nRadius=0\nLong=100000\nLat=0\n"
                .as_bytes(),
            Layer::Random,
        )
        .unwrap();
        Campaign::from_layers(vec![(Layer::Random, layer)], roster)
    }

    #[test]
    fn synthetic_battle_is_deterministic_and_has_the_pieces() {
        let campaign = tiny();
        let vfs = Vfs::new(Vec::<std::path::PathBuf>::new()).unwrap();
        let c = BattleChoices {
            escort_size: 1,
            air_cover: 1,
            target_size: 0,
            ..BattleChoices::default()
        };
        let a = generate_with(&vfs, &campaign, &c, 3, "SSTest").unwrap();
        let b = generate_with(&vfs, &campaign, &c, 3, "SSTest").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.seats, 3);
        assert_eq!(a.target_units, 4 + 2);
        assert_eq!(a.escort_units, 2);
        assert_eq!(a.air_units, 1);
        let file = opensh_sim::mission::mis::parse(a.mis_text.as_bytes()).unwrap();
        assert_eq!(file.units.iter().filter(|u| u.commander).count(), 3);
        assert_eq!(file.groups.len(), 2);
        assert!((194_206..=194_212).contains(&(a.date / 100)));
        let other = BattleChoices { seed: 9, ..c };
        let o = generate_with(&vfs, &campaign, &other, 3, "SSTest").unwrap();
        assert_ne!(a.mis_text, o.mis_text);
    }

    /// A cover with one Allied base (`x`, `y` in mission metres) holding `count` Plane1
    /// aircraft of radius `radius_m`.
    fn cover_with_base(x: f64, y: f64, count: u32, radius_m: f64) -> AirCover {
        use crate::air::{AirBase, AirGroupList, AirType, Squadron};
        use crate::layers::Window;
        use crate::time::CampaignTime;
        let mut cover = AirCover::default();
        cover.bases.push(AirBase {
            name: "Test field".into(),
            class: "TestAirBase".into(),
            origin: "British".into(),
            file_side: 1,
            position: opensh_core::coords::WorldPos::from_mission(x, y, 0.0),
            rating: 2,
            window: Window {
                entry: CampaignTime(i64::MIN),
                exit: CampaignTime(i64::MAX),
            },
            groups: vec![AirGroupList {
                start: 0,
                end: u32::MAX,
                squadrons: vec![Squadron {
                    class: "Plane1".into(),
                    count,
                }],
            }],
        });
        cover.types.insert(
            "plane1".into(),
            AirType {
                class: "Plane1".into(),
                unit_type: 304,
                radius_m,
                anti_submarine: true,
                anti_ship_loadout: None,
            },
        );
        cover
    }

    fn air_choices() -> BattleChoices {
        BattleChoices {
            escort_size: 1,
            air_cover: 1,
            target_size: 3,
            ..BattleChoices::default()
        }
    }

    #[test]
    fn air_cover_flies_from_an_air_base_in_reach() {
        let campaign = tiny();
        let vfs = Vfs::new(Vec::<std::path::PathBuf>::new()).unwrap();
        // The synthetic convoy's leg runs along y = 0; a base 100 km off the sea.
        let cover = cover_with_base(0.0, 100_000.0, 5, 400_000.0);
        let c = air_choices();
        let a = generate_core(&vfs, &campaign, Some(&cover), &c, 2, "SSTest").unwrap();
        let b = generate_core(&vfs, &campaign, Some(&cover), &c, 2, "SSTest").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.air_base.as_deref(), Some("Test field"));
        // Three aircraft wanted by the size, the squadron holds five.
        assert_eq!(a.air_units, 3);
        let file = opensh_sim::mission::mis::parse(a.mis_text.as_bytes()).unwrap();
        let base: Vec<_> = file.units.iter().filter(|u| u.type_code == 406).collect();
        assert_eq!(base.len(), 1);
        assert!(!base[0].commander);
        assert_eq!((base[0].long, base[0].lat), (0.0, 100_000.0));
        assert_eq!(file.units.iter().filter(|u| u.commander).count(), 2);
        // The aircraft start towards the base, 30 km from the target, and fly to it.
        let air = &file.groups[1];
        let target = &file.groups[0].units[0];
        assert!(air.units.iter().all(|u| (300..=305).contains(&u.type_code)));
        // The aircraft are not removed at their last waypoint: they search, then go home.
        assert!(air.units.iter().all(|u| !u.delete_on_last_waypoint));
        assert!(
            file.groups[0]
                .units
                .iter()
                .all(|u| u.delete_on_last_waypoint)
        );
        let lead = &air.units[0];
        assert_eq!(lead.waypoints.len(), 1);
        let d_start = (lead.long - lead.waypoints[0].long).hypot(lead.lat - lead.waypoints[0].lat);
        assert!((d_start - 30_000.0).abs() < 100.0, "{d_start}");
        let d_base = |u: &opensh_sim::mission::mis::MisUnit| {
            (u.long - base[0].long).hypot(u.lat - base[0].lat)
        };
        let _ = target;
        assert!(d_base(lead) < 100_000.0 + 40_000.0);
    }

    #[test]
    fn a_squadron_smaller_than_the_flight_limits_it() {
        let campaign = tiny();
        let vfs = Vfs::new(Vec::<std::path::PathBuf>::new()).unwrap();
        let cover = cover_with_base(0.0, 100_000.0, 1, 400_000.0);
        let b = generate_core(&vfs, &campaign, Some(&cover), &air_choices(), 1, "SSTest").unwrap();
        assert_eq!(b.air_units, 1);
    }

    #[test]
    fn a_base_out_of_the_aircrafts_reach_is_not_used() {
        let campaign = tiny();
        let vfs = Vfs::new(Vec::<std::path::PathBuf>::new()).unwrap();
        let cover = cover_with_base(0.0, 900_000.0, 5, 400_000.0);
        // 150 km away with a 400 km radius is in reach; the same base at 250 km is not.
        assert!(
            generate_core(
                &vfs,
                &campaign,
                Some(&cover_with_base(0.0, 150_000.0, 5, 400_000.0)),
                &air_choices(),
                1,
                "SSTest"
            )
            .unwrap()
            .air_base
            .is_some()
        );
        let cover_far = cover_with_base(0.0, 250_000.0, 5, 400_000.0);
        let far = generate_core(
            &vfs,
            &campaign,
            Some(&cover_far),
            &air_choices(),
            1,
            "SSTest",
        )
        .unwrap();
        assert_eq!(far.air_base, None);
        let b = generate_core(&vfs, &campaign, Some(&cover), &air_choices(), 1, "SSTest").unwrap();
        assert_eq!(b.air_base, None);
        // The flight is the roster's, with no base unit in the file.
        assert_eq!(b.air_units, 3);
        let file = opensh_sim::mission::mis::parse(b.mis_text.as_bytes()).unwrap();
        assert!(file.all_units().all(|u| u.type_code != 406));
    }

    #[test]
    fn bad_arguments_are_refused() {
        let campaign = tiny();
        let vfs = Vfs::new(Vec::<std::path::PathBuf>::new()).unwrap();
        let c = BattleChoices::default();
        assert!(matches!(
            generate_with(&vfs, &campaign, &c, 0, "SSTest"),
            Err(GeneratedError::Seats(0))
        ));
        assert!(matches!(
            generate_with(&vfs, &campaign, &c, 9, "SSTest"),
            Err(GeneratedError::Seats(9))
        ));
        assert!(matches!(
            generate_with(&vfs, &campaign, &c, 2, "Nope"),
            Err(GeneratedError::UnknownBoat(_))
        ));
        let late = BattleChoices {
            year_month: 195_001,
            ..c
        };
        assert!(matches!(
            generate_with(&vfs, &campaign, &late, 2, "SSTest"),
            Err(GeneratedError::OutOfRange { what: "year", .. })
        ));
    }
}
