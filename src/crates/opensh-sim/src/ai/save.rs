//! Save of the AI table (`[sim ai]`): per unit the helmsman (route with its waypoints and
//! zig-zag, the waypoint steered for, progress, the last orders given, the suspension
//! flag), the tick it was alerted and the threat it knows. Nothing is left out: routes
//! are replaced by scripts during play, so they are saved whole.

use opensh_save::persist::{join, load_option_with, parse_key, save_option};
use opensh_save::{DocSection, Persist, SaveError, persist_enum, persist_struct};

use super::boats::{BoatMode, Row as BoatRow};
use super::{AiState, Helmsman, Jump, PathEnd, Route, Waypoint, ZigLeg, ZigZag};

persist_struct!(Jump { to, probability });
persist_enum!(PathEnd { Hold, Stop, Loop });
persist_struct!(Waypoint {
    position,
    speed,
    jump
});
persist_struct!(ZigLeg { offset, seconds });
persist_struct!(ZigZag { legs });
persist_struct!(Route {
    waypoints,
    initial_speed,
    end,
    arrival_radius,
    zigzag,
    depth
});
persist_enum!(BoatMode {
    Patrol,
    Evade,
    Shadow,
    Attack
});
persist_struct!(BoatRow {
    mode,
    threat_at,
    threat,
    target,
    seen_at,
    reported
});
persist_struct!(Helmsman {
    route,
    next,
    finished,
    leg_speed,
    reached,
    started,
    hold_course,
    last_course,
    last_speed,
    depth_ordered,
    suspended
} [skip: dodging]);

impl Persist for AiState {
    fn save(&self, s: &mut DocSection, key: &str) {
        let rows = join(key, "rows");
        s.set(&join(&rows, "n"), self.rows.len());
        for (i, row) in self.rows.iter().enumerate() {
            save_option(s, &join(&rows, &i.to_string()), row);
        }
        self.alerted.save(s, &join(key, "alerted"));
        self.threat.save(s, &join(key, "threat"));
        self.boats.rows.save(s, &join(key, "boats"));
    }

    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
        let rows = join(key, "rows");
        let n: usize = parse_key(s, &join(&rows, "n"))?;
        self.rows.resize_with(n, || None);
        self.rows.truncate(n);
        for (i, row) in self.rows.iter_mut().enumerate() {
            load_option_with(s, &join(&rows, &i.to_string()), row, || {
                Helmsman::new(Route::new(Vec::new(), 0.0))
            })?;
        }
        self.alerted.load(s, &join(key, "alerted"))?;
        self.threat.load(s, &join(key, "threat"))?;
        // Saves before the AI boats' tactics have none.
        let boats = join(key, "boats");
        if s.get(&join(&boats, "n")).is_some() {
            self.boats.rows.load(s, &boats)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::round_trip;
    use crate::state::UnitId;
    use crate::time::Tick;
    use glam::DVec3;

    #[test]
    fn ai_state_round_trips() {
        let mut a = AiState::default();
        for _ in 0..3 {
            a.rows.push(None);
            a.alerted.push(None);
            a.threat.push(None);
        }
        let mut route = Route::new(
            vec![
                Waypoint::new(DVec3::new(1.5, 0.0, -2.25), 4.1),
                Waypoint {
                    position: DVec3::new(100.0, 0.0, 30.0),
                    speed: None,
                    jump: Some(Jump {
                        to: 0,
                        probability: 40,
                    }),
                },
            ],
            3.3,
        );
        route.zigzag = Some(ZigZag::standard());
        route.depth = Some(12.5);
        route.end = PathEnd::Loop;
        a.set_route(UnitId(1), route);
        if let Some(h) = a.rows[1].as_mut() {
            h.next = 1;
            h.reached = 4;
            h.started = Some(Tick(99));
            h.last_course = Some(0.123_456_789_012_345);
            h.suspended = true;
        }
        a.alert(UnitId(2), Tick(77));
        a.boats.rows = vec![
            super::super::boats::Row::default(),
            super::super::boats::Row {
                mode: BoatMode::Shadow,
                threat_at: Some(Tick(5)),
                threat: Some(DVec3::new(4.0, 0.0, -9.0)),
                target: Some(2),
                seen_at: Some(Tick(70)),
                reported: Some(Tick(60)),
            },
        ];
        a.threat[2] = Some(DVec3::new(1.0, 2.0, 3.0));
        let mut b = AiState::default();
        for _ in 0..3 {
            b.rows.push(None);
            b.alerted.push(None);
            b.threat.push(None);
        }
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.helmsman(UnitId(1)), a.helmsman(UnitId(1)));
        assert_eq!(b.boats, a.boats);
        assert_eq!(b.boats.mode(UnitId(1)), BoatMode::Shadow);
    }
}
