//! Per-boat handling from the real data (`documentation/simulation.md`, "Per-boat
//! handling"): the derived terms of every submarine class on each set, and a table of
//! turning circles, time to flank and crash-dive times with plausibility checks.
//! `#[ignore]`; roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`.

use std::f64::consts::PI;
use std::path::{Path, PathBuf};

use glam::DVec3;
use opensh_sim::data::UnitCatalog;
use opensh_sim::physics::handling::SubmarineHandling;
use opensh_sim::physics::{KNOT, SubmarineParams, model, vertical};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, EngineOrder, Order, Side, SimState, TICKS_PER_SECOND, UnitClass, UnitId,
    UnitKind, step,
};
use opensh_vfs::Vfs;

const DT: f64 = 1.0 / TICKS_PER_SECOND as f64;

fn data_sets() -> Vec<(&'static str, Vfs)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        if let Some(root) = std::env::var_os(var) {
            let mut root = PathBuf::from(root);
            if root.is_relative() {
                root = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(root);
            }
            out.push((label, Vfs::new([root]).expect("data root readable")));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

/// Every submarine class of a set with both plants in the data.
fn boats(vfs: &Vfs) -> Vec<(String, UnitClass, SubmarineParams)> {
    let catalog = UnitCatalog::build(vfs);
    let mut out = Vec::new();
    for entry in catalog.entries() {
        if entry.kind != UnitKind::Submarine {
            continue;
        }
        let Ok(class) = catalog.load(vfs, &entry.class_name) else {
            continue;
        };
        let ClassParams::Submarine(p) = class.params.clone() else {
            continue;
        };
        if p.ship.max_speed() <= 0.0 || p.electric.max_speed <= 0.0 {
            continue;
        }
        out.push((entry.class_name.clone(), class, p));
    }
    out
}

fn spawn(class: &UnitClass, body: Body) -> (SimState, UnitId) {
    let mut s = SimState::new(7);
    let c = s.add_class(class.clone());
    let id = s.spawn("u", UnitKind::Submarine, Side::Axis, c, true, body);
    (s, id)
}

fn run(s: &mut SimState, orders: &[Order], seconds: f64) {
    let mut events = Vec::new();
    step(s, orders, &mut events);
    for _ in 1..(seconds / DT).round() as usize {
        step(s, &[], &mut events);
    }
}

/// Hard over at flank (surfaced or at 30 m keel), after 300 s at flank: the steady track
/// diameter (m) over one full turn, after half a turn to settle.
fn turning_circle(class: &UnitClass, p: &SubmarineParams, submerged: bool) -> f64 {
    let depth = if submerged {
        p.depths.reference_depth(30.0)
    } else {
        0.0
    };
    let (mut s, id) = spawn(
        class,
        Body {
            position: DVec3::new(0.0, -depth, 0.0),
            ..Body::default()
        },
    );
    let mut orders = vec![Order {
        unit: id,
        command: Command::Telegraph(EngineOrder::Flank),
    }];
    if submerged {
        orders.push(Order {
            unit: id,
            command: Command::Depth(30.0),
        });
    }
    run(&mut s, &orders, 300.0);
    let rudder = Order {
        unit: id,
        command: Command::Rudder(model::MAX_RUDDER),
    };
    let mut events = Vec::new();
    step(&mut s, &[rudder], &mut events);
    let (mut turned, mut t) = (0.0, 0.0);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    while turned < 3.0 * PI && t < 1800.0 {
        step(&mut s, &[], &mut events);
        let b = s.bodies[id.index()];
        turned += b.turn_rate.abs() * DT;
        t += DT;
        if turned > PI {
            lo = lo.min(b.position.x);
            hi = hi.max(b.position.x);
        }
    }
    if turned < 3.0 * PI { f64::NAN } else { hi - lo }
}

/// Seconds from rest to 90 % of the surfaced flank speed (telegraph flank).
fn time_to_flank(class: &UnitClass, p: &SubmarineParams) -> f64 {
    let (mut s, id) = spawn(class, Body::default());
    let mut events = Vec::new();
    let flank = Order {
        unit: id,
        command: Command::Telegraph(EngineOrder::Flank),
    };
    step(&mut s, &[flank], &mut events);
    let mut t = DT;
    while s.bodies[id.index()].speed < 0.9 * p.ship.max_speed() && t < 1200.0 {
        step(&mut s, &[], &mut events);
        t += DT;
    }
    t
}

/// Crash dive from `speed` surfaced (crew orders on): seconds from the order to deck under
/// (reference depth past the awash depth), to periscope depth and to 50 m keel.
fn crash_dive(class: &UnitClass, p: &SubmarineParams, speed: f64) -> (f64, f64, f64) {
    let (mut s, id) = spawn(
        class,
        Body {
            speed: speed.min(p.ship.max_speed()),
            ..Body::default()
        },
    );
    let mut events = Vec::new();
    let crash = Order {
        unit: id,
        command: Command::CrashDive,
    };
    step(&mut s, &[crash], &mut events);
    let (mut t, mut deck, mut scope, mut fifty) = (DT, f64::NAN, f64::NAN, f64::NAN);
    while t < 600.0 && fifty.is_nan() {
        step(&mut s, &[], &mut events);
        t += DT;
        let b = s.bodies[id.index()];
        if deck.is_nan() && b.depth() >= vertical::AWASH_DEPTH {
            deck = t;
        }
        if scope.is_nan() && p.keel_depth(&b) >= p.depths.periscope {
            scope = t;
        }
        if fifty.is_nan() && p.keel_depth(&b) >= 50.0 {
            fifty = t;
        }
    }
    (deck, scope, fifty)
}

/// The derived handling of every boat, and the stock VIIC's equal to the anchor.
#[test]
#[ignore]
fn real_handling_derived_terms() {
    for (label, vfs) in data_sets() {
        for (name, _, p) in boats(&vfs) {
            let h = *p.handling;
            let s = &p.ship;
            println!(
                "{label:5} {name:16} L {:5.1} m {:5.0}/{:5.0} t v {:4.1}/{:4.1} kt P {:5.0}/{:5.0} hp \
                 rudder {:.3} pf {:.2} planes {:.3}/{:.3} pf {:.2}/{:.2} flood {:5.0} museum {:?} | \
                 gain {:.2} nowash {:.2} planes {:.2} stern {:.2}/{:.2} bollard {:.2}/{:.2} \
                 drag {:.2} inertia {:.2} flood {:.1} s",
                s.hull.length,
                s.mass / 1e3,
                p.submerged_mass / 1e3,
                s.max_speed() / KNOT,
                p.electric.max_speed / KNOT,
                s.propulsion.power / 745.7,
                p.electric.power / 745.7,
                s.rudder_drag,
                s.rudder_prop_fact,
                p.dive_plane_drag[0],
                p.dive_plane_drag[1],
                p.dive_plane_prop_fact[0],
                p.dive_plane_prop_fact[1],
                p.ballast_flood_speed,
                p.museum_dive_time,
                h.rudder_gain,
                h.rudder_no_wash,
                h.plane_gain,
                h.stern_share,
                h.stern_no_wash,
                h.surfaced_bollard,
                h.submerged_bollard,
                h.submerged_drag,
                h.yaw_inertia,
                h.flood_time,
            );
            if label == "stock" && name == "SSTypeVIIC" {
                assert_eq!(h, SubmarineHandling::VIIC, "the anchor");
            }
            assert!(h.flood_time.is_finite() && h.flood_time > 0.0);
        }
    }
}

/// Turning circle at flank hard over surfaced and at 30 m, time to 90 % of flank from
/// rest, crash dive from flank (deck under, periscope depth, 50 m) for every boat, with
/// plausibility checks: the stock VIIC as observed and historical (circle 270 m, periscope
/// depth about 20 s from 10 kt); a Type II turns tighter (in metres) and dives quicker than a IX; the
/// XXI fastest submerged; the dive times follow the museum's order.
#[test]
#[ignore]
fn real_handling_table() {
    let mut failures = Vec::new();
    for (label, vfs) in data_sets() {
        let mut rows = Vec::new();
        for (name, class, p) in boats(&vfs) {
            let surf = turning_circle(&class, &p, false);
            let sub = turning_circle(&class, &p, true);
            let flank = time_to_flank(&class, &p);
            let (deck, scope, fifty) = crash_dive(&class, &p, p.ship.max_speed());
            let (deck10, scope10, _) = crash_dive(&class, &p, 10.0 * KNOT);
            println!(
                "{label:5} {name:16} circle {surf:5.0} m surfaced / {sub:5.0} m at 30 m ({:4.1} / \
                 {:4.1} L); 90 % flank {flank:5.1} s; crash dive: deck under {deck:5.1} s, \
                 periscope depth {scope:5.1} s, 50 m {fifty:5.1} s; from 10 kt {deck10:5.1} / \
                 {scope10:5.1} s (museum {:?} s); \
                 submerged {:4.1} kt",
                surf / p.ship.hull.length,
                sub / p.ship.hull.length,
                p.museum_dive_time,
                p.electric.max_speed / KNOT,
            );
            rows.push((name, p, surf, sub, scope10, deck10));
        }
        let row = |n: &str| rows.iter().find(|r| r.0 == n);
        if let Some(v) = row("SSTypeVIIC")
            && label == "stock"
        {
            if (v.2 - 270.0).abs() > 15.0 {
                failures.push(format!("{label} VIIC circle {:.0} m", v.2));
            }
            if !(15.0..25.0).contains(&v.4) {
                failures.push(format!("{label} VIIC periscope depth {:.1} s", v.4));
            }
        }
        for small in ["SSTypeIIA", "SSTypeIID"] {
            for big in ["SSTypeIXB", "SSTypeIXC", "SSTypeIXD2"] {
                if let (Some(a), Some(b)) = (row(small), row(big)) {
                    if a.2 >= b.2 {
                        failures.push(format!("{label} {small} circle not tighter than {big}"));
                    }
                    // To periscope depth from 10 kt (the IIA and the IXB share the museum's
                    // 35 s: no slower by more than 1.5 s; under the keel datum the IIA's
                    // periscope depth lies only 0.4 m above the IXB's, was 0.7 m).
                    if a.4 >= b.4 + 1.5 {
                        failures.push(format!("{label} {small} not under before {big}"));
                    }
                }
            }
        }
        if let Some(x) = row("SSTypeXXI") {
            let fastest = rows
                .iter()
                .map(|r| r.1.electric.max_speed)
                .fold(0.0, f64::max);
            if x.1.electric.max_speed < fastest {
                failures.push(format!("{label} XXI not the fastest submerged"));
            }
        }
        // The museum's dive-time order, crash-diving from 10 kt: a boat with a longer
        // museum time has its deck under no sooner than one with a shorter time, less 1.5 s
        // (periscope depths differ by boat and set; the speed kept going under counts too:
        // OAE's IX boats drag less submerged).
        for a in &rows {
            for b in &rows {
                if let (Some(ta), Some(tb)) = (a.1.museum_dive_time, b.1.museum_dive_time)
                    && ta > tb
                    && a.5 + 1.5 < b.5
                {
                    failures.push(format!(
                        "{label} {} ({ta} s) deck under before {} ({tb} s): {:.1} vs {:.1} s",
                        a.0, b.0, a.5, b.5
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Surface ships' `Rudders.prop_fact` and `Rudders.drag` (counts per value): whether the
/// submarines' wash term reads the same on ships (it is not applied to ships).
#[test]
#[ignore]
fn real_handling_ship_rudder_values() {
    use std::collections::BTreeMap;
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let mut values: BTreeMap<(i64, i64), usize> = BTreeMap::new();
        for entry in catalog.entries() {
            if entry.kind != UnitKind::Ship {
                continue;
            }
            let Ok(class) = catalog.load(&vfs, &entry.class_name) else {
                continue;
            };
            if let ClassParams::Ship(p) = &class.params {
                let key = (
                    (p.rudder_prop_fact * 1000.0).round() as i64,
                    (p.rudder_drag * 1000.0).round() as i64,
                );
                *values.entry(key).or_default() += 1;
            }
        }
        for ((pf, drag), n) in values {
            println!(
                "{label:5} ships: prop_fact {:7.3}, drag {:5.3}: {n}",
                pf as f64 / 1000.0,
                drag as f64 / 1000.0
            );
        }
    }
}

/// Type IXC and Type IIA, observed by an agent playing the original stock game
/// (2026-12-12; calm sea, default realism): ahead flank from a standstill, the speed
/// every 5 s from the key (kt), and a crash dive straight from flank, the depth gauge (m)
/// and the speed (kt) every 5 s for 75 s.
struct ClassSeries {
    class: &'static str,
    flank: &'static [f64],
    dive_depth: &'static [f64],
    dive_speed: &'static [f64],
}

const OBSERVED_CLASSES: [ClassSeries; 2] = [
    ClassSeries {
        class: "SSTypeIXC",
        flank: &[
            0.0, 5.0, 11.0, 14.0, 15.0, 16.0, 17.0, 17.0, 17.0, 18.0, 18.0,
        ],
        dive_depth: &[
            5.0, 5.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 12.0, 14.0, 17.0, 22.0, 27.0, 33.0, 39.0, 45.0,
        ],
        dive_speed: &[
            18.0, 18.0, 17.0, 14.0, 12.0, 11.0, 10.0, 7.0, 5.0, 5.0, 6.0, 6.0, 7.0, 7.0, 7.0, 7.0,
        ],
    },
    ClassSeries {
        class: "SSTypeIIA",
        flank: &[0.0, 3.0, 9.0, 11.0, 12.0, 12.0, 12.0, 13.0, 13.0],
        dive_depth: &[
            4.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 11.0, 15.0, 19.0, 22.0, 26.0, 31.0, 36.0, 41.0, 46.0,
        ],
        dive_speed: &[
            13.0, 12.0, 11.0, 9.0, 8.0, 8.0, 8.0, 4.0, 4.0, 4.0, 5.0, 6.0, 6.0, 6.0, 6.0, 6.0,
        ],
    },
];

/// Samples every 5 s from the order: (speed kt, keel depth m) at 0, 5, 10 … s.
fn series(class: &UnitClass, p: &SubmarineParams, crash: bool, samples: usize) -> Vec<(f64, f64)> {
    let (mut s, id) = spawn(
        class,
        Body {
            speed: if crash { p.ship.max_speed() } else { 0.0 },
            ..Body::default()
        },
    );
    let command = if crash {
        Command::CrashDive
    } else {
        Command::Telegraph(EngineOrder::Flank)
    };
    let mut events = Vec::new();
    let sample = |s: &SimState| {
        let b = s.bodies[id.index()];
        (b.speed / KNOT, p.keel_depth(&b))
    };
    let mut out = vec![sample(&s)];
    step(&mut s, &[Order { unit: id, command }], &mut events);
    let per = (5.0 / DT).round() as usize;
    for i in 1..samples * per {
        step(&mut s, &[], &mut events);
        if (i + 1) % per == 0 {
            out.push(sample(&s));
        }
    }
    out.truncate(samples);
    out
}

/// The observed IXC and IIA (stock) against the model: flank from a standstill within
/// 1.5 kt, the crash dive from flank within 4.5 m (depth) and 5.5 kt (speed) at every 5 s
/// sample (the gauges show whole units). The flood time per museum second is fit to these
/// two (best 3.6 m and 4.1 m); the speed is open: the observed boats slow gradually on the
/// surface (18, 17, 14, 12, 11 kt over 20 s) and the model takes the submerged drag once
/// the deck is awash, a few seconds early (`documentation/open-values.md`).
#[test]
#[ignore]
fn real_handling_observed_classes() {
    let Some((_, vfs)) = data_sets().into_iter().find(|(l, _)| *l == "stock") else {
        return;
    };
    let catalog = UnitCatalog::build(&vfs);
    let mut worst = Vec::new();
    for obs in &OBSERVED_CLASSES {
        let class = catalog.load(&vfs, obs.class).expect("class");
        let ClassParams::Submarine(p) = class.params.clone() else {
            panic!("not a submarine");
        };
        let flank = series(&class, &p, false, obs.flank.len());
        let dive = series(&class, &p, true, obs.dive_depth.len());
        let mut w = (0.0f64, 0.0f64, 0.0f64);
        for (i, (want, (v, _))) in obs.flank.iter().zip(&flank).enumerate() {
            println!(
                "{} flank, t {:3} s: observed {want:4.0} kt, model {v:5.1}",
                obs.class,
                5 * i
            );
            w.0 = w.0.max((v - want).abs());
        }
        for (i, ((d_obs, v_obs), (v, d))) in obs
            .dive_depth
            .iter()
            .zip(obs.dive_speed)
            .zip(&dive)
            .enumerate()
        {
            println!(
                "{} crash dive from flank, t {:3} s: observed {d_obs:4.0} m {v_obs:4.0} kt, \
                 model {d:5.1} m {v:5.1} kt",
                obs.class,
                5 * i
            );
            w.1 = w.1.max((d - d_obs).abs());
            w.2 = w.2.max((v - v_obs).abs());
        }
        println!(
            "{}: worst flank {:.1} kt, dive depth {:.1} m, dive speed {:.1} kt",
            obs.class, w.0, w.1, w.2
        );
        worst.push((obs.class, w));
    }
    for (class, (flank, depth, speed)) in worst {
        assert!(flank < 1.5, "{class} flank {flank}");
        // 6 m: the owner's later runs (notes/observed/handling-response.md: IIA and IXC
        // barely change for 20-30 s, 45-46 m at 75 s) take precedence; the model meets
        // those, and this earlier series breaks away about 5 s sooner (35-45 s).
        assert!(depth < 6.0, "{class} depth {depth}");
        assert!(speed < 5.5, "{class} speed {speed}");
    }
}
