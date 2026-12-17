//! The fires' tick: burning, the hull and crew damaged, oil on the water.

use super::*;

/// Runs fires (after damage): ignitions from this tick's hits, cargo explosions, the size
/// of each fire (a ship zone's from its damage, a boat's by its own growth and fighting),
/// damage, fires going out, burning oil on the sea.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    let table = state.fire.table.clone().unwrap_or_default();
    for i in 0..state.fire.rows.len().min(state.units.len()) {
        let id = UnitId(i as u32);
        if state.fire.rows[i].zones.is_empty() {
            continue;
        }
        if state.units[i].removed {
            let r = &mut state.fire.rows[i];
            r.fires.iter_mut().for_each(|f| *f = None);
            r.pending.clear();
            continue;
        }
        let pending = std::mem::take(&mut state.fire.rows[i].pending);
        for (n, p) in pending.iter().enumerate() {
            check(state, &table, id, p.zone, Some(*p), n as u64, events);
        }
        if state.fire.rows[i].fires.iter().all(Option::is_none) {
            continue;
        }
        burn(state, id, events);
        if (state.tick.0 + i as u64).is_multiple_of(u64::from(TICKS_PER_SECOND)) {
            burn_damage(state, id, events);
        }
    }
    oil_update(state);
    oil_burns_boats(state, events);
}

/// Surfaced boats inside burning oil: hull damage and burns to the men on deck.
pub(super) fn oil_burns_boats(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.fire.oil.is_empty() {
        return;
    }
    let every_10_s = state
        .tick
        .0
        .is_multiple_of(10 * u64::from(TICKS_PER_SECOND));
    let ids: Vec<UnitId> = state.live_ids().collect();
    for id in ids {
        let i = id.index();
        if state.units[i].kind != UnitKind::Submarine || !state.units[i].alive {
            continue;
        }
        let body = state.bodies[i];
        if !crate::physics::SubmarineParams::surfaced(&body) {
            continue;
        }
        let heat = state
            .fire
            .oil
            .iter()
            .filter(|o| {
                let d = body.position - o.position;
                d.x.hypot(d.z) <= o.radius
            })
            .map(|o| o.intensity)
            .fold(0.0, f64::max);
        if heat <= 0.0 {
            continue;
        }
        damage::fire_damage(state, id, heat * OIL_BOAT_DAMAGE * DT, 0.0, None, events);
        if every_10_s {
            oil_burn_crew(state, id, heat);
        }
    }
}

/// A man on the bridge or at the deck gun may be burnt (every 10 s in burning oil).
pub(super) fn oil_burn_crew(state: &mut SimState, id: UnitId, heat: f64) {
    use crate::crew::Compartment as C;
    let (seed, tick) = (state.seed, state.tick);
    if unit_random(seed, tick, id, Stream::OilBurn.salt()) >= OIL_CREW_BURN * heat {
        return;
    }
    let Some(crew) = state.crew.get_mut(id) else {
        return;
    };
    let mut men = crew.members_in(C::Bridge);
    men.extend(crew.members_in(C::DeckGun));
    if men.is_empty() {
        return;
    }
    let pick =
        (unit_random(seed, tick, id, Stream::OilBurnPick.salt()) * men.len() as f64) as usize;
    let _ = crew.wound(men[pick.min(men.len() - 1)], BURN_DAMAGE);
}

/// Every tick: a ship zone's fire takes the size its damage gives (the highest fire line
/// reached takes over); a boat's grows, burns its fuel and is fought; fires under water
/// go out.
pub(super) fn burn(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let alive = state.units[i].alive;
    let fight = if !alive {
        0.0
    } else if state.units[i].kind == UnitKind::Submarine {
        let repair = if state.sensors.acoustic.silent_running(id) {
            0.0
        } else {
            crate::crew::efficiency(state, id, crate::crew::System::Repair)
                .max(damage::LOCAL_REPAIR)
        };
        repair / BOAT_FIGHT_TIME
    } else {
        0.0
    };
    let body = state.bodies[i];
    let mut out: Vec<(usize, bool)> = Vec::new();
    let mut taken: Vec<(usize, FireKind)> = Vec::new();
    let r = &mut state.fire.rows[i];
    for (k, slot) in r.fires.iter_mut().enumerate() {
        let Some(f) = slot else { continue };
        let z = &r.zones[k];
        let top = world_position(&body, z.centre).y + z.half.y;
        // A submarine's compartments are inside the hull: only a destroyed hull drowns
        // them (they go out when the boat is lost).
        let drowned = if z.compartment.is_some() {
            !alive
        } else {
            top < DROWNED
        };
        if drowned {
            out.push((k, f.kind == FireKind::Oil));
            *slot = None;
            continue;
        }
        if z.compartment.is_none() {
            // A ship zone: size from its damage past the line reached; a hull break's own
            // fire keeps its size as the least.
            let share = r.damage[k] / z.hit_points.max(1e-9);
            if let Some((kind, intensity)) = zone_fire(z, share) {
                if kind != f.kind && f.kind != FireKind::Oil {
                    f.kind = kind;
                    taken.push((k, kind));
                }
                f.intensity = intensity.max(f.floor);
            }
            continue;
        }
        let g = GROWTH[f.kind.index()];
        let mut d = g * f.intensity * (1.0 - f.intensity) - fight * f.intensity;
        f.fuel -= f.intensity * DT;
        if f.fuel <= 0.0 {
            d -= f.intensity / DIE_DOWN;
        }
        f.intensity = (f.intensity + d * DT).clamp(0.0, 1.0);
        if f.intensity < OUT {
            out.push((k, false));
            *slot = None;
        }
    }
    for (k, kind) in taken {
        let at = world_position(&body, state.fire.rows[i].zones[k].centre);
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::FireStarted {
                unit: id,
                zone: k as u16,
                position: at,
                kind,
            },
        });
    }
    for (k, oil) in out {
        if oil {
            let at = world_position(&body, state.fire.rows[i].zones[k].centre);
            spill(state, id, at);
        }
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::FireOut {
                unit: id,
                zone: k as u16,
            },
        });
    }
    if alive
        && state.units[i].kind == UnitKind::Submarine
        && state.fire.burning(id)
        && let Some(crew) = state.crew.get_mut(id)
    {
        crew.set_repairing(true);
    }
}

/// Once a second: damage to the hull, boat compartments and crew from the fires.
pub(super) fn burn_damage(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let r = &state.fire.rows[i];
    let mut structure: Vec<(f64, f64, Option<usize>)> = Vec::new();
    for f in r
        .fires
        .iter()
        .enumerate()
        .filter_map(|(a, f)| Some((a, f.as_ref()?)))
    {
        let (a, f) = f;
        let za = &r.zones[a];
        let rate = if za.compartment.is_some() {
            BOAT_FIRE_DAMAGE
        } else {
            FIRE_STRUCTURE
        };
        structure.push((f.intensity * rate, -za.centre.z, za.compartment));
    }
    // A ship's girder: the fires' load together, capped.
    let load: f64 = structure
        .iter()
        .filter(|s| s.2.is_none())
        .map(|s| s.0 / FIRE_STRUCTURE)
        .sum();
    if load > FIRE_STRUCTURE_CAP {
        let k = FIRE_STRUCTURE_CAP / load;
        for s in structure.iter_mut().filter(|s| s.2.is_none()) {
            s.0 *= k;
        }
    }
    for (amount, along, compartment) in structure {
        damage::fire_damage(state, id, amount, along, compartment, events);
        if let Some(c) = compartment {
            burn_crew(state, id, c, amount / BOAT_FIRE_DAMAGE);
        }
    }
}

/// The crew compartment of a boat compartment (stern first, `damage::BOAT_COMPARTMENTS`).
pub(super) fn crew_compartment(c: usize) -> crate::crew::Compartment {
    use crate::crew::Compartment as C;
    [
        C::SternTorpedo,
        C::ElectricEngines,
        C::DieselEngines,
        C::SternQuarters,
        C::CommandRoom,
        C::RadioRoom,
        C::BowQuarters,
        C::BowTorpedo,
    ][c.min(7)]
}

/// A boat fire of `intensity` may burn a man in its compartment (checked every 10 s).
pub(super) fn burn_crew(state: &mut SimState, id: UnitId, c: usize, intensity: f64) {
    if !(state.tick.0 / u64::from(TICKS_PER_SECOND)).is_multiple_of(10) {
        return;
    }
    let (seed, tick) = (state.seed, state.tick);
    let Some(crew) = state.crew.get_mut(id) else {
        return;
    };
    if unit_random(seed, tick, id, Stream::FireCrewBurn.salt() + c as u64)
        >= BURN_CHANCE * intensity
    {
        return;
    }
    let men = crew.members_in(crew_compartment(c));
    if men.is_empty() {
        return;
    }
    let pick = (unit_random(seed, tick, id, Stream::FireCrewPick.salt() + c as u64)
        * men.len() as f64) as usize;
    let _ = crew.wound(men[pick.min(men.len() - 1)], BURN_DAMAGE);
}

/// Burning oil spreads to its radius, burns, dies down and goes.
pub(super) fn oil_update(state: &mut SimState) {
    let tick = state.tick;
    state.fire.oil.retain_mut(|o| {
        let age = (tick.0 - o.since.0) as f64 * DT;
        o.radius = (o.radius + OIL_SPREAD * DT).min(o.max_radius);
        o.intensity = if age <= o.burn {
            1.0
        } else {
            (1.0 - (age - o.burn) / OIL_FADE).max(0.0)
        };
        o.intensity > 0.0
    });
}
