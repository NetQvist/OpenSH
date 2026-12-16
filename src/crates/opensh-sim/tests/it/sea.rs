//! Sea tests: wave motion of hulls, speed loss in waves, periscope dipping, determinism and
//! cost (`documentation/simulation/sea.md`, "Sea"). Synthetic classes from the stock Type VIIC
//! and the stock C2 cargo ship's numbers (`notes/formats/sim/README.md`); the real-data check
//! `real_sea_slice_classes` loads them from `OPENSH_DATA`.

use crate::common::viic_hull;
use std::f64::consts::PI;
use std::time::Instant;

use glam::DVec3;
use opensh_ocean::SeaState;
use opensh_sim::physics::{HullDims, HullResponse, KNOT, Propulsion, ShipParams, SubmarineParams};
use opensh_sim::sea::{Sea, WaveConfig, wind_direction};
use opensh_sim::sensors;
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, EngineOrder, Order, Side, SimState, Snapshot, TICKS_PER_SECOND, UnitClass,
    UnitId, UnitKind, step,
};
use opensh_vfs::Vfs;

const HP: f64 = 745.7;

/// Stock C2 cargo ship: 140.5 × 19.5 × 7.8 m, 14 225 t, `gc_height` 6.5 m.
fn c2() -> ShipParams {
    ShipParams {
        hull: HullDims {
            length: 140.5,
            beam: 19.5,
            draught: 7.8,
        },
        mass: 14_225.0e3,
        gc_height: 6.5,
        propulsion: Propulsion {
            max_speed: 15.5 * KNOT,
            power: 6000.0 * HP,
            rpm: 90.0,
        },
        unit_type: 102,
        ..ShipParams::default()
    }
}

fn class(name: &str, params: ClassParams) -> UnitClass {
    UnitClass {
        name: name.into(),
        model: String::new(),
        params,
    }
}

/// A state with a sea of `wind` m/s blowing towards compass `towards_deg`.
fn sea_state(wind: f64, towards_deg: f64, seed: u64) -> SimState {
    let mut state = SimState::new(seed);
    state.sea = Sea::new(
        SeaState::wind(wind, wind_direction(towards_deg)),
        seed,
        WaveConfig::default(),
    );
    state
}

fn spawn(state: &mut SimState, params: ClassParams, kind: UnitKind, body: Body) -> UnitId {
    let c = state.add_class(class("test", params));
    state.spawn("u", kind, Side::Allies, c, false, body)
}

fn at(x: f64, heading_deg: f64) -> Body {
    Body {
        position: DVec3::new(x, 0.0, 0.0),
        heading: heading_deg.to_radians(),
        ..Body::default()
    }
}

/// RMS and largest |value| of heave (m), pitch and roll (degrees).
#[derive(Debug, Default, Clone, Copy)]
struct Stats {
    rms: [f64; 3],
    max: [f64; 3],
}

impl Stats {
    /// Significant single amplitude (2 × RMS).
    fn sig(&self, i: usize) -> f64 {
        2.0 * self.rms[i]
    }
}

/// Runs `state` for `warmup + seconds` and returns the wave-pose statistics of `units`
/// over the last `seconds`.
fn run(state: &mut SimState, units: &[UnitId], warmup: f64, seconds: f64) -> Vec<Stats> {
    let mut events = Vec::new();
    let ticks = |s: f64| (s * f64::from(TICKS_PER_SECOND)) as usize;
    for _ in 0..ticks(warmup) {
        step(state, &[], &mut events);
    }
    let mut sum = vec![[0.0; 3]; units.len()];
    let mut max = vec![[0.0f64; 3]; units.len()];
    let n = ticks(seconds);
    for _ in 0..n {
        step(state, &[], &mut events);
        events.clear();
        for (k, id) in units.iter().enumerate() {
            let p = state.physics.waves(*id).pose;
            let v = [p.heave, p.pitch.to_degrees(), p.roll.to_degrees()];
            for i in 0..3 {
                sum[k][i] += v[i] * v[i];
                max[k][i] = max[k][i].max(v[i].abs());
            }
        }
    }
    sum.iter()
        .zip(max)
        .map(|(s, m)| Stats {
            rms: s.map(|x| (x / n as f64).sqrt()),
            max: m,
        })
        .collect()
}

/// VIIC and C2, stopped, one head to sea (heading north, waves travelling south) and one
/// beam on (heading east), 3 km apart.
fn ships_in(wind: f64, seed: u64) -> (SimState, [UnitId; 4]) {
    let mut state = sea_state(wind, 180.0, seed);
    let sub = ClassParams::Submarine(viic());
    let ids = [
        spawn(&mut state, sub.clone(), UnitKind::Submarine, at(0.0, 0.0)),
        spawn(&mut state, sub, UnitKind::Submarine, at(3000.0, 90.0)),
        spawn(
            &mut state,
            ClassParams::Ship(c2()),
            UnitKind::Ship,
            at(6000.0, 0.0),
        ),
        spawn(
            &mut state,
            ClassParams::Ship(c2()),
            UnitKind::Ship,
            at(9000.0, 90.0),
        ),
    ];
    (state, ids)
}

/// The shared Type VIIC with this file's centre of gravity, unit type and default depths.
fn viic() -> SubmarineParams {
    let base = viic_hull();
    SubmarineParams {
        ship: ShipParams {
            gc_height: 2.4,
            unit_type: 200,
            ..base.ship
        },
        ..base
    }
}

#[test]
fn calm_sea_means_no_motion() {
    for mut state in [sea_state(0.0, 0.0, 3), SimState::new(3)] {
        let id = spawn(
            &mut state,
            ClassParams::Ship(c2()),
            UnitKind::Ship,
            at(0.0, 0.0),
        );
        let s = run(&mut state, &[id], 0.0, 30.0);
        assert_eq!(s[0].max, [0.0; 3]);
        assert!(!state.physics.waves(id).active);
        assert_eq!(Snapshot::capture(&state).units[0].position.y, 0.0);
    }
}

#[test]
fn natural_periods_from_the_hull() {
    let sub = HullResponse::for_ship(&viic().ship, true);
    let ship = HullResponse::for_ship(&c2(), false);
    eprintln!("VIIC periods {:?} GM {:.2}", sub.periods, sub.gm);
    eprintln!("C2   periods {:?} GM {:.2}", ship.periods, ship.gm);
    // Heave and pitch periods of a few seconds; the big ship slower in every mode.
    for i in 0..3 {
        assert!(sub.periods[i] > 2.0 && sub.periods[i] < ship.periods[i]);
    }
    assert!(ship.periods[2] > 10.0 && ship.periods[2] < 16.0);
    assert!(ship.gm > 0.5 && ship.gm < 3.0);
}

#[test]
#[allow(clippy::needless_range_loop)] // indices name units, winds and motions
fn motion_grows_with_wind_and_long_ships_pitch_less() {
    let table = opensh_testkit::par_map(&[5.0, 10.0, 15.0], |&wind| {
        let (mut state, ids) = ships_in(wind, 11);
        let s = run(&mut state, &ids, 60.0, 300.0);
        eprintln!(
            "{wind:>4} m/s H_s {:.2} m: VIIC head pitch {:.2}° (max {:.2}) heave {:.2} m, beam roll {:.2}° (max {:.2}); \
             C2 head pitch {:.2}° (max {:.2}) heave {:.2} m, beam roll {:.2}° (max {:.2})",
            state.sea.significant_height(),
            s[0].sig(1),
            s[0].max[1],
            s[0].sig(0),
            s[1].sig(2),
            s[1].max[2],
            s[2].sig(1),
            s[2].max[1],
            s[2].sig(0),
            s[3].sig(2),
            s[3].max[2],
        );
        s
    });
    // Heave and pitch grow with the wind. Roll grows too, except that a short-period hull
    // (the VIIC rolls in 4.4 s) saturates: in a fully developed sea the wave slope at a
    // fixed period above the peak no longer grows with the wind.
    for k in 0..4 {
        for w in 1..3 {
            for i in 0..3 {
                let saturating = i == 2 && k < 2 && w == 2;
                let floor = if saturating { 0.9 } else { 1.0 };
                assert!(
                    table[w][k].rms[i] > floor * table[w - 1][k].rms[i],
                    "unit {k} motion {i} does not grow from wind {} to {}",
                    w - 1,
                    w
                );
            }
        }
    }
    // The long ship pitches less than the short one in the same sea.
    for s in &table {
        assert!(s[2].rms[1] < 0.7 * s[0].rms[1], "{:?} vs {:?}", s[2], s[0]);
    }
    // Head seas pitch more than beam seas; beam seas roll more than head seas.
    let s = &table[1];
    assert!(s[0].rms[1] > s[1].rms[1] && s[1].rms[2] > s[0].rms[2]);
    // Bounded: no wild resonance in the strongest wind.
    assert!(table[2][1].max[2] < 30.0 && table[2][0].max[1] < 15.0);
}

#[test]
fn waves_amplitude_does_not_damp_the_hull() {
    let rms = |amplitude: f64| {
        let mut state = sea_state(10.0, 180.0, 5);
        state.sea.set_config(WaveConfig {
            amplitude,
            attenuation: 0.03,
        });
        let id = spawn(
            &mut state,
            ClassParams::Submarine(viic()),
            UnitKind::Submarine,
            at(0.0, 0.0),
        );
        run(&mut state, &[id], 30.0, 120.0)[0].rms
    };
    // The hull follows the drawn sea in full whatever the data's key says.
    assert_eq!(rms(0.5), rms(1.0));
    assert!(rms(0.5)[0] > 0.1);
}

#[test]
fn head_seas_slow_a_ship_down() {
    let steady = |towards: f64| {
        let mut state = sea_state(15.0, towards, 2);
        // The player's: no master eases her down (`ships_ease_down_in_a_heavy_sea`), so
        // only the waves' own loss shows.
        let c = state.add_class(class("test", ClassParams::Ship(c2())));
        let id = state.spawn("u", UnitKind::Ship, Side::Allies, c, true, at(0.0, 0.0));
        let order = Order {
            unit: id,
            command: Command::Telegraph(EngineOrder::Flank),
        };
        let mut events = Vec::new();
        step(&mut state, &[order], &mut events);
        for _ in 0..(900 * TICKS_PER_SECOND) {
            step(&mut state, &[], &mut events);
            events.clear();
        }
        state.bodies[id.index()].speed / (15.5 * KNOT)
    };
    let speeds = opensh_testkit::par_map(&[180.0, 0.0, 90.0], |&towards| steady(towards));
    let (head, following, beam) = (speeds[0], speeds[1], speeds[2]);
    eprintln!("C2 flank in 15 m/s: head {head:.3}, beam {beam:.3}, following {following:.3}");
    assert!(head < beam && beam < following && following < 1.0);
    assert!(head > 0.75 && head < 0.9, "{head}");
}

#[test]
fn periscope_dips_in_a_high_sea() {
    let dipped = |wind: f64| {
        let mut state = sea_state(wind, 180.0, 9);
        let p = viic();
        let limit = p.depths.reference_depth(p.depths.periscope) + 0.5;
        let mut body = at(0.0, 0.0);
        body.position.y = -p.depths.reference_depth(p.depths.periscope);
        let id = spawn(
            &mut state,
            ClassParams::Submarine(p),
            UnitKind::Submarine,
            body,
        );
        let order = Order {
            unit: id,
            command: Command::Depth(12.0),
        };
        let mut events = Vec::new();
        step(&mut state, &[order], &mut events);
        let mut count = 0;
        let n = 120 * TICKS_PER_SECOND;
        for _ in 0..n {
            step(&mut state, &[], &mut events);
            events.clear();
            let wave = state.physics.waves(id);
            if sensors::periscope_dipped(&state.bodies[id.index()], limit, &wave) {
                count += 1;
            }
        }
        f64::from(count) / f64::from(n)
    };
    let (calm, mid, high) = (dipped(5.0), dipped(10.0), dipped(15.0));
    eprintln!("periscope under water: 5 m/s {calm:.3}, 10 m/s {mid:.3}, 15 m/s {high:.3}");
    assert!(calm < 0.01 && high > mid && high > 0.03);
}

#[test]
fn sensors_take_the_sea_state_from_the_waves() {
    let state = sea_state(15.0, 0.0, 1);
    let s = state.sea.douglas_sea_state().unwrap();
    assert!(s > 5.0 && s < 6.0, "{s}");
    let cfg = sensors::VisualConfig::default();
    let hs = state.sea.significant_height();
    // A boat's 2.5 m silhouette is hidden more than a merchant's 9 m.
    assert!(sensors::wave_masking(&cfg, hs, 2.5) < sensors::wave_masking(&cfg, hs, 9.0));
    assert_eq!(sensors::wave_masking(&cfg, 0.0, 2.5), 1.0);
}

#[test]
fn deterministic_bit_for_bit() {
    let run_once = || {
        let (mut state, _) = ships_in(12.0, 77);
        let mut events = Vec::new();
        let mut snaps = Vec::new();
        for t in 0..400 {
            step(&mut state, &[], &mut events);
            if t % 50 == 0 {
                snaps.push(Snapshot::capture(&state));
            }
        }
        snaps
    };
    let (a, b) = (run_once(), run_once());
    assert_eq!(a, b);
    assert!(a.last().unwrap().units.iter().any(|u| u.roll != 0.0));
}

/// 50 surface units within the detail range at 15 m/s: cost of the waves per unit and
/// tick. Release: `cargo test -p opensh-sim --release --test sea -- --ignored --nocapture
/// stress_sea`.
#[test]
#[ignore]
fn stress_sea_50_units() {
    let measure = |wind: Option<f64>, spacing: f64| {
        let mut state = match wind {
            Some(w) => sea_state(w, 180.0, 4),
            None => SimState::new(4),
        };
        state.sea.prepare();
        let boat = state.add_class(class("boat", ClassParams::Submarine(viic())));
        state.spawn(
            "player",
            UnitKind::Submarine,
            Side::Axis,
            boat,
            true,
            Body::default(),
        );
        for i in 1..50 {
            let a = f64::from(i) * 2.0 * PI / 49.0;
            let body = Body {
                position: DVec3::new(a.sin(), 0.0, a.cos()) * spacing,
                heading: a,
                speed: 4.0,
                ..Body::default()
            };
            spawn(&mut state, ClassParams::Ship(c2()), UnitKind::Ship, body);
        }
        let mut events = Vec::new();
        for _ in 0..200 {
            step(&mut state, &[], &mut events);
            events.clear();
        }
        let n = 4000;
        let start = Instant::now();
        for _ in 0..n {
            step(&mut state, &[], &mut events);
            events.clear();
        }
        start.elapsed().as_secs_f64() / f64::from(n)
    };
    let base = measure(None, 5000.0);
    let close = measure(Some(15.0), 2000.0);
    let near = measure(Some(15.0), 5000.0);
    let far = measure(Some(15.0), 40_000.0);
    let per_unit = (near - base) / 50.0;
    eprintln!(
        "tick, 50 units: no sea {:.1} µs, waves close (detailed) {:.1} µs, near {:.1} µs, far {:.1} µs; waves {:.2} µs per unit per tick ({:.2} detailed)",
        base * 1e6,
        close * 1e6,
        near * 1e6,
        far * 1e6,
        per_unit * 1e6,
        (close - base) / 50.0 * 1e6
    );
    eprintln!(
        "at ×1024 (20 480 ticks/s): {:.2} s of CPU per wall second without sea, {:.2} s with near waves, {:.2} s far",
        base * 20_480.0,
        near * 20_480.0,
        far * 20_480.0
    );
}

fn stock() -> Option<Vfs> {
    let root = opensh_testkit::data_root("OPENSH_DATA")?;
    Some(Vfs::new([root]).expect("data root readable"))
}

/// Real data: the slice's VIIC and C2 classes and the `Sim.cfg` wave keys; prints their
/// periods and motion at 5, 10 and 15 m/s.
#[test]
#[ignore]
fn real_sea_slice_classes() {
    let Some(vfs) = stock() else {
        eprintln!("skipped: set OPENSH_DATA");
        return;
    };
    let config = WaveConfig::load(&vfs);
    assert_eq!(config, WaveConfig::default());
    let load = |name| opensh_sim::data::load_unit_class(&vfs, name).expect("slice class");
    let sub = load(opensh_sim::mission::SLICE_PLAYER_CLASS);
    let ship = load(opensh_sim::mission::SLICE_MERCHANT_CLASS);
    for c in [&sub, &ship] {
        let r = match &c.params {
            ClassParams::Ship(p) => HullResponse::for_ship(p, false),
            ClassParams::Submarine(p) => HullResponse::for_ship(&p.ship, true),
            ClassParams::Torpedo(_) | ClassParams::Aircraft(_) => unreachable!(),
        };
        eprintln!("{}: periods {:.1?} s, GM {:.2} m", c.name, r.periods, r.gm);
    }
    for wind in [5.0, 10.0, 15.0] {
        let mut state = sea_state(wind, 180.0, 11);
        state.sea.set_config(config);
        let mut ids = Vec::new();
        for (k, (c, heading)) in [(&sub, 0.0), (&sub, 90.0), (&ship, 0.0), (&ship, 90.0)]
            .into_iter()
            .enumerate()
        {
            let kind = match c.params {
                ClassParams::Submarine(_) => UnitKind::Submarine,
                _ => UnitKind::Ship,
            };
            let id = state.add_class(c.clone());
            ids.push(state.spawn(
                "u",
                kind,
                Side::Allies,
                id,
                false,
                at(3000.0 * k as f64, heading),
            ));
        }
        let s = run(&mut state, &ids, 60.0, 300.0);
        eprintln!(
            "{wind:>4} m/s: VIIC pitch {:.1}° roll {:.1}° (max {:.1} / {:.1}); C2 pitch {:.1}° roll {:.1}° (max {:.1} / {:.1})",
            s[0].sig(1),
            s[1].sig(2),
            s[0].max[1],
            s[1].max[2],
            s[2].sig(1),
            s[3].sig(2),
            s[2].max[1],
            s[3].max[2]
        );
    }
}

/// A VIIC held at the surface, periscope depth, 25 m and 50 m (keel, the gauge) in a
/// moderate and a heavy sea: surfaced it rides the waves, dived it holds still (the observer,
/// 2026-12-13: submerged, the boat is not affected by the waves); at periscope depth the
/// water over it is still sampled for its periscopes (`documentation/simulation/sea.md`,
/// "Sea").
#[test]
fn dived_boats_do_not_ride_the_waves() {
    let cases: Vec<(f64, f64)> = [10.0, 15.0]
        .into_iter()
        .flat_map(|wind| [0.0, 12.0, 25.0, 50.0].map(|keel| (wind, keel)))
        .collect();
    opensh_testkit::par_map(&cases, |&(wind, keel)| {
        let mut state = sea_state(wind, 180.0, 11);
        let p = viic();
        let reference = if keel > 0.0 {
            p.depths.reference_depth(keel)
        } else {
            0.0
        };
        let mut ids = Vec::new();
        for (k, heading) in [0.0, 90.0].into_iter().enumerate() {
            let mut body = at(3000.0 * k as f64, heading);
            body.position.y = -reference;
            ids.push(spawn(
                &mut state,
                ClassParams::Submarine(p.clone()),
                UnitKind::Submarine,
                body,
            ));
        }
        let orders: Vec<_> = ids
            .iter()
            .map(|&unit| Order {
                unit,
                command: Command::Depth(keel),
            })
            .collect();
        let mut events = Vec::new();
        step(&mut state, &orders, &mut events);
        let s = run(&mut state, &ids, 30.0, 120.0);
        let wave = state.physics.waves(ids[0]);
        eprintln!(
            "{wind:>4} m/s keel {keel:>4} m: heave RMS {:.3} m, pitch RMS {:.3}°, roll RMS {:.3}°; water sampled {} ({:.2} m)",
            s[0].rms[0], s[0].rms[1], s[1].rms[2], wave.active, wave.surface
        );
        if keel == 0.0 {
            assert!(s[0].rms[0] > 0.1 && s[0].rms[1] > 0.3 && s[1].rms[2] > 1.0);
        } else {
            assert_eq!(s[0].max, [0.0; 3], "{wind} {keel}");
            assert_eq!(s[1].max, [0.0; 3], "{wind} {keel}");
            // The periscopes still meet the waves at periscope depth; deeper nothing
            // is sampled.
            assert_eq!(wave.active, keel == 12.0, "{wind} {keel}");
        }
    });
}

/// Heave, pitch and roll statistics of a C2 lying still at `ship` in a 12 m/s beam-to-quarter
/// sea while the player's boat lies at `player` (the distance between them picks the
/// ship's sample rate, `waves::RATES`), with the sea-level visibility `visibility` (m).
fn far_ship(ship: f64, player: f64, visibility: f64) -> Stats {
    let mut state = sea_state(12.0, 135.0, 21);
    state.sensors.environment.visibility = visibility;
    let c = state.add_class(class("boat", ClassParams::Submarine(viic())));
    state.spawn(
        "p",
        UnitKind::Submarine,
        Side::Axis,
        c,
        true,
        at(player, 0.0),
    );
    let id = spawn(
        &mut state,
        ClassParams::Ship(c2()),
        UnitKind::Ship,
        at(ship, 0.0),
    );
    run(&mut state, &[id], 60.0, 300.0)[0]
}

#[test]
fn far_hulls_are_sampled_less_often_and_ride_alike() {
    use opensh_sim::physics::waves::{DETAIL_RANGE, RATES, rate_at};
    assert_eq!(rate_at(0.0), 0);
    assert_eq!(rate_at(RATES[1].0 + 1.0), 1);
    assert_eq!(rate_at(DETAIL_RANGE), RATES.len() - 1);
    // The same hull in the same sea, the player's boat 500 m away (sampled at 4 Hz) and
    // 3 km and 9 km away (slower): about the same motion.
    let x = 9000.0;
    let near = far_ship(x, x - 500.0, 20_000.0);
    for player in [x - 3000.0, 0.0] {
        let far = far_ship(x, player, 20_000.0);
        eprintln!("near {near:?}\nfar {far:?}");
        for i in 0..3 {
            let k = far.rms[i] / near.rms[i];
            assert!((0.85..1.05).contains(&k), "{player} {i}: {k}");
        }
    }
    // In a fog the hull 9 km off is out of sight: not sampled, still.
    assert_eq!(far_ship(x, 0.0, 3000.0).max, [0.0; 3]);
}

#[test]
fn the_waterplane_share_falls_as_the_boat_goes_under() {
    use opensh_sim::physics::waves::waterplane_share;
    let (surfaced, tower) = (0.5, 5.72);
    assert_eq!(waterplane_share(0.0, surfaced, tower), 1.0);
    assert_eq!(waterplane_share(surfaced, surfaced, tower), 1.0);
    let mut last = 1.0;
    for k in 1..=70 {
        let w = waterplane_share(surfaced + 0.1 * f64::from(k), surfaced, tower);
        assert!(w <= last && (last - w) < 0.15, "{k} {w}");
        last = w;
    }
    assert_eq!(last, 0.0);
    assert!(waterplane_share(1.3, surfaced, tower) <= 0.1 + 1e-12);
}

/// Flank speed share an AI C2 makes after 15 minutes heading east in a sea of `wind` m/s
/// running east (following), and her storm limit.
fn eased_c2(wind: f64) -> (f64, Option<f64>, SimState, UnitId) {
    let mut state = sea_state(wind, 90.0, 4);
    let id = spawn(
        &mut state,
        ClassParams::Ship(c2()),
        UnitKind::Ship,
        at(0.0, 90.0),
    );
    let order = Order {
        unit: id,
        command: Command::Telegraph(EngineOrder::Flank),
    };
    let mut events = Vec::new();
    step(&mut state, &[order], &mut events);
    for _ in 0..(900 * TICKS_PER_SECOND) {
        step(&mut state, &[], &mut events);
        events.clear();
    }
    let share = state.bodies[id.index()].speed / (15.5 * KNOT);
    let cap = state.physics.storm_cap(id);
    (share, cap, state, id)
}

#[test]
fn ships_ease_down_in_a_heavy_sea() {
    // A moderate sea: no limit.
    let (calm, cap, ..) = eased_c2(7.0);
    assert_eq!(cap, None);
    // A gale: the master holds her to the limit (following sea: the waves themselves take
    // little), the telegraph order stands.
    let (share, cap, state, id) = eased_c2(17.0);
    let cap = cap.expect("limited in a gale");
    eprintln!("C2 flank: 7 m/s {calm:.3}, 17 m/s {share:.3} (limit {cap:.2})");
    assert!((opensh_sim::physics::heavy_weather::MIN_SHARE..0.9).contains(&cap));
    assert!(share <= cap + 0.02 && share > cap - 0.1, "{share} vs {cap}");
    assert!(calm > share + 0.05);
    let helm = state.physics.helm(id);
    assert_eq!(helm.telegraph, EngineOrder::Flank, "the order stands");
    assert_eq!(helm.ordered_speed, None);
}
