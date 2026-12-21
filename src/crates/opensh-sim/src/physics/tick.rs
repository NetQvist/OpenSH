//! The physics tick: each unit's step (ships at rest skipped), new rows, the damage it carries.

use super::*;

/// Integrates one tick of motion for every live ship and submarine, and for every lost ship
/// still on her way down on her own buoyant body (`DamageState::rides_body`). Emits an
/// attention event when the player's boat reaches an ordered depth.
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
        let id = UnitId(i as u32);
        let hulk = !info.alive && state.damage.rides_body(id);
        if matches!(info.kind, UnitKind::Torpedo | UnitKind::Aircraft) {
            continue;
        }
        let class = &state.classes[info.class.0 as usize];
        if !info.alive && !hulk {
            // A lost ship no longer on her body (broken in two, at rest on the floor): the
            // sea's motion leaves her drawn pose, which her halves are posed from.
            if matches!(class.params, ClassParams::Ship(_)) {
                state.physics.rows[i]
                    .waves
                    .step(tick, waves::Mode::Off, None);
            }
            continue;
        }
        let player = info.player;
        // Out of play (`detail`): a convoy's group places its members; a ship or boat alone
        // runs kinematically, without the sea's motion (a boat at the depth she is at). A
        // hulk is always in play.
        let level = if hulk {
            crate::detail::Detail::Full
        } else {
            state.detail.level(id)
        };
        match level {
            crate::detail::Detail::Full => {}
            crate::detail::Detail::Group => continue,
            crate::detail::Detail::Kinematic => {
                let p = match &class.params {
                    ClassParams::Ship(p) => Some((p, None, 0.0)),
                    ClassParams::Submarine(s) => {
                        Some((&s.ship, Some(s), s.keel_depth(&state.bodies[i])))
                    }
                    _ => None,
                };
                if let Some((p, boat, keel)) = p {
                    // Once a second (spread by unit id): far off only where it goes counts.
                    if !(tick.0 + i as u64).is_multiple_of(kinematic::FAR_TICKS) {
                        continue;
                    }
                    let factor = speed_factor(state, id).clamp(0.0, 1.0);
                    let steer = boat
                        .map_or_else(
                            || handling::HullSteer::of_ship(p),
                            handling::HullSteer::of_boat,
                        )
                        .with_efficiency(steering(state, id));
                    let body = &mut state.bodies[i];
                    let row = &mut state.physics.rows[i];
                    body.vertical_speed = 0.0;
                    let dt = kinematic::FAR_TICKS as f64 * crate::time::DT;
                    kinematic::step_ship_far(p, &steer, row, body, factor, keel, dt);
                    continue;
                }
            }
        }
        let hurt = Hurt {
            sinking: state.damage.is_sinking(id),
            ..Hurt::of(state, id)
        };
        let body = &mut state.bodies[i];
        let row = &mut state.physics.rows[i];
        let scale = row.sea_scale;
        match &class.params {
            ClassParams::Ship(p) => {
                if rests {
                    step_ship_unless_at_rest(p, row, body, hurt, &mut scratch.rest, i);
                } else {
                    step_ship(p, row, body, hurt);
                }
                // She rides the sea while she floats, flooding or lost; with her deck under
                // the sea's motion dies out of her.
                let mode = match sea.mode(body, player, scale) {
                    waves::Mode::Ride(r) if ship_under(&hurt, body) => waves::Mode::Ride(r.idle()),
                    mode => mode,
                };
                ride_waves(row, i, tick, mode, &mut scratch.due);
            }
            ClassParams::Submarine(p) => {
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

/// A ship's deck amidships is under the calm sea (her waves die out of her).
fn ship_under(hurt: &Hurt, body: &Body) -> bool {
    hurt.ship
        .is_some_and(|s| body.position.y + s.model.freeboard < 0.0)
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
/// shows the nearest step unless ordered; the player's boat is then set to Stop with her
/// screws stopped, `step::step_submarine`), ordered depth = spawn depth.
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

/// The engine plant a boat's screws run on now: the diesels on the snorkel or surfaced
/// unless the motors drive her there (dry tanks, the changeover after surfacing), else the
/// motors.
fn engaged_plant(state: &SimState, id: UnitId) -> crate::damage::EnginePlant {
    let row = state.physics.rows.get(id.index());
    let snorkel = row.is_some_and(|r| r.snorkelling);
    let motors = row.is_some_and(|r| r.motors);
    if snorkel || (SubmarineParams::surfaced(&state.bodies[id.index()]) && !motors) {
        crate::damage::EnginePlant::Diesels
    } else {
        crate::damage::EnginePlant::Motors
    }
}

/// The share of the engines' speed unit `id` still has (`Hurt::speed_factor`): a ship's
/// flooding (`DamageState::speed_factor`); a boat's revolution share of the plant engaged
/// (`DamageState::revolution_share`): the larger of its engines' damage (1 − the plant's
/// health, its items' working health) and its engine room's water cuts each screw's
/// revolutions, so the push falls with their cube.
fn speed_factor(state: &SimState, id: UnitId) -> f64 {
    if state.units[id.index()].kind != UnitKind::Submarine {
        return state.damage.speed_factor(id);
    }
    let plant = engaged_plant(state, id);
    let engines = match plant {
        crate::damage::EnginePlant::Diesels => BoatSystem::Diesels,
        crate::damage::EnginePlant::Motors => BoatSystem::ElectricMotors,
    };
    let damage = 1.0 - state.damage.system_health(id, engines).clamp(0.0, 1.0);
    state.damage.revolution_share(id, plant, damage)
}

/// How well unit `id`'s rudder works (0..1, `Hurt::steering`): a boat's steering crew's
/// efficiency × her rudder's health; a ship's rudder, 1 less her `Rudders` zone's wreck
/// (`handling::ship_rudder_health`; she has no crew stations and no boat systems).
fn steering(state: &SimState, id: UnitId) -> f64 {
    if state.units[id.index()].kind == UnitKind::Submarine {
        crew::efficiency(state, id, System::Steering)
            * state.damage.system_health(id, BoatSystem::Rudder)
    } else {
        handling::ship_rudder_health(state, id)
    }
}

impl Hurt {
    /// Crew efficiency (`crew::efficiency`, 1.0 without a crew), boat system health
    /// (`DamageState::system_health`, 1.0 for ships; a ship's steering is her rudder's
    /// health, `handling::ship_rudder_health`), the engines' share
    /// ([`speed_factor`]) and the damage's load points for unit `id`.
    pub(super) fn of(state: &SimState, id: UnitId) -> Self {
        let health = |s| state.damage.system_health(id, s);
        let eff = |s| crew::efficiency(state, id, s);
        let submarine = state.units[id.index()].kind == UnitKind::Submarine;
        Self {
            speed_factor: speed_factor(state, id).clamp(0.0, 1.0),
            sinking: false,
            ship: if submarine {
                None
            } else {
                state.damage.ship_load(id)
            },
            // GUESS: a crew above Normal does not push the plant past its rating. The
            // engines' own damage is in the revolution share (`speed_factor`).
            plant: eff(System::Propulsion).min(1.0) * health(BoatSystem::Propellers),
            diving: eff(System::Diving),
            planes: 0.5 * (health(BoatSystem::BowPlanes) + health(BoatSystem::SternPlanes)),
            steering: steering(state, id),
            heavy: if submarine {
                state.damage.flooding(id)
            } else {
                0.0
            },
            loads: if submarine {
                state.damage.loads(id)
            } else {
                crate::damage::Loads::NONE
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
            snorkel_line: crate::sensors::periscope::snorkel_line(state, id),
            silent: state.sensors.acoustic.silent_running(id),
            creep_below: orders::creep_depth(state, id),
            pumps: crate::damage::repair::pump_health(state, id),
            crew_trim: vertical::crew_trim(state),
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
            player: state.units[id.index()].player,
            boost: if state.units[id.index()].player {
                state.boost
            } else {
                crate::fit::Boost::NONE
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::params::LONG_TON;
    use crate::physics::{HullDims, KNOT, Propulsion, ShipParams};
    use glam::DVec3;

    /// A Type VIIC-sized boat dived at 50 m, lying still (no planes): (state, unit).
    fn dived() -> (SimState, UnitId) {
        let mut state = SimState::new(7);
        let class = state.add_class(UnitClass {
            name: "boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(SubmarineParams {
                ship: ShipParams {
                    hull: HullDims {
                        length: 67.1,
                        beam: 6.2,
                        draught: 4.8,
                    },
                    mass: 761.0 * LONG_TON,
                    propulsion: Propulsion {
                        max_speed: 17.0 * KNOT,
                        ..Propulsion::default()
                    },
                    ..ShipParams::default()
                },
                electric: Propulsion {
                    max_speed: 7.6 * KNOT,
                    ..Propulsion::default()
                },
                submerged_mass: 865.0 * LONG_TON,
                ..SubmarineParams::default()
            }),
        });
        let id = state.spawn(
            "boat",
            UnitKind::Submarine,
            crate::state::Side::Axis,
            class,
            false,
            Body {
                position: DVec3::new(0.0, -50.0, 0.0),
                ..Body::default()
            },
        );
        (state, id)
    }

    fn run(state: &mut SimState, seconds: f64) {
        let mut events = Vec::new();
        for _ in 0..(seconds * crate::time::TICKS_PER_SECOND as f64) as usize {
            crate::step(state, &[], &mut events);
        }
    }

    /// A flooded bow room weighs at the bow: the boat goes down by the head, where a dry
    /// twin stays level; the same water in the stern room puts her stern down.
    #[test]
    fn a_flooded_bow_room_pitches_her_bow_down() {
        const BOW: usize = 7;
        const STERN: usize = 0;
        let flooded = |room: Option<usize>| {
            let (mut state, id) = dived();
            run(&mut state, 2.0);
            if let Some(c) = room {
                // Ten tonnes in the room (well short of full).
                state.damage.add_water(id, c, 10.0);
            }
            run(&mut state, 10.0);
            let loads = state.damage.loads(id);
            (state.bodies[id.index()].pitch.to_degrees(), loads.mass())
        };
        let (level, dry) = flooded(None);
        let (bow, bow_mass) = flooded(Some(BOW));
        let (stern, stern_mass) = flooded(Some(STERN));
        eprintln!(
            "pitch: dry {level:.2}°, bow room {bow:.2}° ({bow_mass:.0} kg), stern room \
             {stern:.2}° ({stern_mass:.0} kg)"
        );
        assert_eq!(dry, 0.0);
        // The room's men clear some of it meanwhile.
        for m in [bow_mass, stern_mass] {
            assert!(m > 5_000.0 && m <= 10_250.0, "{m}");
        }
        assert!(level.abs() < 0.5, "{level}");
        assert!(bow < level - 1.0, "bow {bow} vs {level}");
        assert!(stern > level + 1.0, "stern {stern} vs {level}");
    }

    /// A boat's screws lose revolutions by their own engine room's water from a fifth full,
    /// none left at seven tenths; the motors by the electric room's, the diesels by the
    /// diesel room's; water elsewhere costs nothing.
    #[test]
    fn engine_room_water_cuts_the_engaged_plant() {
        let (mut state, id) = dived();
        assert_eq!(speed_factor(&state, id), 1.0);
        let reserve = state.damage.reserve_buoyancy(id);
        // The control room full: no power lost.
        state.damage.add_water(id, 4, reserve);
        assert_eq!(speed_factor(&state, id), 1.0);
        // The electric room (12 % of the reserve) 45 % full: half the revolutions.
        state
            .damage
            .add_water(id, crate::damage::ELECTRIC_ROOM, 0.45 * 0.12 * reserve);
        assert!((speed_factor(&state, id) - 0.5).abs() < 1e-9);
        // The diesel room's water does not touch the motors.
        state
            .damage
            .add_water(id, crate::damage::DIESEL_ROOM, reserve);
        assert!((speed_factor(&state, id) - 0.5).abs() < 1e-9);
    }

    /// A small merchant at 10 kn with a `Rudders` zone in her zone plan, its two boxes
    /// wrecked by `wreck`: her turn rate (°/s) after a minute hard over.
    fn hard_over_rate(wreck: f64) -> f64 {
        use crate::damage::flotation::{FloatBox, FloatPlan, FloatTable, Reach};
        use crate::physics::params::HullRecord;
        use std::sync::Arc;
        let cfg = "[Zones List]\r\n0=Keel\r\n1=Rudders\r\n\r\n[Keel]\r\nHitPoints=120\r\n\r\n\
                   [Rudders]\r\nHitPoints=10\r\n";
        let table = FloatTable::parse(cfg.as_bytes());
        let b = |zone, z: f64| FloatBox {
            zone,
            centre: DVec3::new(0.0, -3.0, z),
            half: DVec3::splat(1.0),
            armour: None,
            afloat: zone == 0,
        };
        let plan = FloatPlan {
            boxes: vec![b(0, 0.0), b(1, -36.0), b(1, -37.0)],
            zones: table.zones,
            hull_points: 300.0,
            reach: Reach {
                inner: 4.0,
                outer: 5.0,
                piercing: 100.0,
            },
            penetration: table.penetration,
            seam: None,
        };
        let mut state = SimState::new(3);
        state.realism.realistic_ship_sinking_time = false;
        let class = state.add_class(UnitClass {
            name: "small merchant".into(),
            model: String::new(),
            params: ClassParams::Ship(ShipParams {
                hull: HullDims {
                    length: 78.3,
                    beam: 10.6,
                    draught: 6.8,
                },
                mass: 2.325e6,
                propulsion: Propulsion {
                    max_speed: 10.0 * KNOT,
                    power: 1.0e6,
                    ..Propulsion::default()
                },
                unit_type: -1,
                hull_record: Some(HullRecord {
                    hit_points: 300.0,
                    ..HullRecord::DEFAULT
                }),
                ..ShipParams::default()
            }),
        });
        let id = state.spawn(
            "ship",
            UnitKind::Ship,
            crate::state::Side::Allies,
            class,
            false,
            Body {
                speed: 10.0 * KNOT,
                ..Body::default()
            },
        );
        state.damage.fit_flotation(id, Some(&plan));
        state.damage.keel.set_plan(id, Some(Arc::new(plan)));
        let zones = state.damage.flotation_zones_mut(id);
        assert_eq!(zones.len(), 3);
        for w in &mut zones[1..] {
            w.wreck = wreck;
        }
        assert!((Hurt::of(&state, id).steering - (1.0 - wreck)).abs() < 1e-12);
        let mut events = Vec::new();
        let orders = [
            Order {
                unit: id,
                command: Command::Telegraph(EngineOrder::Flank),
            },
            Order {
                unit: id,
                command: Command::Rudder(handling::SHIP_MAX_RUDDER),
            },
        ];
        crate::step(&mut state, &orders, &mut events);
        run(&mut state, 60.0);
        state.bodies[id.index()].turn_rate.to_degrees()
    }

    /// A ship's rudder damage (her `Rudders` zone's wreck) reaches her turn: whole she turns
    /// hard over at her full rate, half wrecked more slowly, wrecked not at all.
    #[test]
    fn a_wrecked_rudder_zone_slows_a_ships_turn() {
        let (whole, half, gone) = (
            hard_over_rate(0.0),
            hard_over_rate(0.5),
            hard_over_rate(1.0),
        );
        eprintln!("hard over: whole {whole:.3}, half {half:.3}, wrecked {gone:.3} °/s");
        assert!(whole > 0.2, "{whole}");
        assert!(half > 0.0 && half < 0.9 * whole, "{half} {whole}");
        assert!(gone.abs() < 1e-6, "{gone}");
    }
}
