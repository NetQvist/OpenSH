//! Hull motion in heavy seas with the stock classes (`documentation/simulation/sea.md`,
//! "Sea"): heave, pitch and roll of the Type VIIC surfaced (head, bow-quartering and beam
//! seas) and of ships of several sizes, against the sea the renderer draws (the full wave
//! field sampled at the hull's bow, stern and sides, displaced points as drawn); the motion
//! of the bridge eye; and how often the periscope head is washed over at 11, 12 and 13 m.
//! `#[ignore]`; root from `OPENSH_DATA`.

use std::path::{Path, PathBuf};

use glam::{DVec2, DVec3};
use opensh_ocean::{OceanParams, SamplerBudget, SeaState, SurfaceSampler, WaveField};
use opensh_sim::data::UnitCatalog;
use opensh_sim::sea::{Sea, WaveConfig, wind_direction};
use opensh_sim::sensors::periscope::{self, Scope};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, EngineOrder, Order, Side, SimState, TICKS_PER_SECOND, UnitClass, UnitId,
    UnitKind, step,
};
use opensh_vfs::Vfs;

fn stock() -> Option<Vfs> {
    let Some(root) = std::env::var_os("OPENSH_DATA") else {
        eprintln!("skipped: set OPENSH_DATA");
        return None;
    };
    let mut root = PathBuf::from(root);
    if root.is_relative() {
        root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root);
    }
    Some(Vfs::new([root]).expect("data root readable"))
}

/// The drawn sea: the renderer's field, sampled with nearly all its variance.
const DRAWN_BUDGET: SamplerBudget = SamplerBudget {
    variance_fraction: 0.999,
    max_components: 6000,
};

/// Height of the fore deck above the surfaced waterline at the bow station (m): the VIIC's
/// deck (`physics::waves::DECK_HEIGHT`).
const FORE_DECK: f64 = 1.3;
/// The bridge eye above the reference point (m; the VIIC's bridge watch, about).
const BRIDGE_EYE: f64 = 5.5;
/// Periscope head above calm water at 12 m on the gauge (stock VIIC fully raised, the
/// model's mast plus the tower data's travel: `documentation/simulation/sensors.md`).
const HEAD_AT_12: f64 = 2.8;

/// One unit to watch.
struct Watch {
    label: String,
    id: UnitId,
    length: f64,
    beam: f64,
    /// Gauge depth of a dived boat (m), `None` afloat.
    keel: Option<f64>,
}

#[derive(Default, Clone, Copy)]
struct Acc {
    n: f64,
    sum2: [f64; 3],
    max: [f64; 3],
    /// Drawn wave elevation RMS at bow, stern, port, starboard.
    wave2: [f64; 4],
    /// Hull minus drawn water at bow, stern, port, starboard (relative motion).
    rel2: [f64; 4],
    /// Samples with green water on the fore deck.
    green: f64,
    /// Bridge eye vertical and sideways excursion (m).
    eye2: [f64; 2],
    /// Periscope head (2.8 m above calm water at 12 m) under the water: the simulation's
    /// own water, the drawn water; the attack periscope washed (`PeriscopeView::washed`).
    covered: [f64; 3],
    /// The attack periscope's head above the calm water (m).
    head: f64,
    /// The simulation's midship water minus the drawn water there (m), squared.
    surf_err2: f64,
    /// Heave excitation (3-station mean): the simulation's (detailed sampler, drawn
    /// points) minus the drawn sea's, and the drawn sea's at reference points (no
    /// inversion) minus at the drawn points.
    exc_err2: [f64; 2],
    exc2: f64,
}

fn rms(sum2: f64, n: f64) -> f64 {
    (sum2 / n.max(1.0)).sqrt()
}

/// The checks on one unit's figures in a wind of `wind` m/s (the game's winds, up to
/// 15 m/s; 20 m/s is only printed).
fn check(wind: f64, w: &Watch, a: &Acc) {
    if wind > 15.0 {
        return;
    }
    let ns = a.n / 5.0;
    let wave = rms(a.wave2[2], ns);
    // The hull's water is the drawn water (within a quarter of the waves).
    assert!(
        rms(a.surf_err2, ns) < wave / 4.0,
        "{}: {}",
        w.label,
        rms(a.surf_err2, ns)
    );
    if w.keel.is_some() {
        // Dived: no wave motion at all; at 12 m the raised scope is washed now and then in
        // the storm, hardly at all in a moderate sea.
        assert_eq!(a.max, [0.0; 3], "{}", w.label);
        let washed = a.covered[2] / ns;
        if w.keel == Some(12.0) {
            let (lo, hi) = if wind >= 15.0 {
                (0.05, 0.3)
            } else {
                (0.0, 0.02)
            };
            assert!(washed >= lo && washed <= hi, "{}: washed {washed}", w.label);
        }
        return;
    }
    let [heave, pitch, roll] = [0, 1, 2].map(|i| rms(a.sum2[i], a.n));
    // Stable, nothing wild.
    assert!(
        a.max[1] < 15.0 && a.max[2] < 30.0,
        "{}: {:?}",
        w.label,
        a.max
    );
    if w.label.starts_with("VIIC") && wind >= 15.0 {
        // A 67 m boat in a 5 m sea: heave near the waves', pitch several degrees, roll
        // 10–20° at its peaks beam on.
        assert!(
            heave > 0.7 * rms(a.wave2[0], ns),
            "{}: heave {heave}",
            w.label
        );
        if w.label.ends_with("head") {
            assert!(pitch > 2.0 && a.max[1] > 5.0, "{}: pitch {pitch}", w.label);
        }
        if w.label.ends_with("beam") {
            assert!(roll > 4.0 && a.max[2] > 12.0, "{}: roll {roll}", w.label);
        }
    }
}

#[test]
#[ignore]
#[allow(clippy::too_many_lines)]
fn real_sea_heavy_motion() {
    let Some(vfs) = stock() else { return };
    let config = WaveConfig::load(&vfs);
    let catalog = UnitCatalog::build(&vfs);
    let load = |name: &str| catalog.load(&vfs, name).ok();
    let Some(boat) = load("SSTypeVIIC") else {
        panic!("no VIIC");
    };
    let ships: Vec<UnitClass> = ["COFlower", "DDClemson", "KLS", "BBKingGeorgeV"]
        .into_iter()
        .filter_map(load)
        .collect();
    let ClassParams::Submarine(bp) = &boat.params else {
        panic!("VIIC is not a submarine")
    };
    let bp = bp.clone();
    eprintln!(
        "Waves amplitude {} attenuation {}",
        config.amplitude, config.attenuation
    );
    for wind in [10.0, 15.0, 20.0] {
        let seed = 11;
        // The game's sea (`sea::sea_state`): the observed wind sea.
        let sea_state = SeaState::observed(wind, wind_direction(180.0));
        let mut state = SimState::new(seed);
        state.sea = Sea::new(sea_state, seed, config);
        let field = WaveField::new(OceanParams::new(sea_state), seed).expect("field");
        let drawn = SurfaceSampler::new(&field, DRAWN_BUDGET);
        let mut watches = Vec::new();
        let mut orders = Vec::new();
        let mut x = 0.0;
        let mut add = |state: &mut SimState,
                       class: &UnitClass,
                       label: String,
                       heading: f64,
                       keel: Option<f64>,
                       orders: &mut Vec<Order>| {
            let c = state.add_class(class.clone());
            let (kind, l, b, reference) = match &class.params {
                ClassParams::Submarine(p) => (
                    UnitKind::Submarine,
                    p.ship.hull.length,
                    p.ship.hull.beam,
                    keel.map_or(0.0, |k| p.depths.reference_depth(k)),
                ),
                ClassParams::Ship(p) => (UnitKind::Ship, p.hull.length, p.hull.beam, 0.0),
                _ => unreachable!(),
            };
            let body = Body {
                position: DVec3::new(x, -reference, 0.0),
                heading: heading.to_radians(),
                ..Body::default()
            };
            x += 3000.0;
            let id = state.spawn("u", kind, Side::Allies, c, false, body);
            if keel.is_some() {
                state.sensors.periscopes.set(id, Scope::Attack, 1.0);
            }
            if let Some(k) = keel {
                orders.push(Order {
                    unit: id,
                    command: Command::Depth(k),
                });
                orders.push(Order {
                    unit: id,
                    command: Command::Telegraph(EngineOrder::Slow),
                });
            }
            watches.push(Watch {
                label,
                id,
                length: l,
                beam: b,
                keel,
            });
        };
        for (h, name) in [(0.0, "head"), (45.0, "bow-quarter"), (90.0, "beam")] {
            add(
                &mut state,
                &boat,
                format!("VIIC {name}"),
                h,
                None,
                &mut orders,
            );
        }
        for k in [11.0, 12.0, 13.0] {
            add(
                &mut state,
                &boat,
                format!("VIIC {k} m"),
                0.0,
                Some(k),
                &mut orders,
            );
        }
        for s in &ships {
            for (h, name) in [(0.0, "head"), (90.0, "beam")] {
                add(
                    &mut state,
                    s,
                    format!("{} {name}", s.name),
                    h,
                    None,
                    &mut orders,
                );
            }
        }
        let mut events = Vec::new();
        step(&mut state, &orders, &mut events);
        let tps = TICKS_PER_SECOND as usize;
        for _ in 0..60 * tps {
            step(&mut state, &[], &mut events);
            events.clear();
        }
        let mut acc = vec![Acc::default(); watches.len()];
        for t in 0..240 * tps {
            step(&mut state, &[], &mut events);
            events.clear();
            let sample = t % 5 == 0;
            let at = sample.then(|| drawn.at(state.tick.seconds()));
            for (w, a) in watches.iter().zip(acc.iter_mut()) {
                let wave = state.physics.waves(w.id);
                let p = wave.pose;
                let v = [p.heave, p.pitch.to_degrees(), p.roll.to_degrees()];
                for (i, v) in v.into_iter().enumerate() {
                    a.sum2[i] += v * v;
                    a.max[i] = a.max[i].max(v.abs());
                }
                a.n += 1.0;
                let body = state.bodies[w.id.index()];
                let Some(at) = &at else { continue };
                let fwd = DVec2::new(body.heading.sin(), -body.heading.cos());
                let stbd = DVec2::new(body.heading.cos(), body.heading.sin());
                let c = DVec2::new(body.position.x, body.position.z);
                let stations = [
                    (0.45 * w.length, 0.0),
                    (-0.45 * w.length, 0.0),
                    (0.0, -0.5 * w.beam),
                    (0.0, 0.5 * w.beam),
                ];
                for (k, (along, across)) in stations.into_iter().enumerate() {
                    let water = f64::from(at.height(c + fwd * along + stbd * across));
                    let hull =
                        body.position.y + p.heave + along * p.pitch.sin() - across * p.roll.sin();
                    a.wave2[k] += water * water;
                    a.rel2[k] += (hull - water) * (hull - water);
                    if k == 0 && w.keel.is_none() && water > hull + FORE_DECK {
                        a.green += 1.0;
                    }
                }
                let mid = f64::from(at.height(c));
                if let Some(sim) = state.sea.detail_at(state.tick.seconds()) {
                    let pts = [-0.4, 0.0, 0.4].map(|f| c + fwd * (f * w.length));
                    let mean = |h: [f64; 3]| (h[0] + 2.0 * h[1] + h[2]) / 4.0;
                    let s4 = sim.height_slope4_drawn([pts[0], pts[1], pts[2], pts[1]], 2);
                    let d4 = at.height_slope4([pts[0], pts[1], pts[2], pts[1]]);
                    let e_sim = mean([0, 1, 2].map(|i| f64::from(s4[i].0)));
                    let e_ref = mean([0, 1, 2].map(|i| f64::from(d4[i].0)));
                    let e_drawn = mean(pts.map(|q| f64::from(at.height(q))));
                    a.exc_err2[0] += (e_sim - e_drawn).powi(2);
                    a.exc_err2[1] += (e_ref - e_drawn).powi(2);
                    a.exc2 += e_drawn * e_drawn;
                }
                if wave.active {
                    a.surf_err2 += (wave.surface - mid).powi(2);
                }
                a.eye2[0] += (p.heave + BRIDGE_EYE * (p.pitch.cos() * p.roll.cos() - 1.0)).powi(2);
                a.eye2[1] += (BRIDGE_EYE * p.roll.sin()).powi(2);
                if w.keel.is_some() {
                    let gauge = bp.depths.keel_depth(body.depth());
                    let head = HEAD_AT_12 + (12.0 - gauge) + p.heave;
                    if head - wave.surface <= 0.0 {
                        a.covered[0] += 1.0;
                    }
                    if head - f64::from(at.height(c)) <= 0.0 {
                        a.covered[1] += 1.0;
                    }
                    let v = periscope::views(&state, w.id)[0];
                    if v.washed {
                        a.covered[2] += 1.0;
                    }
                    a.head = v.head_height;
                }
            }
        }
        eprintln!(
            "\n== wind {wind} m/s: H_s {:.2} m, T_p {:.1} s; sim sampler keeps {:.0} %, drawn {:.1} %",
            state.sea.significant_height(),
            state.sea.peak_period().unwrap_or(0.0),
            100.0 * state.sea.sampler().map_or(0.0, |s| s.kept_fraction()),
            100.0 * drawn.kept_fraction(),
        );
        eprintln!(
            "{:<22} {:>13} {:>13} {:>13} | {:>23} | {:>23} | green | eye v/s | covered sim/drawn, washed (head) | sim water err | heave exc rms, err sim/no-inversion",
            "unit",
            "heave rms/pk",
            "pitch rms/pk",
            "roll rms/pk",
            "wave rms b/s/p/s",
            "rel rms b/s/p/s"
        );
        for (w, a) in watches.iter().zip(&acc) {
            check(wind, w, a);
            let ns = a.n / 5.0;
            eprintln!(
                "{:<22} {:>6.2}/{:>6.2} {:>6.2}/{:>6.2} {:>6.2}/{:>6.2} | {:>5.2} {:>5.2} {:>5.2} {:>5.2} | {:>5.2} {:>5.2} {:>5.2} {:>5.2} | {:>4.0}% | {:.2}/{:.2} | {:.1}% / {:.1}%, {:.1}% ({:.1} m) | {:.2} | {:.2} {:.2} {:.2}",
                w.label,
                rms(a.sum2[0], a.n),
                a.max[0],
                rms(a.sum2[1], a.n),
                a.max[1],
                rms(a.sum2[2], a.n),
                a.max[2],
                rms(a.wave2[0], ns),
                rms(a.wave2[1], ns),
                rms(a.wave2[2], ns),
                rms(a.wave2[3], ns),
                rms(a.rel2[0], ns),
                rms(a.rel2[1], ns),
                rms(a.rel2[2], ns),
                rms(a.rel2[3], ns),
                100.0 * a.green / ns,
                rms(a.eye2[0], ns),
                rms(a.eye2[1], ns),
                100.0 * a.covered[0] / ns,
                100.0 * a.covered[1] / ns,
                100.0 * a.covered[2] / ns,
                a.head,
                rms(a.surf_err2, ns),
                rms(a.exc2, ns),
                rms(a.exc_err2[0], ns),
                rms(a.exc_err2[1], ns),
            );
        }
    }
}

/// Ships easing down in heavy weather (`physics::heavy_weather`, a rule of our own): stock
/// ships ordered flank in the game's observed sea at 10, 15 and 18 m/s (the data's strongest
/// mission wind, and the fronts' +3 m/s over it), head to sea: each one's limit and the
/// share of flank speed she makes after ten minutes.
#[test]
#[ignore]
fn real_sea_storm_slowing() {
    let Some(vfs) = stock() else { return };
    let config = WaveConfig::load(&vfs);
    let catalog = UnitCatalog::build(&vfs);
    let ships: Vec<UnitClass> = ["COFlower", "DDClemson", "KLS", "BBKingGeorgeV"]
        .into_iter()
        .filter_map(|n| catalog.load(&vfs, n).ok())
        .collect();
    assert!(!ships.is_empty(), "no stock ships");
    let mut last: Vec<f64> = vec![1.0; ships.len()];
    for wind in [10.0, 15.0, 18.0] {
        let seed = 5;
        let mut state = SimState::new(seed);
        state.sea = Sea::new(
            SeaState::observed(wind, wind_direction(180.0)),
            seed,
            config,
        );
        let mut ids = Vec::new();
        for (k, class) in ships.iter().enumerate() {
            let c = state.add_class(class.clone());
            let body = Body {
                position: DVec3::new(k as f64 * 2000.0, 0.0, 0.0),
                ..Body::default()
            };
            ids.push(state.spawn("s", UnitKind::Ship, Side::Allies, c, false, body));
        }
        let orders: Vec<Order> = ids
            .iter()
            .map(|&unit| Order {
                unit,
                command: Command::Telegraph(EngineOrder::Flank),
            })
            .collect();
        let mut events = Vec::new();
        step(&mut state, &orders, &mut events);
        for _ in 0..(600 * TICKS_PER_SECOND) {
            step(&mut state, &[], &mut events);
            events.clear();
        }
        let hs = state.sea.significant_height();
        for (k, (&id, class)) in ids.iter().zip(&ships).enumerate() {
            let ClassParams::Ship(p) = &class.params else {
                panic!("{} is not a ship", class.name)
            };
            let cap = state.physics.storm_cap(id).unwrap_or(1.0);
            let share = state.bodies[id.index()].speed / p.max_speed();
            eprintln!(
                "{wind} m/s (Hs {hs:.1} m): {} ({:.0} m): limit {cap:.2}, makes {share:.2} of flank",
                class.name, p.hull.length
            );
            assert!(
                cap <= last[k] + 1e-9,
                "{}: a rougher sea, a higher limit",
                class.name
            );
            assert!(cap >= opensh_sim::physics::heavy_weather::MIN_SHARE);
            assert!(share <= cap + 0.03, "{}: faster than her limit", class.name);
            last[k] = cap;
        }
    }
}

/// The sensors read the sea where each unit is (`documentation/simulation/sensors.md`,
/// "Weather"): in a patrol's fronts a stock Flower corvette (fitted for 1941) in the
/// roughest place hears a dived Type VIIC 800 m off later than one in the calmest, and
/// sees a C2 merchant 6 km off later (or not at all).
#[test]
#[ignore]
fn real_sea_sensors_by_position() {
    use opensh_sim::sensors::SensorEnvironment;
    use opensh_sim::weather::local_sea::{LocalSea, unit_sea_state};
    use opensh_sim::weather::{DynamicWeather, WeatherRules};

    let Some(vfs) = stock() else { return };
    let catalog = UnitCatalog::build(&vfs);
    let load = |n: &str| catalog.load(&vfs, n).expect(n);
    let (flower, boat, c2) = (load("COFlower"), load("SSTypeVIIC"), load("KLS"));
    let mut state = SimState::new(11);
    state.sea = Sea::new(
        SeaState::observed(9.0, wind_direction(90.0)),
        11,
        WaveConfig::load(&vfs),
    );
    let levels = opensh_sim::mission::Weather {
        wind_speed: 9.0,
        wind_heading_deg: 90.0,
        ..Default::default()
    };
    state.set_weather(Some(DynamicWeather::new(levels, WeatherRules::patrol(5.0))));
    state.sensors.sky = None;
    state.sensors.environment = SensorEnvironment {
        daylight: 1.0,
        ..state.sensors.environment
    };
    let mut events = Vec::new();
    step(&mut state, &[], &mut events);
    let local = LocalSea::of(&state).expect("the sea varies by position");
    let mut spots: Vec<(f64, DVec2)> = (-30..=30)
        .flat_map(|i| (-30..=30).map(move |j| DVec2::new(i as f64, j as f64) * 10_000.0))
        .map(|p| (local.scale_at(p), p))
        .collect();
    spots.sort_by(|a, b| a.0.total_cmp(&b.0));
    let places = [spots[0], spots[spots.len() - 1]];
    let (flower, boat, c2) = (
        state.add_class(flower),
        state.add_class(boat),
        state.add_class(c2),
    );
    let mut groups = Vec::new();
    let mut orders = Vec::new();
    for (_, at) in places {
        let p = |dx: f64, y: f64, dz: f64| DVec3::new(at.x + dx, y, at.y + dz);
        let body = |position: DVec3, speed: f64| Body {
            position,
            heading: std::f64::consts::FRAC_PI_2,
            speed,
            ..Body::default()
        };
        let e = state.spawn(
            "escort",
            UnitKind::Ship,
            Side::Allies,
            flower,
            false,
            body(p(0.0, 0.0, 0.0), 0.0),
        );
        let sub = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            boat,
            false,
            body(p(0.0, -30.0, 800.0), 2.5),
        );
        let ship = state.spawn(
            "merchant",
            UnitKind::Ship,
            Side::Axis,
            c2,
            false,
            body(p(0.0, 0.0, -6000.0), 0.0),
        );
        opensh_sim::asw::equip_units(&vfs, &mut state, 19410601, &[e]);
        orders.push(Order {
            unit: sub,
            command: Command::Speed(2.5),
        });
        groups.push((e, sub, ship));
    }
    step(&mut state, &orders, &mut events);
    for _ in 0..(3 * TICKS_PER_SECOND) {
        step(&mut state, &[], &mut events);
    }
    let row = |g: &(UnitId, UnitId, UnitId)| {
        (
            unit_sea_state(&state, g.0).expect("modelled sea"),
            state.bodies[g.1.index()].speed,
            state.sensors.acoustic.time_to_detect(g.0, g.1),
            state.sensors.time_to_detect(g.0, g.2),
        )
    };
    let (calm, rough) = (row(&groups[0]), row(&groups[1]));
    println!(
        "sea scale {:.2} / {:.2}; (sea state, boat speed, to hear, to see): calm {calm:?}, rough {rough:?}",
        places[0].0, places[1].0
    );
    assert!(rough.0 > calm.0 + 1.0);
    assert!(
        (calm.1 - rough.1).abs() < 0.05 * calm.1.max(0.1),
        "boat speeds"
    );
    let worse = |c: Option<f64>, r: Option<f64>| {
        let c = c.expect("the calm escort detects");
        r.is_none_or(|r| r > c * 1.05)
    };
    assert!(worse(calm.2, rough.2), "hearing");
    assert!(worse(calm.3, rough.3), "sight");
}
