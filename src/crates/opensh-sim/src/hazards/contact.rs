//! Hulls against mines and nets: what each touches and what follows.

use super::*;

/// Sets off the mines the hull touches; `near`: the fields that may be in reach of it
/// ([`pair_fields`]), `bounds` every field's bounds.
pub(super) fn mines(
    state: &mut SimState,
    id: UnitId,
    hull: &Hull,
    near: &[(u32, u32)],
    bounds: &[Option<(DVec2, DVec2)>],
    buf: &mut Vec<Mine>,
    events: &mut Vec<SimEvent>,
) {
    let side = state.units[id.index()].side;
    let r = state.hazards.config.mine_radius;
    let reach = hull.half.length() + r;
    // Quick out: no threatening minefield near the hull.
    let threat = |f: u32| {
        let field = &state.hazards.fields[f as usize];
        field.kind == FieldKind::Mines && hull.threatened(field.owner, side)
    };
    let inside = near
        .iter()
        .any(|&(_, f)| threat(f) && bounds_near(bounds[f as usize], hull.centre, reach));
    // Came into play inside a field (`enter_play`): no mines until clear of every one.
    if let Ok(at) = state.hazards.passing.binary_search(&id.0) {
        if !inside {
            state.hazards.passing.remove(at);
        }
        return;
    }
    if !inside {
        return;
    }
    let mut found = Vec::new();
    for &(_, f) in near {
        if threat(f) {
            field_mines_near(state, f, (hull.centre, reach), buf, &mut found);
        }
    }
    let mut hits = Vec::new();
    for (f, mine) in found {
        if hull.touches(mine.position, r) {
            hits.push((f, mine));
        }
    }
    for (f, mine) in hits {
        let k = (f, mine.key);
        if let Err(at) = state.hazards.detonated.binary_search(&k) {
            state.hazards.detonated.insert(at, k);
        }
        let tick = state.tick;
        let damage = state.hazards.config.mine_damage;
        let roll = crate::rng::unit_random(
            state.seed ^ mine.key,
            tick,
            id,
            crate::rng::Stream::MineContact.salt(),
        );
        let effect = damage.min_effect + (damage.max_effect - damage.min_effect) * roll;
        state.hazards.blasts.push(MineBlast {
            position: mine.position,
            effect,
            damage,
        });
        events.push(SimEvent {
            tick,
            kind: SimEventKind::MineDetonated {
                unit: id,
                position: mine.position,
            },
        });
        events.push(SimEvent {
            tick,
            kind: SimEventKind::Explosion {
                position: mine.position,
                // On the torpedo scale, as a depth charge's (the damage comes from the
                // blast above).
                strength: state.damage.scale.charge(effect),
            },
        });
        tracing::debug!(unit = id.0, field = f, "mine set off");
    }
}

/// Holds a submerged boat (or a ship whose keel reaches the net) that meets a net; damage
/// and `NetContact` on a new contact. `near`: the fields that may be in reach of the hull
/// where it was at the start of the tick ([`pair_fields`]); once a net has pushed it, every
/// later field is tested.
pub(super) fn nets(
    state: &mut SimState,
    id: UnitId,
    mut hull: Hull,
    near: &[(u32, u32)],
    contacts: &mut Vec<(u32, u32)>,
    events: &mut Vec<SimEvent>,
) {
    // A surfaced boat passes over the nets (the observer, 2026-12-13).
    if hull.surfaced {
        return;
    }
    let side = state.units[id.index()].side;
    let (net_top, net_drop) = (state.hazards.config.net_top, state.hazards.config.net_drop);
    let reach = hull.half.length();
    let now = state.tick.seconds();
    let n = state.hazards.fields.len();
    // The next field to test, the next pair of `near`, and whether a net moved the hull.
    let (mut next, mut k, mut moved) = (0, 0, false);
    loop {
        let fi = if moved {
            next
        } else {
            while near.get(k).is_some_and(|p| (p.1 as usize) < next) {
                k += 1;
            }
            match near.get(k) {
                Some(p) => p.1 as usize,
                None => break,
            }
        };
        if fi >= n {
            break;
        }
        next = fi + 1;
        let field = &state.hazards.fields[fi];
        if field.kind != FieldKind::Net
            || !field.active_at(now)
            || !hull.threatened(field.owner, side)
            || !field.near(hull.centre, reach)
        {
            continue;
        }
        let held = push_clear(state, id, &mut hull, fi, (net_top, net_drop));
        let Some((point, closing)) = held else {
            continue;
        };
        moved = true;
        let key = (id.0, fi as u32);
        contacts.push(key);
        if state.hazards.net_contacts.contains(&key) {
            continue;
        }
        events.push(SimEvent {
            tick: state.tick,
            kind: SimEventKind::NetContact {
                unit: id,
                position: point,
                speed: closing,
            },
        });
        let energy = 0.5 * hull.mass * closing * closing;
        if energy >= crate::collision::MIN_ENERGY {
            let charge = energy / crate::collision::ENERGY_PER_CHARGE * NET_DAMAGE_SHARE;
            crate::damage::collision_hit(
                state,
                id,
                point,
                charge,
                crate::rng::Stream::NetHit.salt() + fi as u64,
                events,
            );
        }
    }
}

/// [`nets`], one net field `fi` that may hold the hull: each segment the hull meets
/// between the net's top and bottom pushes it back clear (the body and `hull`) and stops
/// it if it was closing; where and how fast it met the last one.
fn push_clear(
    state: &mut SimState,
    id: UnitId,
    hull: &mut Hull,
    fi: usize,
    (net_top, net_drop): (f64, f64),
) -> Option<(DVec3, f64)> {
    let field = &state.hazards.fields[fi];
    let top = (field.height + net_top).min(0.0);
    let mut held: Option<(DVec3, f64)> = None;
    let segments: Vec<(FieldPoint, FieldPoint)> =
        field.segments().map(|(_, a, b)| (a, b)).collect();
    for (a, b) in segments {
        let p0 = DVec2::new(a.position.x, a.position.z);
        let p1 = DVec2::new(b.position.x, b.position.z);
        let len = p0.distance(p1);
        if len <= 1e-6 {
            continue;
        }
        let dir = (p1 - p0) / len;
        let n = dir.perp();
        // The net's bottom: its drop, or the sea floor where that is shallower.
        let mid = (p0 + p1) / 2.0;
        let floor = state
            .seabed
            .depth_at(mid.x, mid.y)
            .filter(|f| f.is_finite() && *f > 0.0)
            .map_or(f64::NEG_INFINITY, |f| -f);
        let bottom = (field.height - net_drop).max(floor);
        if hull.top.min(top) - hull.bottom.max(bottom) <= 0.0 {
            continue;
        }
        // The hull's extent across the net and along it.
        let across = |s: f64| hull.half.x * s * hull.forward.dot(n);
        let half_across =
            hull.half.x * hull.forward.dot(n).abs() + hull.half.y * hull.right.dot(n).abs();
        let half_along =
            hull.half.x * hull.forward.dot(dir).abs() + hull.half.y * hull.right.dot(dir).abs();
        let rel = hull.centre - p0;
        let (dc, ac) = (rel.dot(n), rel.dot(dir));
        if ac + half_along < 0.0 || ac - half_along > len || dc.abs() >= half_across {
            continue;
        }
        // The boat belongs to the side its centre is on (it cannot have passed half
        // way through a net that holds it); push it back clear.
        let s = if dc != 0.0 {
            dc.signum()
        } else {
            -across(1.0).signum()
        };
        let push = half_across - dc * s;
        let n3 = DVec3::new(n.x, 0.0, n.y) * s;
        let body = &mut state.bodies[id.index()];
        body.position += n3 * push;
        hull.centre += n * (s * push);
        let fwd = body.forward();
        let closing = -(fwd * body.speed).dot(n3);
        if closing > 0.0 {
            body.speed = 0.0;
        }
        let point = DVec3::new(
            (p0 + dir * ac.clamp(0.0, len)).x,
            (hull.top.min(top) + hull.bottom.max(bottom)) / 2.0,
            (p0 + dir * ac.clamp(0.0, len)).y,
        );
        held = Some((point, closing.max(0.0)));
    }
    held
}
