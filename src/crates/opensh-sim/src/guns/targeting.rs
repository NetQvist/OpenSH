//! Whether a station can fire (manned, sea, surfaced) and the choice of target (part of
//! [`super`]).

use super::*;

/// Whether a station's crew is at the gun: crew efficiency above 0 with a crew model that
/// has the compartment, else the manned flag (player) or always (AI units).
pub(super) fn manned(state: &SimState, id: UnitId, station: GunStation) -> bool {
    let row = &state.guns.rows[id.index()];
    match state.crew.get(id) {
        Some(c) if c.layout.has(station.compartment()) => {
            crate::crew::efficiency(state, id, station.system()) > 0.0
        }
        _ if row.player || state.units[id.index()].player => row.manned[station.index()],
        _ => true,
    }
}

/// The sea state for gunnery (the modelled sea's, else the sensors' environment).
pub(super) fn sea_state(state: &SimState) -> f64 {
    state
        .sea
        .douglas_sea_state()
        .unwrap_or(state.sensors.environment.sea_state)
}

/// Whether a station can fire now: alive, a boat surfaced, manned, no dive waiting. The
/// sea limit applies when the guns are manned ([`guns_too_rough`]): a crew at the guns
/// stays and fires (the owner, 2026-12-12, from play: crews are not washed off).
pub(super) fn usable(state: &SimState, id: UnitId, station: GunStation) -> bool {
    let info = &state.units[id.index()];
    if !info.alive {
        return false;
    }
    let row = &state.guns.rows[id.index()];
    if row.clearing.is_some() {
        return false;
    }
    match info.kind {
        UnitKind::Submarine => {
            SubmarineParams::surfaced(&state.bodies[id.index()]) && manned(state, id, station)
        }
        UnitKind::Ship => manned(state, id, station),
        UnitKind::Aircraft => true,
        UnitKind::Torpedo => false,
    }
}

/// How far an AI unit's surface guns reach a boat (m): `Sim.cfg [AI Cannons] Max fire
/// range`, the AI's open-fire distance, whatever the guns' own rated range (the owner,
/// 2026-12-13, `notes/observed/combat/flak.md`); `None` without a surface gun that fires
/// (`ai::alarm`: an armed merchant that sees a surfaced boat within it is alerted).
pub fn surface_reach(state: &SimState, id: UnitId) -> Option<f64> {
    state
        .guns
        .mounts(id)
        .iter()
        .any(|m| m.gun.role == GunRole::Surface && m.gun.fires())
        .then_some(state.guns.ai.cannons.max_fire_range)
}

/// A boat counts as a gun target while surfaced.
pub(crate) fn surfaced_boat(state: &SimState, t: UnitId) -> bool {
    state.units[t.index()].kind == UnitKind::Submarine
        && SubmarineParams::surfaced(&state.bodies[t.index()])
}

/// The target a mount engages now, if any.
pub(super) fn choose_target(state: &SimState, id: UnitId, m: &Mount) -> Option<UnitId> {
    let row = &state.guns.rows[id.index()];
    let s = m.station.index();
    let me = state.bodies[id.index()].position;
    let side = state.units[id.index()].side;
    let kind = state.units[id.index()].kind;
    if kind == UnitKind::Aircraft {
        // Strafe the boat under attack.
        let t = state.air.strafing(id)?;
        let d = (state.bodies[t.index()].position - me).length();
        return (surfaced_boat(state, t) && d <= crate::air::STRAFE_RANGE.min(m.gun.max_range))
            .then_some(t);
    }
    if let Some(t) = row.ordered[s] {
        let u = &state.units[t.index()];
        let ok = u.alive
            && match u.kind {
                UnitKind::Aircraft => m.gun.role == GunRole::AntiAircraft,
                UnitKind::Ship => true,
                UnitKind::Submarine => surfaced_boat(state, t),
                UnitKind::Torpedo => false,
            };
        return ok.then_some(t);
    }
    if row.mode[s] != FireMode::FireAtWill {
        return None;
    }
    let player_side = row.player || state.units[id.index()].player;
    // A merchant holds fire until it is attacked (`ai::alarm`).
    if !player_side
        && kind == UnitKind::Ship
        && matches!(&state.class_of(id).params, ClassParams::Ship(p) if p.is_merchant())
        && !state.ai.alerted(id)
    {
        return None;
    }
    let ai = &state.guns.ai;
    // Hostile units this unit holds a contact on, in id order.
    let candidates = || {
        state.ids().filter(move |&t| {
            let u = &state.units[t.index()];
            t != id && u.alive && hostile(side, u.side) && state.sensors.holds(id, t)
        })
    };
    let (wanted, range) = match (m.gun.role, player_side) {
        (GunRole::AntiAircraft, _) => {
            // Aircraft first; AI ships' light guns also at a surfaced boat when there is no
            // aircraft. AI ships' flak has one open-fire distance for both, `[AI AA guns]
            // Max fire range` (the owner, 2026-12-13).
            let open = if !player_side && kind == UnitKind::Ship {
                ai.aa.max_fire_range
            } else {
                FLAK_OPEN_FIRE
            };
            let air = candidates()
                .filter(|t| state.units[t.index()].kind == UnitKind::Aircraft)
                .filter(|t| (state.bodies[t.index()].position - me).length() <= open);
            if let Some(t) = nearest(state, me, air) {
                return Some(t);
            }
            if player_side || kind != UnitKind::Ship {
                return None;
            }
            (Wanted::SurfacedBoat, ai.aa.max_fire_range)
        }
        (GunRole::Surface, true) => (Wanted::Ship, DECK_OPEN_FIRE),
        (GunRole::Surface, false) => (Wanted::SurfacedBoat, ai.cannons.max_fire_range),
    };
    // The AI's open-fire distance is its only limit (the owner, 2026-12-13: the weapon's
    // rated range does not hold it back); the player's guns open fire within their reach.
    let range = if player_side {
        range.min(m.gun.table.max_range().max(m.gun.max_range))
    } else {
        range
    };
    nearest(
        state,
        me,
        candidates()
            .filter(|&t| match wanted {
                Wanted::Ship => state.units[t.index()].kind == UnitKind::Ship,
                Wanted::SurfacedBoat => surfaced_boat(state, t),
            })
            .filter(|t| horizontal(state.bodies[t.index()].position - me) <= range),
    )
}

/// Which surface targets a mount takes ([`choose_target`]).
#[derive(Clone, Copy)]
enum Wanted {
    /// Ships (the player's deck gun).
    Ship,
    /// A surfaced boat (the AI's guns).
    SurfacedBoat,
}

pub(super) fn nearest(
    state: &SimState,
    me: DVec3,
    ids: impl Iterator<Item = UnitId>,
) -> Option<UnitId> {
    ids.map(|t| (t, (state.bodies[t.index()].position - me).length()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(t, _)| t)
}
