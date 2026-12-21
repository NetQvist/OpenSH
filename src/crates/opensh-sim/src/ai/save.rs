//! Save of the AI table (`sim.ai`): per unit the helmsman (route with its waypoints and
//! zig-zag, the waypoint steered for, progress, the last orders given, the suspension
//! flag), the tick it was alerted and the threat it knows, and the torpedo dodges under
//! way. Nothing is left out: routes are replaced by scripts during play, so they are saved
//! whole.

use opensh_save::Value;
use opensh_save::json::load_option_into;
use serde::{Deserialize, Serialize};

use super::boats::Row as BoatRow;
use super::{AiState, Helmsman, Route};

/// The AI table as saved: a saved helmsman loads into the rebuilt one in place (its
/// dodging state is worked out again).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedAi {
    rows: Vec<Value>,
    alerted: Vec<Option<crate::time::Tick>>,
    threat: Vec<Option<glam::DVec3>>,
    boats: Vec<BoatRow>,
    manual: Vec<Option<super::manual::Manual>>,
    dodges: Vec<super::Dodge>,
}

impl opensh_save::Mirror for AiState {
    type Saved = SavedAi;

    fn to_saved(&self) -> SavedAi {
        SavedAi {
            rows: self.rows.iter().map(opensh_save::to_value).collect(),
            alerted: self.alerted.clone(),
            threat: self.threat.clone(),
            boats: self.boats.rows.clone(),
            manual: self.manual.clone(),
            dodges: self.dodges.clone(),
        }
    }

    fn load_saved(&mut self, saved: SavedAi) -> Result<(), String> {
        let n = saved.rows.len();
        self.rows.resize_with(n, || None);
        self.rows.truncate(n);
        for (i, (row, v)) in self.rows.iter_mut().zip(&saved.rows).enumerate() {
            load_option_into(row, v, || Helmsman::new(Route::new(Vec::new(), 0.0)))
                .map_err(|e| e.at_index(i).at_key("rows").to_string())?;
        }
        self.alerted = saved.alerted;
        self.threat = saved.threat;
        self.boats.rows = saved.boats;
        self.manual = saved.manual;
        self.manual.resize(self.rows.len(), None);
        self.dodges = saved.dodges;
        Ok(())
    }

    fn blank() -> AiState {
        AiState::default()
    }
}

opensh_save::mirror_serde!(AiState);

#[cfg(test)]
mod tests {
    use super::super::boats::BoatMode;
    use super::super::*;
    #[allow(unused_imports)]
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
            a.manual.push(None);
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
        a.set_manual(
            UnitId(0),
            Some(super::super::manual::Manual {
                course: 1.5,
                speed: 6.0,
                depth: Some(40.0),
            }),
        );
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
            b.manual.push(None);
        }
        assert_eq!(round_trip(&a, &mut b).unwrap(), None);
        assert_eq!(b.helmsman(UnitId(1)), a.helmsman(UnitId(1)));
        assert_eq!(b.boats, a.boats);
        assert_eq!(b.manual(UnitId(0)), a.manual(UnitId(0)));
        assert!(b.manual(UnitId(0)).is_some());
        assert_eq!(b.boats.mode(UnitId(1)), BoatMode::Shadow);
    }
}
