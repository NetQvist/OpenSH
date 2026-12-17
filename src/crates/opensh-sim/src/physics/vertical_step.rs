//! The submarine's vertical plane per tick ([`step_vertical`]): order timing, ballast and
//! the dive tank, trim and pumps, planes and pitch, and the vertical motion (part of
//! [`super`]; the model's pure functions are in [`super::vertical`]).

use super::*;

/// The vertical plane (`vertical`): ballast, the dive tank and compressed air, the planes
/// (the bow planes steer the depth, [`vertical::bow_plane_share`]; the stern planes the
/// hull's angle, [`vertical::stern_plane_share`]) and the buoyancy drift.
///
/// `wash`: the screws' wash speed ([`model::wash_speed`]) for the stern planes
/// ([`handling::SubmarineHandling::plane_flow`]).
pub(super) fn step_vertical(
    p: &SubmarineParams,
    row: &mut Row,
    body: &mut Body,
    hurt: Hurt,
    wash: f64,
) {
    let s = setup(p, row, body, &hurt, wash);
    ballast(&s, row, &hurt);
    let t = trim(&s, row, body, &hurt);
    planes(&s, &t, row, body, &hurt);
    motion(&s, &t, row, body);
}

/// What the phases of [`step_vertical`] share: the boat's constants and this tick's depth,
/// plane flows, order timing and target.
#[derive(Clone, Copy)]
struct Phase<'a> {
    p: &'a SubmarineParams,
    vert: vertical::Vertical,
    depth: f64,
    /// Water flow over the bow and stern planes, and their sum as rigged.
    flows: [f64; 2],
    plane_flow: f64,
    /// A new depth order has not yet reached the planes.
    holding: bool,
    /// The ordered keel depth (clamped) and the reference depth aimed at.
    to: f64,
    target: f64,
    /// The order means the surface: shallower than the surfaced draught, or at or
    /// shallower than the submerged draught with the keel that shallow
    /// (twoteam/diving_spec_two_team.md 1.5, 5.1 (A)).
    surfacing: bool,
    /// The share of full the main ballast is ordered to (2.3 (A)).
    main: f64,
    diving: f64,
    keel: f64,
    /// The boat's vertical speed (m/s, + = up) and speed through the water (m/s).
    w: f64,
    speed: f64,
}

/// Order timing, the silent-running creep, the target depth and the bow planes' rigging.
fn setup<'a>(
    p: &'a SubmarineParams,
    row: &mut Row,
    body: &Body,
    hurt: &Hurt,
    wash: f64,
) -> Phase<'a> {
    use vertical as v;
    let ship = &p.ship;
    let vert = v::Vertical::new(
        ship.mass,
        p.submerged_mass,
        ship.hull.length,
        ship.hull.beam,
    );
    let depth = body.depth();
    let keel = p.keel_depth(body);
    // The stern planes in the screws' wash, the bow planes once rigged out.
    let flows = p.handling.plane_flows(body.speed, wash);
    let plane_flow = flows[1] + flows[0] * dive::bow_force(row.bow_out);
    // Until a new depth order reaches the planes they stay where they are (the dead time
    // of `orders::PLANES_DELAY`). Under water the vents and the air answer the order at
    // once; on the surface the dive itself (opening the vents) waits with the planes.
    let holding = row.planes_wait > 0.0;
    if holding {
        row.planes_wait -= DT;
    }
    if row.blow_wait > 0.0 {
        row.blow_wait -= DT;
    }
    // A data set's silent-running creep: rigged for silent running with the gauge below
    // the seepage depth, the ordered depth itself grows slowly by speed band, to 300 m
    // (twoteam/diving_spec_two_team.md 11.5 (A?)).
    if let Some(below) = hurt.creep_below
        && keel > below
        && !row.blowing
        && row.helm.ordered_depth > 0.0
        && row.helm.ordered_depth < v::CREEP_MAX_DEPTH
    {
        row.helm.ordered_depth =
            (row.helm.ordered_depth + v::creep_rate(body.speed) * DT).min(v::CREEP_MAX_DEPTH);
    }
    let ordered = if holding && SubmarineParams::surfaced(body) {
        row.planes_target
    } else {
        row.helm.ordered_depth
    };
    let to = ordered.clamp(MIN_ORDER, p.depths.max);
    let surfacing = to <= p.surfaced_draught() || p.at_hull_order(to, keel);
    let target = if surfacing {
        0.0
    } else {
        p.depths.reference_depth(to).max(0.0)
    };
    // "Maintain current depth" keeps the main ballast as it is shallower than the
    // submerged draught and fills it below; any other order sets its share
    // (twoteam/diving_spec_two_team.md 2.3 (A)); an order that counts as "surface" (1.5)
    // empties it (*our reading*: a boat ordered between the two draughts does not ride
    // low, so a boat spawned surfaced stays at her trim; 1.5's part-flooded ballast is A?).
    let main = if surfacing && !row.maintain {
        0.0
    } else if row.maintain {
        if keel < p.submerged_depth() {
            row.flood
        } else {
            1.0
        }
    } else {
        p.ballast_share(to)
    };
    let diving = hurt.diving.max(0.0);
    // The bow planes rig out for any dive and stay out submerged or while the main
    // ballast holds water; surfaced with the surface ordered they fold once level and dry
    // (twoteam/diving_spec_two_team.md 3.7 (A)).
    row.bow_out = dive::rig_bow_planes(
        row.bow_out,
        row.crash || !surfacing || !SubmarineParams::surfaced(body),
        row.planes[0],
        row.flood,
        DT,
    );
    Phase {
        p,
        vert,
        depth,
        flows,
        plane_flow,
        holding,
        to,
        target,
        surfacing,
        main,
        diving,
        keel,
        w: body.vertical_speed,
        speed: body.speed,
    }
}

/// The bow planes' share of the path angle, the hull's angle the rest ([`planes`]; *our
/// reading* of twoteam/diving_spec_two_team.md 3.1 (A)).
const PATH_BOW_SHARE: f64 = 0.5;

/// A tank counts as exactly at its share within this (the blow lands on it).
const TANK_AT_HALF: f64 = 1.0e-9;

/// No order is shallower than this (m; twoteam/diving_spec_two_team.md 1.2 (A)).
pub(super) const MIN_ORDER: f64 = 0.1;

/// The compressed air's pressure now (atm): the store's share of its full pressure, or
/// always full without the realism option (twoteam/diving_spec_two_team.md 5.3, 5.5 (A)).
fn store_pressure(row: &Row, hurt: &Hurt) -> f64 {
    if hurt.air_limited {
        vertical::AIR_STORE_PRESSURE * row.air
    } else {
        vertical::AIR_STORE_PRESSURE
    }
}

/// Blows `kg` of water with compressed air at keel depth `keel`: the store pays in
/// proportion to the volume and the sea pressure ([`vertical::air_cost`]); returns the kg
/// it could pay for.
fn pay_air(row: &mut Row, hurt: &Hurt, kg: f64, keel: f64, reserve: f64) -> f64 {
    if !hurt.air_limited || kg <= 0.0 {
        return kg.max(0.0);
    }
    let cost = vertical::air_cost(kg, keel, reserve);
    let share = if cost > 0.0 {
        (row.air / cost).min(1.0)
    } else {
        1.0
    };
    row.air = (row.air - cost * share).max(0.0);
    kg * share
}

/// Main ballast (flooding, the emergency's fast blow, the ordinary blow by air and the
/// diesels' exhaust), the dive tank and the compressors.
fn ballast(s: &Phase, row: &mut Row, hurt: &Hurt) {
    use vertical as v;
    let Phase {
        p,
        vert,
        main,
        diving,
        keel,
        ..
    } = *s;
    let reserve = vert.reserve.max(1.0);
    if row.flood < main {
        // The vents let water in at `ManBT_flood_speed` times the sea pressure's share, a
        // crash dive and an ordinary dive alike (twoteam/diving_spec_two_team.md 2.2 (A)).
        row.flood =
            (row.flood + diving * DT * dive::flood_share(keel) / p.handling.flood_time).min(main);
    } else if row.flood > main && row.blow_wait <= 0.0 {
        // An emergency blow first blows at the store's full pressure at any depth, until
        // the main ballast passes its line (twoteam/diving_spec_two_team.md 5.2 (A)).
        let fast = row.fast_blow.filter(|&to| row.flood > to);
        if fast.is_none() {
            row.fast_blow = None;
        }
        let kg = if let Some(to) = fast {
            let rate = v::air_blow_rate(store_pressure(row, hurt), keel);
            let want = (rate * DT).min((row.flood - to.max(main)) * reserve);
            pay_air(row, hurt, want * diving.min(1.0), keel, reserve)
        } else {
            // The ordinary blow (5.1 (A)): the diesels' exhaust once they run near the
            // surface, in proportion to their throttle; compressed air at no more than
            // 12 atm only within 2.5 × the submerged draught, and not while the exhaust
            // gives more than 300 l/s.
            let exhaust = if row.diesels && keel < v::EXHAUST_DEPTH {
                v::EXHAUST_RATE * row.throttle.abs().min(1.0)
            } else {
                0.0
            };
            let air = if keel < v::AIR_BLOW_LINE * p.submerged_depth()
                && exhaust <= v::EXHAUST_AIR_STOP
            {
                let supply = store_pressure(row, hurt).min(v::ORDINARY_BLOW_PRESSURE);
                v::air_blow_rate(supply, keel) * diving.min(1.0)
            } else {
                0.0
            };
            let room = (row.flood - main) * reserve;
            let by_exhaust = (exhaust * DT).min(room);
            let by_air = (air * DT).min(room - by_exhaust);
            by_exhaust + pay_air(row, hurt, by_air, keel, reserve)
        };
        // Landing exactly on the share (the bow planes fold only with the ballast dry).
        let left = row.flood - kg / reserve;
        row.flood = if left - main < TANK_AT_HALF {
            main
        } else {
            left
        };
    }
    if s.surfacing || row.flood >= 1.0 {
        row.crash_vents = false;
    }
    dive_tank(s, row, hurt);
    // The compressor runs whenever she counts as surfaced (the keel above the engines'
    // line, or on the snorkel), whether the diesels drive or not, a damaged one at its
    // health's share (twoteam/diving_spec_two_team.md 5.4 (A)).
    if keel <= p.engines_line() || row.snorkelling {
        let reserve = p.submerged_mass - p.ship.mass;
        row.air = (row.air + DT * v::air_recharge(reserve) * hurt.compressor).min(1.0);
    }
}

/// The dive (negative) tank this tick (a step of [`ballast`]): in its fast mode through
/// the vent and with compressed air, otherwise by the pumps towards the depth keeping's
/// wanted fill (twoteam/diving_spec_two_team.md 2.4, 3.5, 4.4 (A)).
fn dive_tank(s: &Phase, row: &mut Row, hurt: &Hurt) {
    use vertical as v;
    let Phase {
        vert,
        holding,
        to,
        surfacing,
        keel,
        ..
    } = *s;
    let volume = vert.dive_tank_volume().max(1.0);
    let w = s.w;
    if row.fast_tank {
        // A crash dive steers the depth with it: flooded or blown in proportion to the
        // depth error and the vertical speed, back to half as she nears the depth; the
        // reset of "maintain" or an emergency blow bring it back to half at the full rate
        // (an emergency only lowers it).
        let flow = if row.crash {
            dive::fast_tank_flow(to - keel, w)
        } else if row.blowing {
            -1.0
        } else {
            (dive::DIVE_TANK_TRIM - row.negative).signum()
        };
        let trim = dive::DIVE_TANK_TRIM;
        if flow > 0.0 && (row.crash || row.negative < trim) {
            let full = if row.crash { 1.0 } else { trim };
            let kg = flow * v::DIVE_VENT_RATE * dive::flood_share(keel) * DT;
            row.negative = (row.negative + kg / volume).min(full);
        } else if flow < 0.0 && row.negative > trim {
            let rate = -flow * v::air_blow_rate(store_pressure(row, hurt), keel);
            let want = (rate * DT).min((row.negative - trim) * volume);
            let kg = pay_air(row, hurt, want, keel, vert.reserve);
            row.negative = (row.negative - kg / volume).max(trim);
        }
        // Back at exactly half the boat returns to ordinary depth keeping (4.4 (A)).
        if (row.negative - trim).abs() < TANK_AT_HALF && (flow < 0.0 || !row.crash) {
            row.fast_tank = false;
            row.tank_wanted = trim;
        }
        return;
    }
    if surfacing && keel <= s.p.submerged_depth() {
        // At the surface the dive tank is set back to half (1.5 (A)); on the way up the
        // surfacing order has it emptied by the pumps (5.1 (A)).
        row.tank_wanted = dive::DIVE_TANK_TRIM;
    } else if !holding {
        row.tank_wanted = dive::ordinary_tank_wanted(row.tank_wanted, to - keel, w, s.speed, keel);
    }
    // The pumps fill and empty it, slowly; too deep for them it floods through its vent.
    let pumps = v::dive_pump_rate(keel) * hurt.pumps.clamp(0.0, 1.0);
    let gap = row.tank_wanted - row.negative;
    if pumps > 0.0 {
        row.negative += gap.clamp(-pumps * DT / volume, pumps * DT / volume);
    } else if gap > 0.0 {
        let kg = v::DIVE_VENT_RATE * dive::flood_share(keel) * DT;
        row.negative = (row.negative + kg / volume).min(row.tank_wanted);
    }
}

/// The trim of [`trim`]: the pitch inertia, the out-of-trim weight and the buoyancy drift.
struct Trim {
    inertia: f64,
    trim: f64,
    drift: f64,
}

/// The reference depth the planes steer for: the crash dive's depth while an order that
/// ended it waits for the planes, the surface (the deck out) when surfacing, else the
/// target.
fn aim(s: &Phase, row: &Row) -> f64 {
    let p = s.p;
    if crash_levelling(s, row) {
        p.depths
            .reference_depth(row.planes_target.clamp(MIN_ORDER, p.depths.max))
    } else if s.surfacing {
        -vertical::AWASH_DEPTH
    } else {
        s.target
    }
}

/// The trim tanks and pumps against damage water, and the resulting drift.
fn trim(s: &Phase, row: &mut Row, body: &Body, hurt: &Hurt) -> Trim {
    use vertical as v;
    let Phase {
        p,
        vert,
        depth,
        target,
        surfacing,
        ..
    } = *s;
    // A heavier hull pitches slower (yaw/pitch inertia; never quicker than the VIIC).
    let inertia = p.handling.yaw_inertia.max(1.0);
    // Which way the depth keeping wants her (+ = up): the bow planes' law.
    let wanted = v::bow_plane_share(aim(s, row) - depth, body.vertical_speed);
    // No suction of the waves pulls her up near the surface and nobody trims for one
    // (twoteam/diving_spec_two_team.md 10.3 (A?)). The crew's pumps work against damage
    // water (not while running silent; the pumps lose rate with depth and with their
    // damage). Damage water pumped overboard leaves the damage model's compartments.
    let damage_water = hurt.heavy * vert.reserve;
    let limit = crate::damage::SILENT_PUMP_LIMIT;
    let slip = depth - target;
    row.pumps_anyway = hurt.silent
        && if row.pumps_anyway {
            slip > 0.25 * v::SILENT_PUMP_SLIP || hurt.heavy > 0.5 * limit
        } else {
            slip > v::SILENT_PUMP_SLIP || hurt.heavy > limit
        };
    row.pumping = false;
    if !surfacing && depth >= v::AWASH_DEPTH && (!hurt.silent || row.pumps_anyway) {
        let tanks = v::TRIM_CAPACITY * vert.mass;
        let wanted = (-damage_water).clamp(-damage_water - tanks, tanks);
        row.pumped = if !row.trimmed {
            // Spawned trimmed, not for damage water.
            0.0
        } else if wanted > row.pumped {
            // Taking water in is quick (flood valves); pumping out is slow.
            model::approach(row.pumped, wanted, v::TRIM_FLOOD_RATE * DT)
        } else {
            let before = row.pumped;
            let after = model::approach(row.pumped, wanted, v::pump_rate(depth) * hurt.pumps * DT);
            let out = before - after;
            row.pumping = out > 0.0;
            // What goes overboard of the damage water is taken from the compartments
            // (`damage`), so the pumped account keeps only the trim-tank share.
            let removed = out.min(damage_water).max(0.0);
            row.pumped_out += removed / vert.reserve.max(1.0);
            after + removed
        };
    }
    row.trimmed = true;
    // Out of trim: the water carried (+ = heavy); the hull's and planes' lift carries it
    // where it works against the depth keeping.
    let mut trim =
        damage_water + row.pumped + dive::dive_tank_weight(row.negative, vert.negative_weight());
    if !surfacing && depth >= v::AWASH_DEPTH && (-trim).signum() != wanted.signum() {
        trim = trim.signum() * (trim.abs() - vert.lift(body.speed)).max(0.0);
    }
    let drift = vert.drift(vert.buoyancy(depth, row.flood, trim));
    Trim {
        inertia,
        trim,
        drift,
    }
}

/// A depth order has ended a crash dive but not yet reached the planes: the planesmen
/// still level her off for the crash dive's depth (`Row::planes_target`).
fn crash_levelling(s: &Phase, row: &Row) -> bool {
    row.crash_hold && !row.crash && s.holding
}

/// The planes, the path angle and the hull's pitch: the bow planes steer the depth, the
/// stern planes the hull's angle (twoteam/diving_spec_two_team.md 3.2, 3.3, 3.4 (A)).
fn planes(s: &Phase, t: &Trim, row: &mut Row, body: &mut Body, hurt: &Hurt) {
    use vertical as v;
    let Phase {
        p,
        depth,
        flows,
        plane_flow,
        holding,
        surfacing,
        diving,
        ..
    } = *s;
    let Trim { inertia, drift, .. } = *t;
    // While a crash dive is on the planesmen keep steering for its depth until a new order
    // reaches them.
    if row.crash {
        row.crash_hold = true;
    } else if !holding {
        row.crash_hold = false;
    }
    let levelling = crash_levelling(s, row);
    let held = holding && !levelling;
    let authority = hurt.planes * diving.min(1.0);
    let (mut down, mut up) = v::path_limits(plane_flow, authority);
    if depth < v::AWASH_DEPTH {
        let afloat = v::afloat_pitch(row.flood);
        down = down.min(afloat);
        up = up.min(afloat);
    }
    let error = aim(s, row) - depth;
    // At the surface (the keel no deeper than the submerged draught) the planes go to
    // level (1.5 (A)).
    let at_surface = surfacing && s.keel <= p.submerged_depth();
    let wanted_pitch = if at_surface {
        0.0
    } else {
        v::ordered_pitch(error)
    };
    let (mut bow, mut stern) = if at_surface {
        (0.0, 0.0)
    } else {
        (
            v::bow_plane_share(error, body.vertical_speed),
            v::stern_plane_share(wanted_pitch, body.pitch),
        )
    };
    // Going astern the pairs swap tasks, the senses reversed (3.4 (A)).
    let astern = body.speed < 0.0;
    if astern {
        (bow, stern) = (-stern, -bow);
    }
    let rate = authority.clamp(v::PITCH_RATE_FLOOR, 1.0);
    let bow = if row.bow_out < 1.0 {
        0.0
    } else if held {
        row.planes[0]
    } else {
        MAX_PLANE_ANGLE * bow
    };
    let stern = if held {
        row.planes[1]
    } else {
        MAX_PLANE_ANGLE * stern
    };
    row.planes = [
        dive::slew(row.planes[0], bow, dive::BOW_PLANE_RATE * rate, DT),
        dive::slew(row.planes[1], stern, dive::STERN_PLANE_RATE * rate, DT),
    ];
    // The path follows the bow planes and the hull's angle together (the two pairs act
    // together, twoteam/diving_spec_two_team.md 3.1 (A); half each is *our reading*, so the
    // bow planes come back to level while she still sinks on her angle, as observed near
    // the crash depth); with the bow planes not yet rigged out the stern planes alone,
    // astern the stern planes steer the depth (3.4 (A)).
    let set = if plane_flow <= 0.0 {
        0.0
    } else if astern {
        -row.planes[1] / MAX_PLANE_ANGLE
    } else if row.bow_out >= 1.0 && flows[0] > 0.0 {
        // The hull's share against the angle she settles at for a full order.
        let settled = v::ORDERED_PITCH * v::hull_settle(flows[1] * authority);
        PATH_BOW_SHARE * row.planes[0] / MAX_PLANE_ANGLE
            + (1.0 - PATH_BOW_SHARE) * body.pitch / settled.max(v::AFLOAT_PITCH_MIN)
    } else {
        row.planes[1] / MAX_PLANE_ANGLE
    }
    .clamp(-1.0, 1.0);
    let mut path_target = if set >= 0.0 { set * up } else { set * down };
    // The planes take the out-of-trim drift off the angle so she changes depth no faster
    // than the observed 1.2 m/s (`vertical::MAX_DEPTH_RATE`; the spec leaves the planes'
    // power open, the recorded dives decide it).
    let u = body.speed.abs();
    if u > v::PLANE_MIN_SPEED {
        let lo = ((-v::MAX_DIVE_RATE - drift) / u).clamp(-1.0, 1.0).asin();
        let hi = ((v::MAX_DEPTH_RATE - drift) / u).clamp(-1.0, 1.0).asin();
        path_target = path_target.clamp(lo.min(hi), hi.max(lo));
    }
    let pitching = authority / inertia;
    row.path = v::pitch_step(row.path, path_target, pitching, dive::PATH_TAU, DT);
    // The hull settles short of the stern planes' ordered angle: the shorter the slower
    // she goes and the weaker her stern planes (3.3 (A)); held while the order waits.
    let hull = if held {
        body.pitch
    } else {
        wanted_pitch * v::hull_settle(flows[1] * authority)
    };
    // Near the surface she pitches about her stern: the bow goes down no further than
    // keeps the screws under, in a seaway under the troughs (the observer, 2026-12-13: the
    // stern never rears out while the bow is still up).
    let mut stern_cap = v::stern_pitch_cap(depth, p.screws, hurt.sea.0);
    // Hanging at the awash depth on her last reserve the waterplane keeps the hull within
    // the afloat angle, though the path may dip under for a moment ([`v::afloat`]).
    if v::afloat(depth, row.flood, surfacing) {
        stern_cap = stern_cap.min(v::afloat_pitch(row.flood));
    }
    body.pitch = v::pitch_step(body.pitch, hull.max(-stern_cap), pitching, DT, DT);
}

/// The vertical speed and position, and the end of a blow or a crash dive.
fn motion(s: &Phase, t: &Trim, row: &mut Row, body: &mut Body) {
    use vertical as v;
    let Phase { p, vert, depth, .. } = *s;
    let Trim { trim, drift, .. } = *t;
    // Floating (deck not yet under): the planes only add their lift to the buoyancy (all
    // of it at the largest afloat angle); under water the boat glides along its path.
    let rate = if depth < v::AWASH_DEPTH {
        let planes = vert.lift(body.speed) * row.path.sin() / v::AFLOAT_PITCH_MAX.sin();
        vert.drift(vert.buoyancy(depth, row.flood, trim) + planes)
    } else {
        v::plane_rate(body.speed, row.path) + drift
    };
    body.vertical_speed = model::lag(body.vertical_speed, rate, model::VERTICAL_TAU, DT);
    advance(body, true);
    if body.position.y > v::AWASH_DEPTH {
        body.position.y = v::AWASH_DEPTH;
        body.vertical_speed = body.vertical_speed.min(0.0);
    }
    if row.blowing && SubmarineParams::surfaced(body) && body.pitch.abs() < 1f64.to_radians() {
        row.blowing = false;
    }
    if row.crash && (p.keel_depth(body) - v::crash_level(&p.depths)).abs() < model::CRASH_REACHED {
        row.crash = false;
    }
}
