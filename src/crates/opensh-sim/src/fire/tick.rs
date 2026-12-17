//! The fires' tick: burning, the hull and crew damaged, oil on the water.

use super::*;

/// Runs fires (after damage): ignitions from this tick's hits, cargo explosions, the size
/// of each fire (a ship zone's from its damage), damage, fires going out, burning oil on
/// the sea, and the named effects of a boat's rooms ([`boat_effects`]; a boat never burns).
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
        for p in &pending {
            check(state, &table, id, p.zone, Some(*p), events);
        }
        if state.units[i].kind == UnitKind::Submarine
            && state.units[i].alive
            && (state.tick.0 + i as u64).is_multiple_of(u64::from(TICKS_PER_SECOND))
        {
            boat_effects(state, id, events);
        }
        if state.fire.rows[i].fires.iter().all(Option::is_none) {
            continue;
        }
        burn(state, id, events);
        if (state.tick.0 + i as u64).is_multiple_of(u64::from(TICKS_PER_SECOND)) {
            burn_damage(state, id, events);
        }
    }
    // Burning oil on the sea is a sight only: it damages no boat and burns no man on deck
    // (twoteam/damage_control_spec_two_team.md 2.3 (A)).
    oil_update(state);
}

/// Every tick: a ship zone's fire takes the size its damage gives (the highest fire line
/// reached takes over); fires under water go out. A fire in a boat's compartment (only from
/// an older save: a boat never burns, twoteam/damage_control_spec_two_team.md 2.1 (A)) goes
/// out at once.
pub(super) fn burn(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let body = state.bodies[i];
    let mut out: Vec<(usize, bool)> = Vec::new();
    let mut taken: Vec<(usize, FireKind)> = Vec::new();
    let r = &mut state.fire.rows[i];
    for (k, slot) in r.fires.iter_mut().enumerate() {
        let Some(f) = slot else { continue };
        let z = &r.zones[k];
        let top = world_position(&body, z.centre).y + z.half.y;
        if z.compartment.is_some() || top < DROWNED {
            out.push((k, f.kind == FireKind::Oil && z.compartment.is_none()));
            *slot = None;
            continue;
        }
        // A ship zone: size from its damage past the line reached; a hull break's own fire
        // keeps its size as the least.
        let share = r.damage[k] / z.hit_points.max(1e-9);
        if let Some((kind, intensity)) = zone_fire(z, share) {
            if kind != f.kind && f.kind != FireKind::Oil {
                f.kind = kind;
                taken.push((k, kind));
            }
            f.intensity = intensity.max(f.floor);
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
}

/// Once a second: damage to a ship's hull girder from its fires (together capped).
pub(super) fn burn_damage(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let r = &state.fire.rows[i];
    let mut structure: Vec<(f64, f64)> = r
        .fires
        .iter()
        .zip(r.zones.iter())
        .filter(|(_, z)| z.compartment.is_none())
        .filter_map(|(f, z)| Some((f.as_ref()?.intensity * FIRE_STRUCTURE, -z.centre.z)))
        .collect();
    // A ship's girder: the fires' load together, capped.
    let load: f64 = structure.iter().map(|s| s.0 / FIRE_STRUCTURE).sum();
    if load > FIRE_STRUCTURE_CAP {
        let k = FIRE_STRUCTURE_CAP / load;
        for s in &mut structure {
            s.0 *= k;
        }
    }
    for (amount, along) in structure {
        damage::fire_damage(state, id, amount, along, None, events);
    }
}

/// A boat's rooms play their data's named effects (`Zones.cfg` `Effect<n>`: `#dc_bubbles`,
/// `#Oil_trace`; twoteam/damage_control_spec_two_team.md 2.2 (D, A)) by the room's own
/// structure damage (`damage::DamageState::location_damage`, which repairs bring down),
/// dived and surfaced alike: each time the damage changes the line with the highest
/// percent reached takes over (a `ZoneEffect`); below the lowest line the effect stops
/// (`ZoneEffectStopped`) and starts afresh once the room is damaged past it again. The
/// zone's `effects_done` holds the bit of the line playing.
pub(super) fn boat_effects(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let tick = state.tick;
    let zones = state.fire.rows[i].zones.clone();
    for (k, z) in zones.iter().enumerate() {
        let Some(place) = z
            .compartment
            .filter(|_| !z.effects.is_empty())
            .and_then(damage::equipment::location_of_hull)
        else {
            continue;
        };
        let share = state.damage.location_damage(id, place);
        let line = z
            .effects
            .iter()
            .enumerate()
            .take(32)
            .filter(|(_, e)| share >= e.start)
            .max_by(|a, b| a.1.start.total_cmp(&b.1.start))
            .map(|(n, _)| n);
        let playing = line.map_or(0, |n| 1u32 << n);
        let done = &mut state.fire.rows[i].effects_done[k];
        if *done == playing {
            continue;
        }
        let was = std::mem::replace(done, playing);
        match line {
            Some(n) => events.push(SimEvent {
                tick,
                kind: SimEventKind::ZoneEffect {
                    unit: id,
                    zone: k as u16,
                    position: world_position(&state.bodies[i], z.centre),
                    name: z.effects[n].name.clone(),
                },
            }),
            None if was != 0 => events.push(SimEvent {
                tick,
                kind: SimEventKind::ZoneEffectStopped {
                    unit: id,
                    zone: k as u16,
                },
            }),
            None => {}
        }
    }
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
