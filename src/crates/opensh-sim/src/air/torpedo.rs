//! Aircraft torpedoes that run in the water, kept for saved games only. No new run starts:
//! the release lets go only stores that behave as bombs and a dropped torpedo has no rule
//! that makes it run (twoteam/behaviour_spec_two_team.md 11.5 (A?, as read), round 4):
//! GWX's `AirTorpedo` is a bomb-type store ([`super::AirLibrary::torpedo_store`]) and its
//! racks are gun mounts (`guns::data::GunLibrary::mounts`); stock and OAE aircraft carry no
//! aerial torpedoes. A saved homing one hunts only with the `pack_air_homing_torpedoes`
//! option on. A run loaded from a save goes on as before: at [`AIR_TORPEDO_DEPTH`]
//! and [`AIR_TORPEDO_SPEED`] on its heading for its range; the first ship or surfaced boat
//! whose hull it meets takes a contact explosion of its damage record's effect (rolled
//! between `MinEF` and `MaxEF`, on the damage model's scale, `damage::EffectScale`). Model:
//! `documentation/simulation/aircraft.md`.

use glam::DVec3;
use opensh_core::angle::heading_vector;

use super::FallingStore;
use super::data::{AIR_TORPEDO_DEPTH, AIR_TORPEDO_SPEED, AirTorpedo};
use crate::event::{SimEvent, SimEventKind};
use crate::guns::data::AmmoDamage;
use crate::rng::{Stream, unit_random};
use crate::state::{SimState, UnitId, UnitKind};
use crate::time::DT;

/// Salt offset of the effect roll within the bomb run's stream.
const EFFECT_SALT: u64 = 0x7000;

/// A straight-running aircraft torpedo in the water.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TorpedoRun {
    /// The aircraft that dropped it.
    pub aircraft: UnitId,
    /// The unit it was aimed at.
    pub target: Option<UnitId>,
    /// Where it is (mission frame, `y` its running depth below the sea).
    pub position: DVec3,
    /// Its course (radians, compass).
    pub heading: f64,
    /// Distance it still runs (m).
    pub left: f64,
    /// Its damage record.
    pub damage: AmmoDamage,
}

/// A torpedo store reaches the water at `point`: a straight one starts its run, a homing
/// one its hunt for the boat it was dropped on ([`super::homing::launch`]) only with the
/// `pack_air_homing_torpedoes` option on (otherwise it is lost).
pub(super) fn enter(
    state: &mut SimState,
    store: &FallingStore,
    torpedo: AirTorpedo,
    point: DVec3,
    events: &mut Vec<SimEvent>,
) {
    let charge = effect_charge(state, store.aircraft, &torpedo.damage, 0);
    if torpedo.homing {
        let allowed = state
            .fidelity
            .on(crate::fidelity::Switch::PackAirHomingTorpedoes);
        if let Some(t) = store
            .target
            .filter(|t| allowed && state.units[t.index()].kind == UnitKind::Submarine)
        {
            let search = torpedo.range / super::homing::HOMING_SPEED;
            super::homing::launch(
                state,
                store.aircraft,
                t,
                point,
                search,
                Some(charge),
                events,
            );
        }
        return;
    }
    state.air.torpedoes.push(TorpedoRun {
        aircraft: store.aircraft,
        target: store.target,
        position: DVec3::new(point.x, -AIR_TORPEDO_DEPTH, point.z),
        heading: store.aim,
        left: torpedo.range,
        damage: torpedo.damage,
    });
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::AirTorpedoDropped {
            aircraft: store.aircraft,
            target: store.target,
        },
    });
}

/// A torpedo's charge on the damage model's scale: its record's effect rolled between
/// `MinEF` and `MaxEF`.
fn effect_charge(state: &SimState, aircraft: UnitId, damage: &AmmoDamage, salt: u64) -> f64 {
    let u = unit_random(
        state.seed,
        state.tick,
        aircraft,
        Stream::BombRun.salt() + EFFECT_SALT + salt,
    );
    let effect = damage.min_effect + u * (damage.max_effect - damage.min_effect).max(0.0);
    state.damage.scale.charge(effect)
}

/// Runs the straight torpedoes one tick: on along their course; the first hull met takes
/// the explosion ([`TorpedoRun`]); spent ones sink.
pub(super) fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.air.torpedoes.is_empty() {
        return;
    }
    let mut runs = std::mem::take(&mut state.air.torpedoes);
    let mut hits = Vec::new();
    runs.retain_mut(|run| {
        let step = AIR_TORPEDO_SPEED * DT;
        run.position += heading_vector(run.heading) * step;
        run.left -= step;
        let surface = DVec3::new(run.position.x, 0.0, run.position.z);
        if let Some(target) = super::struck_hull(state, surface) {
            hits.push((*run, target));
            return false;
        }
        run.left > 0.0
    });
    state.air.torpedoes = runs;
    for (k, (run, target)) in hits.into_iter().enumerate() {
        let strength = effect_charge(state, run.aircraft, &run.damage, 1 + k as u64);
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::AirTorpedoHit {
                aircraft: run.aircraft,
                target,
                position: run.position,
            },
        });
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::Explosion {
                position: run.position,
                strength,
            },
        });
    }
}
