//! The search composition (the default): the target group is found in the campaign's
//! layers within [`SEARCH_DAYS`] of the chosen start, the spot lies on its route at least
//! [`SPOT_END_MARGIN_M`] before the route's end over deep water, and the seats wait
//! [`SEAT_DISTANCE_M`] ahead of it within [`SEAT_CONE_DEG`] of its course.

use crate::air::AirCover;
use crate::campaign::Campaign;
use crate::layers::{GroupCategory, RandomGroup, ScriptedGroup, Window};
use crate::time::{CampaignTime, MINUTES_PER_DAY};

use super::compose::{
    self, DEFAULT_SPEED_KN, Draw, Kind, MAX_COLUMNS, MIN_SPACING_M, Mix, Place, SEAT_LEG_M,
    SeatKind, TargetWish, bearing, is_allied,
};
use super::floor::{SeaFloor, deep_around};
use super::write::UnitOut;
use super::{Checked, Composed, GeneratedError, TIME_WINDOWS};

/// Days from the chosen start searched for a target group (*reference*).
pub(super) const SEARCH_DAYS: u32 = 186;
/// The spot lies at least this far before the end of the group's route, metres
/// (*reference*).
pub(super) const SPOT_END_MARGIN_M: f64 = 100_000.0;
/// Distance of the seats from the target group's centre, metres (*reference*: 2 to 6 km).
pub(super) const SEAT_DISTANCE_M: (f64, f64) = (2_000.0, 6_000.0);
/// Largest angle between the group's course and the bearing from it to a seat, degrees
/// (*reference*).
pub(super) const SEAT_CONE_DEG: f64 = 45.0;
/// Draws of a day, a group and a spot before the search settles for what it has (*ours*).
const SEARCH_TRIES: usize = 64;
/// Smallest distance between two seats, and between a seat and a ship of the target group,
/// metres (*ours*).
pub(super) const SEAT_MIN_GAP_M: f64 = 500.0;
/// Draws of a seat's place before one closer than [`SEAT_MIN_GAP_M`] is kept (*ours*).
const SEAT_REDRAWS: usize = 32;
/// Type codes of a scripted group's escorts: patrol craft to minesweeper (*ours*; random
/// groups name theirs with `Escort`).
const ESCORT_TYPES: std::ops::RangeInclusive<i64> = 0..=5;
/// Formation of a scripted group, which has no `ColumnsNo` or `Spacing` (*ours*).
const SCRIPTED_COLUMNS: u32 = 3;
/// Metres between the ships of a scripted group (*ours*).
const SCRIPTED_SPACING_M: f64 = 500.0;

/// A band of counts `(least, most)`, a count drawn inside it.
pub(super) type Band = (usize, usize);
/// Merchants in a convoy by `target_size` (*guess*: one count each, until the bands are
/// measured).
pub(super) const CONVOY_SHIPS: [Band; 4] = [(4, 4), (8, 8), (14, 14), (22, 22)];
/// Heavy ships in a task force by `target_size` (*guess*).
pub(super) const TASK_FORCE_SHIPS: [Band; 4] = [(2, 2), (4, 4), (6, 6), (9, 9)];
/// Escorts by `escort_size`, the first "none" (*guess*).
pub(super) const ESCORT_SHIPS: [Band; 5] = [(0, 0), (2, 2), (4, 4), (7, 7), (10, 10)];
/// Aircraft of the air cover by `target_size` (*guess*).
pub(super) const AIRCRAFT: [Band; 4] = [(1, 1), (2, 2), (2, 2), (3, 3)];
/// `CrewRating` of escorts and aircraft by `escort_experience` on the data's 0..4 scale
/// (*guess*).
pub(super) const CREW_RATINGS: [i64; 3] = [1, 3, 4];

/// A count of `band`.
fn count_in(band: Band, d: &mut Draw) -> usize {
    band.0 + d.below(band.1.saturating_sub(band.0) + 1)
}

/// One entry of a group: what it adds to the mix.
#[derive(Debug, Clone)]
struct Entry {
    mix: Mix,
    file_side: i64,
    escort: bool,
    count: u32,
}

/// A group of the layers that may be the target: its service window, route and entries.
#[derive(Debug, Clone)]
pub(super) struct Candidate {
    name: String,
    window: Window,
    /// The route: start and waypoints (east, north, knots; a speed of 0 or none keeps the
    /// one before).
    pts: Vec<(f64, f64, f64)>,
    length_m: f64,
    columns: u32,
    spacing_m: f64,
    entries: Vec<Entry>,
}

impl Candidate {
    /// The group's name.
    #[cfg(test)]
    pub(super) fn name(&self) -> &str {
        &self.name
    }

    fn new(
        name: &str,
        window: Window,
        pts: Vec<(f64, f64, f64)>,
        formation: (u32, f64),
        entries: Vec<Entry>,
    ) -> Self {
        let length_m = pts
            .windows(2)
            .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
            .sum();
        Candidate {
            name: name.to_string(),
            window,
            pts,
            length_m,
            columns: formation.0,
            spacing_m: formation.1,
            entries,
        }
    }

    /// A random group of the layers.
    fn of_random(g: &RandomGroup) -> Self {
        let mut pts = vec![(g.long, g.lat, g.speed_kn)];
        pts.extend(g.waypoints.iter().map(|w| (w.long, w.lat, w.speed_kn)));
        let entries = g
            .units
            .iter()
            .map(|u| Entry {
                mix: compose::mix_of(u),
                file_side: u.side,
                escort: u.escort,
                count: u.count,
            })
            .collect();
        Candidate::new(&g.name, g.window, pts, (g.columns, g.spacing_m), entries)
    }

    /// A scripted group of the layers (its command unit's window and route).
    fn of_scripted(g: &ScriptedGroup) -> Self {
        let lead = g.leader();
        let mut pts = vec![(lead.unit.long, lead.unit.lat, lead.unit.speed_kn)];
        pts.extend(
            lead.unit
                .waypoints
                .iter()
                .map(|w| (w.long, w.lat, w.speed_kn)),
        );
        let entries = g
            .units
            .iter()
            .map(|u| Entry {
                mix: Mix {
                    type_code: u.unit.type_code,
                    origin: u.unit.origin.clone(),
                    crew_rating: u.unit.crew_rating,
                    cargo_ext: u.extras.cargo_ext,
                    cargo_int: u.extras.cargo_int,
                },
                file_side: u.unit.side,
                escort: ESCORT_TYPES.contains(&u.unit.type_code),
                count: 1,
            })
            .collect();
        Candidate::new(
            &g.name,
            lead.extras.window,
            pts,
            (SCRIPTED_COLUMNS, SCRIPTED_SPACING_M),
            entries,
        )
    }

    /// Whether the group is of `kind` for the sides of `sides`: a main ship of the kind of
    /// an Allied country.
    fn is(&self, campaign: &Campaign, kind: Kind, sides: u32) -> bool {
        self.entries.iter().any(|e| {
            !e.escort
                && kind.main_types().contains(&e.mix.type_code)
                && is_allied(campaign, &e.mix.origin, e.file_side, sides)
        })
    }
}

/// The groups of the layers a target may be found in: the sea groups of the random and
/// scripted layers with a route long enough to hold a spot ([`spot_allowed`]); scripted
/// stand-alone units and docked groups are not groups at sea.
pub(super) fn candidates(campaign: &Campaign) -> Vec<Candidate> {
    let random = campaign
        .random_groups()
        .filter(|g| g.category == GroupCategory::Sea)
        .map(Candidate::of_random);
    let scripted = campaign
        .scripted_groups()
        .filter(|g| g.category == GroupCategory::Sea && !g.standalone && !g.leader().extras.docked)
        .map(Candidate::of_scripted);
    random
        .chain(scripted)
        .filter(|c| spot_allowed(c.length_m, 0.0))
        .collect()
}

/// Whether a spot `along` metres down a route `length_m` long may hold the battle: at least
/// [`SPOT_END_MARGIN_M`] before the route's end.
pub(super) fn spot_allowed(length_m: f64, along: f64) -> bool {
    along >= 0.0 && length_m - along >= SPOT_END_MARGIN_M
}

/// The target group of `c` (of `kind`) at the spot `along` metres down its route: heading
/// for the end of the leg the spot is on, then the rest of the route.
pub(super) fn place_on(c: &Candidate, kind: Kind, along: f64) -> Place {
    let pts = &c.pts;
    let len = |k: usize| (pts[k + 1].0 - pts[k].0).hypot(pts[k + 1].1 - pts[k].1);
    let mut k = 0;
    let mut rest = along.max(0.0);
    while k + 2 < pts.len() && (rest > len(k) || len(k) <= 0.0) {
        rest -= len(k);
        k += 1;
    }
    let (a, b) = (pts[k], pts[k + 1]);
    let leg = len(k).max(1.0);
    let dir = ((b.0 - a.0) / leg, (b.1 - a.1) / leg);
    let rest = rest.min(leg);
    let speed = [pts[0].2, b.2, a.2]
        .into_iter()
        .find(|&s| s > 0.0)
        .unwrap_or(DEFAULT_SPEED_KN);
    let mut main = Vec::new();
    let mut escorts = Vec::new();
    for e in &c.entries {
        for _ in 0..e.count.clamp(1, 12) {
            if e.escort {
                escorts.push(e.mix.clone());
            } else if kind.main_types().contains(&e.mix.type_code) {
                main.push(e.mix.clone());
            }
        }
    }
    Place {
        centre: (a.0 + dir.0 * rest, a.1 + dir.1 * rest),
        course_deg: bearing((a.0, a.1), (b.0, b.1)),
        dir,
        speed_kn: speed,
        route: pts[k + 1..]
            .iter()
            .map(|p| (p.0, p.1, if p.2 > 0.0 { p.2 } else { speed }))
            .collect(),
        columns: c.columns.clamp(1, MAX_COLUMNS),
        spacing_m: c.spacing_m.max(MIN_SPACING_M),
        main,
        escorts,
        area: c.name.clone(),
    }
}

/// `YYYYMMDD` of `days` after `start`.
fn day_after(start: u32, days: u32) -> u32 {
    CampaignTime::from_codes(i64::from(start), 1200).map_or(start, |t| {
        t.plus_minutes((i64::from(days) * MINUTES_PER_DAY) as f64)
            .date_code()
    })
}

/// One day of the search with the candidates of the kind alive on it.
pub(super) struct Day {
    /// `YYYYMMDD`.
    pub date: u32,
    /// The date the sides are read at ([`compose::side_date`]).
    pub sides: u32,
    /// Indexes into the candidates.
    pub live: Vec<usize>,
}

/// The days of the [`SEARCH_DAYS`] from `start` on which a candidate of `kind` is in
/// service (its window holds the day's noon), with those candidates.
pub(super) fn search_days(
    campaign: &Campaign,
    cands: &[Candidate],
    kind: Kind,
    start: u32,
) -> Vec<Day> {
    let war = compose::side_date(campaign, start);
    (0..SEARCH_DAYS)
        .filter_map(|i| {
            let date = day_after(start, i);
            let sides = date.max(war);
            let noon = CampaignTime::from_codes(i64::from(date), 1200)?;
            let live: Vec<usize> = cands
                .iter()
                .enumerate()
                .filter(|(_, c)| c.window.contains(noon) && c.is(campaign, kind, sides))
                .map(|(k, _)| k)
                .collect();
            (!live.is_empty()).then_some(Day { date, sides, live })
        })
        .collect()
}

/// What the search found.
pub(super) struct Found {
    pub date: u32,
    pub sides: u32,
    pub place: Place,
}

/// The search: a day of the [`SEARCH_DAYS`] from `start` with a group of `kind` in service,
/// one of those groups and a spot on its route ([`spot_allowed`]) over deep water
/// ([`deep_around`]), drawn until one is found ([`SEARCH_TRIES`]); with air cover asked
/// (`air`) the spot must be in reach of an Allied air base ([`compose::has_home`]), else the
/// first spot found without one is kept. When no group of the kind is in service in those
/// days, any group of the kind serves on a day of them (*ours*). `None` when no group of the
/// kind has a spot over deep water.
pub(super) fn find(
    campaign: &Campaign,
    kind: Kind,
    start: u32,
    air: Option<&AirCover>,
    floor: Option<&dyn SeaFloor>,
    d: &mut Draw,
) -> Option<Found> {
    let cands = candidates(campaign);
    let mut days = search_days(campaign, &cands, kind, start);
    if days.is_empty() {
        let war = compose::side_date(campaign, start);
        let any: Vec<usize> = (0..cands.len())
            .filter(|&k| cands[k].is(campaign, kind, war))
            .collect();
        if any.is_empty() {
            return None;
        }
        days = (0..SEARCH_DAYS)
            .map(|i| {
                let date = day_after(start, i);
                Day {
                    date,
                    sides: date.max(war),
                    live: any.clone(),
                }
            })
            .collect();
    }
    let mut without_air = None;
    for _ in 0..SEARCH_TRIES {
        let day = &days[d.below(days.len())];
        let c = &cands[day.live[d.below(day.live.len())]];
        let along = d.unit() * (c.length_m - SPOT_END_MARGIN_M);
        let place = place_on(c, kind, along);
        if !deep_around(floor, place.centre) {
            continue;
        }
        let found = Found {
            date: day.date,
            sides: day.sides,
            place,
        };
        match air {
            Some(cover)
                if !compose::has_home(
                    cover,
                    campaign.roster(),
                    found.place.centre,
                    found.date,
                    found.sides,
                ) =>
            {
                without_air.get_or_insert(found);
            }
            _ => return Some(found),
        }
    }
    without_air
}

/// The seats: each 2 to 6 km from the target's centre ([`SEAT_DISTANCE_M`], the range
/// choice taking its third of the band, *ours*) on a bearing within [`SEAT_CONE_DEG`] of the
/// group's course, at least [`SEAT_MIN_GAP_M`] from the seats before it and from every ship
/// of the target group (`ships`, east and north; the near band lies among the formation's
/// leading ships and its screen) when a draw allows, heading for the target with a first
/// waypoint [`SEAT_LEG_M`] towards it.
pub(super) fn place_seats(
    kind: &SeatKind<'_>,
    place: &Place,
    range: usize,
    seats: usize,
    ships: &[(f64, f64)],
    d: &mut Draw,
) -> Vec<UnitOut> {
    let (near, far) = SEAT_DISTANCE_M;
    let third = (far - near) / 3.0;
    let (lo, hi) = (
        near + third * range.min(2) as f64,
        near + third * (range.min(2) + 1) as f64,
    );
    let mut at: Vec<(f64, f64)> = Vec::with_capacity(seats);
    for _ in 0..seats {
        let mut p = place.centre;
        for _ in 0..SEAT_REDRAWS {
            let r = lo + d.unit() * (hi - lo);
            let off = (d.unit() * 2.0 - 1.0) * SEAT_CONE_DEG;
            let b = (place.course_deg + off).to_radians();
            p = (place.centre.0 + r * b.sin(), place.centre.1 + r * b.cos());
            if at
                .iter()
                .chain(ships)
                .all(|q| (q.0 - p.0).hypot(q.1 - p.1) >= SEAT_MIN_GAP_M)
            {
                break;
            }
        }
        at.push(p);
    }
    at.iter()
        .enumerate()
        .map(|(i, &p)| {
            let to_c = (place.centre.0 - p.0, place.centre.1 - p.1);
            let dist = to_c.0.hypot(to_c.1).max(1.0);
            let leg = SEAT_LEG_M.min(dist);
            let to = (p.0 + to_c.0 / dist * leg, p.1 + to_c.1 / dist * leg);
            kind.unit(i, p, place.centre, to)
        })
        .collect()
}

/// The battle by the search: the kind, the search, the bands, the local time window, the
/// target, the air cover and the seats, every draw from the seed.
pub(super) fn battle(
    campaign: &Campaign,
    cover: Option<&AirCover>,
    floor: Option<&dyn SeaFloor>,
    ch: &Checked<'_>,
    seed: u64,
    seats: usize,
) -> Result<Composed, GeneratedError> {
    let mut d = Draw::new(seed);
    let kind = super::draw_kind(ch.target_type, &mut d);
    let start = ch.start.0 * 10_000 + ch.start.1 * 100 + 1;
    let air = if ch.air > 0 { cover } else { None };
    let found = find(campaign, kind, start, air, floor, &mut d).unwrap_or_else(|| {
        let sides = compose::side_date(campaign, start);
        let origin = compose::fallback_origin(campaign, sides);
        Found {
            date: start,
            sides,
            place: super::preset::fallback_place(kind, &mut d, &origin),
        }
    });
    let main = count_in(
        match kind {
            Kind::Convoy => CONVOY_SHIPS[ch.size],
            Kind::TaskForce => TASK_FORCE_SHIPS[ch.size],
        },
        &mut d,
    );
    let escorts = count_in(ESCORT_SHIPS[ch.escort_size], &mut d);
    // The time: a local time inside the chosen window. A mission file's clock is the local
    // clock of its first seat's time zone, one hour per 15 degrees of longitude (the
    // mission loader's and the HUD clock's rule), so the hour is written as drawn.
    let (first_hour, hours) = TIME_WINDOWS[ch.time_of_day];
    let hour = (first_hour + d.below(hours as usize) as u32) % 24;
    let minute = d.below(60) as u32;
    let wind_heading_deg = d.below(360) as f64;
    let wish = TargetWish {
        main,
        escorts,
        escort_rating: CREW_RATINGS[ch.experience],
        date: found.date,
        sides: found.sides,
    };
    let mut used = Vec::new();
    let target = compose::build_target(campaign, &found.place, &wish, &mut used, &mut d)
        .ok_or(GeneratedError::NoTargets(found.date))?;
    let air = air.map(|cover| {
        let count = count_in(AIRCRAFT[ch.size], &mut d);
        compose::build_air(
            campaign,
            cover,
            &found.place,
            count,
            &wish,
            &mut used,
            &mut d,
        )
    });
    let seat_kind = SeatKind {
        roster: campaign.roster(),
        boat: ch.boat,
        date: found.date,
        sides: found.sides,
    };
    let ships: Vec<(f64, f64)> = target.units.iter().map(|u| (u.long, u.lat)).collect();
    let seat_units = place_seats(&seat_kind, &found.place, ch.range, seats, &ships, &mut d);
    Ok(Composed {
        kind,
        area: found.place.area.clone(),
        date: found.date,
        time: (hour, minute),
        wind_heading_deg,
        target,
        air,
        seats: seat_units,
    })
}
