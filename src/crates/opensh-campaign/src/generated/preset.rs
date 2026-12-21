//! The preset composition, OpenSH's own extra `generated_mission_preset`: a month of the six
//! and a day up to the 28th, a template's leg ([`choose_place`]), the seats in a line abreast
//! at the chosen range ([`build_seats`]). Its output for given choices and data does not
//! change.

use crate::air::AirCover;
use crate::campaign::Campaign;
use crate::layers::{GroupCategory, RandomGroup};
use crate::time::CampaignTime;

use super::compose::{
    self, DEFAULT_SPEED_KN, Draw, ESCORT_FALLBACK, Kind, MAX_COLUMNS, MIN_SPACING_M, Mix, Place,
    SEAT_LEG_M, SeatKind, TargetWish, bearing, is_allied, mix_of,
};
use super::write::UnitOut;
use super::{Checked, Composed, GeneratedError, TIME_WINDOWS};

/// Merchants in a convoy by `target_size` (the preset; *our choice*; the menu has four
/// sizes).
const CONVOY_SIZES: [usize; 4] = [4, 8, 14, 22];
/// Heavy ships in a task force by `target_size` (the preset; *our choice*).
const TASK_FORCE_SIZES: [usize; 4] = [2, 4, 6, 9];
/// Escorts by `escort_size` (the preset; *our choice*; the menu has five values, the first
/// "none").
const ESCORT_COUNTS: [usize; 5] = [0, 2, 4, 7, 10];
/// `CrewRating` of escorts and aircraft by `escort_experience` (the preset; *our choice*:
/// novice, the loader's default of veteran, elite on the 0..4 scale of the data).
const EXPERIENCE_RATINGS: [i64; 3] = [1, 3, 4];
/// Aircraft in the cover flight by `target_size` (the preset; *our choice*).
const AIR_COUNTS: [usize; 4] = [1, 2, 2, 3];
/// Distance from the target group's centre to the seats' centre, metres, by `range`
/// (the preset; *our choice*; the data's four multiplayer files start 10 to 16 km apart).
const RANGES_M: [f64; 3] = [8_000.0, 15_000.0, 25_000.0];
/// Metres between neighbouring seats in the preset's line abreast (*our choice*).
const SEAT_SPACING_M: f64 = 2_500.0;
/// Shortest leg of a route that can hold the preset's engagement, metres (*our choice*).
const MIN_LEG_M: f64 = 40_000.0;
/// Fallback places when the data has no usable group: legs in the North Atlantic (*our
/// choice*, near where the data's multiplayer storm mission starts).
const FALLBACK_LEGS: [((f64, f64), (f64, f64)); 2] = [
    ((-1_260_000.0, 5_690_000.0), (-1_100_000.0, 5_640_000.0)),
    ((-1_150_000.0, 5_650_000.0), (-1_300_000.0, 5_720_000.0)),
];

fn qualifies(campaign: &Campaign, g: &RandomGroup, kind: Kind, date: u32) -> bool {
    g.category == GroupCategory::Sea
        && !g.waypoints.is_empty()
        && g.units.iter().any(|u| {
            !u.escort
                && kind.main_types().contains(&u.type_code)
                && is_allied(campaign, &u.origin, u.side, date)
        })
}

/// Picks the template and the leg of its route the engagement happens on (the preset).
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

/// The fallback place when no group fits (*our choice*), with the mix of `kind` left to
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

/// The preset's seats: a line abreast `range_m` ahead of the target on its course, facing
/// it, each with a first waypoint towards it.
pub(super) fn build_seats(
    kind: &SeatKind<'_>,
    place: &Place,
    range_m: f64,
    seats: usize,
) -> Vec<UnitOut> {
    let ahead = (
        place.centre.0 + place.dir.0 * range_m,
        place.centre.1 + place.dir.1 * range_m,
    );
    let perp = (-place.dir.1, place.dir.0);
    let facing = (-place.dir.0, -place.dir.1);
    (0..seats)
        .map(|i| {
            let off = (i as f64 - (seats as f64 - 1.0) * 0.5) * SEAT_SPACING_M;
            let p = (ahead.0 + perp.0 * off, ahead.1 + perp.1 * off);
            let to = (p.0 + facing.0 * SEAT_LEG_M, p.1 + facing.1 * SEAT_LEG_M);
            kind.unit(i, p, place.centre, to)
        })
        .collect()
}

/// The battle by the preset.
pub(super) fn battle(
    campaign: &Campaign,
    cover: Option<&AirCover>,
    ch: &Checked<'_>,
    seed: u64,
    seats: usize,
) -> Result<Composed, GeneratedError> {
    let (start_year, start_month) = ch.start;
    let mut d = Draw::new(seed);
    // The date: a month of the six from the chosen one, any day up to the 28th.
    let month_index = start_month - 1 + d.below(6) as u32;
    let (year, month) = (start_year + month_index / 12, month_index % 12 + 1);
    let day = 1 + d.below(28) as u32;
    let date = year * 10_000 + month * 100 + day;
    // The time: inside the chosen window (the last one wraps over midnight).
    let (first_hour, hours) = TIME_WINDOWS[ch.time_of_day];
    let hour = (first_hour + d.below(hours as usize) as u32) % 24;
    let minute = d.below(60) as u32;
    let wind_heading_deg = d.below(360) as f64;
    let kind = super::draw_kind(ch.target_type, &mut d);
    let sides = compose::side_date(campaign, date);
    let place = choose_place(campaign, kind, date, sides, &mut d).unwrap_or_else(|| {
        fallback_place(kind, &mut d, &compose::fallback_origin(campaign, sides))
    });
    let main = match kind {
        Kind::Convoy => CONVOY_SIZES[ch.size],
        Kind::TaskForce => TASK_FORCE_SIZES[ch.size],
    };
    let wish = TargetWish {
        main,
        escorts: ESCORT_COUNTS[ch.escort_size],
        escort_rating: EXPERIENCE_RATINGS[ch.experience],
        date,
        sides,
    };
    let mut used = Vec::new();
    let target = compose::build_target(campaign, &place, &wish, &mut used, &mut d)
        .ok_or(GeneratedError::NoTargets(date))?;
    let air = cover.filter(|_| ch.air > 0).map(|cover| {
        compose::build_air(
            campaign,
            cover,
            &place,
            AIR_COUNTS[ch.size],
            &wish,
            &mut used,
            &mut d,
        )
    });
    let seat_kind = SeatKind {
        roster: campaign.roster(),
        boat: ch.boat,
        date,
        sides,
    };
    let seat_units = build_seats(&seat_kind, &place, RANGES_M[ch.range], seats);
    Ok(Composed {
        kind,
        area: place.area,
        date,
        time: (hour, minute),
        wind_heading_deg,
        target,
        air,
        seats: seat_units,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roster::{Roster, RosterClass};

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
        let kind = SeatKind {
            roster: &roster,
            boat: &boat,
            date: 19_420_101,
            sides: 19_420_101,
        };
        let seats = build_seats(&kind, &place, 15_000.0, 4);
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
