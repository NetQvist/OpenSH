//! The enemy noticing the boat's radar (`documentation/simulation/sensors-radar.md`,
//! "Enemy intercept").
//!
//! No AI unit carries a radar warning receiver in any set's data, so the rule is *our
//! choice*: a hostile warship or aircraft notices a boat radar that has radiated within
//! [`INTERCEPT_RANGE_FACTOR`] × its set's range (and inside the radar horizon between them)
//! for [`NOTICE_TIME`]; from then it knows roughly where the emitter is (bearing true, the
//! range off by up to ±[`RANGE_ERROR`]) until the data's decay for imprecise sensor contacts
//! (`Contacts.cfg`, 600 s in every set: the hold of a hydrophone bearing, the same kind of
//! fix) after it last heard it. Escorts
//! hunt that position like a hydrophone bearing (`asw::escort`), patrolling aircraft fly to
//! it (`air`). Checked once a simulated second; saved with the patrol (a save without the
//! table loads with no intercepts). The first listener to notice a boat that no listener
//! held raises [`SimEventKind::RadarIntercepted`] (*our choice*: the player is told, the
//! radio man's report).

use glam::DVec3;

use super::acoustic::{Fix, hostile};
use super::radar::{AERIAL_HEIGHT, radar_horizon};
use crate::event::{SimEvent, SimEventKind};
use crate::scratch::refill;
use crate::state::{ShipCategory, SimState, UnitId, UnitKind};
use crate::time::{DT, TICKS_PER_SECOND, Tick};

/// An emission is heard this many times farther than the set's own echo range (one way
/// against two). *Our choice.*
pub const INTERCEPT_RANGE_FACTOR: f64 = 1.5;
/// Seconds of emission in range before it is noticed. *Our choice.*
pub const NOTICE_TIME: f64 = 30.0;
/// Largest share by which the estimated range is off. *Our choice.*
pub const RANGE_ERROR: f64 = 0.3;
/// Height of a ship's listening aerial (m). *Guess.*
pub const SHIP_AERIAL: f64 = 10.0;

/// What one listener knows of one emitter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Intercept {
    /// The emitting boat.
    pub target: UnitId,
    /// Estimated position of the emitter when last heard.
    pub position: DVec3,
    /// First heard in the current run of hearings.
    pub since: Tick,
    /// Last heard.
    pub last: Tick,
    /// Heard long enough to act on.
    pub noticed: bool,
}

impl Default for Intercept {
    fn default() -> Self {
        Intercept {
            target: UnitId(0),
            position: DVec3::ZERO,
            since: Tick(0),
            last: Tick(0),
            noticed: false,
        }
    }
}

/// Every listener's intercepts (rows by unit).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InterceptState {
    rows: Vec<Vec<Intercept>>,
}

impl InterceptState {
    /// The intercepts of `listener`.
    pub fn of(&self, listener: UnitId) -> &[Intercept] {
        self.rows.get(listener.index()).map_or(&[], |r| &r[..])
    }

    /// The listener's fix on `target` from its radar, if noticed and fresh.
    pub fn fix(&self, listener: UnitId, target: UnitId) -> Option<Fix> {
        self.of(listener)
            .iter()
            .find(|i| i.target == target && i.noticed)
            .map(|i| Fix {
                position: i.position,
                velocity: DVec3::ZERO,
                at: i.last,
            })
    }

    /// Where `listener` should go: the freshest noticed intercept's position.
    pub fn heading_point(&self, listener: UnitId) -> Option<DVec3> {
        self.of(listener)
            .iter()
            .filter(|i| i.noticed)
            .max_by_key(|i| i.last.0)
            .map(|i| i.position)
    }
}

/// The intercepts' part of a patrol save (`crate::save`, `documentation/saves.md`).
mod save {
    use opensh_save::persist::join;
    use opensh_save::{DocSection, Persist, SaveError};

    use super::{Intercept, InterceptState};

    opensh_save::persist_struct!(Intercept {
        target,
        position,
        since,
        last,
        noticed,
    });

    impl Persist for InterceptState {
        fn save(&self, s: &mut DocSection, key: &str) {
            self.rows.save(s, &join(key, "rows"));
        }
        fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError> {
            let rows = join(key, "rows");
            // Saves from before the table have none: no intercepts.
            self.rows.clear();
            if s.get(&join(&rows, "n")).is_some() {
                self.rows.load(s, &rows)?;
            }
            Ok(())
        }
    }
}

/// Whether unit `i` listens for radar (our rule: live AI warships and aircraft).
fn listens(state: &SimState, i: usize) -> bool {
    let u = &state.units[i];
    u.alive
        && !u.player
        && match u.kind {
            UnitKind::Aircraft => true,
            UnitKind::Ship => state.class_of(UnitId(i as u32)).category() == ShipCategory::Warship,
            _ => false,
        }
}

/// Once a simulated second: every listener hears the emitting radars in range.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    // Off unless a mod's tuning asks (twoteam/behaviour_spec_two_team.md 2.13 (A)).
    if !state.tuning.enemy_radar_intercept {
        return;
    }
    let tick = state.tick;
    if !tick.0.is_multiple_of(u64::from(TICKS_PER_SECOND)) {
        return;
    }
    let n = state.units.len();
    if state.sensors.intercept.rows.len() < n {
        state.sensors.intercept.rows.resize(n, Vec::new());
    }
    let mut scratch = std::mem::take(&mut state.scratch.intercept);
    let InterceptScratch {
        emitters,
        heard,
        held,
        noticed,
    } = &mut scratch;
    // The boats some listener already held before this second (no new report for them).
    refill(
        held,
        state
            .sensors
            .intercept
            .rows
            .iter()
            .flatten()
            .filter(|k| k.noticed)
            .map(|k| k.target),
    );
    noticed.clear();
    // Kept like any imprecise contact (*data*: `Contacts.cfg`, our use).
    let hold = state.sensors.acoustic.config.hydrophone_decay;
    let radar = &state.sensors.radar;
    let emitting = radar
        .fitted()
        .filter(|id| radar.emitting(*id) && state.units[id.index()].alive)
        .filter_map(|id| {
            let set = radar.radar(id)?;
            let reach = set.max_range * radar.family.range_factor * INTERCEPT_RANGE_FACTOR;
            Some((id, state.bodies[id.index()].position, reach))
        });
    refill(emitters, emitting);
    for i in 0..n {
        let row_live = listens(state, i);
        let me = UnitId(i as u32);
        let from = state.bodies[i].position;
        let height = if state.units[i].kind == UnitKind::Aircraft {
            from.y.max(1.0)
        } else {
            SHIP_AERIAL
        };
        heard.clear();
        if row_live {
            for &(e, at, reach) in emitters.iter() {
                if !hostile(state.units[i].side, state.units[e.index()].side) {
                    continue;
                }
                let d = at - from;
                let range = d.x.hypot(d.z);
                if range <= reach.min(radar_horizon(AERIAL_HEIGHT, height)) {
                    // Bearing true, range off by a per-listener draw.
                    let k = 1.0
                        + RANGE_ERROR
                            * (2.0
                                * crate::rng::unit_random(
                                    state.seed,
                                    Tick(tick.0 / (60 * u64::from(TICKS_PER_SECOND))),
                                    me,
                                    crate::rng::Stream::Intercept.salt() ^ u64::from(e.0),
                                )
                                - 1.0);
                    heard.push((e, from + DVec3::new(d.x, 0.0, d.z) * k));
                }
            }
        }
        let row = &mut state.sensors.intercept.rows[i];
        for &(e, position) in heard.iter() {
            match row.iter_mut().find(|k| k.target == e) {
                Some(k) => {
                    if (tick.0.saturating_sub(k.last.0)) as f64 * DT > 2.0 {
                        k.since = tick;
                    }
                    k.last = tick;
                    k.position = position;
                    if !k.noticed && (tick.0 - k.since.0) as f64 * DT >= NOTICE_TIME {
                        k.noticed = true;
                        noticed.push((e, me));
                    }
                }
                None => row.push(Intercept {
                    target: e,
                    position,
                    since: tick,
                    last: tick,
                    noticed: NOTICE_TIME <= 0.0,
                }),
            }
        }
        if row_live {
            row.retain(|k| (tick.0.saturating_sub(k.last.0)) as f64 * DT <= hold);
        } else {
            // A listener out of play (sunk, removed) holds nothing; its room goes too (a
            // patrol keeps a row for every unit it ever streamed in).
            *row = Vec::new();
        }
    }
    for (n, &(boat, by)) in noticed.iter().enumerate() {
        let first = !held.contains(&boat) && !noticed[..n].iter().any(|(b, _)| *b == boat);
        if first {
            events.push(SimEvent {
                tick,
                kind: SimEventKind::RadarIntercepted { boat, by },
            });
        }
    }
    state.scratch.intercept = scratch;
}

/// The intercept's per-second buffers (`scratch`).
#[derive(Default)]
pub(crate) struct InterceptScratch {
    /// The emitting radars: unit, position and reach.
    emitters: Vec<(UnitId, DVec3, f64)>,
    /// What one listener hears: emitter and its estimated position.
    heard: Vec<(UnitId, DVec3)>,
    /// Boats some listener held noticed before this second.
    held: Vec<UnitId>,
    /// Intercepts noticed this second: boat and listener.
    noticed: Vec<(UnitId, UnitId)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_noticed_intercepts_give_a_fix() {
        let mut s = InterceptState::default();
        s.rows.push(vec![Intercept {
            target: UnitId(3),
            position: DVec3::new(100.0, 0.0, 0.0),
            since: Tick(0),
            last: Tick(10),
            noticed: false,
        }]);
        assert!(s.fix(UnitId(0), UnitId(3)).is_none());
        s.rows[0][0].noticed = true;
        assert_eq!(s.fix(UnitId(0), UnitId(3)).unwrap().at, Tick(10));
        assert_eq!(
            s.heading_point(UnitId(0)),
            Some(DVec3::new(100.0, 0.0, 0.0))
        );
    }

    #[test]
    fn intercepts_are_saved_and_old_saves_load_empty() {
        use opensh_save::{DocSection, Persist};
        let a = InterceptState {
            rows: vec![
                Vec::new(),
                vec![Intercept {
                    target: UnitId(0),
                    position: DVec3::new(1.5, 0.0, -2.25),
                    since: Tick(3),
                    last: Tick(40),
                    noticed: true,
                }],
            ],
        };
        let mut b = InterceptState::default();
        assert_eq!(crate::save::round_trip(&a, &mut b).unwrap(), None);
        let mut doc = DocSection::new("t");
        a.save(&mut doc, "intercept");
        assert!(doc.remove("intercept.rows.n").is_some());
        b.load(&doc, "intercept").unwrap();
        assert_eq!(b, InterceptState::default());
    }
}
