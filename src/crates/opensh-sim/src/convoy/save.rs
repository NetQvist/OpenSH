//! Save of the convoy table (`sim.convoy`): the constants, every formation (guide,
//! velocity, route progress, zig-zag, reaction, torpedo hits, members with their
//! stations, states and last orders) and the member index of every unit. Nothing is left
//! out: formations are made during play (groups entering), so the whole table is saved.

use glam::{DVec2, DVec3};

use super::{Convoy, ConvoyId, Member, MemberState, PathEnd, Reaction, UnitId};
use crate::time::Tick;

impl Default for Member {
    fn default() -> Self {
        Self {
            unit: UnitId(0),
            station: DVec2::ZERO,
            merchant: false,
            state: MemberState::OnStation,
            behind: None,
            last_course: None,
            last_speed: None,
            hunted: false,
        }
    }
}

impl Default for Convoy {
    fn default() -> Self {
        Self {
            id: ConvoyId(0),
            leader: UnitId(0),
            members: Vec::new(),
            route: Vec::new(),
            end: PathEnd::Hold,
            arrival_radius: 0.0,
            next: 0,
            finished: false,
            leg_speed: 0.0,
            guide: DVec3::ZERO,
            velocity: DVec3::ZERO,
            axis: 0.0,
            zigzag: None,
            started: Tick(0),
            under_way: 0.0,
            reaction: Reaction::Steady,
            hits: Vec::new(),
            date: 0,
            pace_limit: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    #[allow(unused_imports)]
    use super::*;
    use crate::save::round_trip;

    #[test]
    fn convoy_state_round_trips() {
        let mut a = ConvoyState::default();
        let member = |u: u32| Member {
            unit: UnitId(u),
            station: DVec2::new(100.5, -250.25),
            merchant: u == 1,
            state: MemberState::Straggling,
            behind: Some((Tick(5), 1_800.123_456_789)),
            last_course: Some(1.234_567_890_123),
            last_speed: None,
            hunted: true,
        };
        a.convoys.push(Convoy {
            id: ConvoyId(0),
            leader: UnitId(1),
            members: vec![member(1), member(2)],
            route: vec![crate::ai::Waypoint::new(DVec3::new(5.0, 0.0, 9.0), 4.0)],
            zigzag: Some(super::super::convoy_zigzag()),
            reaction: Reaction::EmergencyTurn {
                offset: 0.785,
                until: Tick(900),
            },
            hits: vec![Tick(3), Tick(7)],
            under_way: 432_000.5,
            ..Convoy::default()
        });
        a.member_of = vec![None, Some((0, 0)), Some((0, 1))];
        a.config.station_time = 99.5;
        let mut b = ConvoyState::default();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.convoys, a.convoys);
    }

    /// A member saved with the sonar flag older saves carry still loads.
    #[test]
    fn an_older_members_sonar_flag_is_ignored() {
        let text = r#"{"unit":4,"hunted":true,"sonar_on":true}"#;
        let value = opensh_save::parse_value(text).expect("parses");
        let m: Member = opensh_save::json::from_value(&value).expect("an older member loads");
        assert_eq!((m.unit, m.hunted), (UnitId(4), true));
    }
}
