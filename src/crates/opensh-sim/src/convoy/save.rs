//! Save of the convoy table (`[sim convoy]`): the constants, every formation (guide,
//! velocity, route progress, zig-zag, reaction, torpedo hits, members with their
//! stations, states and last orders) and the member index of every unit. Nothing is left
//! out: formations are made during play (groups entering), so the whole table is saved.

use opensh_save::persist::join;
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_newtype, persist_struct};

use glam::{DVec2, DVec3};

use super::{
    Convoy, ConvoyConfig, ConvoyId, ConvoyState, Member, MemberState, PathEnd, Reaction, UnitId,
};
use crate::time::Tick;

persist_newtype!(ConvoyId);
persist_enum!(MemberState {
    OnStation,
    Straggling,
    Scattered,
    Lost
});
persist_struct!(ConvoyConfig {
    station_time,
    max_correction,
    rejoin_distance,
    speed_margin,
    wheel_extra,
    zigzag_speed,
    straggle_distance,
    straggle_time,
    emergency_turn,
    emergency_time,
    escort_min_speed,
    escort_extra,
    weave_leg,
    weave_distance,
    scatter_losses,
    loss_window,
    raider_range,
    catch_up
});
persist_struct!(Member {
    unit,
    station,
    merchant,
    state,
    behind,
    last_course,
    last_speed,
    hunted,
    sonar_on
});
persist_struct!(Convoy {
    id,
    leader,
    members,
    route,
    end,
    arrival_radius,
    next,
    finished,
    leg_speed,
    guide,
    velocity,
    axis,
    zigzag,
    started,
    under_way [if_saved],
    reaction,
    hits,
    date,
    pace_limit
});

impl Persist for Reaction {
    fn save(&self, s: &mut DocSection, key: &str) {
        match self {
            Reaction::Steady => {
                s.set(key, "steady");
            }
            Reaction::Scattered => {
                s.set(key, "scattered");
            }
            Reaction::EmergencyTurn { offset, until } => {
                s.set(key, "emergency_turn");
                offset.save(s, &join(key, "offset"));
                until.save(s, &join(key, "until"));
            }
        }
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let v = opensh_save::persist::raw(s, key)?;
        *self = match v {
            "steady" => Reaction::Steady,
            "scattered" => Reaction::Scattered,
            "emergency_turn" => {
                let mut offset = 0.0_f64;
                let mut until = Tick(0);
                offset.load(s, &join(key, "offset"))?;
                until.load(s, &join(key, "until"))?;
                Reaction::EmergencyTurn { offset, until }
            }
            _ => return Err(s.bad(key, v)),
        };
        Ok(())
    }
}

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
            sonar_on: false,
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

impl Persist for ConvoyState {
    fn save(&self, s: &mut DocSection, key: &str) {
        self.config.save(s, &join(key, "config"));
        self.convoys.save(s, &join(key, "convoys"));
        self.member_of.save(s, &join(key, "member_of"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        self.config.load(s, &join(key, "config"))?;
        self.convoys.load(s, &join(key, "convoys"))?;
        self.member_of.load(s, &join(key, "member_of"))
    }
}

#[cfg(test)]
mod tests {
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
            sonar_on: false,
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
}
