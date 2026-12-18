//! The physics tick: each unit's step (ships at rest skipped), new rows, the damage it carries.

use super::*;

/// Integrates one tick of motion for every live ship and submarine. Emits an attention
/// event when the player's boat reaches an ordered depth.
pub fn update(state: &mut SimState, events: &mut Vec<SimEvent>) {
    carry_out_orders(state, events);
    heavy_weather::update(state);
    let sea = WaveSea::new(state);
    let tick = state.tick;
    // The hulls due a sample of the sea are sampled after the loop, side by side.
    let mut scratch = std::mem::take(&mut state.scratch.waves);
    scratch.due.clear();
    // Every step taken when comparing with the brute force (`set_brute_force_pairs`).
    if state.scratch.brute_force {
        scratch.rest.clear();
    }
    let rests = !state.scratch.brute_force;
    for i in state.live_ids().map(|id| id.index()) {
        let info = &state.units[i];
        if !info.alive || matches!(info.kind, UnitKind::Torpedo | UnitKind::Aircraft) {
            continue;
        }
        let class = &state.classes[info.class.0 as usize];
        let player = info.player;
        let id = UnitId(i as u32);
        // Out of play (`detail`): a convoy's group places its members; a ship or boat alone
        // runs kinematically, without the sea's motion (a boat at the depth she is at).
        match state.detail.level(id) {
            crate::detail::Detail::Full => {}
            crate::detail::Detail::Group => continue,
            crate::detail::Detail::Kinematic => {
                let p = match &class.params {
                    ClassParams::Ship(p) => Some((p, 0.0)),
                    ClassParams::Submarine(s) => Some((&s.ship, s.keel_depth(&state.bodies[i]))),
                    _ => None,
                };
                if let Some((p, keel)) = p {
                    // Once a second (spread by unit id): far off only where it goes counts.
                    if !(tick.0 + i as u64).is_multiple_of(kinematic::FAR_TICKS) {
                        continue;
                    }
                    let body = &mut state.bodies[i];
                    let row = &mut state.physics.rows[i];
                    let factor = state.damage.speed_factor(id).clamp(0.0, 1.0)
                        * sea.speed_factor(p, body, row.sea_scale);
                    body.vertical_speed = 0.0;
                    let dt = kinematic::FAR_TICKS as f64 * crate::time::DT;
                    kinematic::step_ship_far(p, row, body, factor, keel, dt);
                    continue;
                }
            }
        }
        let hurt = Hurt {
            speed_factor: state.damage.speed_factor(id).clamp(0.0, 1.0),
            sinking: state.damage.is_sinking(id),
            flooding: state.damage.flooding(id) > 0.0,
            ..Hurt::of(state, id)
        };
        let body = &mut state.bodies[i];
        let row = &mut state.physics.rows[i];
        let scale = row.sea_scale;
        match &class.params {
            ClassParams::Ship(p) => {
                let hurt = Hurt {
                    speed_factor: hurt.speed_factor * sea.speed_factor(p, body, scale),
                    ..hurt
                };
                if rests {
                    step_ship_unless_at_rest(p, row, body, hurt, &mut scratch.rest, i);
                } else {
                    step_ship(p, row, body, hurt);
                }
                let mode = if hurt.sinking || hurt.flooding {
                    waves::Mode::Off
                } else {
                    sea.mode(body, player, scale)
                };
                ride_waves(row, i, tick, mode, &mut scratch.due);
            }
            ClassParams::Submarine(p) => {
                let hurt = if SubmarineParams::surfaced(body) {
                    Hurt {
                        speed_factor: hurt.speed_factor * sea.speed_factor(&p.ship, body, scale),
                        ..hurt
                    }
                } else {
                    hurt
                };
                step_submarine(p, row, body, hurt);
                let mode = if hurt.sinking {
                    waves::Mode::Off
                } else {
                    sea.mode_submarine(p, body, player, scale)
                };
                ride_waves(row, i, tick, mode, &mut scratch.due);
                if row.depth_pending && depth_reached(p, row, body) {
                    row.depth_pending = false;
                    if player {
                        let depth = row.helm.ordered_depth.clamp(p.depths.surface, p.depths.max);
                        let depth = if p.depths.surfaces(depth) { 0.0 } else { depth };
                        events.push(AttentionReason::DepthReached { depth }.event_with(
                            UnitId(i as u32),
                            state.tick,
                            &state.tuning.attention,
                        ));
                    }
                }
            }
            ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => {}
        }
    }
    sample_waves(state, &mut scratch);
    state.scratch.waves = scratch;
}

/// A ship's step, skipped while she is at rest: when a step changed nothing (to the bit),
/// and her row (its waves aside: they step on their own), body and allowance are still
/// those, the next step would change nothing either (`step_ship` reads nothing else). A
/// moored ship costs nothing; anything that moves her (an order, a push, damage) steps
/// her again.
pub(super) fn step_ship_unless_at_rest(
    p: &ShipParams,
    row: &mut Row,
    body: &mut Body,
    hurt: Hurt,
    rest: &mut Vec<Option<(Row, Body, Hurt)>>,
    i: usize,
) {
    // The waves' running state is theirs; only the hull's response is read here.
    let key = |row: &Row| Row {
        waves: waves::WaveRow::of(row.waves.response),
        ..*row
    };
    if rest.len() <= i {
        rest.resize(i + 1, None);
    }
    if let Some((r, b, h)) = &rest[i]
        && h == &hurt
        && same_bits(b, body)
        && same_row(r, &key(row))
    {
        return;
    }
    let (row0, body0) = (key(row), *body);
    step_ship(p, row, body, hurt);
    let row1 = key(row);
    rest[i] = (same_bits(&body0, body) && same_row(&row0, &row1)).then_some((row1, *body, hurt));
}

/// The bodies are the same to the bit (`-0.0` is not `0.0`).
pub(super) fn same_bits(a: &Body, b: &Body) -> bool {
    let f = |b: &Body| {
        [
            b.position.x,
            b.position.y,
            b.position.z,
            b.heading,
            b.speed,
            b.vertical_speed,
            b.turn_rate,
            b.pitch,
            b.roll,
        ]
        .map(f64::to_bits)
    };
    f(a) == f(b)
}

/// The rows are equal, and to the bit in what a ship's step writes.
pub(super) fn same_row(a: &Row, b: &Row) -> bool {
    let f = |r: &Row| {
        [
            r.helm.rudder,
            r.helm.ordered_speed.unwrap_or(f64::NAN),
            r.rudder_order,
            r.throttle,
            r.engine_dir,
            r.reversing,
        ]
        .map(f64::to_bits)
    };
    a == b && f(a) == f(b)
}

/// True when the boat is at its ordered depth (surfaced for an order to the surface).
pub(super) fn depth_reached(p: &SubmarineParams, row: &Row, body: &Body) -> bool {
    let to = row.helm.ordered_depth.clamp(p.depths.surface, p.depths.max);
    if p.depths.surfaces(to) {
        SubmarineParams::surfaced(body)
    } else {
        (p.keel_depth(body) - to).abs() < model::DEPTH_REACHED
    }
}

/// Initialises the helm from the spawn body: engines at the spawn speed (the telegraph
/// shows the nearest step unless ordered), ordered depth = spawn depth.
pub(super) fn init_row(
    row: &mut Row,
    body: &Body,
    telegraph: &Telegraph,
    max_speed: f64,
    keel: f64,
) {
    if row.ready {
        return;
    }
    row.ready = true;
    if max_speed > 0.0 {
        // A unit spawned under way has its engines running, even if an order came first.
        let fraction = body.speed / max_speed;
        row.throttle = fraction.clamp(-1.0, 1.0);
        if row.throttle != 0.0 {
            row.engine_dir = row.throttle.signum();
        }
        if !row.telegraph_ordered {
            row.helm.telegraph = nearest_step(telegraph, fraction);
        }
    }
    // A boat spawned surfaced is on the surface order (her main ballast empty); one spawned
    // under water holds her keel depth. Her keel datum can lie below the hull's draught, and
    // an order between the draughts would flood part of the main ballast (1.5 (A), round 4).
    let surfaced = body.depth() <= model::SURFACED_TOLERANCE;
    if !row.depth_ordered {
        row.helm.ordered_depth = if surfaced { 0.0 } else { keel };
    }
    if !surfaced {
        row.flood = 1.0;
        row.bow_out = 1.0;
    }
    row.pitch_rate = 0.0;
}

/// The diesels count as whole at this health or more (*ours*: the damage model has one
/// health for both diesels).
const DIESELS_WHOLE: f64 = 0.999;
/// Above this health of the two diesels together one of them is still fit to charge: a
/// diesel at half damage or more never charges (twoteam/behaviour_spec_two_team.md 1.3
/// (A); *ours*: with one health for both, at a quarter both may be half gone).
const DIESELS_CHARGE: f64 = 0.25;

impl Hurt {
    /// Crew efficiency (`crew::efficiency`, 1.0 without a crew) and boat system health
    /// (`DamageState::system_health`, 1.0 for ships) for unit `id`.
    pub(super) fn of(state: &SimState, id: UnitId) -> Self {
        let health = |s| state.damage.system_health(id, s);
        let eff = |s| crew::efficiency(state, id, s);
        let snorkel = state.physics.snorkelling(id);
        let surfaced = SubmarineParams::surfaced(&state.bodies[id.index()]) || snorkel;
        let engines = if surfaced {
            health(BoatSystem::Diesels)
        } else {
            health(BoatSystem::ElectricMotors)
        };
        let submarine = state.units[id.index()].kind == UnitKind::Submarine;
        Self {
            speed_factor: 1.0,
            sinking: false,
            flooding: false,
            // GUESS: a crew above Normal does not push the plant past its rating.
            plant: eff(System::Propulsion).min(1.0) * engines * health(BoatSystem::Propellers),
            diving: eff(System::Diving),
            planes: 0.5 * (health(BoatSystem::BowPlanes) + health(BoatSystem::SternPlanes)),
            steering: eff(System::Steering) * health(BoatSystem::Rudder),
            heavy: if submarine {
                state.damage.flooding(id)
            } else {
                0.0
            },
            battery_drain: state.realism.limited_batteries,
            electric_floor: if state.realism.limited_batteries {
                state.tuning.electric_floor_kw * 1000.0
            } else {
                0.0
            },
            battery_health: health(BoatSystem::Batteries).clamp(0.0, 1.0),
            air_limited: state.realism.limited_compressed_air,
            compressor: crate::supplies::compressor_health(state, id),
            no_fuel: state.supplies.out_of_fuel(id),
            snorkel: state.tuning.snorkel_wind.map_or(SnorkelLimit::Free, |w| {
                w.limit(state.sea.sea_state().map_or(0.0, |s| s.wind.speed))
            }),
            silent: state.sensors.acoustic.silent_running(id),
            creep_below: orders::creep_depth(state, id),
            pumps: crate::damage::repair::pump_health(state, id),
            sea: if state.sea.has_waves() {
                (
                    state.sea.significant_height(),
                    crate::sea::peak_wavenumber(state.sea.peak_period()),
                )
            } else {
                (0.0, 0.0)
            },
            diesels_whole: health(BoatSystem::Diesels) >= DIESELS_WHOLE,
            diesels_charge: health(BoatSystem::Diesels) > DIESELS_CHARGE,
            boost: if state.units[id.index()].player {
                state.boost
            } else {
                crate::fit::Boost::NONE
            },
        }
    }
}
