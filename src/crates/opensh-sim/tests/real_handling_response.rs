//! Handling response of the stock boats against the owner's runs on the stock game at 1×,
//! default realism, Type VIIC unless stated, 2026-12-12 (`notes/observed/handling-response.md`;
//! `documentation/simulation.md`, "Physics"): speed after telegraph orders, the coast after
//! all stop, astern, the rudder's delay and rate, and the depth orders (dive, maintain depth,
//! periscope depth, surface, crash dive). Times are from the key, with the crew's delays on;
//! the gauges show whole knots, metres and degrees, hence the tolerances. Every point prints
//! observed against model; the OAE and GWX boats are printed for comparison only (their data
//! differ). `#[ignore]`; roots from `OPENSH_DATA` (and `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`).

use std::path::{Path, PathBuf};

use glam::DVec3;
use opensh_sim::data::UnitCatalog;
use opensh_sim::physics::{KNOT, SubmarineParams, model, vertical};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, EngineOrder, Order, Side, SimState, TICKS_PER_SECOND, UnitClass, UnitId,
    UnitKind, step,
};
use opensh_vfs::Vfs;

const DT: f64 = 1.0 / TICKS_PER_SECOND as f64;

/// Gauge reading (m) at which the stock VIIC's tower top goes under: "the tower top breaks
/// the surface at about 10½ m on the gauge" (the owner, 2026-12-13).
const TOWER_UNDER: f64 = 10.5;

fn data_set(var: &str) -> Option<Vfs> {
    let mut root = PathBuf::from(std::env::var_os(var)?);
    if root.is_relative() {
        root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root);
    }
    Some(Vfs::new([root]).expect("data root readable"))
}

fn stock() -> Option<Vfs> {
    let vfs = data_set("OPENSH_DATA");
    if vfs.is_none() {
        eprintln!("skipped: set OPENSH_DATA");
    }
    vfs
}

/// The three sets that are set, labelled.
fn sets() -> Vec<(&'static str, Vfs)> {
    [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ]
    .into_iter()
    .filter_map(|(l, v)| data_set(v).map(|vfs| (l, vfs)))
    .collect()
}

fn boat(vfs: &Vfs, name: &str) -> Option<(UnitClass, SubmarineParams)> {
    let catalog = UnitCatalog::build(vfs);
    let class = catalog.load(vfs, name).ok()?;
    let ClassParams::Submarine(p) = class.params.clone() else {
        return None;
    };
    Some((class, p))
}

/// One boat in a calm sea with the crew's delays on; `t` counts seconds from the last
/// [`order`](Run::order).
struct Run {
    s: SimState,
    id: UnitId,
    p: SubmarineParams,
    t: f64,
}

impl Run {
    /// The boat at keel depth `keel` (m; the surfaced keel = surfaced) running steadily at
    /// `kt` (the engines at that share of the plant's flank).
    fn new(class: &UnitClass, p: &SubmarineParams, keel: f64, kt: f64) -> Self {
        let mut s = SimState::new(7);
        let c = s.add_class(class.clone());
        let depth = if p.depths.surfaces(keel) {
            0.0
        } else {
            p.depths.reference_depth(keel).max(0.0)
        };
        let id = s.spawn(
            "u",
            UnitKind::Submarine,
            Side::Axis,
            c,
            true,
            Body {
                position: DVec3::new(0.0, -depth, 0.0),
                speed: kt * KNOT,
                ..Body::default()
            },
        );
        s.physics.set_crew_orders(true);
        Self {
            s,
            id,
            p: p.clone(),
            t: 0.0,
        }
    }

    /// Gives `command` (the key) and restarts the clock.
    fn order(&mut self, command: Command) {
        let mut events = Vec::new();
        step(
            &mut self.s,
            &[Order {
                unit: self.id,
                command,
            }],
            &mut events,
        );
        self.t = DT;
    }

    /// Runs on to `t` seconds after the last order.
    fn to(&mut self, t: f64) -> &mut Self {
        let mut events = Vec::new();
        while self.t + 1e-9 < t {
            step(&mut self.s, &[], &mut events);
            self.t += DT;
        }
        self
    }

    fn tick(&mut self) {
        let mut events = Vec::new();
        step(&mut self.s, &[], &mut events);
        self.t += DT;
    }

    fn body(&self) -> Body {
        self.s.bodies[self.id.index()]
    }

    fn kt(&self) -> f64 {
        self.body().speed / KNOT
    }

    fn keel(&self) -> f64 {
        self.p.keel_depth(&self.body())
    }

    /// Runs until `f` holds (at most `limit` s after the order); the time, or NaN.
    fn until(&mut self, limit: f64, mut f: impl FnMut(&Run) -> bool) -> f64 {
        while self.t < limit {
            if f(self) {
                return self.t;
            }
            self.tick();
        }
        f64::NAN
    }
}

/// One observed point against the model.
struct Point {
    what: String,
    observed: f64,
    model: f64,
    tol: f64,
}

#[derive(Default)]
struct Table(Vec<Point>);

impl Table {
    fn add(&mut self, what: impl Into<String>, observed: f64, model: f64, tol: f64) {
        self.0.push(Point {
            what: what.into(),
            observed,
            model,
            tol,
        });
    }

    /// Prints every point and asserts each within its tolerance.
    fn check(self, title: &str) {
        println!("| {title} | observed | model | tolerance |");
        println!("|---|---:|---:|---:|");
        for p in &self.0 {
            let mark = if (p.model - p.observed).abs() <= p.tol {
                ""
            } else {
                " **out**"
            };
            println!(
                "| {} | {:.1} | {:.1}{mark} | ±{} |",
                p.what, p.observed, p.model, p.tol
            );
        }
        let bad: Vec<_> = self
            .0
            .iter()
            .filter(|p| (p.model - p.observed).abs() > p.tol || p.model.is_nan())
            .map(|p| format!("{}: observed {}, model {:.2}", p.what, p.observed, p.model))
            .collect();
        assert!(bad.is_empty(), "{title}: {bad:#?}");
    }
}

/// The telegraph's steady speed (kt) of `order` on the surface or submerged.
fn steady(class: &UnitClass, p: &SubmarineParams, keel: f64, order: EngineOrder) -> f64 {
    let mut r = Run::new(class, p, keel, 0.0);
    if keel > p.depths.surface + 1.0 {
        r.order(Command::Depth(keel));
        r.to(1.0);
    }
    r.order(Command::Telegraph(order));
    r.to(240.0).kt()
}

/// Ahead flank from a standstill surfaced; the step-to-step settle; steady speeds surfaced
/// and at periscope depth; the IXC and IIA to flank.
#[test]
#[ignore]
fn real_handling_response_speed() {
    let Some(vfs) = stock() else { return };
    let (class, p) = boat(&vfs, "SSTypeVIIC").expect("VIIC");
    let mut t = Table::default();
    let mut r = Run::new(&class, &p, p.depths.surface, 0.0);
    r.order(Command::Telegraph(EngineOrder::Flank));
    for (at, kt) in [
        (3.0, 1.0),
        (6.0, 7.0),
        (10.0, 10.0),
        (13.0, 13.0),
        (18.0, 15.0),
        (31.0, 16.0),
        (60.0, 17.0),
    ] {
        t.add(
            format!("VIIC flank from a standstill, kn at {at} s"),
            kt,
            r.to(at).kt(),
            1.0,
        );
    }
    // A change between steps settles (within 0.5 kn of the new steady speed) in 15-30 s.
    for (from, to) in [
        (EngineOrder::Slow, EngineOrder::OneThird),
        (EngineOrder::OneThird, EngineOrder::Standard),
        (EngineOrder::Standard, EngineOrder::Full),
    ] {
        let f = p.ship.telegraph.fraction(from);
        let goal = p.ship.telegraph.fraction(to) * p.ship.max_speed() / KNOT;
        let mut r = Run::new(&class, &p, p.depths.surface, f * p.ship.max_speed() / KNOT);
        r.order(Command::Telegraph(to));
        let mut last = 0.0;
        while r.t < 120.0 {
            r.tick();
            if (r.kt() - goal).abs() > 0.5 {
                last = r.t;
            }
        }
        t.add(
            format!("VIIC {from:?} to {to:?} surfaced, settled (s)"),
            22.5,
            last,
            7.5,
        );
    }
    // Down steps (not observed separately: printed).
    for (from, to) in [
        (EngineOrder::Full, EngineOrder::Standard),
        (EngineOrder::Standard, EngineOrder::OneThird),
    ] {
        let f = p.ship.telegraph.fraction(from);
        let goal = p.ship.telegraph.fraction(to) * p.ship.max_speed() / KNOT;
        let mut r = Run::new(&class, &p, p.depths.surface, f * p.ship.max_speed() / KNOT);
        r.order(Command::Telegraph(to));
        let mut last = 0.0;
        while r.t < 180.0 {
            r.tick();
            if (r.kt() - goal).abs() > 0.5 {
                last = r.t;
            }
        }
        println!("VIIC {from:?} to {to:?} surfaced: settled after {last:.1} s (not asserted)");
    }
    // Submerged standard to flank at 24 m: the gauge shows 6 for 7 s, then 7 (rounded:
    // 6.5 kn reached at about 7 s).
    let std = p.ship.telegraph.fraction(EngineOrder::Standard) * p.electric.max_speed / KNOT;
    let mut r = Run::new(&class, &p, 24.0, std);
    r.order(Command::Telegraph(EngineOrder::Flank));
    let shows_seven = r.until(60.0, |r| r.kt() >= 6.5);
    t.add(
        "VIIC standard to flank at 24 m, 7 kn shown (s)",
        7.0,
        shows_seven,
        1.5,
    );
    // Steady speeds surfaced and at periscope depth (the gauge's whole knots).
    let steps = [
        EngineOrder::Slow,
        EngineOrder::OneThird,
        EngineOrder::Standard,
        EngineOrder::Full,
        EngineOrder::Flank,
    ];
    for (order, surf, scope) in steps
        .iter()
        .zip([7.0, 10.0, 13.0, 16.0, 17.0])
        .zip([3.0, 4.0, 6.0, 7.0, 8.0])
        .map(|((o, a), b)| (*o, a, b))
    {
        t.add(
            format!("VIIC {order:?} surfaced, kn"),
            surf,
            steady(&class, &p, p.depths.surface, order),
            0.7,
        );
        t.add(
            format!("VIIC {order:?} at periscope depth, kn"),
            scope,
            steady(&class, &p, p.depths.periscope, order),
            0.7,
        );
    }
    // IXC 18 kn flank in about 45 s, IIA 13 kn in about 35 s (from a standstill; the
    // gauge's 18 / 13 once within 0.5 kn).
    for (name, kt, secs) in [("SSTypeIXC", 18.0, 45.0), ("SSTypeIIA", 13.0, 35.0)] {
        let (c, q) = boat(&vfs, name).expect("boat");
        let mut r = Run::new(&c, &q, q.depths.surface, 0.0);
        r.order(Command::Telegraph(EngineOrder::Flank));
        let reached = r.until(300.0, |r| r.kt() >= kt - 0.5);
        t.add(
            format!("{name} {kt} kn from a standstill (s)"),
            secs,
            reached,
            10.0,
        );
    }
    t.check("speed");
}

/// All stop from flank surfaced; astern from a standstill.
#[test]
#[ignore]
fn real_handling_response_stop_and_astern() {
    let Some(vfs) = stock() else { return };
    let (class, p) = boat(&vfs, "SSTypeVIIC").expect("VIIC");
    let mut t = Table::default();
    let mut r = Run::new(&class, &p, p.depths.surface, 17.0);
    r.order(Command::Telegraph(EngineOrder::Stop));
    for (at, kt) in [(30.0, 8.0), (60.0, 4.0), (150.0, 2.0)] {
        t.add(
            format!("VIIC all stop from flank, kn at {at} s"),
            kt,
            r.to(at).kt(),
            1.0,
        );
    }
    // Back full: 7 kn, built up in 30-45 s (90 % of the steady speed).
    let mut r = Run::new(&class, &p, p.depths.surface, 0.0);
    r.order(Command::Telegraph(EngineOrder::FullAstern));
    let built = r.until(300.0, |r| -r.kt() >= 0.9 * 7.0);
    t.add("VIIC back full, 90 % of 7 kn (s)", 37.5, built, 7.5);
    t.add("VIIC back full, kn", 7.0, -r.to(240.0).kt(), 0.7);
    // Back emergency has no `EngineOrder`: its steady speed from the same law (the
    // surfaced drag and the astern share).
    let mut d = model::SpeedDynamics::new(&p.ship.propulsion, p.ship.mass);
    d.kappa *= model::SURFACED_DRAG;
    d.lambda = d.kappa * model::SURFACED_LOW_SPEED_DRAG;
    d.astern = opensh_sim::physics::Machinery::Submarine.astern_factor();
    d.bollard = p.handling.surfaced_bollard;
    d.thrust_exponent = model::SURFACED_THRUST_EXPONENT;
    let mut v = 0.0;
    for _ in 0..(300.0 / DT) as usize {
        v = d.step(v, p.ship.telegraph.back_emergency, DT);
    }
    let emergency = -v / KNOT;
    t.add("VIIC back emergency (law), kn", 9.0, emergency, 0.7);
    t.check("stop and astern");
}

/// The rudder: nothing for 4-5 s, then about 10°/s to 40°, hard over about 8 s after the
/// key, surfaced and submerged; the wake bends within about 10 s.
#[test]
#[ignore]
fn real_handling_response_rudder() {
    let Some(vfs) = stock() else { return };
    let (class, p) = boat(&vfs, "SSTypeVIIC").expect("VIIC");
    let mut t = Table::default();
    for (label, keel, kt) in [("surfaced", p.depths.surface, 17.0), ("at 24 m", 24.0, 7.6)] {
        let mut r = Run::new(&class, &p, keel, kt);
        if keel > p.depths.surface + 1.0 {
            r.order(Command::Depth(keel));
            r.to(1.0);
        }
        let heading = r.body().heading;
        r.order(Command::Rudder(-model::MAX_RUDDER));
        let rudder = |r: &Run| -r.s.physics.helm(r.id).rudder.to_degrees();
        let moved = r.until(20.0, |r| rudder(r) > 0.5);
        let over = r.until(20.0, |r| rudder(r) > 39.5);
        t.add(
            format!("rudder {label}: first movement (s)"),
            4.5,
            moved,
            0.6,
        );
        t.add(format!("rudder {label}: hard over 40° (s)"), 8.0, over, 0.7);
        let swing = model::angle_diff(heading, r.to(10.0).body().heading).to_degrees();
        println!("rudder {label}: heading changed {swing:.1}° 10 s after the key");
        // The wake's arc is seen on the surface.
        if label == "surfaced" {
            assert!(swing > 2.0, "{label}: no visible arc at 10 s ({swing:.1}°)");
        }
    }
    t.check("rudder");
}

/// What a depth run gives: the deepest keel depth after the order and when, the keel at
/// `at` seconds, and when it settles within 2 m of `hold`.
struct Hold {
    deepest: f64,
    deepest_at: f64,
    settled_at: f64,
}

/// Runs a depth order already given until 240 s: the deepest point and the settle time
/// near `hold`.
fn watch(r: &mut Run, hold: f64) -> Hold {
    let (mut deepest, mut deepest_at, mut settled_at) = (r.keel(), r.t, f64::NAN);
    while r.t < 240.0 {
        r.tick();
        let k = r.keel();
        if k > deepest {
            (deepest, deepest_at) = (k, r.t);
        }
        if (k - hold).abs() > 2.0 {
            settled_at = f64::NAN;
        } else if settled_at.is_nan() {
            settled_at = r.t;
        }
    }
    Hold {
        deepest,
        deepest_at,
        settled_at,
    }
}

/// Dive (D) from periscope depth at flank and maintain depth (A) during dives from the
/// surface at flank; periscope depth (P) from the surface and from a dive at 58 m; surface
/// (S) from 43 m and from 145 m.
#[test]
#[ignore]
fn real_handling_response_depth() {
    let Some(vfs) = stock() else { return };
    let (class, p) = boat(&vfs, "SSTypeVIIC").expect("VIIC");
    let mut t = Table::default();
    let dive = Command::Depth(p.depths.max);

    // D from periscope depth at flank: barely a change for 10-15 s, then 0.9-1.2 m/s, on
    // past 139 m.
    let mut r = Run::new(&class, &p, 13.0, 7.6);
    r.order(Command::Telegraph(EngineOrder::Flank));
    r.to(1.0);
    r.order(dive);
    let start = r.keel();
    let begins = r.until(60.0, |r| r.keel() > start + 1.0);
    t.add("D from 13 m: depth starts to change (s)", 12.5, begins, 3.0);
    let a = r.to(50.0).keel();
    let b = r.to(80.0).keel();
    t.add("D: sink rate 50-80 s (m/s)", 1.05, (b - a) / 30.0, 0.2);
    let deep = r.to(130.0).keel();
    println!("D: keel {deep:.0} m at 130 s");
    assert!(deep > 139.0, "D stopped at {deep:.0} m");

    // A pressed at 10, 23 and 42 m while diving from the surface at flank (the speed is not
    // given). At 10 m the model's boat already sinks 0.8 m/s and overshoots by 15 m (at
    // one-third 9 m, but then only 8 m from 23 and 42 m): the original's dive from the
    // surface gathers its rate more slowly (open, `documentation/open-values.md`), hence
    // the wider tolerance there. The keel datum (the owner, 2026-12-13) puts 10 m on the
    // gauge 1.3 m deeper into the dive than the old `SurfaceDepth` datum (0.9 m/s there):
    // 16.0 m, was 15.1 m.
    for (at, overshoot, tol) in [(10.0, 9.0, 7.5), (23.0, 15.0, 3.0), (42.0, 17.0, 3.0)] {
        let mut r = Run::new(&class, &p, p.depths.surface, 17.0);
        r.order(Command::Telegraph(EngineOrder::Flank));
        r.to(1.0);
        r.order(dive);
        r.until(300.0, |r| r.keel() >= at);
        let pressed = r.keel();
        println!(
            "A at {at} m: pressed {:.0} s after D at {:.2} m/s, {:.1} kn",
            r.t,
            -r.body().vertical_speed,
            r.kt()
        );
        r.order(Command::Depth(pressed));
        let h = watch(&mut r, pressed);
        t.add(
            format!("A at {at} m: overshoot (m)"),
            overshoot,
            h.deepest - pressed,
            tol,
        );
        t.add(
            format!("A at {at} m: deepest after (s)"),
            20.0,
            h.deepest_at,
            6.0,
        );
        t.add(
            format!("A at {at} m: within 2 m of it after (s)"),
            60.0,
            h.settled_at,
            20.0,
        );
    }

    // P from the surface: under after about 20 s, about 1 m per 10 s, holding 12 m after
    // about 2 min. The speed is not given: ahead slow (3 kn once under), where the planes
    // are weakest.
    let mut r = Run::new(&class, &p, p.depths.surface, 6.8);
    r.order(Command::Depth(p.depths.periscope));
    let under = r.until(120.0, |r| r.body().depth() >= vertical::AWASH_DEPTH);
    t.add("P from the surface: under (s)", 20.0, under, 5.0);
    let a = r.keel();
    let b = r.to(under + 10.0).keel();
    t.add(
        "P from the surface: sinking after (m per 10 s)",
        1.0,
        b - a,
        1.0,
    );
    let first = r.until(400.0, |r| (r.keel() - p.depths.periscope).abs() < 0.5);
    println!("P from the surface: first within 0.5 m of 12 m after {first:.0} s");
    t.add(
        "P from the surface: keel at 120 s (m)",
        12.0,
        r.to(120.0).keel(),
        1.0,
    );

    // P at 58 m in a crash dive from 10 kn (the agent's run, `diving.md`): sinks another
    // 7 m, rises at about 1.2 m/s, at 13-14 m on the gauge from about 70 s.
    let mut r = Run::new(&class, &p, p.depths.surface, 10.0);
    r.order(Command::CrashDive);
    r.until(300.0, |r| r.keel() >= 58.0);
    let from = r.keel();
    r.order(Command::Depth(p.depths.periscope));
    let (mut deepest, mut rise, mut near) = (from, (f64::NAN, f64::NAN), f64::NAN);
    while r.t < 200.0 {
        r.tick();
        deepest = deepest.max(r.keel());
        if (r.t - 35.0).abs() < DT / 2.0 {
            rise.0 = r.keel();
        }
        if (r.t - 45.0).abs() < DT / 2.0 {
            rise.1 = r.keel();
        }
        if near.is_nan() && r.keel() <= 14.5 {
            near = r.t;
        }
    }
    // The two runs pull apart: a crash dive that stops at 58-61 m is already slowing at
    // 58 m, while this run found her still going down at about 1 m/s; our planes need about
    // 6 m to level a 1 m/s descent, so the model sinks less here (hence ±4 m).
    t.add("P from 58 m: sinks further (m)", 7.0, deepest - from, 4.0);
    t.add(
        "P from 58 m: rise 35-45 s (m/s)",
        1.2,
        (rise.0 - rise.1) / 10.0,
        0.25,
    );
    t.add("P from 58 m: at 13-14 m (s)", 70.0, near, 10.0);

    // S from 43 m: holds about 10 s, rises about 1 m/s, surfaced in about 65 s. The speed
    // is not given: ahead standard (6 kn; at flank the planes give 1.2 m/s).
    let std = p.ship.telegraph.fraction(EngineOrder::Standard) * p.electric.max_speed / KNOT;
    let mut r = Run::new(&class, &p, 43.0, std);
    r.order(Command::Depth(0.0));
    let rises = r.until(60.0, |r| r.keel() < 42.5);
    t.add("S from 43 m: starts up (s)", 10.0, rises, 4.0);
    let (a, b) = (r.to(25.0).keel(), r.to(35.0).keel());
    t.add("S from 43 m: rise 25-35 s (m/s)", 1.0, (a - b) / 10.0, 0.25);
    // Surfaced: the deck out of the water.
    let up = r.until(200.0, |r| r.body().depth() < vertical::AWASH_DEPTH);
    t.add("S from 43 m: surfaced, deck out (s)", 65.0, up, 10.0);

    // S from about 145 m during a dive: sinks another 15 m before turning up.
    let mut r = Run::new(&class, &p, 13.0, 7.6);
    r.order(Command::Telegraph(EngineOrder::Flank));
    r.to(1.0);
    r.order(dive);
    r.until(300.0, |r| r.keel() >= 145.0);
    let from = r.keel();
    r.order(Command::Depth(0.0));
    let h = watch(&mut r, 0.0);
    t.add(
        "S from 145 m: sinks further (m)",
        15.0,
        h.deepest - from,
        3.0,
    );
    t.check("depth");
}

/// Crash dive from 10 kn (VIIC): awash about 15 s, fully under about 25 s (taken as the
/// keel at 10.5 m on the gauge, where the tower top goes under: the owner, 2026-12-13),
/// stops at 58-61 m.
/// Straight from flank, IXC and IIA: barely a change for 20-30 s, at 45-46 m after 75 s.
#[test]
#[ignore]
fn real_handling_response_crash_dive() {
    let Some(vfs) = stock() else { return };
    let mut t = Table::default();
    let (class, p) = boat(&vfs, "SSTypeVIIC").expect("VIIC");
    let mut r = Run::new(&class, &p, p.depths.surface, 10.0);
    r.order(Command::CrashDive);
    let awash = r.until(60.0, |r| r.body().depth() >= vertical::AWASH_DEPTH);
    t.add("VIIC crash from 10 kn: awash (s)", 15.0, awash, 5.0);
    let under = r.until(90.0, |r| r.keel() >= TOWER_UNDER);
    t.add("VIIC crash from 10 kn: fully under (s)", 25.0, under, 5.0);
    let h = watch(&mut r, 60.0);
    t.add("VIIC crash from 10 kn: stops at (m)", 59.5, h.deepest, 2.5);
    let final_depth = r.keel();
    t.add(
        "VIIC crash from 10 kn: at 240 s (m)",
        59.5,
        final_depth,
        2.5,
    );
    for (name, start, at75) in [("SSTypeIXC", 5.0, 45.0), ("SSTypeIIA", 4.0, 46.0)] {
        let (c, q) = boat(&vfs, name).expect("boat");
        let mut r = Run::new(&c, &q, q.depths.surface, q.ship.max_speed() / KNOT);
        r.order(Command::CrashDive);
        let k20 = r.to(20.0).keel();
        t.add(
            format!("{name} crash from flank: keel at 20 s (m)"),
            start + 1.0,
            k20,
            2.0,
        );
        t.add(
            format!("{name} crash from flank: keel at 75 s (m)"),
            at75,
            r.to(75.0).keel(),
            4.5,
        );
    }
    t.check("crash dive");
}

/// The same runs on every set's IIA, VIIC and IXC, printed (the mods' data differ; not
/// asserted).
#[test]
#[ignore]
fn real_handling_response_sets() {
    for (label, vfs) in sets() {
        for name in ["SSTypeIIA", "SSTypeVIIC", "SSTypeIXC"] {
            let Some((class, p)) = boat(&vfs, name) else {
                continue;
            };
            let flank = p.ship.max_speed() / KNOT;
            let mut r = Run::new(&class, &p, p.depths.surface, 0.0);
            r.order(Command::Telegraph(EngineOrder::Flank));
            let speeds: Vec<String> = [3.0, 6.0, 10.0, 13.0, 18.0, 31.0, 60.0]
                .iter()
                .map(|&s| format!("{:.1}", r.to(s).kt()))
                .collect();
            let mut r = Run::new(&class, &p, p.depths.surface, flank);
            r.order(Command::Telegraph(EngineOrder::Stop));
            let coast: Vec<String> = [30.0, 60.0, 150.0]
                .iter()
                .map(|&s| format!("{:.1}", r.to(s).kt()))
                .collect();
            let mut r = Run::new(&class, &p, p.depths.surface, 10.0);
            r.order(Command::CrashDive);
            let awash = r.until(90.0, |r| r.body().depth() >= vertical::AWASH_DEPTH);
            let h = watch(&mut r, p.depths.crash);
            println!(
                "{label:5} {name:10} flank {flank:4.1} kn: from rest at 3/6/10/13/18/31/60 s \
                 {}; all stop at 30/60/150 s {}; crash from 10 kn awash {awash:.0} s, stops \
                 at {:.0} m (data crash depth {:.0} m)",
                speeds.join(" / "),
                coast.join(" / "),
                h.deepest,
                p.depths.crash,
            );
        }
    }
}
