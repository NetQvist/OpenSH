//! The player's hand on a gun (part of [`super`]): at the deck gun or flak station the
//! player lays one mount himself ([`GunCommand::Lay`]) and pulls its trigger
//! ([`GunCommand::Fire`]); that mount's crew no longer chooses a target or fires.
//!
//! The mount trains and elevates towards the laid bearing and elevation at its training and
//! elevating speeds (the data's `obj_Turret.Traverse.speed` and `Elevation.speed`), within
//! its traverse arc and elevation limits (*data*). A round goes where the gun points: the
//! range table gives its range from the elevation, and it strikes the first hull its fall
//! crosses or the water; a round laid at an aircraft flies as a real shell (`flak`); the
//! gun's own dispersion (no crew laying error, the aim is the player's) and the sea's
//! scatter it. Ammunition, clip, reload and the change of kind are the crew path's
//! ([`super::firing`]); the loaders still need the crew (a station not manned does not
//! fire, `usable`).

use std::f64::consts::TAU;

use super::*;

/// A pull of the trigger keeps it pulled this long (s): a held key's repeats keep a clip
/// gun firing, a single press fires one round (*ours*).
pub const TRIGGER_HOLD: f64 = 0.25;
/// A hand-laid round passing within this many times an aircraft's presented radius (plus
/// a fused round's burst radius) of where the aircraft will be is a round at it, flown as a
/// real shell (`flak`). *Ours* (wide enough that the round's scatter decides).
pub const HAND_AIR_GATE: f64 = 4.0;

/// Below this elevation (rad) a round's range comes from a flat trajectory from the muzzle
/// height (drag-free); above, from the gun's range table (*ours*: the table starts at the
/// muzzle's height and 0°).
const FLAT_FIRE: f64 = 0.0175;

/// Where the player lays a mount (`GunCommand::Lay`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GunLay {
    /// Which mount of the station (0: its first; flak: the seat's mount).
    pub mount: u8,
    /// Bearing relative to the bow (rad, clockwise).
    pub bearing: f64,
    /// Elevation above the horizontal (rad).
    pub elevation: f64,
}

/// The player's hand on a station (not saved: the game lays it again each frame while the
/// player is at the gun; after a load the crew lays until then).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Hand {
    pub(super) lay: GunLay,
    /// The mount's present elevation (rad).
    pub(super) elevation: f64,
    /// The trigger is pulled until this tick.
    pub(super) trigger: Tick,
}

/// A mount's pose and limits for the gun view (`StationView::mounts`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MountPose {
    /// Training relative to the bow (rad, clockwise, 0..2π).
    pub train: f64,
    /// Elevation (rad): the hand's present elevation, else 0.
    pub elevation: f64,
    /// Traverse arc relative to the bow (degrees, clockwise; *data*).
    pub traverse: (f64, f64),
    /// Elevation limits (degrees; *data*).
    pub limits: (f64, f64),
    /// The player lays it.
    pub hand: bool,
}

/// The index of mount `mi` among its station's mounts.
pub(super) fn index_in_station(row: &Row, mi: usize) -> u8 {
    let s = row.mounts[mi].station;
    row.mounts[..mi].iter().filter(|m| m.station == s).count() as u8
}

/// Whether the player lays mount `mi` of row `i`.
pub(super) fn is_hand(state: &SimState, i: usize, mi: usize) -> bool {
    let row = &state.guns.rows[i];
    let s = row.mounts[mi].station.index();
    row.hand[s].is_some_and(|h| h.lay.mount == index_in_station(row, mi))
}

/// The pose of each mount of a station.
pub(super) fn poses(row: &Row, station: GunStation) -> Vec<MountPose> {
    row.mounts
        .iter()
        .enumerate()
        .filter(|(_, m)| m.station == station)
        .map(|(mi, m)| {
            let hand =
                row.hand[station.index()].filter(|h| h.lay.mount == index_in_station(row, mi));
            MountPose {
                train: m.train,
                elevation: hand.map_or(m.elevation, |h| h.elevation),
                traverse: m.gun.traverse,
                limits: m.gun.elevation,
                hand: hand.is_some(),
            }
        })
        .collect()
}

/// The training a mount takes towards `wanted` (rad, relative to the bow) from `current`
/// in one step of at most `step` rad: inside a limited arc it never crosses the dead
/// zone, and a bearing outside the arc is held at the nearer limit.
pub fn train_towards(traverse: (f64, f64), current: f64, wanted: f64, step: f64) -> f64 {
    let (lo, hi) = traverse;
    if hi - lo >= 359.0 {
        let d = crate::air::flight::angle_to(current, wanted);
        return (current + d.clamp(-step, step)).rem_euclid(TAU);
    }
    let lo = lo.to_radians();
    let span = (hi.to_radians() - lo).rem_euclid(TAU);
    let offset = |a: f64| (a - lo).rem_euclid(TAU);
    let clamp = |u: f64| {
        if u <= span {
            u
        } else if u - span < TAU - u {
            span
        } else {
            0.0
        }
    };
    let (u_now, u_want) = (clamp(offset(current)), clamp(offset(wanted)));
    let u = u_now + (u_want - u_now).clamp(-step, step);
    (lo + u).rem_euclid(TAU)
}

/// The hand-laid mount's step: train and elevate it, and fire while the trigger is pulled
/// and a round is ready. True when it fired this tick.
pub(super) fn update(
    state: &mut SimState,
    id: UnitId,
    mi: usize,
    sea: f64,
    crew: f64,
    events: &mut Vec<SimEvent>,
) -> bool {
    let i = id.index();
    let tick = state.tick;
    let disabled = mount_health(state, id, mi) <= MOUNT_DISABLED;
    let s = state.guns.rows[i].mounts[mi].station.index();
    let Some(mut hand) = state.guns.rows[i].hand[s] else {
        return false;
    };
    let m = &mut state.guns.rows[i].mounts[mi];
    // The crew's own laying is off: no target, no site.
    m.target = None;
    m.site = None;
    let step = m.gun.traverse_speed.max(1.0).to_radians() * DT;
    m.train = limits::train_step(
        m.limits.as_deref(),
        m.gun.traverse,
        m.train,
        hand.lay.bearing,
        step,
    );
    let (lo, hi) = m.gun.elevation;
    let wanted = hand
        .lay
        .elevation
        .clamp(lo.to_radians(), hi.to_radians().max(lo.to_radians()));
    let rise = m.gun.elevation_speed.max(1.0).to_radians() * DT;
    hand.elevation += (wanted - hand.elevation).clamp(-rise, rise);
    m.elevation = hand.elevation;
    state.guns.rows[i].hand[s] = Some(hand);
    let m = &mut state.guns.rows[i].mounts[mi];
    if m.in_clip == 0 {
        if disabled {
            return false;
        }
        reload_mount(m, false, 0.0);
    }
    // The loaders work on whether or not the trigger is pulled; a ready round waits.
    m.count_down(DT * crew.max(0.25), tick);
    m.cooldown = m.cooldown.max(0.0);
    let mut fired = false;
    let mut shots = 0;
    while tick.0 < hand.trigger.0 && state.guns.rows[i].mounts[mi].cooldown <= 0.0 && shots < 8 {
        shots += 1;
        if !fire(state, id, mi, sea, crew, events) {
            break;
        }
        fired = true;
    }
    fired
}

/// A hand-laid round's fate against one unit: where along the line of fire it strikes (m)
/// and the outcome.
struct Struck {
    along: f64,
    target: UnitId,
    outcome: ShellOutcome,
    end: DVec3,
    time: f64,
}

/// Fires one round of the hand-laid mount `mi` where it points; false if it cannot (no
/// ammunition, the clip empty, a change of kind first).
fn fire(
    state: &mut SimState,
    id: UnitId,
    mi: usize,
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
    let Some(slot) = pick_slot(state, id, m, m.gun.role == GunRole::AntiAircraft) else {
        return false;
    };
    let kind = m.gun.ammo[slot].kind;
    if m.loaded_kind.is_some_and(|k| k != kind) {
        state.guns.rows[i].mounts[mi].change_ammo(kind);
        return false;
    }
    let s = m.station.index();
    let Some(hand) = state.guns.rows[i].hand[s] else {
        return false;
    };
    let gun = m.gun.clone();
    let shell = gun.ammo[slot].shell.as_ref();
    let damage = shell.map_or(AmmoDamage::SMALL, |s| s.damage);
    let fused = matches!(kind, AmmoKind::AntiAircraft) && shell.is_some();
    let body = state.bodies[i];
    let origin = body.position + DVec3::Y * MUZZLE_HEIGHT;
    let bearing = body.heading + m.train;
    let los = opensh_core::angle::heading_vector(bearing);
    let perp = DVec3::new(-los.z, 0.0, los.x);
    let e = hand.elevation;
    let (draws, _) = round_draws(state.seed, tick, id, u64::from(m.fired) * 16 + mi as u64);
    let badly_damaged = mount_health(state, id, mi) <= MOUNT_DISABLED;
    let reach = gun.max_range.max(gun.table.max_range());
    let round = Round {
        origin,
        los,
        perp,
        e,
        gun: &gun,
        reach,
        sea,
        crew,
        draws: &draws,
    };
    // Laid at an aircraft: the round flies as a real shell (`flak`) along the barrel,
    // scattered by the gun's dispersion; a time-fused one set to burst at the aircraft.
    let at_air = air_struck(state, id, &round, fused, damage);
    let mut flight = None;
    let (target, outcome, end, time) = match at_air {
        Some(s) => {
            let dir = scattered(&round);
            let fuse = if fused {
                (s.time * (1.0 + FUSE_ERROR * normal(draws[5], draws[6]))).max(DT)
            } else {
                NO_FUSE
            };
            let reach = shell.map_or(NO_FUSE, |s| s.fuse_range);
            let f = flak::launch(&gun, origin, dir, DVec3::ZERO, draws[0], (fuse, reach));
            let (_, end, ticks) = flak::plan(origin, f);
            flight = Some(f);
            (Some(s.target), ShellOutcome::Flak, end, ticks as f64 * DT)
        }
        None => match surface_struck(state, id, &round, kind) {
            Some(s) => (Some(s.target), s.outcome, s.end, s.time),
            None => {
                let (outcome, end, time) = miss(&round);
                (None, outcome, end, time)
            }
        },
    };
    let effect = damage.min_effect + (damage.max_effect - damage.min_effect) * draws[7];
    let m = &mut state.guns.rows[i].mounts[mi];
    m.ammo[slot] -= 1;
    m.note_round(tick);
    m.loaded_kind = Some(kind);
    after_round(m, 0.0, badly_damaged);
    let impact = Tick(tick.0 + (time / DT).round().max(1.0) as u64);
    events.push(SimEvent {
        tick,
        kind: SimEventKind::GunFired {
            unit: id,
            mount: mi as u8,
            position: origin,
            target,
            time,
        },
    });
    state.guns.shells.push(Shell {
        shooter: id,
        mount: mi as u8,
        target,
        ammo: kind,
        origin,
        end,
        fired: tick,
        impact,
        outcome,
        damage,
        effect,
        flight,
    });
    true
}

/// The direction a hand-laid round leaves the barrel (unit): along the barrel scattered by
/// the gun's dispersion and the sea (σ as [`air_struck`]'s, across and up).
fn scattered(round: &Round<'_>) -> DVec3 {
    let dir = round.los * round.e.cos() + DVec3::Y * round.e.sin();
    let sigma = (ballistics::BASE_ANGULAR_SIGMA
        + ballistics::SEA_ANGULAR_SIGMA * round.sea.max(0.0))
        / round.crew.clamp(0.5, 2.0);
    let up = round.perp.cross(dir).normalize_or(DVec3::Y);
    (dir + round.perp * (normal(round.draws[1], round.draws[2]) * sigma)
        + up * (normal(round.draws[3], round.draws[4]) * sigma))
        .normalize_or(dir)
}

/// One round as laid: from `origin` along `los` (horizontal; `perp` to its right) at
/// elevation `e`, the gun, its reach, the sea and crew factors and the round's draws.
#[derive(Clone, Copy)]
struct Round<'a> {
    origin: DVec3,
    los: DVec3,
    perp: DVec3,
    e: f64,
    gun: &'a GunParams,
    reach: f64,
    sea: f64,
    crew: f64,
    draws: &'a [f64; 8],
}

/// The aircraft a round laid along `los` at elevation `e` is laid at: the nearest whose
/// position after the time of flight lies within [`HAND_AIR_GATE`] × (its presented radius
/// plus a fused round's burst radius) of the round's path. Such a round flies as a real
/// shell, which decides whether it strikes (`flak`).
fn air_struck(
    state: &SimState,
    id: UnitId,
    round: &Round<'_>,
    fused: bool,
    damage: AmmoDamage,
) -> Option<Struck> {
    let Round {
        origin,
        los,
        e,
        gun,
        reach,
        ..
    } = *round;
    let dir = los * e.cos() + DVec3::Y * e.sin();
    let mut best: Option<Struck> = None;
    for t in state.live_ids() {
        let u = &state.units[t.index()];
        if t == id || !u.alive || u.kind != UnitKind::Aircraft {
            continue;
        }
        let tb = state.bodies[t.index()];
        let tv = tb.forward() * tb.speed + DVec3::Y * tb.vertical_speed;
        let time = gun.table.time_to((tb.position - origin).length());
        let future = tb.position + tv * time;
        let rel = future - origin;
        let along = rel.dot(dir);
        if along <= 0.0 || along > reach {
            continue;
        }
        // The round's point at that distance, dropped by gravity over its flight.
        let round = dir * along - DVec3::Y * 0.5 * ballistics::G * time * time;
        let miss = (rel - round).reject_from(dir).length();
        let radius = flak::presented_radius(state, t) + if fused { damage.max_radius } else { 0.0 };
        if miss <= HAND_AIR_GATE * radius && best.as_ref().is_none_or(|b| along < b.along) {
            best = Some(Struck {
                along,
                target: t,
                outcome: ShellOutcome::Aircraft,
                end: future,
                time,
            });
        }
    }
    best
}

/// A trajectory from the elevation: range to the water (m), time of flight (s), angle of
/// descent (rad), or `None` above the table (past the angle of maximum range: a round at
/// aircraft).
fn trajectory(gun: &GunParams, e: f64) -> Option<(f64, f64, f64)> {
    if e < FLAT_FIRE {
        // From the muzzle's height, drag-free: h + v t sin e − g t²/2 = 0.
        let v = gun.muzzle_speed.max(1.0);
        let (vs, vc) = (v * e.sin(), v * e.cos());
        let t = (vs + (vs * vs + 2.0 * ballistics::G * MUZZLE_HEIGHT).sqrt()) / ballistics::G;
        let descent = (ballistics::G * t - vs).atan2(vc);
        return Some((vc * t, t, descent));
    }
    let pts = &gun.table.points;
    let last = pts.last()?;
    if e > last.elevation + 1e-9 {
        return None;
    }
    let k = pts.iter().position(|p| p.elevation >= e)?;
    if k == 0 {
        let p = pts[0];
        return Some((p.range, p.time, p.descent));
    }
    let (a, b) = (pts[k - 1], pts[k]);
    let f = (e - a.elevation) / (b.elevation - a.elevation).max(1e-12);
    let lerp = |x: f64, y: f64| x + (y - x) * f;
    Some((
        lerp(a.range, b.range),
        lerp(a.time, b.time),
        lerp(a.descent, b.descent),
    ))
}

/// The round's height above the water (m) at `x` m along the line of fire, for a
/// trajectory of range `r` leaving at `e` and falling at `d`: a cubic with those slopes
/// at both ends, from the muzzle's height to the water.
fn height_at(x: f64, r: f64, e: f64, d: f64) -> f64 {
    let r = r.max(1.0);
    let a = e.tan() / r;
    let b = (d.tan() / r - a) / r;
    MUZZLE_HEIGHT * (1.0 - x / r) + x * (r - x) * (a + b * x)
}

/// The first ship or surfaced boat whose outline the round's fall crosses: it strikes the
/// side (its height at the near face within the hull) or comes down on the deck (above at
/// the near face, below the top at the far face).
fn surface_struck(
    state: &SimState,
    id: UnitId,
    round: &Round<'_>,
    kind: AmmoKind,
) -> Option<Struck> {
    let Round {
        origin,
        los,
        perp,
        e,
        gun,
        sea,
        crew,
        draws,
        ..
    } = *round;
    let (range, time, descent) = trajectory(gun, e)?;
    let sigma = dispersion(range, sea, 0.0, time, crew);
    let range = range + normal(draws[0], draws[1]) * sigma.along;
    let lateral = normal(draws[2], draws[3]) * sigma.lateral;
    let lowest = if matches!(kind, AmmoKind::HighExplosive | AmmoKind::AntiAircraft) {
        0.0
    } else {
        -UNDERWATER_HIT
    };
    let flat = DVec3::new(origin.x, 0.0, origin.z);
    let mut best: Option<Struck> = None;
    for t in state.live_ids() {
        let u = &state.units[t.index()];
        if t == id || !u.alive || !matches!(u.kind, UnitKind::Ship | UnitKind::Submarine) {
            continue;
        }
        if u.kind == UnitKind::Submarine && !surfaced_boat(state, t) {
            continue;
        }
        let tb = state.bodies[t.index()];
        let rel0 = tb.position - flat;
        let along0 = rel0.dot(los);
        if along0 <= 0.0 || along0 > range + 500.0 {
            continue;
        }
        let t_at = time * (along0 / range.max(1.0)).clamp(0.0, 1.0);
        let future = tb.position + tb.forward() * tb.speed * t_at;
        let rel = future - flat;
        let along_c = rel.dot(los);
        let off = lateral - rel.dot(perp);
        let (l, b) = state.class_of(t).length_beam();
        let fwd = tb.forward();
        let aspect = fwd.dot(perp).abs();
        let half_width = 0.5 * (l * aspect + b * (1.0 - aspect));
        if off.abs() > half_width {
            continue;
        }
        let half_depth = 0.5 * (l * (1.0 - aspect) + b * aspect);
        let top = match u.kind {
            UnitKind::Submarine => {
                let tower = match &state.class_of(t).params {
                    ClassParams::Submarine(p) => p.tower_height(),
                    _ => crate::physics::params::TOWER_HEIGHT,
                };
                if off.abs() <= tower_half_span(fwd.dot(perp)) {
                    tower
                } else {
                    BOAT_DECK
                }
            }
            _ => state
                .damage
                .hull(t)
                .map_or(5.0, |h| SHIP_TARGET_HEIGHT * h.height),
        };
        let (near, far) = ((along_c - half_depth).max(0.0), along_c + half_depth);
        let (z_near, z_far) = (
            height_at(near, range, e, descent),
            height_at(far, range, e, descent),
        );
        if z_near < lowest || z_far > top {
            continue;
        }
        // The side if the round is below the top at the near face, else where it comes
        // down through the top.
        let (x, z) = if z_near <= top {
            (near, z_near)
        } else {
            let f = (z_near - top) / (z_near - z_far).max(1e-9);
            (near + f * (far - near), top)
        };
        if best.as_ref().is_some_and(|s| s.along <= x) {
            continue;
        }
        let point = flat + los * x + perp * lateral + DVec3::Y * z;
        let right = DVec3::new(tb.heading.cos(), 0.0, tb.heading.sin());
        let d = point - future;
        let local = DVec3::new(
            d.dot(fwd).clamp(-0.5 * l, 0.5 * l),
            z,
            d.dot(right).clamp(-0.5 * b, 0.5 * b),
        );
        best = Some(Struck {
            along: x,
            target: t,
            outcome: ShellOutcome::Hull { local },
            end: point,
            time: time * (x / range.max(1.0)).clamp(0.0, 1.0),
        });
    }
    best
}

/// Where a round that meets nothing ends: in the water at its range, or (laid above the
/// table: at aircraft) bursting at the gun's reach along its line.
fn miss(round: &Round<'_>) -> (ShellOutcome, DVec3, f64) {
    let Round {
        origin,
        los,
        perp,
        e,
        gun,
        reach,
        sea,
        crew,
        draws,
    } = *round;
    match trajectory(gun, e) {
        Some((range, time, _)) => {
            let sigma = dispersion(range, sea, 0.0, time, crew);
            let range = range + normal(draws[0], draws[1]) * sigma.along;
            let lateral = normal(draws[2], draws[3]) * sigma.lateral;
            let p = origin + los * range + perp * lateral;
            (ShellOutcome::Water, DVec3::new(p.x, 0.0, p.z), time)
        }
        None => {
            let dir = los * e.cos() + DVec3::Y * e.sin();
            let time = gun.table.time_to(reach);
            (ShellOutcome::Air, origin + dir * reach, time)
        }
    }
}
