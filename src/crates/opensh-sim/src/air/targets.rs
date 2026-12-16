//! What an aircraft may attack: prey, stores against it, preferences, echo and radar range.

use super::*;

/// Damage to an aircraft from a shell (`guns`; `effect` on the `AmmoDamageInfo` scale).
pub(crate) fn hit(
    state: &mut SimState,
    id: UnitId,
    effect: f64,
    by: Option<UnitId>,
    events: &mut Vec<SimEvent>,
) {
    let tick = state.tick;
    let alive = state.units[id.index()].alive;
    let Some(r) = state.air.rows.get_mut(id.index()).filter(|r| r.aircraft) else {
        return;
    };
    if !alive || effect <= 0.0 {
        return;
    }
    r.damage += effect;
    let health = (1.0 - r.damage / r.hit_points).clamp(0.0, 1.0);
    events.push(SimEvent {
        tick,
        kind: SimEventKind::AircraftDamaged { unit: id, health },
    });
    if health <= 0.0 {
        r.mode = AirMode::Down;
        state.units[id.index()].alive = false;
        events.push(SimEvent {
            tick,
            kind: SimEventKind::AircraftDestroyed { unit: id, by },
        });
    } else if health <= 1.0 - ABORT_DAMAGE && r.mode == AirMode::Attack {
        r.mode = AirMode::Return;
    }
}

/// Keel depth of a submarine unit (m), its periscope keel depth and whether it snorkels.
pub(super) fn boat_depth(state: &SimState, id: UnitId) -> Option<(f64, f64, bool)> {
    let ClassParams::Submarine(p) = &state.class_of(id).params else {
        return None;
    };
    let body = &state.bodies[id.index()];
    Some((
        p.keel_depth(body),
        p.depths.periscope + 0.5,
        state.physics.snorkelling(id),
    ))
}

/// Whether an aircraft may attack `target` now: a live submarine surfaced or at periscope
/// depth, or (with `last_shallow`, the last tick it was) dived less than [`DIVED_WINDOW`]
/// ago.
pub(super) fn attackable(state: &SimState, target: UnitId, last_shallow: Option<Tick>) -> bool {
    let info = &state.units[target.index()];
    if !info.alive || info.kind != UnitKind::Submarine {
        return false;
    }
    let Some((keel, periscope, _)) = boat_depth(state, target) else {
        return false;
    };
    keel <= periscope
        || last_shallow
            .is_some_and(|t| state.tick.0.saturating_sub(t.0) as f64 * DT <= DIVED_WINDOW)
}

pub(super) fn prey_of(state: &SimState, t: UnitId) -> Option<Prey> {
    match state.units[t.index()].kind {
        UnitKind::Submarine => Some(Prey::Boat),
        UnitKind::Ship => Some(Prey::Ship),
        UnitKind::Aircraft => Some(Prey::Aircraft),
        UnitKind::Torpedo => None,
    }
}

/// Whether the unit's guns can fire: a mount with a shell link and rounds left.
pub(super) fn has_guns(state: &SimState, id: UnitId) -> bool {
    state
        .guns
        .mounts(id)
        .iter()
        .any(|m| m.gun.fires() && m.ammo.iter().any(|&n| n > 0))
}

/// Whether the aircraft can attack prey of this kind with what it carries: a submarine
/// with any store, a ship with a bomb (a contact-fused store; depth charges only go
/// deep), an aircraft only as a fighter with its guns (*our choice*: the data gives the
/// roles, `UnitType`, not the rules of engagement; bombers' gunners only defend, `guns`).
pub(super) fn can_attack(stores: &[StoreParams], role: AirRole, guns: bool, prey: Prey) -> bool {
    match prey {
        Prey::Boat => !stores.is_empty(),
        Prey::Ship => stores.iter().any(against_ships),
        Prey::Aircraft => role == AirRole::Fighter && guns,
    }
}

/// Whether a store can hurt a ship: a bomb (contact-fused) or a torpedo that runs
/// straight (a homing one hunts boats: the data's acoustic torpedoes, *historical*: the
/// aircraft's homing torpedoes were for submarines).
pub(super) fn against_ships(s: &StoreParams) -> bool {
    s.contact_fuse || s.torpedo.is_some_and(|t| !t.homing)
}

/// Stores usable against prey of this kind.
pub(super) fn usable_stores(stores: &[StoreParams], prey: Prey) -> usize {
    match prey {
        Prey::Boat => stores.len(),
        Prey::Ship => stores.iter().filter(|s| against_ships(s)).count(),
        Prey::Aircraft => 0,
    }
}

/// The store an aircraft drops next on prey of this kind: on a ship the last bomb or
/// straight torpedo, on a boat the last store.
pub(super) fn next_store(stores: &[StoreParams], prey: Prey) -> Option<usize> {
    match prey {
        Prey::Ship => stores.iter().rposition(against_ships),
        Prey::Boat => stores.len().checked_sub(1),
        Prey::Aircraft => None,
    }
}

/// Whether the aircraft's next drop on its target is a straight-running torpedo (flown
/// low and released at range, [`torpedo`]).
pub(super) fn torpedo_next(state: &SimState, id: UnitId) -> bool {
    let r = &state.air.rows[id.index()];
    r.target
        .and_then(|t| prey_of(state, t))
        .and_then(|prey| next_store(&r.stores, prey))
        .and_then(|k| r.stores[k].torpedo)
        .is_some_and(|t| !t.homing)
}

/// Order of preference of the prey by the aircraft's role (lower first; *our choice*
/// after the roles the data names): fighters hostile aircraft (bombers and patrol aircraft
/// before fighters), then ships, then boats; bombers ships, then boats; patrol aircraft
/// boats, then ships.
pub(super) fn preference(role: AirRole, prey: Prey, prey_role: Option<AirRole>) -> u8 {
    match (role, prey) {
        (AirRole::Fighter, Prey::Aircraft) => u8::from(prey_role == Some(AirRole::Fighter)),
        (AirRole::Fighter, Prey::Ship) => 2,
        (AirRole::Fighter, Prey::Boat) => 3,
        (AirRole::Bomber, Prey::Ship) => 0,
        (AirRole::Bomber, Prey::Boat) => 1,
        (AirRole::Patrol, Prey::Boat) => 0,
        (AirRole::Patrol, Prey::Ship) => 1,
        (_, Prey::Aircraft) => 9,
    }
}

/// The role of an aircraft unit, `None` for other units.
pub(super) fn role_of(state: &SimState, id: UnitId) -> Option<AirRole> {
    match &state.class_of(id).params {
        ClassParams::Aircraft(p) => Some(p.role()),
        _ => None,
    }
}

/// Whether `target` is still worth attacking as `prey`: a boat by [`attackable`], a ship
/// afloat, an aircraft flying (not landed, not going down).
pub(super) fn prey_alive(
    state: &SimState,
    target: UnitId,
    prey: Prey,
    last_shallow: Option<Tick>,
) -> bool {
    let info = &state.units[target.index()];
    if !info.alive || info.removed {
        return false;
    }
    match prey {
        Prey::Boat => attackable(state, target, last_shallow),
        Prey::Ship => true,
        Prey::Aircraft => state.air.rows.get(target.index()).is_some_and(|r| {
            r.aircraft && matches!(r.mode, AirMode::Patrol | AirMode::Attack | AirMode::Return)
        }),
    }
}

/// Echo area of a boat or ship for the radar (m²), `None` if it shows nothing above the
/// water.
pub(super) fn echo_area(state: &SimState, id: UnitId) -> Option<f64> {
    if state.units[id.index()].kind == UnitKind::Ship {
        let (l, _) = state.class_of(id).length_beam();
        return Some(l * SHIP_ECHO_HEIGHT);
    }
    let body = &state.bodies[id.index()];
    let (keel, periscope, snorkel) = boat_depth(state, id)?;
    if SubmarineParams::surfaced(body) {
        let (l, _) = state.class_of(id).length_beam();
        Some(l * BOAT_HEIGHT)
    } else if snorkel {
        Some(SNORKEL_ECHO)
    } else if keel <= periscope && crate::sensors::periscope::head_exposed(state, id) {
        Some(PERISCOPE_ECHO)
    } else {
        None
    }
}

/// Radar range against an echo of `area` m² (m; 0 = not seen).
pub fn radar_range(set: &RadarSet, area: f64) -> f64 {
    let min = set.min_surface.max(0.01);
    if area < min {
        return 0.0;
    }
    set.max_range * (area / (RADAR_FULL_ECHO * min)).powf(0.25).min(1.0)
}
