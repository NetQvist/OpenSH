//! Lifeboats and men in the water after a sinking (`documentation/simulation/hazards.md`,
//! "Hazards and aftermath"). The original shows them as atmosphere only: sinking ships put
//! out lifeboats and men in the water that drift for a while; nobody can pick them up
//! (the owner, 2026-12-13, `notes/observed/combat/hazards.md`). Only data sets with the lifeboat
//! models have them (`HazardConfig::survivors`: OAE and GWX).
//!
//! A ship that sank (not alive, not taken out of the scenario) puts out the lifeboats its
//! `.val` names (*data*, [`super::data`]: 2 to 10 by the ship's lifeboat group; a ship
//! without one launches none) and [`swimmers`] men by its length (*guess*) beside its
//! hull. A lifeboat drifts away from the wreck at its raft's mover speed for the mover's
//! track time (*data*: OAE and GWX 325 m in 2 h; GWX's second raft 540 m), then is gone;
//! a man in the water floats where he is for [`SWIMMER_LIFE`] (*guess*).

use glam::DVec3;

use crate::event::{SimEvent, SimEventKind};
use crate::state::{SimState, UnitId, UnitKind};
use crate::time::{DT, TICKS_PER_SECOND, Tick};

/// A lifeboat stays this long after the sinking when its raft has no mover track (s).
/// *Guess*; the data's rafts run 7200 s.
pub const LIFEBOAT_LIFE: f64 = 7200.0;
/// A man in the water stays this long (s). *Guess* (the data's men have no track).
pub const SWIMMER_LIFE: f64 = 1200.0;
/// Lifeboat models: two rafts and the rowing boat (variants 0 to 2); men in the water have
/// two (variants 0 and 1).
pub const LIFEBOAT_MODELS: u8 = 3;
/// Survivors kept at most (the oldest go first).
pub const MAX_SURVIVORS: usize = 96;

/// Men in the water of a ship of `length` metres: one per 20 m, 2 to 8. *Guess.*
pub fn swimmers(length: f64) -> u32 {
    (length / 20.0).round().clamp(2.0, 8.0) as u32
}

/// A lifeboat or a man in the water.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SurvivorKind {
    /// A lifeboat with its crew.
    #[default]
    Lifeboat,
    /// A man in the water.
    Swimmer,
}

/// One survivor object.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Survivor {
    /// What.
    pub kind: SurvivorKind,
    /// The ship it came from.
    pub ship: UnitId,
    /// Where (mission frame, sea level).
    pub position: DVec3,
    /// Compass heading (radians).
    pub heading: f64,
    /// Its drift (m/s, horizontal; a lifeboat's raft mover, a man none).
    pub push: DVec3,
    /// Put out.
    pub since: Tick,
    /// Which model (a lifeboat 0 to 2, a man 0 or 1).
    pub variant: u8,
    /// Its number among its ship's survivors (with `ship`, a stable key).
    pub index: u8,
}

impl Default for Survivor {
    fn default() -> Self {
        Self {
            kind: SurvivorKind::Lifeboat,
            ship: UnitId(0),
            position: DVec3::ZERO,
            heading: 0.0,
            push: DVec3::ZERO,
            since: Tick(0),
            variant: 0,
            index: 0,
        }
    }
}

impl Survivor {
    /// The renderer's view.
    pub fn view(&self) -> super::SurvivorView {
        super::SurvivorView {
            kind: self.kind,
            position: self.position,
            heading: self.heading,
            variant: self.variant,
            key: (u64::from(self.ship.0) << 8) | u64::from(self.index),
        }
    }

    fn life(&self, config: &super::HazardConfig) -> f64 {
        match self.kind {
            SurvivorKind::Lifeboat => {
                let t = config.raft_drift[usize::from(self.variant % LIFEBOAT_MODELS)].time;
                if t > 0.0 { t } else { LIFEBOAT_LIFE }
            }
            SurvivorKind::Swimmer => SWIMMER_LIFE,
        }
    }
}

/// Puts out the survivors of ships that sank, moves the survivors, removes the old ones.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.hazards.config.survivors {
        let sunk: Vec<UnitId> = state
            .ids()
            .filter(|&id| {
                let u = &state.units[id.index()];
                u.kind == UnitKind::Ship
                    && !u.alive
                    && !u.removed
                    && state.hazards.launched.binary_search(&id.0).is_err()
            })
            .collect();
        for id in sunk {
            launch(state, id, events);
        }
    }
    if state.hazards.survivors.is_empty() {
        return;
    }
    let now = state.tick;
    let h = &mut state.hazards;
    let config = &h.config;
    h.survivors.retain(|s| {
        let t = now.0.saturating_sub(s.since.0) as f64 / f64::from(TICKS_PER_SECOND);
        t <= s.life(config)
    });
    for s in &mut h.survivors {
        s.position += s.push * DT;
    }
}

/// Puts out the survivors of sunk ship `id` beside its hull.
fn launch(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let h = &mut state.hazards;
    if let Err(at) = h.launched.binary_search(&id.0) {
        h.launched.insert(at, id.0);
    }
    let (length, beam) = state.class_of(id).length_beam();
    let body = state.bodies[id.index()];
    let mut centre = body.position;
    centre.y = 0.0;
    let fwd = body.forward();
    let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
    let boats = state.hazards.config.lifeboats_of(&state.class_of(id).model);
    let men = swimmers(length);
    let drift = state.hazards.config.raft_drift;
    let seed = state.seed;
    let tick = state.tick;
    let r =
        |salt: u64| crate::rng::unit_random(seed ^ crate::rng::seed_key::SURVIVORS, tick, id, salt);
    let mut k = 0u64;
    let mut index = 0u8;
    for (kind, n) in [
        (SurvivorKind::Lifeboat, boats),
        (SurvivorKind::Swimmer, men),
    ] {
        for i in 0..n {
            k += 4;
            // Alternate sides, spread along the hull, a few metres off it.
            let side = if (i + u32::from(kind == SurvivorKind::Swimmer)) % 2 == 0 {
                1.0
            } else {
                -1.0
            };
            let along = (r(k) - 0.5) * length.max(10.0) * 0.8;
            let off = beam / 2.0 + 5.0 + 15.0 * r(k + 1);
            let position = centre + fwd * along + right * (side * off);
            let away = (right * side + fwd * (r(k + 2) - 0.5) * 0.6).normalize_or_zero();
            let models = match kind {
                SurvivorKind::Lifeboat => LIFEBOAT_MODELS,
                SurvivorKind::Swimmer => 2,
            };
            let variant = ((r(k + 3) * f64::from(models)) as u8).min(models - 1);
            let push = match kind {
                SurvivorKind::Lifeboat => away * drift[usize::from(variant)].speed(),
                SurvivorKind::Swimmer => DVec3::ZERO,
            };
            state.hazards.survivors.push(Survivor {
                kind,
                ship: id,
                position,
                heading: away.x.atan2(-away.z),
                push,
                since: tick,
                variant,
                index,
            });
            index = index.wrapping_add(1);
        }
    }
    let excess = state.hazards.survivors.len().saturating_sub(MAX_SURVIVORS);
    state.hazards.survivors.drain(..excess);
    let seen = state.player().is_some_and(|p| state.sensors.holds(p, id));
    events.push(SimEvent {
        tick,
        kind: SimEventKind::SurvivorsLaunched {
            ship: id,
            position: centre,
            lifeboats: boats,
            swimmers: men,
            seen,
        },
    });
}
