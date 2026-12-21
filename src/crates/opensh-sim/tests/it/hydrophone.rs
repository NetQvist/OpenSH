//! The boat's hydrophone under the crew's detection rule
//! (`documentation/simulation/sensors.md`, "Detection rule"):
//! a rate from the set's base rate and straight-line terms, no threshold. The rule wins
//! over values fitted to detection timings.
//! Stock constants (`AcousticConfig::default`), the boat's 20 km set.

use glam::DVec3;
use opensh_sim::physics::{HullDims, ShipParams, SubmarineParams};
use opensh_sim::sensors::acoustic::{AcousticConfig, AcousticSet, Heard, Rule, acoustic_rate};
use opensh_sim::state::ClassParams;
use opensh_sim::weapons::KNOT;
use opensh_sim::{Body, Side, SimState, UnitClass, UnitId, UnitKind, step};

/// The rate (per second) at which the stopped boat's hydrophone hears a surface ship at
/// `knots` `distance` m off, in sea state `sea`, the boat moving at `own` kn: the crew's
/// rule (twoteam/ai_escorts_spec_two_team.md 2.5, the player's crew (A)).
fn rate(knots: f64, warship: bool, sea: f64, own: f64, distance: f64) -> f64 {
    let cfg = AcousticConfig::default();
    // The crew's noise term reads the target's revolutions against the set's
    // `RPMDetLevel`; revolutions follow speed, a merchant's top 10 kn, a destroyer's 32 kn
    // (stand-ins).
    let top = if warship { 32.0 } else { 10.0 };
    let heard = Heard {
        distance,
        noise: 1.0,
        area: 0.0,
        own_speed: own * KNOT,
        own_share: own / (2.0 * 8.9),
        revs: (knots / top).min(1.0),
        target_height: 10.0,
        waves: 0.0,
        wave_height: opensh_sim::sensors::detect::wave_figure_of(sea),
        health: 1.0,
    };
    acoustic_rate(
        &cfg.hydrophone,
        &AcousticSet::boat_hydrophone(),
        Rule::Crew { realistic: true },
        &heard,
    )
}

#[test]
fn a_merchant_is_heard_out_to_the_sets_range() {
    // No threshold: a chance anywhere within the set's 20 km, falling with distance.
    let near = rate(8.0, false, 1.0, 0.0, 8000.0);
    let far = rate(8.0, false, 1.0, 0.0, 19_000.0);
    eprintln!("merchant 8 kn: {near:.3}/s at 8 km, {far:.3}/s at 19 km");
    assert!(near > far && far > 0.0);
    assert_eq!(rate(8.0, false, 1.0, 0.0, 20_001.0), 0.0);
}

#[test]
fn a_fast_destroyer_is_heard_faster_than_a_creeping_one() {
    let fast = rate(17.0, true, 1.0, 0.0, 10_000.0);
    let creeping = rate(10.0, true, 1.0, 0.0, 10_000.0);
    let crawling = rate(5.0, true, 1.0, 0.0, 10_000.0);
    eprintln!("destroyer 17 kn {fast:.3}/s, 10 kn {creeping:.3}/s, 5 kn {crawling:.3}/s");
    assert!(fast > creeping && creeping > 0.0);
    // Under a quarter of its revolutions (`RPMDetLevel` 0.25) it is not heard at all
    // (twoteam/ai_escorts_spec_two_team.md 2.5, the player's crew (A)).
    assert_eq!(crawling, 0.0);
}

#[test]
fn rough_seas_lower_the_rate() {
    let calm = rate(8.0, false, 2.0, 0.0, 10_000.0);
    let rough = rate(8.0, false, 6.0, 0.0, 10_000.0);
    let storm = rate(8.0, false, 8.0, 0.0, 10_000.0);
    eprintln!("merchant 8 kn: calm {calm:.3}/s, sea state 6 {rough:.3}/s, 8 {storm:.3}/s");
    assert!(rough < calm && storm < rough);
}

#[test]
fn own_speed_dulls_the_set_in_a_straight_line() {
    let still = rate(8.0, false, 1.0, 0.0, 10_000.0);
    let at = |kn: f64| rate(8.0, false, 1.0, kn, 10_000.0) / still;
    eprintln!("own speed: 8 kn {:.2}, 15 kn {:.2}", at(8.0), at(15.0));
    // Stock speed factor 0.5: 1 − 0.5 × knots ÷ (screws × top speed in m/s), the stand-in
    // boat 2 screws and 8.9 m/s (twoteam/ai_escorts_spec_two_team.md 2.5 (A)).
    let line = |kn: f64| 1.0 - 0.5 * kn / (2.0 * 8.9);
    assert!((at(15.0) - line(15.0)).abs() < 1e-9, "{}", at(15.0));
    for kn in 0..25 {
        let (a, b) = (at(kn as f64), at(kn as f64 + 1.0));
        assert!(b <= a && a - b < 0.08, "{kn} kn: {a} -> {b}");
    }
}

/// The stopped boat at 20 m with four merchants at 8 kn heading east 14 km to her north (the
/// first `near` m off), under the data set's sensor factors `factors`; each tick of
/// `seconds` stepped, the ships her hydrophone holds. With a charge disturbance in
/// `factors`, a charge goes off every 10 s, so the enemy's totals stay well above 1.
fn convoy(
    near: Option<f64>,
    factors: opensh_sim::sensors::factors::SensorFactors,
    seconds: u64,
) -> Vec<Vec<UnitId>> {
    let stir = factors.charge_disturbance;
    let mut state = SimState::new(3);
    state.tuning.sensor_factors = factors;
    let sub = state.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams::default()),
    });
    let ship = state.add_class(UnitClass {
        name: "merchant".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 120.0,
                beam: 16.0,
                draught: 7.0,
            },
            unit_type: 102,
            ..ShipParams::default()
        }),
    });
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        sub,
        true,
        Body {
            position: DVec3::new(0.0, -20.0, 0.0),
            // Heading east: the ships to the north are abeam, in the set's arc.
            heading: std::f64::consts::FRAC_PI_2,
            ..Body::default()
        },
    );
    let mut ships: Vec<UnitId> = Vec::new();
    for k in 0..4 {
        let r = if k == 0 {
            near.unwrap_or(14_000.0)
        } else {
            14_000.0
        };
        ships.push(state.spawn(
            "merchant",
            UnitKind::Ship,
            Side::Allies,
            ship,
            false,
            Body {
                position: DVec3::new(-600.0 + 400.0 * k as f64, 0.0, -r),
                heading: std::f64::consts::FRAC_PI_2,
                speed: 8.0 * KNOT,
                ..Body::default()
            },
        ));
    }
    let mut events = Vec::new();
    let mut held = Vec::new();
    for k in 0..seconds * 20 {
        if let Some(c) = stir.filter(|_| k % 200 == 0) {
            let now = state.tick;
            state.sensors.acoustic.impairment.record_charge(now, &c);
        }
        for &s in &ships {
            state.bodies[s.index()].speed = 8.0 * KNOT;
        }
        state.bodies[boat.index()].position.y = -20.0;
        state.bodies[boat.index()].speed = 0.0;
        step(&mut state, &[], &mut events);
        held.push(
            ships
                .iter()
                .copied()
                .filter(|&s| state.sensors.acoustic.hydrophone_fix(boat, s).is_some())
                .collect(),
        );
    }
    if stir.is_some() {
        // The run was impaired for the enemy: the boat's hydrophone total is well above 1.
        let mut out = opensh_sim::sensors::impairment::Impairment::default();
        opensh_sim::sensors::impairment::compute(&state, &mut out);
        let total = out.against(boat.index()).hydrophone;
        assert!(total > 2.0, "the enemy's hydrophone total {total}");
    }
    held
}

/// The crew's rule has no threshold: four merchants at 8 kn 14 km off are all heard
/// within three minutes, and one brought to 9 km too.
#[test]
fn a_convoy_14_km_off_is_heard() {
    let heard = |near: Option<f64>| {
        convoy(near, Default::default(), 180)
            .last()
            .map_or(0, Vec::len)
    };
    assert_eq!(heard(None), 4, "a convoy of 8 kn merchants 14 km off");
    assert_eq!(heard(Some(9000.0)), 4, "its nearest ship at 9 km");
}

/// The enemy impairment's totals act on the enemy's sets only
/// (`documentation/simulation/sensor-factors.md`, "Impairment totals"): with OAE-like values
/// and charges going off all the while (an enemy hydrophone total of about 4 to 7), the
/// boat's own hydrophone near the surface hears tick for tick exactly as without them.
#[test]
fn the_enemy_impairment_leaves_the_boats_hydrophone_alone() {
    use opensh_sim::sensors::factors::{DepthEffect, SensorFactors};
    use opensh_sim::sensors::impairment::{ChargeDisturbance, OutOfCharges, ShallowWater};
    let oae = SensorFactors {
        year_effect: vec![(1939, 1.0), (1945, 0.1)],
        charge_disturbance: Some(ChargeDisturbance {
            duration: 60.0,
            fading_point: 0.0,
            hydrophone: 3.0,
            sonar: 0.3,
            own_hydrophone: 3.0,
        }),
        near_surface: Some(DepthEffect {
            hydrophone: 1.5,
            sonar: 0.0,
            max_depth: 40.0,
        }),
        shallow_water: Some(ShallowWater {
            effect: DepthEffect {
                hydrophone: 4.0,
                sonar: 8.0,
                max_depth: 100.0,
            },
            linear: 0.3,
            exponential: 0.1,
        }),
        out_of_charges: Some(OutOfCharges {
            attempts: 60,
            hours: 2.0,
            message: 0,
        }),
        ..SensorFactors::default()
    };
    let near = Some(9000.0);
    let stock = convoy(near, Default::default(), 120);
    assert!(stock.iter().any(|h| !h.is_empty()), "something is heard");
    assert_eq!(convoy(near, oae, 120), stock);
}

/// The packs' hydrophone block (`documentation/simulation/sensors-periscopes-acoustic.md`,
/// "Hydrophone block"), stepped: with block depths deeper than her keel the player's boat
/// hears nothing of a merchant 3 km off; once the cause ends she stays deaf 10 game seconds
/// more (still deaf at 9 s, hearing at 10 s). An AI boat beside her is never blocked and
/// gains the merchant all the while.
#[test]
fn the_block_deafens_the_players_hydrophone_ten_game_seconds_past_its_cause() {
    use opensh_sim::sensors::acoustic::BLOCK_DEPTHS;
    let mut state = SimState::new(5);
    let sub = state.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams::default()),
    });
    let ship = state.add_class(UnitClass {
        name: "merchant".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 120.0,
                beam: 16.0,
                draught: 7.0,
            },
            unit_type: 102,
            ..ShipParams::default()
        }),
    });
    let boat_at = |x: f64| Body {
        position: DVec3::new(x, -20.0, 0.0),
        heading: std::f64::consts::FRAC_PI_2,
        ..Body::default()
    };
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        sub,
        true,
        boat_at(0.0),
    );
    let ai = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        sub,
        false,
        boat_at(50.0),
    );
    let merchant = state.spawn(
        "merchant",
        UnitKind::Ship,
        Side::Allies,
        ship,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, -3000.0),
            heading: std::f64::consts::FRAC_PI_2,
            speed: 8.0 * KNOT,
            ..Body::default()
        },
    );
    let mut events = Vec::new();
    // One tick: whether the boat's hydrophone hears the merchant.
    let mut tick = |state: &mut SimState| {
        state.bodies[merchant.index()].speed = 8.0 * KNOT;
        for b in [boat, ai] {
            state.bodies[b.index()].position.y = -20.0;
            state.bodies[b.index()].speed = 0.0;
        }
        step(state, &[], &mut events);
        state
            .sensors
            .acoustic
            .heard()
            .iter()
            .any(|s| s.target == merchant)
    };
    // Unblocked she hears it at once.
    assert!(tick(&mut state), "heard without a block");
    // Blocked (her keel shallower than the depths) for 60 s: nothing; the AI boat gains it.
    state.tuning.hydrophone_block_depth = Some([40.0; 4]);
    for k in 0..60 * 20 {
        assert!(!tick(&mut state), "heard while blocked at tick {k}");
    }
    assert!(
        state
            .sensors
            .acoustic
            .hydrophone_fix(ai, merchant)
            .is_some(),
        "the AI boat is never blocked"
    );
    // The cause ends (her keel deeper than every type's depth, on the motors): deaf for
    // 10 game seconds more.
    state.tuning.hydrophone_block_depth = Some(BLOCK_DEPTHS);
    let heard: Vec<bool> = (0..15 * 20).map(|_| tick(&mut state)).collect();
    let first = heard.iter().position(|&h| h).expect("heard again");
    assert!(heard[..9 * 20].iter().all(|&h| !h), "still deaf 9 s after");
    assert_eq!(first + 1, 10 * 20, "hearing at 10 s: tick {first}");
    assert!(heard[first..].iter().all(|&h| h));
}
