//! Per-tick upkeep: a boat's leaks, pumps and crush depth, and the flooding of every hull
//! (part of [`super`]). A ship's flooding reads her pose from her buoyant body
//! (`physics::ship_body`) and publishes her water as load points (`damage::loads`); it never
//! writes her pose.

use super::*;

/// Passes the damage the boat's locations took since the last tick on to the men in them
/// (`crew::Crew::hit_by_damage`: every kind of damage, shells, charges, collisions, grounding).
fn hurt_crew(state: &mut SimState, id: UnitId) {
    let shares = std::mem::take(&mut state.damage.rows[id.index()].crew_share);
    if shares.iter().all(|&s| s <= 0.0) {
        return;
    }
    let (seed, tick) = (state.seed, state.tick);
    let Some(crew) = state.crew.get_mut(id) else {
        return;
    };
    for (loc, &share) in shares.iter().enumerate() {
        let Some(place) = equipment::location_of_index(loc) else {
            continue;
        };
        crew.hit_by_damage(place, share, |man| {
            unit_random(
                seed,
                tick,
                id,
                Stream::Wound.salt() ^ (1 << 40) ^ ((loc as u64) << 20) ^ u64::from(man),
            )
        });
    }
}

/// Per tick for a live submarine: the crew stops leaks, the pumps work, and below the
/// crush depth the pressure damages the hull.
pub(super) fn boat_upkeep(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    if !state.damage.rows[i].hull.is_some_and(|h| h.submarine) {
        return;
    }
    // Damage control: leaks sealed, flood water cleared and repairs by the local crews and
    // the team (none while silent, manual, unless the boat must pump, `physics`).
    repair::upkeep(state, id, events);
    hurt_crew(state, id);
    // Drawn once for the mission; a loaded game draws again at the save time (8.5 (A?)).
    if state.damage.rows[i].crush_spread.0.is_none() {
        state.damage.rows[i].crush_spread = Drawn(Some(crush_spread(state, id)));
    }
    let crush = state.damage.crush_depth(id);
    // The centre of gravity's height above the keel datum: the `.sim`'s `gc_height`
    // (*data*), else half the surfaced draught (`physics::vertical::gc_height`).
    let gc = match &state.class_of(id).params {
        ClassParams::Submarine(p) => crate::physics::vertical::gc_height(p),
        _ => 0.0,
    };
    let body = state.bodies[i];
    let tick = state.tick;
    // The pumps move ballast and trim water only, never flood water (twoteam/
    // behaviour_spec_two_team.md 6.16 (A)): what `physics` counts as pumped is dropped.
    let _ = state.physics.take_pumped_out(id);
    let seepage = state
        .tuning
        .silent_seepage
        .filter(|_| state.sensors.acoustic.silent_running(id));
    let row = &mut state.damage.rows[i];
    let Some(hull) = row.hull.filter(|h| h.submarine) else {
        return;
    };
    // A data set's seepage while rigged for silent running deep (`tuning::SilentSeepage`;
    // stock none), shared out by the intact compartments' volumes.
    if let Some(s) = seepage
        && !row.broken
    {
        let water = s.inflow(keel_of(row, &body)) * DT;
        let room: f64 = (0..hull.compartments)
            .filter(|&c| !row.destroyed[c])
            .map(|c| row.capacity[c])
            .sum();
        if water > 0.0 && room > 0.0 {
            for c in (0..hull.compartments).filter(|&c| !row.destroyed[c]) {
                row.flooded[c] =
                    (row.flooded[c] + water * row.capacity[c] / room).min(row.capacity[c]);
            }
        }
    }
    row.pumping = false;
    let keel = keel_of(row, &body);
    // The hull wears by the depth of her centre of gravity: the keel datum less `gc_height`,
    // the depth the physics carries her weight at (`physics::vertical::sections_at`).
    let centre = keel - gc;
    if let Some(crush) = crush
        && centre > CRUSH_START * crush
    {
        // Straight-line wear from the start to the `.zon`'s `CrashSpeed` at the effective
        // crush depth and on beyond it; the wear lowers the crush depth, so she wears
        // faster and faster (twoteam/diving_spec_two_team.md 8.3 (A), corrected: no
        // further factor). `CrashSpeed` is in the `.zon` hull's own hit points.
        let start = CRUSH_START * crush;
        let share = row
            .hull_crush
            .map_or(CRUSH_SPEED_SHARE, |c| c.speed / c.hit_points);
        row.damage += hull.hit_points * share * (centre - start) / (crush - start).max(1.0) * DT;
        let warn = row
            .crush_warned
            .is_none_or(|t| (tick.0 - t.0) as f64 * DT >= CRUSH_WARNING_INTERVAL);
        if warn {
            row.crush_warned = Some(tick);
            events.push(SimEvent {
                tick,
                kind: SimEventKind::CrushDepth {
                    unit: id,
                    depth: keel,
                    crush,
                },
            });
        }
        if row.damage >= hull.hit_points && !row.broken {
            row.broken = true;
            row.damage = hull.hit_points;
            for c in 0..hull.compartments {
                row.inflow[c] += row.capacity[c] / BROKEN_FILL_TIME;
            }
        }
    }
}

/// Per tick for a live ship with a `.zon` hull record and hit points left (*reference*): her
/// hull wears once her centre of mass lies past the start of her effective crush depth
/// ([`ship_crush`]), and each flotation zone with a `Crash Depth` whose centre lies past the
/// start of its own limit is wrecked and holed by its crush ([`zone_crush`]). Both limits
/// shrink with her hit points, so a ship that settles as she loses them fails zone by zone.
/// Nothing once her hit points are spent (her death follows in [`flood`]).
pub(super) fn ship_upkeep(state: &mut SimState, id: UnitId) {
    let i = id.index();
    let Some(hull) = state.damage.rows[i].hull.filter(|h| !h.submarine) else {
        return;
    };
    let (Some(m), Some(record)) = (hull.ship, hull.record) else {
        return;
    };
    let body = state.bodies[i];
    let plan = state.damage.keel.plan(id);
    let row = &mut state.damage.rows[i];
    if row.damage >= hull.hit_points {
        return;
    }
    let share = (1.0 - row.damage / hull.hit_points).clamp(0.0, 1.0);
    if let Some(flood) = row.flood.as_mut()
        && let Some(plan) = plan.as_deref().filter(|_| flood.zoned())
    {
        for (k, (b, w)) in plan.boxes.iter().zip(flood.zones.iter_mut()).enumerate() {
            let Some(z) = plan.zone(k) else { continue };
            let depth = -crate::fire::world_position(&body, b.centre).y;
            let d = zone_crush(
                z.crash_depth,
                share,
                record.crash_speed,
                z.hit_points,
                depth,
            ) * DT;
            if d > 0.0 {
                w.wreck = (w.wreck + d).min(1.0);
                w.hole = (w.hole + d).min(1.0);
            }
        }
    }
    row.damage += ship_crush(&m, &record, &body, share) * HULL_POINT_HIT_POINTS * DT;
}

/// A ship's hull crush wear now (hit points of the data's scale a second, [`crush_wear`]):
/// her centre of mass (her model's `KG` above the keel, the keel at her draught below the
/// floating line) against her effective crush depth from her record's `CrashDepth` and the
/// `share` of her hit points left ([`crush_limit`]), at her record's `CrashSpeed`.
pub(super) fn ship_crush(
    m: &ship::ShipModel,
    record: &crate::physics::params::HullRecord,
    body: &Body,
    share: f64,
) -> f64 {
    let centre = m.draft - body.position.y - m.kg;
    crush_wear(
        record.crash_speed,
        crush_limit(record.crash_depth, share),
        centre,
    )
}

/// One tick of a ship's flotation zones ([`flotation`]): the blasts on their way reach their
/// zones, the holed zones fill while their lowest point is under the sea, and their water
/// goes into the compartments they span (`water`), on their side. True once the zones hold
/// all her reserve between them: she can no longer float, whatever room the compartments
/// have left.
pub(super) fn flood_zones(
    plan: &flotation::FloatPlan,
    flood: &mut ship::Flood,
    m: &ship::ShipModel,
    water: &mut [f64],
    body: &Body,
    pace: f64,
) -> bool {
    flotation::land(&mut flood.zones, DT);
    let wet = |b: &flotation::FloatBox| {
        let low = DVec3::new(b.centre.x, b.bottom(), b.centre.z);
        crate::fire::world_position(body, low).y < 0.0
    };
    let reserve = m.reserve();
    for (k, share) in flotation::fill(plan, &mut flood.zones, wet, DT, pace) {
        let b = &plan.boxes[k];
        // Model z runs aft; the compartments count forward of midships.
        let span = [-(b.centre.z + b.half.z), -(b.centre.z - b.half.z)];
        let side = (b.centre.x / (0.25 * m.beam)).clamp(-1.0, 1.0);
        flood.pour(m, water, span, share * reserve, side);
    }
    flotation::swamped(plan, &flood.zones)
}

/// Integrates flooding of a live unit and declares the unit lost when the physics says so
/// (ships: [`ship::Flood::loss`] on her buoyant body's pose, which the flooding reads
/// ([`ship::Flood::pose_from`]) and never writes; or her death once her hull's hit points are
/// spent, from any source: every zone of her hull is wrecked and she is lost by her flood
/// model's mode, else **break** if her hull broke, else **founder**; a ship whose keel broke
/// is lost [`super::keel::BREAK_LOSS_DELAY`] after the break; submarines: only once the
/// hull's hit points are spent, by blows or by the pressure below the crush depth: the water
/// in her rooms is weight the physics carries, [`DamageState::loads`], never a loss of its
/// own). A lost ship opens to the sea ([`ship::Flood::open_lost`]) and goes down on her own
/// body ([`Sinking::on_body`]); one broken with hull halves splits into them
/// ([`super::keel::Halves::split`]), one broken without them follows the break motion
/// ([`Sinking::broken`]).
pub(super) fn flood(state: &mut SimState, id: UnitId, events: &mut Vec<SimEvent>) {
    let i = id.index();
    let keel_loss = state.damage.keel.loss_due(id, state.tick);
    // A broken keel's loss waits for its delay (`keel::BREAK_LOSS_DELAY`).
    let keel_waits = state.damage.keel.is_broken(id) && !keel_loss;
    let sections = state.damage.keel.of(id).and_then(|k| k.break_z);
    let pace = sinking_pace(state);
    let opening = state
        .tunables
        .get(crate::tunables::Tunable::LostHullOpening);
    let plan = state.damage.keel.plan(id);
    let body = state.bodies[i];
    let row = &mut state.damage.rows[i];
    let Some(hull) = row.hull else { return };
    let mode = match (hull.ship, row.flood.as_mut()) {
        (Some(m), Some(flood)) => {
            // Her hit points spent (blows, fire, collisions, crush): she dies now, or once a
            // broken keel's delay has run.
            let dead = row.damage >= hull.hit_points && !keel_waits;
            if dead {
                row.damage = hull.hit_points;
                if let Some(p) = plan.as_deref().filter(|_| flood.zoned()) {
                    flotation::wreck_hull(p, &mut flood.zones);
                }
            }
            flood.pose_from(&body);
            let swamped = plan
                .as_deref()
                .filter(|_| flood.zoned())
                .is_some_and(|p| flood_zones(p, flood, &m, &mut row.flooded, &body, pace));
            if !dead && flood.holes.is_empty() && row.flooded.iter().all(|w| *w <= 0.0) {
                return;
            }
            flood.step_at(&m, &mut row.flooded, pace);
            let mode = match flood.loss(&m) {
                Some(mode) => mode,
                None if keel_loss => LossMode::Break,
                None if (swamped || dead) && flood.broken => LossMode::Break,
                None if swamped || dead => LossMode::Founder,
                None => return,
            };
            flood.open_lost(&m, opening);
            mode
        }
        _ => {
            // Water comes in through a room's hole only while its lowest point lies under
            // the sea, the same at any depth.
            mark_dry(row, &hull, &body);
            for c in 0..hull.compartments {
                let q = row.sea_inflow(c);
                row.flooded[c] = (row.flooded[c] + q * DT).min(row.capacity[c]);
            }
            if !row.broken {
                return;
            }
            LossMode::Founder
        }
    };
    row.loss = Some(mode);
    // The reference point's height with the keel on the sea floor, where one is known.
    let keel = row.depths.map_or(hull.dims.draft, |d| d.datum());
    let on_floor = state
        .seabed
        .depth_at(body.position.x, body.position.z)
        .map(|f| keel - f);
    row.sinking = Some(match (hull.ship, mode, sections) {
        (Some(m), LossMode::Break, Some(break_z)) => {
            // Model z runs aft: the seam lies −z forward of the reference point.
            let halves = super::keel::Halves::split(
                &m,
                -break_z,
                hull.hit_points,
                body.speed,
                body_motion(&body),
            );
            state.damage.keel.split(id, halves);
            Sinking::on_body(state.tick, &body, on_floor)
        }
        // Broken in two with no halves in her model: the break motion.
        (Some(_), LossMode::Break, None) => {
            Sinking::broken(state.seed, state.tick, id, &hull.dims, &body, on_floor)
        }
        (Some(_), ..) => Sinking::on_body(state.tick, &body, on_floor),
        (None, ..) => Sinking::start(state.seed, state.tick, id, &hull.dims, &body, on_floor),
    });
    state.units[i].alive = false;
    events.push(SimEvent {
        tick: state.tick,
        kind: SimEventKind::Sunk { unit: id },
    });
}

/// A body's calm pose as the ship body's motion (rates as the body has them: the vertical
/// speed; the pitch and roll rates are the physics' own).
pub(super) fn body_motion(body: &Body) -> crate::physics::ship_body::BodyMotion {
    crate::physics::ship_body::BodyMotion {
        heave: body.position.y,
        heave_rate: body.vertical_speed,
        pitch: body.pitch,
        roll: body.roll,
        ..Default::default()
    }
}

/// The pace of every flow of a ship's flooding: 1, or with the realism switch
/// `RealisticShipSinkingTime` and the OpenSH extra `realistic_damage_factors` both on 1 /
/// the tunable `damage.realistic_sinking_factor` ([`ship::REALISTIC_SINKING_FACTOR`],
/// *guess*). In Faithful the realism switch only counts toward the realism percentage.
pub(super) fn sinking_pace(state: &SimState) -> f64 {
    if state.realism.realistic_ship_sinking_time
        && state
            .fidelity
            .on(crate::fidelity::Switch::RealisticDamageFactors)
    {
        1.0 / state
            .tunables
            .get(crate::tunables::Tunable::RealisticSinkingFactor)
            .max(1e-9)
    } else {
        1.0
    }
}

/// Marks the boat rooms whose lowest point stands above the sea ([`Row::dry`]): the bottom of
/// each room's box (the hull box's, at both ends of its span along the hull) on the boat's
/// pitch.
fn mark_dry(row: &mut Row, hull: &Hull, body: &Body) {
    let n = row.spans.len();
    row.dry.resize(n, false);
    let (sin, cos) = body.pitch.sin_cos();
    for c in 0..n {
        row.dry[c] = row.spans[c].is_some_and(|[lo, hi]| {
            let low = |along: f64| body.position.y + along * sin - hull.dims.draft * cos;
            low(lo).min(low(hi)) >= 0.0
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::physics::{HullDims, ShipParams, SubmarineParams};
    use crate::state::{Body, ClassParams, Side, SimState, UnitClass, UnitId, UnitKind};
    use glam::DVec3;

    /// A VIIC-sized boat (300 m crush depth from her `MaxDepth`, gauge datum 4.8 m) whose
    /// centre of gravity lies `gc` above her keel.
    fn boat(gc: f64) -> (SimState, UnitId) {
        let mut state = SimState::new(5);
        let mut p = SubmarineParams {
            ship: ShipParams {
                hull: HullDims {
                    length: 67.1,
                    beam: 6.2,
                    draught: 4.8,
                },
                mass: 761.0e3,
                gc_height: gc,
                ..ShipParams::default()
            },
            submerged_mass: 865.0e3,
            sim_surfaced_draught: 4.8,
            submerged_draught: 6.4,
            ..SubmarineParams::default()
        };
        p.depths.keel = p.surfaced_draught();
        let class = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(p),
        });
        let id = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            class,
            false,
            Body::default(),
        );
        (state, id)
    }

    /// The hull's integrity after `seconds` with the boat's keel held at `keel` m.
    fn held(gc: f64, keel: f64, seconds: f64) -> f64 {
        let (mut state, id) = boat(gc);
        let mut events = Vec::new();
        for _ in 0..(seconds * crate::time::TICKS_PER_SECOND as f64) as usize {
            // Pinned, at rest (the physics would not take her there).
            state.bodies[id.index()] = Body {
                position: DVec3::new(0.0, -(keel - 4.8), 0.0),
                ..Body::default()
            };
            crate::step(&mut state, &[], &mut events);
        }
        state.damage.integrity(id)
    }

    /// The crush wear starts where the centre of gravity (the keel datum less `gc_height`)
    /// reaches seven tenths of the crush depth, not at half the surfaced draught.
    #[test]
    fn crush_wear_starts_at_the_centre_of_gravity_depth() {
        let (state, id) = boat(1.0);
        let start = super::CRUSH_START * state.damage.crush_depth(id).unwrap();
        // The centre of gravity half a metre short of the start: whole.
        assert_eq!(held(1.0, start + 1.0 - 0.5, 10.0), 1.0);
        // Half a metre past it: worn, though half the draught above the keel (2.4 m) would
        // still lie short of the start.
        assert!(held(1.0, start + 1.0 + 0.5, 10.0) < 1.0);
        // A higher centre of gravity lies shallower: the same keel wears it less.
        let keel = start + 3.0;
        assert!(held(2.4, keel, 10.0) > held(1.0, keel, 10.0));
    }
}
