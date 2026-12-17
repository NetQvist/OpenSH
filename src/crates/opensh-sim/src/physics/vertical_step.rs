//! The submarine's vertical plane per tick ([`step_vertical`]): order timing, ballast and
//! the dive tank, trim and pumps, planes and pitch, and the vertical motion (part of
//! [`super`]; the model's pure functions are in [`super::vertical`]).

use super::*;

/// The vertical plane (`vertical`): ballast, negative tank and HP air, planes-set pitch and
/// the buoyancy drift; the depth helmsman orders a vertical speed ([`vertical::helmsman_rate`]).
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
    ballast(&s, row, body, &hurt);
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
    /// The ordered depth (clamped) and the reference depth aimed at.
    to: f64,
    target: f64,
    surfacing: bool,
    diving: f64,
    keel: f64,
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
    // The stern planes in the screws' wash, the bow planes as far as rigged out.
    let flows = p.handling.plane_flows(body.speed, wash);
    let plane_flow = flows[1] + flows[0] * row.bow_out;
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
    // A data set's silent-running creep: sinking slowly past the ordered depth below the
    // seepage depth, the ordered depth on the gauge follows her down, so the crew does not
    // start the pumps (a fresh order further off is left alone).
    if let Some(below) = hurt.creep_below
        && !holding
        && !row.crash
        && !row.blowing
        && body.vertical_speed < 0.0
    {
        let keel = p.keel_depth(body);
        let past = keel - row.helm.ordered_depth;
        if keel > below
            && past > model::DEPTH_REACHED
            && past < model::DEPTH_REACHED + v::CREEP_WINDOW
        {
            row.helm.ordered_depth = keel;
        }
    }
    let ordered = if holding && SubmarineParams::surfaced(body) {
        row.planes_target
    } else {
        row.helm.ordered_depth
    };
    let to = ordered.clamp(p.depths.surface, p.depths.max);
    let surfacing = p.depths.surfaces(to);
    let target = if surfacing {
        0.0
    } else {
        p.depths.reference_depth(to).max(0.0)
    };
    let diving = hurt.diving.max(0.0);
    // The bow planes rig out for any dive and stay out submerged; surfaced with the
    // surface ordered they fold once level.
    row.bow_out = dive::rig_bow_planes(
        row.bow_out,
        row.crash || !surfacing || !SubmarineParams::surfaced(body),
        row.planes[0],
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
        diving,
        keel: p.keel_depth(body),
    }
}

/// Main ballast (flooding, the HP-air blow and the exhaust), the dive tank and the
/// compressors.
fn ballast(s: &Phase, row: &mut Row, body: &Body, hurt: &Hurt) {
    use vertical as v;
    let Phase {
        p,
        vert,
        depth,
        plane_flow,
        surfacing,
        diving,
        ..
    } = *s;
    // Surfacing: the helmsman comes up on the planes and blows near the surface (or at
    // once when the planes cannot lift her: too slow, or sinking).
    let planes_lift = v::plane_rate(
        body.speed,
        v::path_limits(plane_flow, hurt.planes * diving.min(1.0)).1,
    );
    // Sinking: the drift of her out-of-trim weight that the hull's lift does not carry
    // (not the planes' own dive, which the helmsman is already taking off).
    let heavy = hurt.heavy * vert.reserve
        + row.pumped
        + dive::dive_tank_weight(row.negative, vert.negative_weight());
    let sinking = if depth >= v::AWASH_DEPTH {
        vert.drift(-(heavy - vert.lift(body.speed)).max(0.0))
    } else {
        0.0
    };
    let blow = row.blowing
        || depth < v::BLOW_DEPTH
        || planes_lift < v::BLOW_PLANE_RATE
        || sinking < -v::BLOW_PLANE_RATE;
    if surfacing {
        // HP air down to the exhaust share (Boyle: more air per tank volume at depth, less
        // near the surface),
        // then the diesel exhaust finishes on the surface. The blow waits
        // `orders::BLOW_DELAY` after the order (the observer, 2026-12-12: every depth order
        // starts with a delay; stopped at periscope depth the gauge does not move for about
        // 10 s).
        // A boat heavy with damage water that the tanks blown to the exhaust share would not
        // float (`heavy` at least their buoyancy) is blown dry with HP air: the chief keeps
        // blowing while she does not come up ([`v::blow_stop`]).
        let stop = v::blow_stop(heavy, vert.reserve);
        if !blow || row.blow_wait > 0.0 {
        } else if row.flood > stop && (row.air > 0.0 || !hurt.air_limited) {
            // Deeper than the usual blow the same air moves less water, shallower more
            // (Boyle).
            let pressure = (10.0 + v::BLOW_DEPTH) / (10.0 + depth.max(0.0));
            let step = (diving * DT * pressure * v::AIR_BLOW_RATE).min(row.flood - stop);
            let cost = if hurt.air_limited {
                step * (1.0 + depth.max(0.0) / 10.0) / v::AIR_PER_RESERVE
            } else {
                0.0
            };
            let share = if cost > 0.0 {
                (row.air / cost).min(1.0)
            } else {
                1.0
            };
            row.flood -= step * share;
            row.air = (row.air - cost * share).max(0.0);
        }
        // Once the deck is out the exhaust blows too, alongside the HP air.
        if blow && row.blow_wait <= 0.0 && depth < v::AWASH_DEPTH {
            // The exhaust: her waterline rises steadily, easing off near her trim
            // ([`v::exhaust_rate`]).
            row.flood = (row.flood - DT * v::exhaust_rate(row.flood)).max(0.0);
        }
    } else {
        // The vents a crash dive opened stay open when a depth order ends it (periscope
        // depth ordered while she is still going under): the tanks go on filling at the
        // crash dive's rate, so she does not hang bow-down at the surface on half-full
        // tanks with the stern and screws up (*our choice*).
        let share = if row.crash || row.crash_vents {
            1.0
        } else {
            dive::ORDINARY_FLOOD_SHARE
        };
        row.flood = (row.flood
            + diving * share * DT * dive::flood_share(depth) / p.handling.flood_time)
            .min(1.0);
    }
    if surfacing || row.flood >= 1.0 {
        row.crash_vents = false;
    }
    dive_tank(s, row, body, hurt);
    // The compressors run surfaced and on the snorkel (the diesels' air), a damaged one
    // at its health's share.
    if SubmarineParams::surfaced(body) || row.snorkelling {
        row.air = (row.air + DT * v::AIR_RECHARGE * hurt.compressor).min(1.0);
    }
}

/// The dive (negative) tank this tick (a step of [`ballast`]).
fn dive_tank(s: &Phase, row: &mut Row, body: &Body, hurt: &Hurt) {
    use vertical as v;
    let Phase {
        p,
        vert,
        depth,
        plane_flow,
        holding,
        to,
        surfacing,
        diving,
        keel,
        ..
    } = *s;
    // The dive (negative) tank: full in a crash dive down to periscope depth, then back to
    // its trim; in an ordinary depth change full to go down, empty to come up, back to the
    // trim near the depth ([`dive::dive_tank_target`]).
    let tank = if holding && !row.crash {
        // The chief answers with the planesmen.
        row.negative
    } else if row.crash {
        if keel < p.depths.periscope {
            1.0
        } else {
            dive::DIVE_TANK_TRIM
        }
    } else if surfacing {
        // Surfacing blows the main tanks; the dive tank stays at its trim.
        dive::DIVE_TANK_TRIM
    } else {
        // Flooded full to push her down only in a dive ordered on the surface: to about
        // periscope depth when that is the order, only until the deck is under in a dive
        // deeper than that. Otherwise descending under water it holds a small extra weight
        // where the planes fall short of the steepest path ([`dive::descent_fill`]),
        // trimmed back as she levels off.
        let tank = dive::dive_tank_target(to - keel, body.vertical_speed);
        let reach =
            p.depths.periscope.max(p.depths.datum() + p.tower_height()) + dive::DIVE_TANK_BAND;
        let getting_under = depth < v::AWASH_DEPTH || to < reach;
        if row.surface_dive && keel < reach && getting_under {
            tank
        } else {
            // The planes' shortfall by their flow alone (damaged planes are not made up
            // for); the chief needs his control-room crew, and a depth change of more than
            // the depth-reached band (a boat at her depth stays on her trim).
            let fill = if to - keel > model::DEPTH_REACHED {
                dive::descent_fill(v::path_limits(plane_flow, 1.0).0)
            } else {
                dive::DIVE_TANK_TRIM
            };
            tank.min(dive::DIVE_TANK_TRIM + (fill - dive::DIVE_TANK_TRIM) * diving.min(1.0))
        }
    };
    row.negative = if tank > row.negative {
        (row.negative + DT / v::NEGATIVE_FLOOD_TIME).min(tank)
    } else {
        // Blown with HP air like the main tanks, by its volume (out of air it stays).
        let step = (row.negative - tank).min(DT / v::NEGATIVE_BLOW_TIME);
        let cost = if hurt.air_limited && vert.reserve > 0.0 {
            step * vert.negative_weight() / vert.reserve * (1.0 + depth.max(0.0) / 10.0)
                / v::AIR_PER_RESERVE
        } else {
            0.0
        };
        let share = if cost > 0.0 {
            (row.air / cost).min(1.0)
        } else {
            1.0
        };
        row.air = (row.air - cost * share).max(0.0);
        row.negative - step * share
    };
}

/// The trim of [`trim`]: the pitch inertia, the helmsman's wanted vertical rate, the
/// out-of-trim weight and the buoyancy drift.
struct Trim {
    inertia: f64,
    wanted: f64,
    trim: f64,
    drift: f64,
}

/// The helmsman's wanted rate, near-surface suction, the trim tanks and pumps, and the
/// resulting drift.
fn trim(s: &Phase, row: &mut Row, body: &Body, hurt: &Hurt) -> Trim {
    use vertical as v;
    let Phase {
        p,
        vert,
        depth,
        target,
        surfacing,
        diving,
        ..
    } = *s;
    let ship = &p.ship;
    // Net force: buoyancy less out-of-trim weight (damage water, negative tank); under
    // way submerged, the hull and planes carry part of that weight when it works against
    // the helmsman.
    // A heavier hull pitches slower (yaw/pitch inertia; never quicker than the VIIC).
    let inertia = p.handling.yaw_inertia.max(1.0);
    // Surfacing he aims to bring the deck out ([`vertical::AWASH_DEPTH`] above the
    // surfaced trim); a crash dive is levelled off harder.
    let levelling = crash_levelling(s, row);
    let aim = if levelling {
        p.depths
            .reference_depth(row.planes_target.clamp(p.depths.surface, p.depths.max))
    } else if surfacing {
        -v::AWASH_DEPTH
    } else {
        target
    };
    let brake = if row.crash || levelling {
        v::CRASH_BRAKE_SHARE
    } else {
        v::BRAKE_SHARE
    };
    let wanted = v::helmsman_rate(
        aim - depth,
        body.vertical_speed,
        body.speed,
        hurt.planes * diving.min(1.0) / inertia,
        brake,
    );
    // Near-surface suction in a seaway pulls the boat up (item 8).
    let suction = if depth >= v::AWASH_DEPTH {
        vert.suction(hurt.sea.0, hurt.sea.1, depth + 0.5 * ship.hull.draught)
    } else {
        0.0
    };
    // The crew trims submerged: trim tanks against suction, bilge pumps against damage
    // water (not while running silent; the pumps lose rate with depth and with their
    // damage). Damage water pumped overboard leaves the damage model's compartments.
    // The tanks are trimmed for the deeper of where she is and where she is going
    // ([`v::trim_suction`]): taken in for the strong suction just under the surface on the
    // way down, the water would leave her heavy at the ordered depth for minutes while the
    // slow pumps put it out (bow-up on the planes; stopped, sinking on).
    let trim_suction = v::trim_suction(depth, target, |d| {
        vert.suction(hurt.sea.0, hurt.sea.1, d + 0.5 * ship.hull.draught)
    });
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
        let wanted = (trim_suction - damage_water).clamp(-damage_water - tanks, tanks);
        row.pumped = if !row.trimmed {
            // Spawned trimmed for the sea, not for damage water.
            trim_suction.clamp(-tanks, tanks)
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
    // Out of trim: the water carried less the sea's suction (+ = heavy). The trim water
    // is there to balance the suction, so the hull's and planes' lift carries only what
    // is left of the two: lifting the water alone left the suction to pull her up (at
    // flank in a sea a steady 0.7-2.6° bow-down on the planes at a held depth).
    let mut trim = damage_water + row.pumped - suction
        + dive::dive_tank_weight(row.negative, vert.negative_weight());
    if !surfacing && depth >= v::AWASH_DEPTH && (-trim).signum() != wanted.signum() {
        trim = trim.signum() * (trim.abs() - vert.lift(body.speed)).max(0.0);
    }
    let drift = vert.drift(vert.buoyancy(depth, row.flood, trim));
    Trim {
        inertia,
        wanted,
        trim,
        drift,
    }
}

/// A depth order has ended a crash dive but not yet reached the planes: the planesmen
/// still level her off for the crash dive's depth (`Row::planes_target`).
fn crash_levelling(s: &Phase, row: &Row) -> bool {
    row.crash_hold && !row.crash && s.holding
}

/// The planes, the path angle and the hull's pitch.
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
        keel,
        ..
    } = *s;
    let Trim {
        inertia,
        wanted,
        drift,
        ..
    } = *t;
    let ship = &p.ship;
    // Planes: the helmsman's path angle within its cap (up to rise to the surface while
    // blowing); afloat the waterplane holds her nearly level until the tanks fill; the
    // angle changes no faster than the planes can turn the hull, and the hull's pitch
    // follows the path up to its own caps.
    let authority = hurt.planes * diving.min(1.0);
    let (mut down, mut up) = v::path_limits(plane_flow, authority);
    if depth < v::AWASH_DEPTH {
        let afloat = v::afloat_pitch(row.flood);
        down = down.min(afloat);
        up = up.min(afloat);
    }
    // The bow's reference depth: out of the water once above the awash depth.
    let bow_out = depth - body.pitch.sin() * 0.5 * ship.hull.length < v::AWASH_DEPTH;
    let wanted_pitch = wanted_path(s, row, body, wanted, drift, (down, up), bow_out);
    let pitching = authority / inertia;
    // The planesmen put the planes over by the share of the steepest path they want (both
    // sets alike; the bow planes only once rigged out), held while the order waits; the
    // planes turn at their own rates and the path follows what they set.
    let share = |want: f64, limit: f64| if limit > 0.0 { want / limit } else { 0.0 };
    // A crash dive holds the planes at full dive, easing them back to level about 10 m
    // above the target while she keeps sinking to it (the observer, 2026-12-13, screenshots:
    // hard over at 12 and 41 m, nearly level at 57 m, straight at 60 m; she settles at
    // `CrashDepth`, 70 m; [`v::crash_plane_share`]).
    let cruising = wanted <= 1e-6 - (body.speed.abs() * v::PATH_CAP.sin()).min(v::MAX_DEPTH_RATE);
    if row.crash && cruising {
        row.crash_hold = true;
    }
    let command = if row.crash {
        -MAX_PLANE_ANGLE * v::crash_plane_share(row.helm.ordered_depth, keel)
    } else {
        MAX_PLANE_ANGLE
            * if wanted_pitch >= 0.0 {
                share(wanted_pitch, up)
            } else {
                share(wanted_pitch, down)
            }
    };
    let rate = authority.clamp(v::PITCH_RATE_FLOOR, 1.0);
    let stern = if holding { row.planes[1] } else { command };
    let bow = if row.bow_out < 1.0 {
        0.0
    } else if holding {
        row.planes[0]
    } else {
        command
    };
    row.planes = [
        dive::slew(row.planes[0], bow, dive::BOW_PLANE_RATE * rate, DT),
        dive::slew(row.planes[1], stern, dive::STERN_PLANE_RATE * rate, DT),
    ];
    let set = dive::deflection(row.planes, flows, row.bow_out);
    let mut path_target = if set >= 0.0 { set * up } else { set * down };
    // A new order ends the crash dive; until it reaches the planes (`holding`) the
    // planesmen go on levelling her off for the crash dive's depth: the observed boat
    // ordered to periscope depth at 58 m (1.0 m/s, levelling off) went on down 7 m, easing
    // (62, 64, 65 m every 5 s), and turned only after about 15 s
    // (`notes/observed/handling/diving.md`).
    if row.crash_hold && !row.crash && holding {
        // The order that ended the crash dive has not reached the planes: she follows the
        // crash dive's helmsman (its rate capped at `vertical::MAX_DEPTH_RATE`), not the
        // full path her hard-over planes would give a fast boat (a XXI at 17 kn: 2.7 m/s,
        // 15 m past a depth ordered during the dive), nor the path frozen at the order
        // (that sank 10 m past it).
        path_target = wanted_pitch;
    } else if row.crash_hold && (row.crash || !holding) {
        // Hard over, she still goes down no faster than the observed crash dives (about
        // 1.2 m/s; `vertical::MAX_DEPTH_RATE`): the flooded tanks already carry her; and
        // as the planes come back she answers the helmsman, easing in to the crash depth,
        // until the crash dive ends there.
        path_target = if row.crash && cruising {
            path_target.max(wanted_pitch)
        } else {
            wanted_pitch
        };
        if !row.crash && (row.planes[1] - command).abs() < 1f64.to_radians() {
            row.crash_hold = false;
        }
    }
    row.path = v::pitch_step(row.path, path_target, pitching, dive::PATH_TAU, DT);
    // Near the surface she pitches about her stern: the bow goes down no further than
    // keeps the screws under, in a seaway under the troughs (the observer, 2026-12-13: the stern never rears out
    // while the bow is still up; from flank only the tips break the surface for a moment).
    let mut stern_cap = v::stern_pitch_cap(depth, p.screws, hurt.sea.0);
    // Hanging at the awash depth on her last reserve the waterplane keeps the hull within
    // the afloat angle, though the path may dip under for a moment ([`v::afloat`]).
    if v::afloat(depth, row.flood, surfacing) {
        stern_cap = stern_cap.min(v::afloat_pitch(row.flood));
    }
    body.pitch = v::pitch_step(
        body.pitch,
        v::hull_pitch(row.path, row.crash, surfacing && row.blowing).max(-stern_cap),
        pitching,
        DT,
        DT,
    );
}

/// The path angle the planesmen want (a step of [`planes`]): levelling off a crash dive,
/// coming up blowing or on the planes, or the helmsman's path within `(down, up)`.
fn wanted_path(
    s: &Phase,
    row: &Row,
    body: &Body,
    wanted: f64,
    drift: f64,
    (down, up): (f64, f64),
    bow_out: bool,
) -> f64 {
    use vertical as v;
    let Phase {
        depth, surfacing, ..
    } = *s;
    if crash_levelling(s, row) {
        v::wanted_pitch(wanted, drift, body.speed, (down, up))
    } else if surfacing && row.blowing {
        // Blowing ballast she comes up at the full angle, the bow breaking first, then
        // levels (the observer, 2026-12-13, screenshots: about 15° bow-up from 60 m to the
        // surface, level within about 7 s of the bow breaking).
        if bow_out || depth <= v::AWASH_DEPTH {
            0.0
        } else {
            up
        }
    } else if surfacing {
        // Up on the planes, easing towards the surface as the helmsman does towards any
        // depth (the blow's lift counts); level once the deck is out.
        if depth > v::AWASH_DEPTH {
            v::wanted_pitch(wanted, drift, body.speed, (down, up)).max(0.0)
        } else {
            0.0
        }
    } else {
        v::wanted_pitch(wanted, drift, body.speed, (down, up))
    }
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
