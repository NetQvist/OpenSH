//! Guns against land sites: choosing, engaging and firing at a site (part of [`super`]).

use super::*;

/// Whether land site `si` can be fired at by `id`'s side at all: in action and hostile.
pub(super) fn site_stands(state: &SimState, id: UnitId, si: u32) -> bool {
    let side = state.units[id.index()].side;
    let site = state.land.sites.get(si as usize);
    site.is_some_and(|s| s.in_action() && hostile(side, s.side))
}

/// Whether mount `m` of `id` can fire at land site `si` now: the site stands
/// ([`site_stands`]) within the gun's range, the visibility and the mount's arc.
fn site_in_reach(state: &SimState, id: UnitId, m: &Mount, si: u32) -> bool {
    if !site_stands(state, id, si) {
        return false;
    }
    let body = &state.bodies[id.index()];
    let at = state.land.sites[si as usize].position;
    let reach = m
        .gun
        .max_range
        .min(m.gun.table.max_range())
        .min(state.sensors.environment.visibility.max(0.0));
    let bearing = crate::air::flight::bearing(mount_origin(body, m), at);
    let relative = (bearing - body.heading)
        .rem_euclid(std::f64::consts::TAU)
        .to_degrees();
    horizontal(at - body.position) <= reach
        && in_arc(&m.gun, relative)
        && m.limits.as_ref().is_none_or(|l| l.open(relative))
}

/// Whether mount `m` of `id` fires at land sites at all: only the player's side, only
/// surface guns (the deck gun; the observer's request, 2026-12-13), only firing at will.
fn fires_at_sites(state: &SimState, id: UnitId, m: &Mount) -> bool {
    let row = &state.guns.rows[id.index()];
    (row.player || state.units[id.index()].player)
        && m.gun.role == GunRole::Surface
        && row.mode[m.station.index()] == FireMode::FireAtWill
        && !state.land.sites.is_empty()
}

/// The land site ordered for mount `m`'s station (a defence or a structure), while the
/// mount can fire at it.
pub(super) fn ordered_site(state: &SimState, id: UnitId, m: &Mount) -> Option<u32> {
    let si = state.guns.rows[id.index()].site[m.station.index()]?;
    (fires_at_sites(state, id, m) && site_in_reach(state, id, m, si)).then_some(si)
}

/// The land site mount `m` of `id` engages when it has no unit target (`land`): the
/// station's ordered site ([`ordered_site`]), else the nearest hostile defence it can fire at.
pub(super) fn choose_site(state: &SimState, id: UnitId, m: &Mount) -> Option<u32> {
    if !fires_at_sites(state, id, m) {
        return None;
    }
    if let Some(si) = ordered_site(state, id, m) {
        return Some(si);
    }
    if state.guns.rows[id.index()].ordered[m.station.index()].is_some() {
        return None;
    }
    let me = state.bodies[id.index()].position;
    // At will the gun takes defences only; a structure only when ordered.
    state
        .land
        .sites
        .iter()
        .enumerate()
        .filter(|&(i, s)| s.kind.is_defence() && site_in_reach(state, id, m, i as u32))
        .min_by(|a, b| horizontal(a.1.position - me).total_cmp(&horizontal(b.1.position - me)))
        .map(|(i, _)| i as u32)
}

/// Lays mount `mi` of `id` on land site `si` and fires its rounds that are due; true if it
/// is laid on the site (firing or about to).
pub(super) fn engage_site(
    state: &mut SimState,
    id: UnitId,
    mi: usize,
    si: u32,
    sea: f64,
    events: &mut Vec<SimEvent>,
) -> bool {
    let tick = state.tick;
    let i = id.index();
    let station = state.guns.rows[i].mounts[mi].station;
    let body = state.bodies[i];
    let at = state.land.sites[si as usize].position;
    let from = mount_origin(&body, &state.guns.rows[i].mounts[mi]);
    let bearing = crate::air::flight::bearing(from, at);
    let relative = (bearing - body.heading).rem_euclid(std::f64::consts::TAU);
    let crew = crate::crew::efficiency(state, id, station.system()).max(0.0);
    let disabled = mount_health(state, id, mi) <= MOUNT_DISABLED;
    let m = &mut state.guns.rows[i].mounts[mi];
    if m.in_clip == 0 {
        if disabled {
            return false;
        }
        reload_mount(m, false, 0.0);
    }
    if !in_arc(&m.gun, relative.to_degrees())
        || m.limits
            .as_ref()
            .is_some_and(|l| !l.open(relative.to_degrees()))
    {
        m.site = None;
        return false;
    }
    if m.site != Some(si) {
        let slew = crate::air::flight::angle_to(m.train, relative)
            .abs()
            .to_degrees()
            / m.gun.traverse_speed.max(1.0);
        m.laid_at = Tick(tick.0 + ((slew + LAY_TIME) / DT).round() as u64);
        m.site = Some(si);
        let u = unit_random(state.seed, tick, id, Stream::ShoreLayX.salt() + mi as u64);
        let v = unit_random(state.seed, tick, id, Stream::ShoreLayY.salt() + mi as u64);
        m.bias = normal(u, v) * RANGE_ESTIMATE_ERROR * horizontal(at - body.position);
    }
    m.train = relative;
    if tick.0 < m.laid_at.0 {
        return true;
    }
    m.count_down(DT * crew.max(0.25), tick);
    let mut shots = 0;
    while state.guns.rows[i].mounts[mi].cooldown <= 0.0 && shots < 8 {
        shots += 1;
        if !fire_at_site(state, id, mi, si, sea, crew, events) {
            break;
        }
    }
    true
}

/// Fires one round of mount `mi` at land site `si`: laid on the site's position (or at the
/// range set by hand), with the player's gunnery's dispersion ([`dispersion`]) and range
/// bias; it strikes the site when it falls on the footprint widened by the round's
/// full-damage radius (`land::site_at`). False if it cannot fire (no ammunition, out of
/// range).
pub(super) fn fire_at_site(
    state: &mut SimState,
    id: UnitId,
    mi: usize,
    si: u32,
    sea: f64,
    crew: f64,
    events: &mut Vec<SimEvent>,
) -> bool {
    let tick = state.tick;
    let i = id.index();
    let m = &state.guns.rows[i].mounts[mi];
    if m.in_clip == 0 {
        return false;
    }
    let Some(slot) = pick_slot(state, id, m, false) else {
        return false;
    };
    let kind = m.gun.ammo[slot].kind;
    if m.loaded_kind.is_some_and(|k| k != kind) {
        state.guns.rows[i].mounts[mi].change_ammo(kind);
        return false;
    }
    let gun = m.gun.clone();
    let damage = gun.ammo[slot]
        .shell
        .as_ref()
        .map_or(AmmoDamage::SMALL, |s| s.damage);
    let body = state.bodies[i];
    let origin = body.position + DVec3::Y * MUZZLE_HEIGHT;
    let site = state.land.sites[si as usize].position;
    let target_range = horizontal(site - origin);
    let Some(traj) = gun.table.at(target_range) else {
        return false;
    };
    let salt = u64::from(m.fired) * 16 + mi as u64;
    let rnd: [f64; 7] = std::array::from_fn(|k| {
        unit_random(
            state.seed,
            tick,
            id,
            Stream::ShoreShot.salt() + salt * 8 + k as u64,
        )
    });
    let los = {
        let d = site - origin;
        DVec3::new(d.x, 0.0, d.z).normalize_or_zero()
    };
    let perp = DVec3::new(-los.z, 0.0, los.x);
    let sigma = dispersion(traj.range, sea, 0.0, traj.time, crew);
    let by_hand =
        state.guns.rows[i].laid[GunStation::of(gun.role).index()].map(|l| l - target_range);
    let m = &mut state.guns.rows[i].mounts[mi];
    let along = by_hand.unwrap_or(m.bias) + normal(rnd[0], rnd[1]) * sigma.along;
    m.bias *= 0.5;
    let lateral = normal(rnd[2], rnd[3]) * sigma.lateral;
    let end = site + los * along + perp * lateral;
    let hit = crate::land::site_at(state, end, damage.min_radius) == Some(si as usize);
    let effect = damage.min_effect + (damage.max_effect - damage.min_effect) * rnd[4];
    let badly_damaged = mount_health(state, id, mi) <= MOUNT_DISABLED;
    let m = &mut state.guns.rows[i].mounts[mi];
    m.ammo[slot] -= 1;
    m.note_round(tick);
    m.loaded_kind = Some(kind);
    after_round(m, 0.0, badly_damaged);
    let impact = Tick(tick.0 + (traj.time / DT).round().max(1.0) as u64);
    events.push(SimEvent {
        tick,
        kind: SimEventKind::GunFired {
            unit: id,
            mount: mi as u8,
            position: origin,
            target: None,
            time: traj.time,
        },
    });
    state.guns.shells.push(Shell {
        shooter: id,
        mount: mi as u8,
        target: None,
        ammo: kind,
        origin,
        end,
        fired: tick,
        impact,
        outcome: ShellOutcome::Site { site: si, hit },
        damage,
        effect,
        flight: None,
    });
    true
}
