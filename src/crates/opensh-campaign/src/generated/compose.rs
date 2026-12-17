//! Choosing the place, the target group, the escorts, the air cover and the seats.

use opensh_core::rng::splitmix64;

use crate::air::{AirBase, AirCover};
use crate::campaign::Campaign;
use crate::layers::{GroupCategory, RandomGroup};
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
const ALLIED: i64 = 1;
/// Stock multiplayer seats are on side 2 (the Axis).
pub(super) const SEAT_SIDE: i64 = 2;

/// Merchants in a convoy by `target_size` (*our choice*; the menu has four sizes).
pub(super) const CONVOY_SIZES: [usize; 4] = [4, 8, 14, 22];
/// Heavy ships in a task force by `target_size` (*our choice*).
pub(super) const TASK_FORCE_SIZES: [usize; 4] = [2, 4, 6, 9];
/// Escorts by `escort_size` (*our choice*; the menu has five values, the first "none").
pub(super) const ESCORT_COUNTS: [usize; 5] = [0, 2, 4, 7, 10];
/// `CrewRating` of escorts and aircraft by `escort_experience` (*our choice*: novice,
/// the loader's default of veteran, elite on the 0..4 scale of the data).
pub(super) const EXPERIENCE_RATINGS: [i64; 3] = [1, 3, 4];
/// Aircraft in the cover flight by `target_size` (*our choice*).
pub(super) const AIR_COUNTS: [usize; 4] = [1, 2, 2, 3];
/// Distance from the target group's centre to the seats' centre, metres, by `range`
/// (*our choice*; the data's four multiplayer files start 10 to 16 km apart).
pub(super) const RANGES_M: [f64; 3] = [8_000.0, 15_000.0, 25_000.0];
/// Metres between neighbouring seats in the line abreast.
const SEAT_SPACING_M: f64 = 2_500.0;
/// Metres from a seat to its first waypoint.
const SEAT_LEG_M: f64 = 3_000.0;
/// Speed of the seats, knots (the data's multiplayer seats: 5).
const SEAT_SPEED_KN: f64 = 5.0;
/// Depth of the seats (the mission files' `Height` of a boat at periscope depth).
const SEAT_HEIGHT_M: f64 = -12.0;
/// Shortest leg of a route that can hold the engagement, metres.
const MIN_LEG_M: f64 = 40_000.0;
/// Speed a group without a speed in its template steams at, knots (*our choice*).
const DEFAULT_SPEED_KN: f64 = 9.0;
/// Smallest spacing between ships, metres.
const MIN_SPACING_M: f64 = 400.0;
/// Largest number of formation columns.
const MAX_COLUMNS: u32 = 6;
/// Largest distance of the air base from the target as a share of the aircraft's radius of
/// action (*our choice*): the sim counts the flight to the target against the fuel (`2 x`
/// the radius at take-off) and sends the aircraft home with a reserve, so a base at the
/// full radius sends it home on arrival; at half it has fuel left to search and attack.
const BASE_REACH_SHARE: f64 = 0.5;
/// Distance of the air cover's start from the target, metres (*our choice*).
const AIR_START_M: f64 = 30_000.0;
/// Offset between the aircraft of a flight, metres.
const AIR_SPACING_M: f64 = 300.0;

/// Fallback places when the data has no usable template: legs in the North Atlantic
/// (*our choice*, near where the data's multiplayer storm mission starts).
const FALLBACK_LEGS: [((f64, f64), (f64, f64)); 2] = [
    ((-1_260_000.0, 5_690_000.0), (-1_100_000.0, 5_640_000.0)),
    ((-1_150_000.0, 5_650_000.0), (-1_300_000.0, 5_720_000.0)),
];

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
    fn main_types(self) -> std::ops::RangeInclusive<i64> {
        match self {
            Kind::Convoy => MERCHANT_TYPES,
            Kind::TaskForce => CAPITAL_TYPES,
        }
    }
}

/// One entry of a template's mix: what a unit of the target may be.
#[derive(Debug, Clone)]
struct Mix {
    type_code: i64,
    origin: String,
    crew_rating: i64,
    cargo_ext: i64,
    cargo_int: i64,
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
    columns: u32,
    spacing_m: f64,
    main: Vec<Mix>,
    escorts: Vec<Mix>,
    /// Name of the template (the area), empty for the fallback.
    pub area: String,
}

/// Compass bearing in degrees from `a` to `b` (east, north).
pub(super) fn bearing(a: (f64, f64), b: (f64, f64)) -> f64 {
    (b.0 - a.0).atan2(b.1 - a.1).to_degrees().rem_euclid(360.0)
}

fn is_allied(campaign: &Campaign, origin: &str, file_side: i64, date: u32) -> bool {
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

fn qualifies(campaign: &Campaign, g: &RandomGroup, kind: Kind, date: u32) -> bool {
    g.category == GroupCategory::Sea
        && !g.waypoints.is_empty()
        && g.units.iter().any(|u| {
            !u.escort
                && kind.main_types().contains(&u.type_code)
                && is_allied(campaign, &u.origin, u.side, date)
        })
}

fn mix_of(u: &crate::layers::RandomUnit) -> Mix {
    Mix {
        type_code: u.type_code,
        origin: u.origin.clone(),
        crew_rating: u.crew_rating,
        cargo_ext: u.cargo_ext,
        cargo_int: u.cargo_int,
    }
}

/// Picks the template and the leg of its route the engagement happens on.
pub(super) fn choose_place(
    campaign: &Campaign,
    kind: Kind,
    date: u32,
    sides: u32,
    d: &mut Draw,
) -> Option<Place> {
    let at = CampaignTime::from_codes(i64::from(date), 0);
    let all: Vec<&RandomGroup> = campaign
        .random_groups()
        .filter(|g| qualifies(campaign, g, kind, sides))
        .collect();
    let live: Vec<&RandomGroup> = all
        .iter()
        .copied()
        .filter(|g| at.is_some_and(|t| g.window.contains(t)))
        .collect();
    let pool = if live.is_empty() { all } else { live };
    if pool.is_empty() {
        return None;
    }
    let g = pool[d.below(pool.len())];
    let mut pts: Vec<(f64, f64, f64)> = vec![(g.long, g.lat, g.speed_kn)];
    pts.extend(g.waypoints.iter().map(|w| (w.long, w.lat, w.speed_kn)));
    let len = |k: usize| (pts[k + 1].0 - pts[k].0).hypot(pts[k + 1].1 - pts[k].1);
    let legs: Vec<usize> = (0..pts.len() - 1)
        .filter(|&k| len(k) >= MIN_LEG_M)
        .collect();
    let k = if legs.is_empty() {
        (0..pts.len() - 1).max_by(|&a, &b| len(a).total_cmp(&len(b)))?
    } else {
        legs[d.below(legs.len())]
    };
    let (a, b) = (pts[k], pts[k + 1]);
    let leg = len(k).max(1.0);
    let dir = ((b.0 - a.0) / leg, (b.1 - a.1) / leg);
    // Somewhere in the first third of the leg, so the seats ahead stay on it.
    let along = d.unit() * leg * 0.3;
    let centre = (a.0 + dir.0 * along, a.1 + dir.1 * along);
    let speed = [g.speed_kn, b.2, a.2]
        .into_iter()
        .find(|&s| s > 0.0)
        .unwrap_or(DEFAULT_SPEED_KN);
    let mut main = Vec::new();
    let mut escorts = Vec::new();
    for u in &g.units {
        for _ in 0..u.count.clamp(1, 12) {
            if u.escort {
                escorts.push(mix_of(u));
            } else if kind.main_types().contains(&u.type_code) {
                main.push(mix_of(u));
            }
        }
    }
    Some(Place {
        centre,
        course_deg: bearing((a.0, a.1), (b.0, b.1)),
        dir,
        speed_kn: speed,
        route: pts[k + 1..]
            .iter()
            .map(|p| (p.0, p.1, if p.2 > 0.0 { p.2 } else { speed }))
            .collect(),
        columns: g.columns.clamp(1, MAX_COLUMNS),
        spacing_m: g.spacing_m.max(MIN_SPACING_M),
        main,
        escorts,
        area: g.name.clone(),
    })
}

/// The fallback place when no template fits (*our choice*), with the mix of `kind` left to
/// the roster.
pub(super) fn fallback_place(kind: Kind, d: &mut Draw, origin: &str) -> Place {
    let (a, b) = FALLBACK_LEGS[d.below(FALLBACK_LEGS.len())];
    let leg = (b.0 - a.0).hypot(b.1 - a.1);
    let dir = ((b.0 - a.0) / leg, (b.1 - a.1) / leg);
    let along = d.unit() * leg * 0.3;
    let types: &[i64] = match kind {
        Kind::Convoy => &[101, 102, 102, 102],
        Kind::TaskForce => &[6, 7, 9],
    };
    let mix = |t: i64| Mix {
        type_code: t,
        origin: origin.to_string(),
        crew_rating: 3,
        cargo_ext: -1,
        cargo_int: -1,
    };
    Place {
        centre: (a.0 + dir.0 * along, a.1 + dir.1 * along),
        course_deg: bearing(a, b),
        dir,
        speed_kn: DEFAULT_SPEED_KN,
        route: vec![(b.0, b.1, DEFAULT_SPEED_KN)],
        columns: 3,
        spacing_m: 500.0,
        main: types.iter().map(|&t| mix(t)).collect(),
        escorts: ESCORT_FALLBACK.iter().map(|&t| mix(t)).collect(),
        area: String::new(),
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
                origin: class.origin.clone(),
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

/// The nearest Allied air base of the campaign layers alive on `wish.date` whose squadrons
/// on that date hold an anti-submarine aircraft of `AIR_TYPES` whose radius of action (the
/// data's `MaxRadius`) is at least twice the distance to the target ([`BASE_REACH_SHARE`]),
/// with the aircraft class:
/// the first of `AIR_TYPES` the base has, a class drawn among that type's squadrons.
fn pick_home<'a>(
    cover: &'a AirCover,
    roster: &'a Roster,
    place: &Place,
    wish: &TargetWish,
    d: &mut Draw,
) -> Option<Home<'a>> {
    let t = noon(wish.date);
    let mut bases: Vec<(f64, &AirBase)> = cover
        .bases
        .iter()
        .filter(|b| b.window.contains(t) && cover.side_of(b, wish.sides) == ALLIED)
        .map(|b| {
            let [x, y, _] = b.position.to_mission();
            ((x - place.centre.0).hypot(y - place.centre.1), b)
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
        let squadrons = base.squadrons_on(wish.date);
        for &want in &AIR_TYPES {
            let of_type: Vec<(&crate::air::Squadron, &RosterClass)> = squadrons
                .iter()
                .filter(|s| s.count > 0 && fit(s) == Some(want))
                .filter_map(|s| {
                    roster
                        .class(&base.origin, &s.class)
                        .filter(|c| c.available(wish.date))
                        .map(|c| (s, c))
                })
                .collect();
            if !of_type.is_empty() {
                let (s, c) = of_type[d.below(of_type.len())];
                return Some(Home {
                    base,
                    class: c,
                    unit_type: want,
                    squadron: s.count,
                });
            }
        }
    }
    None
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
            origin: class.origin.clone(),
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
            origin: h.base.origin.clone(),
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

/// The seats: a line abreast `range_m` ahead of the target on its course, facing it, each
/// with a first waypoint towards it.
pub(super) fn build_seats(
    roster: &Roster,
    place: &Place,
    range_m: f64,
    seats: usize,
    boat: &RosterClass,
    date: u32,
    sides: u32,
) -> Vec<UnitOut> {
    let ahead = (
        place.centre.0 + place.dir.0 * range_m,
        place.centre.1 + place.dir.1 * range_m,
    );
    let perp = (-place.dir.1, place.dir.0);
    let facing = (-place.dir.0, -place.dir.1);
    let label = if boat.display_name.is_empty() {
        boat.class_name.as_str()
    } else {
        boat.display_name.as_str()
    };
    (0..seats)
        .map(|i| {
            let off = (i as f64 - (seats as f64 - 1.0) * 0.5) * SEAT_SPACING_M;
            let p = (ahead.0 + perp.0 * off, ahead.1 + perp.1 * off);
            UnitOut {
                name: format!("{label}#{}", i + 1),
                class: boat.class_name.clone(),
                type_code: if boat.type_code >= 0 {
                    boat.type_code
                } else {
                    SUBMARINE_TYPE
                },
                origin: boat.origin.clone(),
                side: roster.side_of(&boat.origin, sides).unwrap_or(SEAT_SIDE),
                commander: true,
                cargo_ext: -1,
                cargo_int: -1,
                cfg_date: date,
                long: p.0,
                lat: p.1,
                height: SEAT_HEIGHT_M,
                heading_deg: bearing(p, place.centre),
                speed_kn: SEAT_SPEED_KN,
                crew_rating: 3,
                waypoints: vec![Wp {
                    speed_kn: SEAT_SPEED_KN,
                    long: p.0 + facing.0 * SEAT_LEG_M,
                    lat: p.1 + facing.1 * SEAT_LEG_M,
                    height: SEAT_HEIGHT_M,
                }],
            }
        })
        .collect()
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

    #[test]
    fn bearings_are_compass_degrees() {
        assert!((bearing((0.0, 0.0), (0.0, 10.0))).abs() < 1e-9);
        assert!((bearing((0.0, 0.0), (10.0, 0.0)) - 90.0).abs() < 1e-9);
        assert!((bearing((0.0, 0.0), (-10.0, 0.0)) - 270.0).abs() < 1e-9);
    }

    #[test]
    fn seats_face_the_target_in_a_line() {
        let place = fallback_place(Kind::Convoy, &mut Draw::new(3), "British");
        let mut roster = Roster::default();
        roster.add(RosterClass {
            class_name: "SSTest".into(),
            origin: "German".into(),
            category: "Submarine".into(),
            type_code: 200,
            appearance: 0,
            disappearance: 99_999_999,
            display_name: "Type Test".into(),
            hulls: Vec::new(),
        });
        let boat = roster.class("German", "SSTest").unwrap().clone();
        let seats = build_seats(&roster, &place, 15_000.0, 4, &boat, 19_420_101, 19_420_101);
        assert_eq!(seats.len(), 4);
        assert!(seats.iter().all(|s| s.commander && s.class == "SSTest"));
        assert_eq!(seats[0].name, "Type Test#1");
        for s in &seats {
            let dist = (s.long - place.centre.0).hypot(s.lat - place.centre.1);
            assert!((14_000.0..25_000.0).contains(&dist), "{dist}");
            assert_eq!(s.waypoints.len(), 1);
        }
        let gap = (seats[1].long - seats[0].long).hypot(seats[1].lat - seats[0].lat);
        assert!((gap - SEAT_SPACING_M).abs() < 1e-6);
    }
}
