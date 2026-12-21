//! Patrol-save of the hydrophone and sonar tables (`crate::save`).
//!
//! Saved: whether each sonar is pinging and each boat running silent, the hydrophone and
//! sonar tracks, each sonar's tracks of the decoys and the echo it follows (a save without
//! them loads with none), the water disturbances, the last ping and ping-report ticks, the sound reports, the
//! manual pings and what the player's hydrophone hears this tick (`heard`; a save without
//! it loads as nothing heard).
//!
//! Left out: the constants (`config`: from the data), the sets (`hydrophones`,
//! `sonars`: made at spawn and fitted again by the scenario's equipping) and their sweeping
//! beams (`beams`: a boat set up from a save starts them at the first sector,
//! answers_round5_detect AI 2.5 (A)).

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::super::*;
    #[allow(unused_imports)]
    use super::*;
    use crate::save::round_trip;

    #[test]
    fn acoustic_state_round_trips() {
        let mut a = AcousticState::default();
        a.sonar_active = vec![false, true];
        a.silent = vec![true, false];
        let t = Track {
            held: true,
            last_seen: Tick(3),
            last_position: DVec3::new(1.0, 2.0, 3.0),
            ..Track::default()
        };
        a.hydro = vec![vec![t], Vec::new()].into();
        a.sonar = vec![Vec::new(), vec![Track::default(), t]].into();
        a.disturbances = vec![(DVec3::new(5.0, -30.0, 9.0), Tick(100))];
        a.last_pinged = vec![None, Some(Tick(42))];
        a.last_ping = vec![Some(Tick(40)), None];
        a.reports
            .insert((1, 0), (SpeedClass::Fast, true, RangeClass::Long, Tick(8)));
        a.reports.insert(
            (0, 1),
            (SpeedClass::Slow, false, RangeClass::Short, Tick(9)),
        );
        a.pings.insert((0, 1), 3);
        *a.decoy_echoes.track_mut(1, 4, 0) = t;
        a.decoy_echoes
            .choose(1, 0, DVec3::ZERO, Some(DVec3::new(900.0, 0.0, 0.0)), 100.0);
        assert_eq!(a.decoy_echoes.followed(UnitId(1), UnitId(0)), Some(4));
        a.heard = vec![HydrophoneSignal {
            target: UnitId(2),
            bearing: 1.5,
            range: 4000.0,
            reach: 6000.0,
        }];
        let mut b = AcousticState::default();
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
    }
}
