//! The land sites' tick: what they see, their guns firing, their shells landing.

use super::*;

/// In the dark for the eyes: below the visual model's night light.
pub(crate) fn dark(state: &SimState) -> bool {
    state.sensors.environment.daylight < crate::sensors::SILHOUETTE_NIGHT_LIGHT
}

/// Can `site` see a surfaced boat at `distance` now?
pub(crate) fn site_sees(state: &SimState, site: &LandSite, distance: f64) -> bool {
    let env = &state.sensors.environment;
    let day = site.sight.min(env.visibility);
    let reach = if !dark(state) {
        day
    } else {
        crate::sensors::SILHOUETTE_NIGHT_RANGE.min(day)
    };
    distance <= reach
}

/// The surfaced hostile boats (id, position).
pub(super) fn boats(state: &SimState) -> Vec<(UnitId, Side, DVec3)> {
    state
        .ids()
        .filter_map(|id| {
            let u = &state.units[id.index()];
            let b = &state.bodies[id.index()];
            (u.alive && u.kind == UnitKind::Submarine && SubmarineParams::surfaced(b))
                .then_some((id, u.side, b.position))
        })
        .collect()
}

pub(super) fn hostile(site: Side, boat: Side) -> bool {
    crate::sensors::acoustic::hostile(site, boat)
}

/// Per tick, after the guns: searchlights pick up boats, batteries and flak fire, rounds
/// land.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    land_shells(state, events);
    if !state.land.sites.iter().any(LandSite::in_action) {
        return;
    }
    let boats = boats(state);
    let tick = state.tick;
    for si in 0..state.land.sites.len() {
        let site = &state.land.sites[si];
        if !site.in_action() || !matches!(site.kind, SiteKind::Battery | SiteKind::Flak) {
            continue;
        }
        let target = boats
            .iter()
            .filter(|(_, side, p)| {
                hostile(site.side, *side) && site_sees(state, site, horizontal(*p - site.position))
            })
            .min_by(|a, b| {
                horizontal(a.2 - site.position).total_cmp(&horizontal(b.2 - site.position))
            })
            .copied();
        state.land.sites[si].target = target.map(|t| t.0.0);
        let Some((tid, _, tpos)) = target else {
            continue;
        };
        let range = horizontal(tpos - state.land.sites[si].position);
        // The boat's bearing from the site's heading (degrees clockwise): what each mount's
        // traverse limits and `Fire[]` windows are tested against.
        let relative = (crate::air::flight::bearing(state.land.sites[si].position, tpos)
            - state.land.sites[si].heading)
            .rem_euclid(std::f64::consts::TAU)
            .to_degrees();
        for gi in 0..state.land.sites[si].guns.len() {
            let gun = &state.land.sites[si].guns[gi];
            let ai = *state.guns.ai.class(gun.role());
            if tick.0 < gun.next.0
                || range > gun.max_range.min(ai.max_fire_range)
                || !gun.can_engage(relative, range)
            {
                continue;
            }
            fire(state, si, gi, tid, range, &ai, events);
        }
    }
}

/// One round from gun `gi` of site `si` at boat `t`, `range` metres away.
pub(super) fn fire(
    state: &mut SimState,
    si: usize,
    gi: usize,
    t: UnitId,
    range: f64,
    ai: &crate::guns::AiGunClass,
    events: &mut Vec<SimEvent>,
) {
    let max_error_deg = ai.max_error_deg;
    let tick = state.tick;
    let site = &state.land.sites[si];
    let gun = &site.guns[gi];
    let salt =
        Stream::BatteryShot.salt() + (si as u64) * 4096 + u64::from(site.fired) * 8 + gi as u64;
    let r = |k: u64| unit_random(state.seed, tick, t, salt * 8 + k);
    let tb = state.bodies[t.index()];
    let to = tb.position - site.position;
    let los = DVec3::new(to.x, 0.0, to.z).normalize_or_zero();
    let perp = DVec3::new(-los.z, 0.0, los.x);
    // The boat's outline seen from the site: length and beam by the aspect.
    let dims = state.damage.hull(t);
    let (length, beam) = dims.map_or((65.0, 6.0), |d| (d.length, d.beam));
    let fwd = tb.forward();
    let along_cos = fwd.dot(los).abs();
    let along_sin = fwd.dot(perp).abs();
    let half_width = 0.5 * (along_sin * length + along_cos * beam);
    let half_depth = 0.5 * (along_cos * length + along_sin * beam) + FALL_BAND_M;
    // The volley's aim point: a random point of what the boat shows above the water (the
    // observer, 2026-12-13, as for ships' guns), the rounds scattered round it.
    let tower_height = match &state.class_of(t).params {
        crate::state::ClassParams::Submarine(p) => p.tower_height(),
        _ => crate::physics::params::TOWER_HEIGHT,
    };
    let volley = gun.fired / gun.volley.max(1);
    let v = |k: u64| {
        unit_random(
            state.seed,
            Tick(u64::from(volley)),
            t,
            Stream::BatteryBoatAim.salt() + (si as u64) * 4096 + gi as u64 * 8 + k,
        )
    };
    let (aim_along, height) = crate::guns::silhouette_aim(length, tower_height, v(0), v(1), v(2));
    let k = fwd.dot(perp);
    let angle = (max_error_deg * crate::guns::skill_error_factor(site.skill)).to_radians();
    let spread = angle.tan() * range;
    let lateral = aim_along * k + (2.0 * r(0) - 1.0) * spread;
    let along = (2.0 * r(1) - 1.0) * 2.0 * spread;
    let on_tower = lateral.abs() <= crate::guns::tower_half_span(k).min(half_width);
    let top = if on_tower {
        tower_height
    } else {
        crate::guns::BOAT_DECK
    };
    let hit = lateral.abs() <= half_width && along.abs() <= half_depth && height <= top;
    // Where along the hull it strikes: the point under the round's line across the fire
    // (bow- or stern-on, the aim point's).
    let reach = if height > crate::guns::BOAT_DECK {
        crate::guns::TOWER_HALF
    } else {
        0.5 * length
    };
    let along_hull = if k.abs() > 0.2 {
        lateral / k
    } else {
        aim_along
    }
    .clamp(-reach, reach);
    let local = DVec3::new(along_hull, height, 0.0);
    let flight = range / gun.muzzle_speed;
    let impact = Tick(tick.0 + (flight * f64::from(TICKS_PER_SECOND)).ceil().max(1.0) as u64);
    let damage = gun.damage();
    let effect = damage.min_effect + r(2) * (damage.max_effect - damage.min_effect);
    let diameter = crate::guns::hole_diameter(gun.calibre, AmmoKind::HighExplosive, &damage);
    let end = tb.position + tb.forward() * tb.speed * flight + perp * lateral + los * along;
    // The volley's pause, a share per round.
    let pause = r(3) * ai.max_fire_wait * crate::guns::skill_pause_factor(site.skill)
        / f64::from(gun.volley.max(1));
    let next = Tick(
        tick.0
            + ((gun.interval + pause) * f64::from(TICKS_PER_SECOND))
                .ceil()
                .max(1.0) as u64,
    );
    let position = site.position;
    let site = &mut state.land.sites[si];
    site.guns[gi].next = next;
    site.guns[gi].fired += 1;
    site.fired += 1;
    if hit {
        site.hits += 1;
    }
    state.land.shells.push(LandShell {
        site: si as u32,
        gun: gi as u8,
        fired: tick,
        target: Some(t.0),
        impact,
        hit,
        end: DVec3::new(end.x, 0.0, end.z),
        effect,
        area: std::f64::consts::PI * diameter * diameter / 4.0,
        penetration: damage.penetration,
        local,
    });
    events.push(SimEvent {
        tick,
        kind: SimEventKind::LandGunFired {
            site: si as u32,
            gun: gi as u8,
            position,
            target: t,
        },
    });
}

/// Rounds arriving this tick: hits on the hull, splashes.
pub(super) fn land_shells(state: &mut SimState, events: &mut Vec<SimEvent>) {
    if state.land.shells.is_empty() {
        return;
    }
    let tick = state.tick;
    let (now, later): (Vec<LandShell>, Vec<LandShell>) = std::mem::take(&mut state.land.shells)
        .into_iter()
        .partition(|s| s.impact.0 <= tick.0);
    state.land.shells = later;
    for s in now {
        match s.target.map(UnitId) {
            Some(t) if s.hit && state.units.get(t.index()).is_some_and(|u| u.alive) => {
                let tb = state.bodies[t.index()];
                let point = tb.position + tb.forward() * s.local.x + DVec3::Y * s.local.y;
                events.push(SimEvent {
                    tick,
                    kind: SimEventKind::LandShellHit {
                        site: s.site,
                        target: t,
                        position: point,
                    },
                });
                let charge = state.damage.scale.charge(s.effect);
                let struck = crate::damage::shell_hit(
                    state,
                    t,
                    point,
                    charge,
                    s.penetration,
                    s.area,
                    events,
                );
                // The men where it struck, as under a ship's guns.
                crate::guns::wound_crew(state, t, struck, s.effect, s.site as u64);
            }
            _ => events.push(SimEvent {
                tick,
                kind: SimEventKind::ShellBurst {
                    position: s.end,
                    air: false,
                },
            }),
        }
    }
}
