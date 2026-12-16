//! What a boat has in plain sight: the ships its bridge or raised periscope shows, whether
//! or not the watch has reported them. The lock takes these as well as held contacts
//! (`documentation/game/periscope-and-tdc.md`, "Lock"): the player locks what the optic
//! draws, while the watch's sightings (`sensors`, capped by the data's periscope range)
//! stay what the map and the reports show.

use opensh_core::coords::horizon_distance;

use crate::sensors::periscope;
use crate::sensors::{BRIDGE_EYE_HEIGHT, ContactView, SURFACED_MAX_DEPTH};
use crate::state::{SimState, UnitId, UnitKind};

/// The observer's eye above the water: the bridge surfaced, else the highest raised
/// periscope head that clears the water; `None` when it sees nothing.
fn eye(state: &SimState, observer: UnitId) -> Option<f64> {
    let u = &state.units[observer.index()];
    if !u.alive || u.removed {
        return None;
    }
    match u.kind {
        UnitKind::Submarine if state.bodies[observer.index()].depth() <= SURFACED_MAX_DEPTH => {
            Some(BRIDGE_EYE_HEIGHT)
        }
        UnitKind::Submarine => periscope::eye(state, observer),
        _ => None,
    }
}

/// The visibility the picture has (m): the weather's where it varies, at night scaled as
/// the drawn fog (`factors::night_look`).
fn visibility(state: &SimState) -> impl Fn(glam::DVec3) -> f64 + '_ {
    let night = crate::sensors::factors::night_look(state).visibility_scale;
    let field = crate::weather::visibility_field(state);
    move |p| field(p) * night
}

/// True if `target` is a ship or a surfaced boat that can be a contact, alive and in
/// the patrol.
fn showable(state: &SimState, target: UnitId) -> bool {
    let u = &state.units[target.index()];
    if !u.alive || u.removed || !crate::sensors::is_contact(&state.class_of(target).params) {
        return false;
    }
    match u.kind {
        UnitKind::Ship => true,
        UnitKind::Submarine => state.bodies[target.index()].depth() <= SURFACED_MAX_DEPTH,
        _ => false,
    }
}

/// True if `target` stands above `observer`'s horizon (the drawn one, from the eye and the
/// target's highest point) and inside the visibility at both.
fn sees(
    state: &SimState,
    observer: UnitId,
    eye: f64,
    target: UnitId,
    vis: &impl Fn(glam::DVec3) -> f64,
) -> Option<ContactView> {
    if target == observer || !showable(state, target) {
        return None;
    }
    let from = state.bodies[observer.index()].position;
    let at = state.bodies[target.index()].position;
    let d = at - from;
    let range = d.x.hypot(d.z);
    let top = state.damage.hull(target).map_or(0.0, |h| h.height);
    let horizon = horizon_distance(eye) + horizon_distance(top);
    let limit = if state.realism.realistic_sensors {
        horizon.min(vis(from)).min(vis(at))
    } else {
        horizon
    };
    (range <= limit).then(|| ContactView {
        target,
        bearing: opensh_core::angle::bearing_of(d),
        range,
    })
}

/// True if `observer` has `target` in plain sight now.
pub fn in_plain_sight(state: &SimState, observer: UnitId, target: UnitId) -> bool {
    let Some(eye) = eye(state, observer) else {
        return false;
    };
    let vis = visibility(state);
    sees(state, observer, eye, target, &vis).is_some()
}

/// The units `observer` has in plain sight, in id order, with true bearing and range.
pub fn plain_sight(state: &SimState, observer: UnitId) -> Vec<ContactView> {
    let Some(eye) = eye(state, observer) else {
        return Vec::new();
    };
    let vis = visibility(state);
    state
        .live_ids()
        .filter_map(|t| sees(state, observer, eye, t, &vis))
        .collect()
}
