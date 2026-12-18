//! The submarine's vertical plane per tick ([`step_vertical`]): order timing, ballast and
//! the dive tank, trim and pumps, planes and the hull's motion under their forces (part of
//! [`super`]; the model's pure functions are in [`super::vertical`]).

use super::*;

/// The vertical plane (`vertical`): ballast, the dive tank and compressed air, the planes
/// (the bow planes steer the depth, [`vertical::bow_plane_share`]; the stern planes the
/// hull's angle, [`vertical::stern_plane_share`]) and the hull's heave and pitch under the
/// planes' forces, her weight and buoyancy and her own resistance ([`motion`]).
///
/// `thrust`: the screws' thrust (N, signed) for the stern planes' share of it
/// (twoteam/diving_spec_two_team.md 3.1 (A), `prop_fact`).
pub(super) fn step_vertical(
    p: &SubmarineParams,
    row: &mut Row,
    body: &mut Body,
    hurt: Hurt,
    thrust: f64,
) {
    let s = setup(p, row, body, &hurt);
    ballast(&s, row, &hurt);
    let trim = trim(&s, row, &hurt);
    planes(&s, row, body);
    motion(&s, trim, row, body, &hurt, thrust);
}

/// What the phases of [`step_vertical`] share: the boat's constants and this tick's depth,
/// plane flows, order timing and target.
#[derive(Clone, Copy)]
struct Phase<'a> {
    p: &'a SubmarineParams,
    vert: vertical::Vertical,
    depth: f64,
    /// A new depth order has not yet reached the planes.
    holding: bool,
    /// The ordered keel depth (clamped) and the reference depth aimed at.
    to: f64,
    target: f64,
    /// The order is dropped: at or shallower than the submerged draught with the keel's
    /// highest point that shallow (1.5 (A), round 4): planes level, the dive tank to half,
    /// no depth keeping; the main ballast keeps the order's share.
    dropped: bool,
    /// The order means the surface (shallower than the surfaced draught, 5.1 (A): the main
    /// ballast is blown) or is dropped: the boat makes for the surface.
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
fn setup<'a>(p: &'a SubmarineParams, row: &mut Row, body: &Body, hurt: &Hurt) -> Phase<'a> {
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
    // the seepage depth, the ordered depth itself grows slowly by the speed the boat makes,
    // to 300 m, without a new order (the tanks' order settings are not redone;
    // twoteam/diving_spec_two_team.md 11.5 (A?, round 4 (A) for the gauge and the speed)).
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
    let surface_order = to <= p.surfaced_draught();
    let dropped = p.at_hull_order(to, keel, body.pitch);
    let surfacing = surface_order || dropped;
    let target = if surfacing {
        0.0
    } else {
        p.depths.reference_depth(to).max(0.0)
    };
    // "Maintain current depth" keeps the main ballast as it is shallower than the
    // submerged draught and fills it below; any other order sets its share, an order to
    // the surface empties it (twoteam/diving_spec_two_team.md 2.3, 5.1 (A)); a dropped
    // order between the draughts keeps its share (1.5 (A), round 4).
    let main = if row.maintain {
        if keel < p.submerged_depth() {
            row.flood
        } else {
            1.0
        }
    } else if surface_order {
        0.0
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
        holding,
        to,
        target,
        dropped,
        surfacing,
        main,
        diving,
        keel,
        w: body.vertical_speed,
        speed: body.speed,
    }
}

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

/// The diesel-driven screws' ordered revolutions summed (0..the screw count): each at the
/// telegraph's share (an ordered speed as its share of the diesels' flank; astern counts
/// nothing, A?), a declutched charging diesel's at full (twoteam/diving_spec_two_team.md 5.1
/// (A), round 4).
fn exhaust_screws(p: &SubmarineParams, row: &Row) -> f64 {
    let max = p.ship.max_speed();
    let share = match row.helm.ordered_speed {
        Some(v) if max > 0.0 => v / max,
        _ => p.ship.telegraph.fraction(row.helm.telegraph),
    }
    .clamp(0.0, 1.0);
    let screws = f64::from(p.screw_count.max(1));
    if row.declutched {
        1.0 + share * (screws - 1.0)
    } else {
        share * screws
    }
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
            // The ordinary blow (5.1 (A)): the diesels' exhaust once the screws are on the
            // diesels (fully surfaced, or on the snorkel) with the keel above 10.3 m, by
            // each diesel screw's ordered revolutions over the sea pressure; compressed air
            // at no more than 12 atm only within 2.5 × the submerged draught (the keel
            // depth), and not while the exhaust gives more than 300 l/s.
            let on_diesels = row.diesels && (row.under_clock <= 0.0 || row.snorkelling);
            let exhaust = if on_diesels {
                v::exhaust_rate(exhaust_screws(p, row), keel)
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
    let Phase { vert, to, keel, .. } = *s;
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
    if s.dropped {
        // A dropped order sets the dive tank back to half (1.5 (A)).
        row.tank_wanted = dive::DIVE_TANK_TRIM;
    } else {
        // Set afresh every step from the signal (2.4, 3.5 (A), round 4): the order's full
        // or empty lasts one step.
        row.tank_wanted = dive::ordinary_tank_wanted(to - keel, w, s.speed, keel);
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

/// The trim tanks and pumps against damage water: the out-of-trim weight (kg, + = heavy).
fn trim(s: &Phase, row: &mut Row, hurt: &Hurt) -> f64 {
    use vertical as v;
    let Phase {
        vert,
        depth,
        target,
        surfacing,
        ..
    } = *s;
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
    // Out of trim: the water carried (+ = heavy); the planes carry it by their force.
    damage_water + row.pumped + dive::dive_tank_weight(row.negative, vert.negative_weight())
}

/// A depth order has ended a crash dive but not yet reached the planes: the planesmen
/// still level her off for the crash dive's depth (`Row::planes_target`).
fn crash_levelling(s: &Phase, row: &Row) -> bool {
    row.crash_hold && !row.crash && s.holding
}

/// The planesmen: the bow planes steer the depth, the stern planes the hull's angle eased
/// by the pitch rate (twoteam/diving_spec_two_team.md 3.2, 3.3, 3.4 (A)); both pairs turn at
/// their one fixed rate (3.1 (A)).
fn planes(s: &Phase, row: &mut Row, body: &Body) {
    use vertical as v;
    let Phase {
        depth,
        holding,
        dropped,
        ..
    } = *s;
    // While a crash dive is on the planesmen keep steering for its depth until a new order
    // reaches them.
    if row.crash {
        row.crash_hold = true;
    } else if !holding {
        row.crash_hold = false;
    }
    let levelling = crash_levelling(s, row);
    let held = holding && !levelling;
    let error = aim(s, row) - depth;
    // A dropped order (at the surface, 1.5 (A)): the planes are ordered level.
    let (mut bow, mut stern) = if dropped {
        (0.0, 0.0)
    } else {
        (
            v::bow_plane_share(error, body.vertical_speed),
            v::stern_plane_share(v::ordered_pitch(error), body.pitch, row.pitch_rate),
        )
    };
    // Going astern the pairs swap tasks, the senses reversed (3.4 (A)).
    if body.speed < 0.0 {
        (bow, stern) = (-stern, -bow);
    }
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
        dive::slew(row.planes[0], bow, dive::BOW_PLANE_RATE, DT),
        dive::slew(row.planes[1], stern, dive::STERN_PLANE_RATE, DT),
    ];
}

/// The `.sim`'s `UD` resistance lines (surfaced, submerged) where a boat's data gives none:
/// the stock boats' 0.1 and 0.15 (*ours*: without them she would have no up-and-down
/// resistance).
const UD_FALLBACK: [f64; 2] = [0.1, 0.15];

/// The `.sim`'s plane `drag` where a boat's data gives none: the stock boats' 0.025
/// (*ours*: without it the planes would give nothing).
const PLANE_DRAG_FALLBACK: f64 = 0.025;

/// The hull's heave and pitch under the planes' forces, her weight and buoyancy, her
/// righting and her own up-and-down resistance section by section; the planes' drag on her
/// way; then the position, and the end of a blow or a crash dive
/// (twoteam/diving_spec_two_team.md 3.1, 3.3, 9.3, 9.4 (A), round 4). No cap on the path
/// angle or the vertical speed: she settles where the resistance meets the forces.
fn motion(s: &Phase, trim: f64, row: &mut Row, body: &mut Body, hurt: &Hurt, thrust: f64) {
    use vertical as v;
    let Phase {
        p,
        vert,
        depth,
        surfacing,
        ..
    } = *s;
    let length = vert.length;
    // The resistance lines and the planes are scaled by the `.sim`'s mass (the surfaced
    // displacement where it gives none; 9.4 (A)); she heaves and pitches with a share of
    // her submerged mass ([`v::HEAVE_MASS_SHARE`], fitted).
    let m_hydro = p.ship.mass.max(1.0);
    let heave = v::HEAVE_MASS_SHARE * vert.mass.max(1.0);
    let inertia = heave * length * length / 12.0;
    let u = body.speed;
    let (theta, q) = (body.pitch, row.pitch_rate);
    let (sin, cos) = theta.sin_cos();
    let cos = cos.max(0.1);
    // Her speed across her own axis, from the vertical speed and the speed along it.
    let wn = (body.vertical_speed - u * sin) / cos;
    let (surfaced_draught, submerged_draught) = (p.surfaced_draught(), p.submerged_depth());
    let ud = if p.ship.drag_submerged.ud > 0.0 {
        [p.ship.drag_surfaced.ud, p.ship.drag_submerged.ud]
    } else {
        UD_FALLBACK
    };
    // The hull's up-and-down resistance and the reserve buoyancy's spread along her, each
    // section by its own keel depth (4.1, 9.4).
    let (mut force, mut moment) = (0.0, 0.0);
    let mut mean_under = 0.0;
    let section_mass = m_hydro / v::HULL_SECTIONS as f64;
    let band = p.band_keel(body);
    for i in 0..v::HULL_SECTIONS {
        let x = v::section_place(i, length);
        let (wet, under) = v::section_band(band - x * sin, surfaced_draught, submerged_draught);
        mean_under += under / v::HULL_SECTIONS as f64;
        let coeff = (ud[0] + (ud[1] - ud[0]) * under) * wet;
        let f = v::section_resistance(wn + q * x, coeff, section_mass);
        force += f;
        moment += f * x;
        // The reserve buoyancy over the same band (4.1 (A)): a section deeper than the
        // others holds more of it. Its sum is the whole hull's (the weight below, the
        // sections' mean share); along the length it rights her near the surface.
        moment += model::G * vert.reserve / v::HULL_SECTIONS as f64 * under * x * cos;
    }
    // The planes: each pair along its own normal, the cross-flow at its place; the stern
    // planes add the screws' thrust × `prop_fact` × sin δ; × their health; a small share
    // out of the water (3.1 (A)). The force's part along her axis is their drag (9.3).
    let places = [v::BOW_PLANE_PLACE * length, -v::STERN_PLANE_PLACE * length];
    // Their height above the reference point: the bow planes at the surfaced waterline,
    // the stern planes by the screws (*ours*, A? as their places).
    let heights = [0.0, p.screws.map_or(-0.5 * surfaced_draught, |s| s[1])];
    let (mut planes_up, mut axial) = (0.0, 0.0);
    for k in 0..2 {
        // The planes' angles are + = rise; the stern planes rise by pushing the stern down
        // (bow up), so their force acts the other way.
        let x = places[k];
        let delta = if k == 1 {
            -row.planes[1]
        } else {
            row.planes[0]
        };
        let drag = Some(p.dive_plane_drag[k])
            .filter(|d| *d > 0.0)
            .unwrap_or(PLANE_DRAG_FALLBACK);
        let mut f = v::plane_force(v::cross_flow(u, wn + q * x, delta), drag, m_hydro);
        if k == 1 {
            f += thrust * p.dive_plane_prop_fact[1] * delta.sin();
        } else {
            f *= dive::bow_force(row.bow_out);
        }
        let plane_depth = depth - x * sin - heights[k] * cos;
        let wet = if plane_depth > 0.0 {
            1.0
        } else {
            v::OUT_OF_WATER_SHARE
        };
        // The planesmen's manning scales it too, as before (*ours*: the crew model).
        f *= hurt.planes.clamp(0.0, 1.0) * hurt.diving.clamp(0.0, 1.0) * wet;
        let up = f * delta.cos();
        planes_up += up;
        force += up;
        moment += up * x;
        axial -= f * delta.sin();
    }
    // The hull's righting: buoyancy at half the submerged draught against the weight at
    // the `.sim`'s centre of gravity (3.3 (A); stock boats hold half their surfaced
    // draught, which stands in where the data gives none).
    let gc = if p.ship.gc_height > 0.0 {
        p.ship.gc_height
    } else {
        0.5 * surfaced_draught
    };
    moment += v::righting_moment(vert.mass, submerged_draught, gc, theta);
    // The reserve buoyancy over the band (4.1 (A)): the sections' mean share, the same
    // the righting above counts; above her surfaced trim the hull out of the water.
    let weight = if depth > 0.0 {
        vert.reserve * (mean_under - row.flood) - trim
    } else {
        vert.buoyancy(depth, row.flood, trim)
    };
    let w = if depth < v::AWASH_DEPTH {
        // Floating (deck not yet under): she settles on her waterplane, the planes adding
        // their force to the buoyancy.
        let rate = vert.drift(weight + planes_up / model::G);
        model::lag(body.vertical_speed, rate, model::VERTICAL_TAU, DT)
    } else {
        let wn = wn + ((force + weight * model::G * cos) / heave - q * u) * DT;
        u * sin + wn * cos
    };
    let mut q = q + moment / inertia * DT;
    let mut pitch = theta + q * DT;
    // Near the surface she pitches about her stern: the bow goes down no further than
    // keeps the screws under, in a seaway under the troughs (the observer, 2026-12-13: the
    // stern never rears out while the bow is still up). Hanging at the awash depth on her
    // last reserve the waterplane keeps the hull within the afloat angle ([`v::afloat`]).
    let mut down = v::stern_pitch_cap(depth, p.screws, hurt.sea.0);
    let mut up = std::f64::consts::FRAC_PI_2;
    if v::afloat(depth, row.flood, surfacing) {
        let afloat = v::afloat_pitch(row.flood);
        down = down.min(afloat);
        up = afloat;
    }
    if pitch < -down {
        pitch = -down;
        q = q.max(0.0);
    } else if pitch > up {
        pitch = up;
        q = q.min(0.0);
    }
    body.pitch = pitch;
    row.pitch_rate = q;
    body.vertical_speed = w;
    // The planes' drag on her way (9.3): her speed's own mass, as the engines'.
    let m_speed = p.submerged_mass.max(p.ship.mass).max(1.0)
        * model::FREE_FLOODING_MASS
        * (1.0 + model::ADDED_MASS);
    body.speed += axial / m_speed * DT;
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
