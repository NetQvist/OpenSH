//! The pieces both compositions use: draws, the sides, the target group, the escorts, the
//! air cover and a seat.

use opensh_core::rng::splitmix64;

use crate::air::{AirBase, AirCover};
use crate::campaign::Campaign;
use crate::roster::{Roster, RosterClass};
use crate::spawn::{formation, rotate};
use crate::time::CampaignTime;

use super::write::{UnitOut, Wp};

/// Type codes of merchant ships a convoy is made of: tanker, cargo, troop transport,
/// coastal vessel (`notes/content/units/unit-folders.md`, "Unit type codes").
pub(super) const MERCHANT_TYPES: std::ops::RangeInclusive<i64> = 101..=104;
/// Type codes of the heavy units of a task force: light and heavy cruiser, escort and fleet
/// carrier, battlecruiser, battleship.
pub(super) const CAPITAL_TYPES: std::ops::RangeInclusive<i64> = 6..=11;
/// Type codes of escorts when the template names none: corvette, frigate, destroyer
/// escort, destroyer (*our choice*).
pub(super) const ESCORT_FALLBACK: [i64; 4] = [1, 2, 3, 4];
/// Type codes of the aircraft that cover a target, in the order tried: patrol, bomber,
/// torpedo bomber.
pub(super) const AIR_TYPES: [i64; 3] = [304, 301, 303];
/// `Type` code of a submarine seat.
pub(super) const SUBMARINE_TYPE: i64 = 200;
/// Side value of the Allies in the mission files.
pub(super) const ALLIED: i64 = 1;
/// Stock multiplayer seats are on side 2 (the Axis).
pub(super) const SEAT_SIDE: i64 = 2;

/// Metres from a seat to its first waypoint (*our choice*).
pub(super) const SEAT_LEG_M: f64 = 3_000.0;
/// Speed of the seats, knots (*data*: the multiplayer missions' seats, 5).
pub(super) const SEAT_SPEED_KN: f64 = 5.0;
/// Depth of the seats (*data*: the mission files' `Height` of a boat at periscope depth).
pub(super) const SEAT_HEIGHT_M: f64 = -12.0;
/// Speed a group without a speed in its template steams at, knots (*our choice*).
pub(super) const DEFAULT_SPEED_KN: f64 = 9.0;
/// Smallest spacing between ships, metres (*our choice*).
pub(super) const MIN_SPACING_M: f64 = 400.0;
/// Largest number of formation columns (*our choice*).
pub(super) const MAX_COLUMNS: u32 = 6;
/// Largest distance of the air base from the target as a share of the aircraft's radius of
/// action (*our choice*): the sim counts the flight to the target against the fuel (`2 x`
/// the radius at take-off) and sends the aircraft home with a reserve, so a base at the
/// full radius sends it home on arrival; at half it has fuel left to search and attack.
const BASE_REACH_SHARE: f64 = 0.5;
/// Distance of the air cover's start from the target, metres (*our choice*).
const AIR_START_M: f64 = 30_000.0;
/// Offset between the aircraft of a flight, metres.
const AIR_SPACING_M: f64 = 300.0;

/// A deterministic stream of draws.
pub(super) struct Draw(u64);

impl Draw {
    pub(super) fn new(seed: u64) -> Self {
        Draw(splitmix64(seed))
    }

    pub(super) fn next(&mut self) -> u64 {
        self.0 = splitmix64(self.0);
        self.0
    }

    /// A number in `0..n` (0 for `n == 0`).
    pub(super) fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }

    /// A number in `[0, 1)`.
    pub(super) fn unit(&mut self) -> f64 {
        opensh_core::rng::unit_f64(self.next())
    }
}

/// The kind of target group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Convoy,
    TaskForce,
}

impl Kind {
    /// Type codes of the group's main ships.
    pub(super) fn main_types(self) -> std::ops::RangeInclusive<i64> {
        match self {
            Kind::Convoy => MERCHANT_TYPES,
            Kind::TaskForce => CAPITAL_TYPES,
        }
    }
}

/// One entry of a group's mix: what a unit of the target may be.
#[derive(Debug, Clone)]
pub(super) struct Mix {
    pub type_code: i64,
    pub origin: String,
    pub crew_rating: i64,
    pub cargo_ext: i64,
    pub cargo_int: i64,
}

/// Where the battle is and what the template says about the group.
pub(super) struct Place {
    /// Centre of the target group.
    pub centre: (f64, f64),
    /// Course, compass degrees.
    pub course_deg: f64,
    /// Unit vector (east, north) of the course.
    pub dir: (f64, f64),
    /// Speed, knots.
    pub speed_kn: f64,
    /// The route after the centre: points and speeds.
    pub route: Vec<(f64, f64, f64)>,
    /// Formation columns.
    pub columns: u32,
    /// Metres between ships.
    pub spacing_m: f64,
    /// The mix of the main ships.
    pub main: Vec<Mix>,
    /// The mix of the escorts.
    pub escorts: Vec<Mix>,
    /// Name of the group (the area), empty for the fallback.
    pub area: String,
}

/// Compass bearing in degrees from `a` to `b` (east, north).
pub(super) fn bearing(a: (f64, f64), b: (f64, f64)) -> f64 {
    (b.0 - a.0).atan2(b.1 - a.1).to_degrees().rem_euclid(360.0)
}

/// Whether a unit of `origin` (written with `file_side`) is Allied at `date`: the side of
/// `DefSide.cfg`, else the file's.
pub(super) fn is_allied(campaign: &Campaign, origin: &str, file_side: i64, date: u32) -> bool {
    campaign.roster().side_of(origin, date).unwrap_or(file_side) == ALLIED
}

/// The date whose sides the battle uses: `date`, or the first month start after it on
/// which the data (`DefSide.cfg`) has an Allied country, so a battle dated before the war
/// still has an enemy (every country is neutral then). `date` itself if none ever is.
pub(super) fn side_date(campaign: &Campaign, date: u32) -> u32 {
    let origins: Vec<&str> = campaign
        .random_groups()
        .flat_map(|g| g.units.iter())
        .map(|u| u.origin.as_str())
        .collect();
    let any = |d: u32| {
        origins
            .iter()
            .any(|o| campaign.roster().side_of(o, d) == Some(ALLIED))
    };
    let (mut year, mut month) = (date / 10_000, date / 100 % 100);
    let mut d = date;
    for _ in 0..SIDE_SEARCH_MONTHS {
        if any(d) {
            return d;
        }
        month += 1;
        if month > 12 {
            (year, month) = (year + 1, 1);
        }
        d = year * 10_000 + month * 100 + 1;
    }
    date
}

/// The country a battle's unit carries: `origin`, or none where the battle's sides are
/// those of another day than its own ([`side_date`]): a mission's units follow their
/// country's side of the day (`opensh_sim::sides`), and would be at peace; a unit without a
/// country keeps the side it is written with.
fn country(origin: &str, date: u32, sides: u32) -> String {
    if sides == date {
        origin.to_string()
    } else {
        String::new()
    }
}

/// How many months ahead [`side_date`] looks.
const SIDE_SEARCH_MONTHS: usize = 96;

/// The allied origins of the data's random groups at `date`, sorted.
fn allied_origins(campaign: &Campaign, date: u32) -> Vec<String> {
    let mut v: Vec<String> = campaign
        .random_groups()
        .flat_map(|g| g.units.iter())
        .filter(|u| is_allied(campaign, &u.origin, u.side, date))
        .map(|u| u.origin.clone())
        .collect();
    v.sort();
    v.dedup();
    v
}

pub(super) fn mix_of(u: &crate::layers::RandomUnit) -> Mix {
    Mix {
        type_code: u.type_code,
        origin: u.origin.clone(),
        crew_rating: u.crew_rating,
        cargo_ext: u.cargo_ext,
        cargo_int: u.cargo_int,
    }
}

/// A class of `type_code` available at `date`, from the first of `origins` that has one.
fn pick_class<'a>(
    roster: &'a Roster,
    origins: &[&str],
    type_code: i64,
    date: u32,
    d: &mut Draw,
) -> Option<&'a RosterClass> {
    for o in origins {
        let live: Vec<&RosterClass> = roster
            .of_type(o, type_code)
            .filter(|c| c.available(date))
            .collect();
        if !live.is_empty() {
            return Some(live[d.below(live.len())]);
        }
    }
    None
}

/// A unique name for a ship of `class` in service at `date`: a hull name not yet used,
/// else `<display name>#<n>`.
fn ship_name(class: &RosterClass, date: u32, used: &mut Vec<String>, d: &mut Draw) -> String {
    let hulls: Vec<&str> = class
        .hulls_on(date)
        .map(|h| h.name.as_str())
        .filter(|n| !n.is_empty() && !used.iter().any(|u| u == n))
        .collect();
    let base = if class.hulls.len() > 1 && !hulls.is_empty() {
        hulls[d.below(hulls.len())].to_string()
    } else if class.display_name.is_empty() {
        class.class_name.clone()
    } else {
        class.display_name.clone()
    };
    let mut name = base.clone();
    let mut n = 1;
    while used.contains(&name) {
        n += 1;
        name = format!("{base}#{n}");
    }
    used.push(name.clone());
    name
}

/// The AI target group's units, command unit first, escorts last. Returns the units and
/// the number of escorts among them.
pub(super) struct Target {
    pub units: Vec<UnitOut>,
    pub escorts: usize,
}

pub(super) struct TargetWish {
    pub main: usize,
    pub escorts: usize,
    pub escort_rating: i64,
    pub date: u32,
    /// The date the sides are read at ([`side_date`]).
    pub sides: u32,
}

/// Builds the target group on `place` for `wish`; `None` if no unit could be chosen.
pub(super) fn build_target(
    campaign: &Campaign,
    place: &Place,
    wish: &TargetWish,
    used: &mut Vec<String>,
    d: &mut Draw,
) -> Option<Target> {
    let roster = campaign.roster();
    let allied = allied_origins(campaign, wish.sides);
    let allied_refs: Vec<&str> = allied.iter().map(String::as_str).collect();
    let mut units: Vec<UnitOut> = Vec::new();
    let mut count_escorts = 0;
    let slots = [(false, wish.main), (true, wish.escorts)];
    for (escort, n) in slots {
        let mixes = if escort { &place.escorts } else { &place.main };
        for _ in 0..n {
            let (type_code, origin, rating, ext, int) = if mixes.is_empty() {
                let t = ESCORT_FALLBACK[d.below(ESCORT_FALLBACK.len())];
                let origin = place.main.first().map_or("", |m| m.origin.as_str());
                (t, origin.to_string(), wish.escort_rating, -1, -1)
            } else {
                let m = &mixes[d.below(mixes.len())];
                (
                    m.type_code,
                    m.origin.clone(),
                    m.crew_rating,
                    m.cargo_ext,
                    m.cargo_int,
                )
            };
            let mut order = vec![origin.as_str()];
            order.extend(allied_refs.iter().copied().filter(|o| *o != origin));
            let Some(class) = pick_class(roster, &order, type_code, wish.date, d) else {
                continue;
            };
            let name = ship_name(class, wish.date, used, d);
            units.push(UnitOut {
                name,
                class: class.class_name.clone(),
                type_code,
                origin: country(&class.origin, wish.date, wish.sides),
                side: roster.side_of(&class.origin, wish.sides).unwrap_or(ALLIED),
                commander: false,
                cargo_ext: if escort { -1 } else { ext },
                cargo_int: if escort { -1 } else { int },
                cfg_date: wish.date,
                long: 0.0,
                lat: 0.0,
                height: 0.0,
                heading_deg: place.course_deg,
                speed_kn: place.speed_kn,
                crew_rating: if escort { wish.escort_rating } else { rating },
                waypoints: Vec::new(),
            });
            if escort {
                count_escorts += 1;
            }
        }
    }
    if units.len() == count_escorts {
        return None;
    }
    // Place on the formation: the same layout the campaign's convoys use.
    let main_count = units.len() - count_escorts;
    let stations = formation(main_count, count_escorts, place.columns, place.spacing_m);
    for (u, st) in units.iter_mut().zip(&stations) {
        let (de, dn) = rotate(*st, place.course_deg);
        u.long = place.centre.0 + de;
        u.lat = place.centre.1 + dn;
    }
    // The command unit carries the route; the others keep station on it.
    let shift = (
        units[0].long - place.centre.0,
        units[0].lat - place.centre.1,
    );
    units[0].waypoints = place
        .route
        .iter()
        .map(|&(x, y, s)| Wp {
            speed_kn: s,
            long: x + shift.0,
            lat: y + shift.1,
            height: 0.0,
        })
        .collect();
    Some(Target {
        units,
        escorts: count_escorts,
    })
}

/// The air cover: the flight and, when the data has one in reach, its air base.
pub(super) struct Air {
    /// The aircraft, the first the flight leader.
    pub(super) units: Vec<UnitOut>,
    /// The air base the flight comes from and returns to (`Type` 406, written as a
    /// `[Unit n]` after the seats as the data's multiplayer mission does).
    pub(super) base: Option<UnitOut>,
}

/// An air base and the aircraft it sends.
struct Home<'a> {
    base: &'a AirBase,
    class: &'a RosterClass,
    unit_type: i64,
    squadron: u32,
}

/// Noon of `date`: the time the bases' service windows are read at (*our choice*).
fn noon(date: u32) -> CampaignTime {
    CampaignTime::from_codes(i64::from(date), 1200).unwrap_or(CampaignTime(0))
}

/// The aircraft an air base can send to a target: the base, the aircraft type and that
/// type's squadrons with their classes.
type Homes<'a> = (
    &'a AirBase,
    i64,
    Vec<(&'a crate::air::Squadron, &'a RosterClass)>,
);

/// The nearest Allied air base of the campaign layers alive on `date` whose squadrons on
/// that date hold an anti-submarine aircraft of `AIR_TYPES` whose radius of action (the
/// data's `MaxRadius`) is at least twice the distance to `centre` ([`BASE_REACH_SHARE`]),
/// with the first of `AIR_TYPES` the base has and that type's squadrons.
fn homes<'a>(
    cover: &'a AirCover,
    roster: &'a Roster,
    centre: (f64, f64),
    date: u32,
    sides: u32,
) -> Option<Homes<'a>> {
    let t = noon(date);
    let mut bases: Vec<(f64, &AirBase)> = cover
        .bases
        .iter()
        .filter(|b| b.window.contains(t) && cover.side_of(b, sides) == ALLIED)
        .map(|b| {
            let [x, y, _] = b.position.to_mission();
            ((x - centre.0).hypot(y - centre.1), b)
        })
        .collect();
    bases.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (dist, base) in bases {
        let fit = |s: &&crate::air::Squadron| {
            cover
                .types
                .get(&s.class.to_ascii_lowercase())
                .filter(|ty| ty.anti_submarine && ty.radius_m * BASE_REACH_SHARE >= dist)
                .map(|ty| i64::from(ty.unit_type))
        };
        let squadrons = base.squadrons_on(date);
        for &want in &AIR_TYPES {
            let of_type: Vec<(&crate::air::Squadron, &RosterClass)> = squadrons
                .iter()
                .filter(|s| s.count > 0 && fit(s) == Some(want))
                .filter_map(|s| {
                    roster
                        .class(&base.origin, &s.class)
                        .filter(|c| c.available(date))
                        .map(|c| (s, c))
                })
                .collect();
            if !of_type.is_empty() {
                return Some((base, want, of_type));
            }
        }
    }
    None
}

/// Whether an Allied air base of the campaign layers can send aircraft to `centre` on
/// `date` ([`homes`]): the air cover's reach.
pub(super) fn has_home(
    cover: &AirCover,
    roster: &Roster,
    centre: (f64, f64),
    date: u32,
    sides: u32,
) -> bool {
    homes(cover, roster, centre, date, sides).is_some()
}

/// The air base of [`homes`] for the target of `wish`, with the aircraft class drawn among
/// that type's squadrons.
fn pick_home<'a>(
    cover: &'a AirCover,
    roster: &'a Roster,
    place: &Place,
    wish: &TargetWish,
    d: &mut Draw,
) -> Option<Home<'a>> {
    let (base, unit_type, of_type) = homes(cover, roster, place.centre, wish.date, wish.sides)?;
    let (s, c) = of_type[d.below(of_type.len())];
    Some(Home {
        base,
        class: c,
        unit_type,
        squadron: s.count,
    })
}

/// The air cover: a flight of up to `count` aircraft starting `AIR_START_M` from the target
/// and flying to it, then searching there. The aircraft come from the nearest Allied air
/// base of the campaign layers in reach ([`pick_home`]): the base is part of the battle, so
/// they have a home to return to (a base the sim registers as the aircraft's home), and the
/// flight starts on the line from the target to it. With no base in reach the flight is of
/// the first of `AIR_TYPES` the roster has at `date` and the sim gives it a home half its
/// radius of action behind its start. Fewer aircraft than `count` when the squadron holds
/// fewer.
pub(super) fn build_air(
    campaign: &Campaign,
    cover: &AirCover,
    place: &Place,
    count: usize,
    wish: &TargetWish,
    used: &mut Vec<String>,
    d: &mut Draw,
) -> Air {
    let (rating, date, sides) = (wish.escort_rating, wish.date, wish.sides);
    let roster = campaign.roster();
    let home = pick_home(cover, roster, place, wish, d);
    let (type_code, class, count) = if let Some(h) = &home {
        (h.unit_type, h.class, count.min(h.squadron as usize))
    } else {
        let allied = allied_origins(campaign, sides);
        let origins: Vec<&str> = allied.iter().map(String::as_str).collect();
        let Some((t, c)) = AIR_TYPES
            .iter()
            .find_map(|&t| pick_class(roster, &origins, t, date, d).map(|c| (t, c)))
        else {
            return Air {
                units: Vec::new(),
                base: None,
            };
        };
        (t, c, count)
    };
    let height = crate::air::PATROL_HEIGHT;
    let drawn = d.unit() * std::f64::consts::TAU;
    let (bearing_to_start, start_m) = match &home {
        Some(h) => {
            let [x, y, _] = h.base.position.to_mission();
            let off = (x - place.centre.0, y - place.centre.1);
            (off.0.atan2(off.1), off.0.hypot(off.1).min(AIR_START_M))
        }
        None => (drawn, AIR_START_M),
    };
    let start = (
        place.centre.0 + start_m * bearing_to_start.sin(),
        place.centre.1 + start_m * bearing_to_start.cos(),
    );
    let heading = bearing(start, place.centre);
    let mut out = Vec::new();
    for i in 0..count {
        let off = i as f64 * AIR_SPACING_M;
        let (de, dn) = rotate((off, 0.0), heading);
        let mut u = UnitOut {
            name: ship_name(class, date, used, d),
            class: class.class_name.clone(),
            type_code,
            origin: country(&class.origin, date, sides),
            side: roster.side_of(&class.origin, sides).unwrap_or(ALLIED),
            commander: false,
            cargo_ext: -1,
            cargo_int: -1,
            cfg_date: date,
            long: start.0 + de,
            lat: start.1 + dn,
            height,
            heading_deg: heading,
            speed_kn: 0.0,
            crew_rating: rating,
            waypoints: Vec::new(),
        };
        if i == 0 {
            u.waypoints.push(Wp {
                speed_kn: 0.0,
                long: place.centre.0,
                lat: place.centre.1,
                height,
            });
        }
        out.push(u);
    }
    let base = home.map(|h| {
        let [long, lat, _] = h.base.position.to_mission();
        UnitOut {
            name: h.base.name.clone(),
            class: h.base.class.clone(),
            type_code: crate::air::AIR_BASE_TYPE,
            origin: country(&h.base.origin, date, sides),
            side: cover.side_of(h.base, sides),
            commander: false,
            cargo_ext: -1,
            cargo_int: -1,
            cfg_date: date,
            long,
            lat,
            height: 0.0,
            heading_deg: 0.0,
            speed_kn: 0.0,
            crew_rating: h.base.rating,
            waypoints: Vec::new(),
        }
    });
    Air { units: out, base }
}

/// What every seat shares: the boat class and the dates.
pub(super) struct SeatKind<'a> {
    pub roster: &'a Roster,
    pub boat: &'a RosterClass,
    /// The battle's date.
    pub date: u32,
    /// The date the sides are read at ([`side_date`]).
    pub sides: u32,
}

impl SeatKind<'_> {
    /// Seat `i`: `[Unit i+1]`, the commander, at `at`, heading for the target's `centre`,
    /// with one first waypoint `to`.
    pub(super) fn unit(
        &self,
        i: usize,
        at: (f64, f64),
        centre: (f64, f64),
        to: (f64, f64),
    ) -> UnitOut {
        let boat = self.boat;
        let label = if boat.display_name.is_empty() {
            boat.class_name.as_str()
        } else {
            boat.display_name.as_str()
        };
        UnitOut {
            name: format!("{label}#{}", i + 1),
            class: boat.class_name.clone(),
            type_code: if boat.type_code >= 0 {
                boat.type_code
            } else {
                SUBMARINE_TYPE
            },
            origin: country(&boat.origin, self.date, self.sides),
            side: self
                .roster
                .side_of(&boat.origin, self.sides)
                .unwrap_or(SEAT_SIDE),
            commander: true,
            cargo_ext: -1,
            cargo_int: -1,
            cfg_date: self.date,
            long: at.0,
            lat: at.1,
            height: SEAT_HEIGHT_M,
            heading_deg: bearing(at, centre),
            speed_kn: SEAT_SPEED_KN,
            crew_rating: 3,
            waypoints: vec![Wp {
                speed_kn: SEAT_SPEED_KN,
                long: to.0,
                lat: to.1,
                height: SEAT_HEIGHT_M,
            }],
        }
    }
}

/// The country a fallback group is taken from: the first allied one of the data's random
/// groups at `date`.
pub(super) fn fallback_origin(campaign: &Campaign, date: u32) -> String {
    campaign
        .random_groups()
        .flat_map(|g| g.units.iter())
        .map(|u| u.origin.as_str())
        .filter(|o| campaign.roster().side_of(o, date) == Some(ALLIED))
        .min()
        .unwrap_or_default()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_are_deterministic_and_bounded() {
        let mut a = Draw::new(7);
        let mut b = Draw::new(7);
        for _ in 0..20 {
            assert_eq!(a.next(), b.next());
        }
        assert_eq!(a.below(0), 0);
        for _ in 0..100 {
            assert!(a.below(5) < 5);
            let u = a.unit();
            assert!((0.0..1.0).contains(&u));
        }
        assert_ne!(Draw::new(1).next(), Draw::new(2).next());
    }

    /// A sea class of `origin` and `type_code` in service from `appearance` to
    /// `disappearance`, both days included.
    fn class_in(name: &str, type_code: i64, appearance: u32, disappearance: u32) -> RosterClass {
        RosterClass {
            class_name: name.into(),
            origin: "British".into(),
            category: "Sea".into(),
            type_code,
            appearance,
            disappearance,
            display_name: name.into(),
            hulls: Vec::new(),
        }
    }

    #[test]
    fn an_escort_class_in_service_on_the_battles_date_is_eligible_that_day() {
        const DATE: u32 = 19_420_615;
        let mut roster = Roster::default();
        roster.add(class_in("Cargo", 102, 19_380_101, 19_451_231));
        roster.add(class_in("Entering", 4, DATE, 19_451_231));
        roster.add(class_in("Leaving", 4, 19_380_101, DATE));
        roster.add(class_in("Gone", 4, 19_380_101, DATE - 1));
        roster.add(class_in("Later", 4, DATE + 1, 19_451_231));
        roster.set_sides(vec![crate::roster::SideEntry {
            country: "British".into(),
            side: ALLIED,
            start: 0,
            end: 99_999_999,
        }]);
        let campaign = Campaign::from_layers(Vec::new(), roster);
        let mix = |type_code| Mix {
            type_code,
            origin: "British".into(),
            crew_rating: 2,
            cargo_ext: -1,
            cargo_int: -1,
        };
        let place = Place {
            centre: (0.0, 0.0),
            course_deg: 90.0,
            dir: (1.0, 0.0),
            speed_kn: 8.0,
            route: vec![(100_000.0, 0.0, 8.0)],
            columns: 2,
            spacing_m: 500.0,
            main: vec![mix(102)],
            escorts: vec![mix(4)],
            area: String::new(),
        };
        let wish = TargetWish {
            main: 2,
            escorts: 6,
            escort_rating: 3,
            date: DATE,
            sides: DATE,
        };
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..40 {
            let mut d = Draw::new(seed);
            let t = build_target(&campaign, &place, &wish, &mut Vec::new(), &mut d).unwrap();
            assert_eq!(t.escorts, 6, "every escort slot filled");
            seen.extend(t.units.iter().skip(2).map(|u| u.class.clone()));
        }
        // The classes entering and leaving service that day are both offered; the ones out
        // of service on it never are.
        assert_eq!(
            seen.into_iter().collect::<Vec<_>>(),
            ["Entering".to_string(), "Leaving".to_string()]
        );
        // The rule itself: entry ≤ date ≤ exit, both days included.
        let c = class_in("x", 4, DATE, DATE);
        assert!(c.available(DATE) && !c.available(DATE - 1) && !c.available(DATE + 1));
    }

    #[test]
    fn scripted_convoys_are_offered_beside_the_random_ones() {
        use crate::layers::{Layer, parse_layer};
        let random = "[Mission]\nTitle=\n\n\
[RndGroup 1]\nGroupName=Random convoy\nCategory=0\nCommandEntry=0\nLong=0\nLat=0\n\
Heading=90\nSpeed=8\nColumnsNo=3\nSpacing=500\nDelayMin=60\nDelayMinInterv=1000\n\
SpawnProbability=100\nRandStartRadius=0\nGameEntryDate=19380101\nGameEntryTime=0\n\
GameExitDate=19451231\nGameExitTime=0\n\n\
[RndGroup 1.RndUnit 1]\nType=102\nOrigin=British\nSide=1\nNo=3\nEscort=false\n\
CrewRating=2\nSpawnProbability=100\n\n\
[RndGroup 1.Waypoint 1]\nSpeed=8\nRadius=0\nLong=300000\nLat=0\n\n";
        let scripted = "[Mission]\nTitle=\n\n\
[Group 1]\nGroupName=Scripted convoy\nCommandUnitName=C#1\nCategory=0\n\n\
[Group 1.Unit 1]\nName=C#1\nClass=Cargo\nType=102\nOrigin=British\nSide=1\n\
DockedShip=false\nGameEntryDate=19380101\nGameEntryTime=0\nGameExitDate=19451231\n\
GameExitTime=0\nLong=0\nLat=500000\nHeading=90\nSpeed=7\n\n\
[Group 1.Unit 1.Waypoint 1]\nSpeed=7\nRadius=0\nLong=300000\nLat=500000\n\n";
        let mut roster = Roster::default();
        roster.add(class_in("Cargo", 102, 19_380_101, 19_451_231));
        roster.set_sides(vec![crate::roster::SideEntry {
            country: "British".into(),
            side: ALLIED,
            start: 0,
            end: 99_999_999,
        }]);
        let campaign = Campaign::from_layers(
            vec![
                (
                    Layer::Random,
                    parse_layer(random.as_bytes(), Layer::Random).unwrap(),
                ),
                (
                    Layer::Scripted,
                    parse_layer(scripted.as_bytes(), Layer::Scripted).unwrap(),
                ),
            ],
            roster,
        );
        let mut areas = std::collections::BTreeSet::new();
        for seed in 0..64 {
            let found = super::super::search::find(
                &campaign,
                Kind::Convoy,
                19_420_601,
                None,
                None,
                &mut Draw::new(seed),
            )
            .unwrap();
            areas.insert(found.place.area);
        }
        assert_eq!(
            areas.into_iter().collect::<Vec<_>>(),
            ["Random convoy".to_string(), "Scripted convoy".to_string()],
            "both layers' convoys are candidates"
        );
    }

    #[test]
    fn bearings_are_compass_degrees() {
        assert!((bearing((0.0, 0.0), (0.0, 10.0))).abs() < 1e-9);
        assert!((bearing((0.0, 0.0), (10.0, 0.0)) - 90.0).abs() < 1e-9);
        assert!((bearing((0.0, 0.0), (-10.0, 0.0)) - 270.0).abs() < 1e-9);
    }
}
