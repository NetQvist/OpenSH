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

/// The crew factor of each of a crewed boat's flak mounts (twoteam/crew_spec_two_team.md
/// 3.5 (A): each flak gun works by its own mount's level, from its own men only, without
/// the bridge officer; A?: an unmanned mount, at None, does not fire): 0 at None, else the
/// level's value, at least `crew::SENSOR_FLOOR` (7.4). `None` for other mounts and for
/// units without a crew model. Fills `out` with one entry per mount of `id` (the levels
/// worked out once for all its flak mounts).
pub(super) fn flak_mount_crews(state: &SimState, id: UnitId, out: &mut Vec<Option<f64>>) {
    let row = &state.guns.rows[id.index()];
    out.clear();
    out.resize(row.mounts.len(), None);
    let Some(crew) = state.crew.get(id) else {
        return;
    };
    if !crew.layout.has(crate::crew::Compartment::Flak) {
        return;
    }
    let n = row
        .mounts
        .iter()
        .filter(|m| m.station == GunStation::Flak)
        .count();
    if n == 0 {
        return;
    }
    let levels = crew.flak_mount_levels(n);
    let mut k = 0;
    for (m, c) in row.mounts.iter().zip(out.iter_mut()) {
        if m.station != GunStation::Flak {
            continue;
        }
        let level = levels[k];
        k += 1;
        *c = Some(if level == crate::crew::EfficiencyLevel::None {
            0.0
        } else {
            level.value().max(crate::crew::SENSOR_FLOOR)
        });
    }
}

/// The sea state for gunnery (the modelled sea's, else the sensors' environment).
pub(super) fn sea_state(state: &SimState) -> f64 {
    state
        .sea
        .douglas_sea_state()
        .unwrap_or(state.sensors.environment.sea_state)
}

/// Whether a station can fire now: alive, a boat surfaced, manned, a ship's mounts not
/// under water ([`mounts_awash`]). The
/// sea limit applies when the guns are manned ([`guns_too_rough`]): a crew at the guns
/// stays and fires (the observer, 2026-12-12, from play: crews are not washed off).
pub(super) fn usable(state: &SimState, id: UnitId, station: GunStation) -> bool {
    let info = &state.units[id.index()];
    if !info.alive {
        return false;
    }
    match info.kind {
        UnitKind::Submarine => {
            SubmarineParams::surfaced(&state.bodies[id.index()]) && manned(state, id, station)
        }
        UnitKind::Ship => manned(state, id, station) && !mounts_awash(&state.bodies[id.index()]),
        UnitKind::Aircraft => true,
        UnitKind::Torpedo => false,
    }
}

/// How far an AI unit's surface guns reach a boat (m): `Sim.cfg [AI Cannons] Max fire
/// range`, the AI's open-fire distance, whatever the guns' own rated range (the observer,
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
        return aircraft_target(state, id, m, me, side);
    }
    let player_side = row.player || state.units[id.index()].player;
    if let Some(t) = row.ordered[s] {
        return ordered_target(state, id, m, t, me, player_side);
    }
    if row.mode[s] != FireMode::FireAtWill {
        return None;
    }
    // A merchant holds fire until it is attacked (`ai::alarm`); a neutral one fires at once
    // on an offender it holds (twoteam/ai_escorts_spec_two_team.md 1.3 (A);
    // answers_round9_tactics confA1 AI 1.3 (A): while the offender's clock runs every neutral
    // treats it as an enemy in every respect, whether or not it was attacked itself).
    if !player_side
        && kind == UnitKind::Ship
        && state.units[id.index()].side != crate::state::Side::Neutral
        && matches!(&state.class_of(id).params, ClassParams::Ship(p) if p.is_merchant())
        && !state.ai.alerted(id)
    {
        return None;
    }
    let ai = &state.guns.ai;
    // Hostile units this unit holds a contact on, in id order (a removed unit is not
    // alive).
    let candidates = || {
        state.sensors.held_by(id).filter(move |&t| {
            let u = &state.units[t.index()];
            // A neutral also fires on a unit that hit a neutral (`asw::neutral`,
            // twoteam/ai_escorts_spec_two_team.md 1.3 (A)).
            t != id && u.alive && crate::asw::hostile_units(state, id, t)
        })
    };
    let (wanted, range) = match (m.gun.role, player_side) {
        (GunRole::AntiAircraft, _) => {
            // Aircraft first; AI ships' light guns also at a surfaced boat when there is no
            // aircraft. AI ships' flak has one open-fire distance for both, `[AI AA guns]
            // Max fire range` (the observer, 2026-12-13).
            let open = if !player_side && kind == UnitKind::Ship {
                ai.aa.max_fire_range
            } else {
                state
                    .guns
                    .crew
                    .flak_selection
                    .min(row.engage[s].unwrap_or(f64::INFINITY))
            };
            let air = candidates()
                .filter(|t| state.units[t.index()].kind == UnitKind::Aircraft)
                .filter(|t| (state.bodies[t.index()].position - me).length() <= open);
            let pick = if player_side {
                pick_aircraft(state, me, row.air, air)
            } else {
                nearest(state, me, air)
            };
            if let Some(t) = pick {
                return Some(t);
            }
            if player_side || kind != UnitKind::Ship {
                return None;
            }
            (Wanted::SurfacedBoat, ai.aa.max_fire_range)
        }
        (GunRole::Surface, true) => (Wanted::Ship, state.guns.crew.deck_selection),
        (GunRole::Surface, false) => (Wanted::SurfacedBoat, ai.cannons.max_fire_range),
    };
    // The AI's open-fire distance is its only limit (the observer, 2026-12-13: the weapon's
    // rated range does not hold it back); the player's guns open fire within their reach.
    let range = if player_side {
        range
            .min(m.gun.table.max_range().max(m.gun.max_range))
            .min(row.engage[s].unwrap_or(f64::INFINITY))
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

/// [`choose_target`] for an aircraft's guns: the boat or ship it strafes, or the aircraft a
/// fighter chases, else the nearest hostile aircraft held within reach.
fn aircraft_target(
    state: &SimState,
    id: UnitId,
    m: &Mount,
    me: DVec3,
    side: crate::state::Side,
) -> Option<UnitId> {
    let reach = crate::air::STRAFE_RANGE.min(m.gun.max_range);
    let within = |t: UnitId| (state.bodies[t.index()].position - me).length() <= reach;
    // Strafe the boat or ship under attack, or shoot at the aircraft a fighter chases.
    if let Some(t) = state.air.strafing(id) {
        let u = &state.units[t.index()];
        let fit = u.alive
            && match u.kind {
                UnitKind::Submarine => surfaced_boat(state, t),
                UnitKind::Ship | UnitKind::Aircraft => true,
                UnitKind::Torpedo => false,
            };
        if fit && within(t) {
            return Some(t);
        }
    }
    // Otherwise the gunners defend: the nearest hostile aircraft held within reach
    // (*our choice*: bombers' and patrol aircraft's turrets against fighters).
    nearest(
        state,
        me,
        state.sensors.held_by(id).filter(|&t| {
            let u = &state.units[t.index()];
            t != id && u.alive && u.kind == UnitKind::Aircraft && hostile(side, u.side) && within(t)
        }),
    )
}

/// [`choose_target`] for a mount given target `t` by order: `t` if the gun can take it
/// and, for the player's side, it has closed within the officer's engagement range.
fn ordered_target(
    state: &SimState,
    id: UnitId,
    m: &Mount,
    t: UnitId,
    me: DVec3,
    player_side: bool,
) -> Option<UnitId> {
    let row = &state.guns.rows[id.index()];
    let s = m.station.index();
    let u = &state.units[t.index()];
    let ok = u.alive
        && match u.kind {
            UnitKind::Aircraft => m.gun.role == GunRole::AntiAircraft,
            UnitKind::Ship => true,
            UnitKind::Submarine => surfaced_boat(state, t),
            UnitKind::Torpedo => false,
        };
    // The officer's engagement range holds the crew until the target closes.
    let held = player_side
        && row.engage[s].is_some_and(|e| {
            let d = state.bodies[t.index()].position - me;
            let d = if u.kind == UnitKind::Aircraft {
                d.length()
            } else {
                horizontal(d)
            };
            d > e
        });
    (ok && !held).then_some(t)
}

/// Which surface targets a mount takes ([`choose_target`]).
#[derive(Clone, Copy)]
enum Wanted {
    /// Ships (the player's deck gun).
    Ship,
    /// A surfaced boat (the AI's guns).
    SurfacedBoat,
}

/// The aircraft the player's flak takes by the officer's priority (*our choice*): the
/// nearest of the preferred kind (fighters: unit type 300, bombers: 301..=303, closing: range
/// shrinking), else the nearest of all.
pub(super) fn pick_aircraft(
    state: &SimState,
    me: DVec3,
    priority: AirPriority,
    ids: impl Iterator<Item = UnitId>,
) -> Option<UnitId> {
    let ids: Vec<UnitId> = ids.collect();
    let preferred = |t: &UnitId| match priority {
        AirPriority::Any => true,
        AirPriority::Fighters | AirPriority::Bombers => {
            let ty = match &state.class_of(*t).params {
                ClassParams::Aircraft(p) => p.unit_type,
                _ => return false,
            };
            if priority == AirPriority::Fighters {
                ty == 300
            } else {
                (301..=303).contains(&ty)
            }
        }
        AirPriority::Closing => {
            let b = &state.bodies[t.index()];
            let v = b.forward() * b.speed + DVec3::Y * b.vertical_speed;
            v.dot(me - b.position) > 0.0
        }
    };
    nearest(state, me, ids.iter().copied().filter(preferred))
        .or_else(|| nearest(state, me, ids.into_iter()))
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
