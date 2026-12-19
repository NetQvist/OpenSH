//! The head start of units that entered before the mission starts (design:
//! `documentation/simulation/missions.md`, "Placement").
//!
//! A unit (a group: its command unit) whose `GameEntryDate` is the start date with a
//! `GameEntryTime` earlier than the start has been under way since its entry time: it is
//! dead-reckoned along its own waypoints for those minutes before it is spawned, as the
//! campaign's head start places its scripted groups (`documentation/campaign/layers.md`,
//! "Head start"). Its start speed holds to the first waypoint and a waypoint's `Speed`
//! from that waypoint on (0 stops a ship there for good; an aircraft keeps its speed);
//! a `Loop` that always jumps (100 %) is taken, a chance jump is not. Members without
//! waypoints keep their station (move with the command unit). The player's boat never
//! moves, and an entry time of 0 (the editor's default, no time set) is no head start
//! (*ours*). Positions stay in map metres; [`advance`] runs after the random radii
//! ([`super::placement::scatter`]).

use super::mis::{MisFile, MisUnit};

/// Metres per second per knot.
const KNOT: f64 = 1852.0 / 3600.0;

/// Legs walked at most per unit (a cap against a loop of waypoints at one point).
const MAX_LEGS: usize = 10_000;

/// Minutes of `HHMM`.
fn minutes(hhmm: i64) -> i64 {
    (hhmm / 100) * 60 + hhmm % 100
}

/// Minutes `unit` has been under way at the start (`date`, `start_hhmm`), 0 for none.
fn head_start(unit: &MisUnit, date: i64, start_hhmm: i64) -> i64 {
    if unit.commander || unit.entry_date != date || unit.entry_time <= 0 {
        return 0;
    }
    (minutes(start_hhmm) - minutes(unit.entry_time)).max(0)
}

/// Where a unit is after its head start.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Reckoned {
    /// Metres east and north moved.
    east: f64,
    north: f64,
    /// Compass degrees.
    heading_deg: f64,
    /// Knots.
    speed_kn: f64,
    /// Index of the waypoint steered for next.
    next_wp: usize,
}

/// Dead-reckons `unit` along its waypoints for `minutes`.
fn reckon(unit: &MisUnit, minutes: i64) -> Reckoned {
    let aircraft = (300..=305).contains(&unit.type_code);
    let (start_e, start_n) = (unit.long, unit.lat);
    let (mut e, mut n) = (start_e, start_n);
    let mut heading = unit.heading_deg;
    let mut speed = unit.speed_kn;
    let mut next = 0usize;
    let mut left = minutes as f64 * 60.0;
    let wps = &unit.waypoints;
    for _ in 0..MAX_LEGS {
        let step = speed.max(0.0) * KNOT;
        if left <= 0.0 || step <= 0.0 {
            break;
        }
        let Some(w) = wps.get(next) else {
            // Past the last waypoint the route holds its course.
            let r = heading.to_radians();
            e += r.sin() * step * left;
            n += r.cos() * step * left;
            break;
        };
        if !(w.long.is_finite() && w.lat.is_finite()) {
            next += 1;
            continue;
        }
        let (de, dn) = (w.long - e, w.lat - n);
        let leg = de.hypot(dn);
        if leg > 0.0 {
            heading = de.atan2(dn).to_degrees().rem_euclid(360.0);
        }
        if step * left < leg {
            e += de / leg * step * left;
            n += dn / leg * step * left;
            break;
        }
        left -= leg / step;
        (e, n) = (w.long, w.lat);
        if w.speed_kn.is_finite() && (w.speed_kn > 0.0 || !aircraft) {
            speed = w.speed_kn.max(0.0);
        }
        next = match w.loop_to.and_then(|to| usize::try_from(to).ok()) {
            Some(to) if w.loop_probability >= 100 && to < wps.len() => to,
            _ => next + 1,
        };
    }
    Reckoned {
        east: e - start_e,
        north: n - start_n,
        heading_deg: heading,
        speed_kn: speed,
        next_wp: next.min(wps.len()),
    }
}

/// Moves `unit` to `r`: by its offset, on its course and speed, steering for its next
/// waypoint.
fn apply(unit: &mut MisUnit, r: Reckoned) {
    unit.long += r.east;
    unit.lat += r.north;
    unit.heading_deg = r.heading_deg;
    unit.speed_kn = r.speed_kn;
    unit.next_wp = r.next_wp;
}

/// `file` with every unit that entered earlier on the start day moved along its route to
/// where it is at the start. Returns the number of units moved.
pub fn advance(file: &mut MisFile) -> usize {
    let date = file.header.date_code();
    let start = i64::from(file.header.hour) * 100 + i64::from(file.header.minute);
    let mut moved = 0;
    for group in &mut file.groups {
        let c = group.command_index();
        let Some(leader) = group.units.get(c) else {
            continue;
        };
        let minutes = head_start(leader, date, start);
        if minutes <= 0 {
            continue;
        }
        let lead = reckon(leader, minutes);
        for (i, unit) in group.units.iter_mut().enumerate() {
            if unit.commander {
                continue;
            }
            let r = if i == c {
                lead
            } else if unit.waypoints.is_empty() {
                // Keeps station: the leader's offset, course and speed.
                Reckoned { next_wp: 0, ..lead }
            } else {
                reckon(unit, minutes)
            };
            apply(unit, r);
            moved += 1;
        }
    }
    for unit in &mut file.units {
        let minutes = head_start(unit, date, start);
        if minutes > 0 {
            let r = reckon(unit, minutes);
            apply(unit, r);
            moved += 1;
        }
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::mis::{MisGroup, MisHeader, MisWaypoint};

    fn wp(long: f64, lat: f64, speed: f64) -> MisWaypoint {
        MisWaypoint {
            long,
            lat,
            speed_kn: speed,
            loop_to: None,
            loop_probability: 100,
            ..MisWaypoint::default()
        }
    }

    fn file(entry_time: i64) -> MisFile {
        let leader = MisUnit {
            name: "L".into(),
            entry_date: 19400413,
            entry_time,
            heading_deg: 0.0,
            speed_kn: 10.0,
            waypoints: vec![
                wp(1852.0 * 5.0, 0.0, 20.0),
                wp(1852.0 * 5.0, 1852.0 * 50.0, 20.0),
            ],
            ..MisUnit::default()
        };
        let member = MisUnit {
            name: "M".into(),
            entry_date: 19400413,
            entry_time,
            lat: 500.0,
            ..MisUnit::default()
        };
        MisFile {
            header: MisHeader {
                year: 1940,
                month: 4,
                day: 13,
                hour: 12,
                minute: 45,
                ..MisHeader::default()
            },
            groups: vec![MisGroup {
                command_unit_name: "L".into(),
                units: vec![leader, member],
                ..MisGroup::default()
            }],
            ..MisFile::default()
        }
    }

    #[test]
    fn a_group_that_entered_earlier_is_under_way_at_the_start() {
        // Entered 12:00, start 12:45: 30 min at 10 kn to the first waypoint (5 nm), then
        // 15 min at 20 kn north.
        let mut f = file(1200);
        assert_eq!(advance(&mut f), 2);
        let (l, m) = (&f.groups[0].units[0], &f.groups[0].units[1]);
        assert!((l.long - 1852.0 * 5.0).abs() < 1e-6, "{}", l.long);
        assert!((l.lat - 1852.0 * 5.0).abs() < 1e-6, "{}", l.lat);
        assert_eq!((l.heading_deg, l.speed_kn, l.next_wp), (0.0, 20.0, 1));
        // The member keeps its station.
        assert!((m.long - l.long).abs() < 1e-6 && (m.lat - l.lat - 500.0).abs() < 1e-6);
    }

    #[test]
    fn no_entry_time_a_later_one_or_another_day_is_no_head_start() {
        for (time, day) in [(0, 13), (1300, 13), (1200, 12)] {
            let mut f = file(time);
            f.groups[0].units[0].entry_date = 19400400 + day;
            let before = f.clone();
            assert_eq!(advance(&mut f), 0);
            assert_eq!(f, before);
        }
    }

    #[test]
    fn a_ship_stops_at_a_waypoint_of_speed_zero() {
        let mut f = file(1000);
        f.groups[0].units[0].waypoints[0].speed_kn = 0.0;
        advance(&mut f);
        let l = &f.groups[0].units[0];
        assert!((l.long - 1852.0 * 5.0).abs() < 1e-6 && l.lat.abs() < 1e-6);
        assert_eq!(l.speed_kn, 0.0);
    }
}
