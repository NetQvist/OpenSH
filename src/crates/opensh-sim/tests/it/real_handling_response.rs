//! Handling response of the stock boats against the observer's runs on the stock game at 1×,
//! default realism, Type VIIC unless stated, 2026-12-12 (`notes/observed/handling/handling-response.md`;
//! `documentation/simulation/physics.md`, "Physics"): speed after telegraph orders, the coast after
//! all stop, astern, the rudder's delay and rate, and the depth orders (dive, maintain depth,
//! periscope depth, surface, crash dive). Times are from the key, with the crew's delays on;
//! the gauges show whole knots, metres and degrees, hence the tolerances. Every point prints
//! observed against model; the OAE and GWX boats are printed for comparison only (their data
//! differ). `#[ignore]`; roots from `OPENSH_DATA` (and `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`).

use std::sync::Arc;

use glam::{DVec2, DVec3};
use opensh_sim::data::UnitCatalog;
use opensh_sim::physics::{KNOT, SubmarineParams, model, vertical};
use opensh_sim::seabed::{FlatSeabed, SlopedSeabed};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, EngineOrder, Order, Side, SimEventKind, SimState, TICKS_PER_SECOND, UnitClass,
    UnitId, UnitKind, step,
};
use opensh_vfs::Vfs;

const DT: f64 = 1.0 / TICKS_PER_SECOND as f64;

fn data_set(var: &str) -> Option<Vfs> {
    let root = opensh_testkit::data_root(var)?;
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
        // A boat started under way coasts at Stop until her first order
        // (twoteam/answers_round9_boat.md stopcreep DIV 4.1): the steady run is ordered.
        if kt != 0.0 {
            s.physics.set_crew_orders(false);
            step(
                &mut s,
                &[Order {
                    unit: id,
                    command: Command::Speed(kt * KNOT),
                }],
                &mut Vec::new(),
            );
        }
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

    /// An observed point the specification overrides: printed against the model, not
    /// asserted (the observation stays recorded, `notes/observed/handling/`).
    fn spec(&mut self, what: impl Into<String>, observed: f64, model: f64) {
        self.add(
            format!("{} (specification)", what.into()),
            observed,
            model,
            f64::INFINITY,
        );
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
    // Ahead slow from rest, every 15 s: 0, 4, 6, 6, 6, 7, 7 (an agent playing the original
    // stock game, 2026-12-12, `notes/observed/handling/orders.md`; whole knots).
    let mut r = Run::new(&class, &p, p.depths.surface, 0.0);
    r.order(Command::Telegraph(EngineOrder::Slow));
    for (i, kt) in [0.0, 4.0, 6.0, 6.0, 6.0, 7.0, 7.0].into_iter().enumerate() {
        let at = 15.0 * i as f64;
        t.add(
            format!("VIIC slow from a standstill, kn at {at} s"),
            kt,
            r.to(at.max(DT)).kt(),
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
        let goal =
            p.ship.telegraph.fraction(to) * p.ship.max_speed() / KNOT * model::STEADY_SPEED_SHARE;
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
        let goal =
            p.ship.telegraph.fraction(to) * p.ship.max_speed() / KNOT * model::STEADY_SPEED_SHARE;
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
    // The recorded low steps (an agent playing the original stock game, 2026-12-12,
    // `notes/observed/handling/orders.md`; the gauge unsigned, whole knots, every 15 s):
    // Back slow from 2 kn ahead 2, 1, 2, 3, 3, 3, 3, 3, 4; then Back standard 4, 4, 5, 5,
    // 5, 5, 6, 6, 6; Back full from 2 kn ahead 2, 4, 6, 7, 7, 7. Within 1 kn (rounding
    // and the shot's timing).
    let series = |r: &mut Run, order: EngineOrder, obs: &[f64], t: &mut Table, label: &str| {
        r.order(Command::Telegraph(order));
        for (i, kn) in obs.iter().enumerate() {
            let at = 15.0 * i as f64;
            let v = r.to(at.max(DT)).kt().abs();
            t.add(format!("VIIC {label}, kn at {at} s"), *kn, v, 1.0);
        }
    };
    let mut r = Run::new(&class, &p, p.depths.surface, 2.0);
    let slow = [2.0, 1.0, 2.0, 3.0, 3.0, 3.0, 3.0, 3.0, 4.0];
    series(
        &mut r,
        EngineOrder::SlowAstern,
        &slow,
        &mut t,
        "back slow from 2 ahead",
    );
    let standard = [4.0, 4.0, 5.0, 5.0, 5.0, 5.0, 6.0, 6.0, 6.0];
    series(
        &mut r,
        EngineOrder::HalfAstern,
        &standard,
        &mut t,
        "then back standard",
    );
    let mut r = Run::new(&class, &p, p.depths.surface, 2.0);
    let full = [2.0, 4.0, 6.0, 7.0, 7.0, 7.0];
    series(
        &mut r,
        EngineOrder::FullAstern,
        &full,
        &mut t,
        "back full from 2 ahead",
    );
    // Back emergency has no `EngineOrder`: its steady speed from the same law (the screws
    // turn for the throttle's share of flank, the astern share of it; `step::surge`).
    let emergency = -p.ship.telegraph.fraction(EngineOrder::EmergencyAstern)
        * model::STEADY_SPEED_SHARE
        * opensh_sim::physics::handling::SUBMARINE_ASTERN_SPEED
        * p.ship.max_speed()
        / KNOT;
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
    // Points marked `spec` follow the depth keeping, plane power and resistance of
    // twoteam/diving_spec_two_team.md 3.1, 3.3, 3.5, 4.1 (A) over the recorded runs
    // (instructions/sources.md): printed against the observation, not asserted.

    // D from periscope depth at flank: barely a change for 10-15 s, then 0.9-1.2 m/s, on
    // past 139 m.
    let mut r = Run::new(&class, &p, 13.0, 7.6);
    r.order(Command::Telegraph(EngineOrder::Flank));
    r.to(1.0);
    r.order(dive);
    let start = r.keel();
    let begins = r.until(60.0, |r| r.keel() > start + 1.0);
    t.spec("D from 13 m: depth starts to change (s)", 12.5, begins);
    let a = r.to(50.0).keel();
    let b = r.to(80.0).keel();
    t.add("D: sink rate 50-80 s (m/s)", 1.05, (b - a) / 30.0, 0.2);
    // On past 139 m: the record's 139 m 123.6 s after D (1 m on the gauge, 2.5 s between
    // shots at 1.2 m/s: ±4 m).
    let deep = r.to(123.6).keel();
    t.spec("D from 13 m: keel at 123.6 s (m)", 139.0, deep);

    // A pressed in the three recorded runs (an agent playing the original stock game,
    // 2026-12-12, `notes/observed/handling/diving.md`), as they were run: at 10 m in a dive
    // from the surface at ahead one third (A 40 s after D), at 23 and 42 m in dives from
    // periscope depth at ahead standard (A 30 and 55 s after D). Deepest 19 / 38 / 59 m at
    // 20-25 s, back within 1-2 m of the pressed depth after about a minute. At 10 m the
    // model's boat stops sooner (5 m past, about 12 s): the original's tanks go on filling
    // after A (open, `documentation/open-values.md`), hence the wider tolerance there.
    let third = p.ship.telegraph.fraction(EngineOrder::OneThird) * p.ship.max_speed() / KNOT;
    let std = p.ship.telegraph.fraction(EngineOrder::Standard) * p.electric.max_speed / KNOT;
    for (at, overshoot, tol) in [(10.0, 9.0, 7.5), (23.0, 15.0, 3.0), (42.0, 17.0, 3.0)] {
        let mut r = if at < p.depths.periscope {
            let mut r = Run::new(&class, &p, p.depths.surface, third);
            r.order(Command::Telegraph(EngineOrder::OneThird));
            r
        } else {
            let mut r = Run::new(&class, &p, p.depths.periscope, std);
            r.order(Command::Telegraph(EngineOrder::Standard));
            r
        };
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
        // Round 6's hull (the whole mass and pitch inertia, twoteam/answers_round6_hull.md
        // (A)) carries her about 21 m past at 23 and 42 m, deepest after about 30 s: the
        // specification decides there (asked, r6dive); at 10 m still asserted.
        if at < p.depths.periscope {
            t.add(
                format!("A at {at} m: overshoot (m)"),
                overshoot,
                h.deepest - pressed,
                tol,
            );
        } else {
            t.spec(
                format!("A at {at} m: overshoot (m)"),
                overshoot,
                h.deepest - pressed,
            );
        }
        if at < p.depths.periscope {
            // Open (`documentation/open-values.md`): the original goes on sinking for 20-25 s
            // and takes a minute to come back; ours stops after about 13 s and is back in
            // about 30 s. Printed, not asserted.
            println!(
                "A at {at} m (open): deepest after {:.1} s (observed 20-25), within 2 m after \
                 {:.1} s (observed about 60)",
                h.deepest_at, h.settled_at
            );
            continue;
        }
        t.spec(
            format!("A at {at} m: deepest after (s)"),
            22.5,
            h.deepest_at,
        );
        t.add(
            format!("A at {at} m: within 2 m of it after (s)"),
            60.0,
            h.settled_at,
            20.0,
        );
    }

    // P from the surface at ahead slow (6.8 kn surfaced). The observer's run of 2026-12-12
    // ("under after about 20 s, about 1 m per 10 s, 12 m after about 2 min") was not a timed
    // run (the observer, 2026-12-13, `notes/observed/handling/dive-sequence.md`), so it is judged by its
    // effect: at slow the planes do almost nothing and she goes down mostly on her tanks;
    // she gets under slowly (about 25-40 s), sinks faster as the tanks fill faster with
    // depth, eases off near periscope depth as the crew trims her back, and never sinks a
    // steady 3 m per 10 s; 12 m after about 2 min.
    let mut r = Run::new(&class, &p, p.depths.surface, 6.8);
    r.order(Command::Depth(p.depths.periscope));
    let under = r.until(120.0, |r| r.body().depth() >= vertical::AWASH_DEPTH);
    t.add("P at slow: under (s)", 32.5, under, 7.5);
    // Sinking per 10 s from the order to periscope depth.
    let mut r = Run::new(&class, &p, p.depths.surface, 6.8);
    r.order(Command::Depth(p.depths.periscope));
    let mut keels = vec![r.keel()];
    while r.t < 120.0 && r.keel() < p.depths.periscope - 0.5 {
        keels.push(r.to(r.t + 10.0).keel());
    }
    let rates: Vec<f64> = keels.windows(2).map(|w| w[1] - w[0]).collect();
    println!("P at slow: under after {under:.1} s, then m per 10 s {rates:.2?}");
    assert!(!rates.is_empty(), "P at slow: at periscope depth at once");
    let fastest = rates.iter().copied().fold(0.0, f64::max);
    let at = rates.iter().position(|&x| x == fastest).unwrap_or(0);
    // "No steady 3 m per 10 s" (the observer, 2026-12-13): never two 10 s windows running
    // at 3 m or more.
    let steady = rates
        .windows(2)
        .filter(|w| w[0] >= 3.0 && w[1] >= 3.0)
        .count();
    t.add(
        "P at slow: 10 s pairs both sinking 3 m or more",
        0.0,
        steady as f64,
        0.5,
    );
    t.add(
        "P at slow: sinking grows after the order (m per 10 s, 1 = by a metre or more)",
        1.0,
        (fastest - rates[0]).clamp(0.0, 1.0),
        0.5,
    );
    let last = *rates.last().unwrap_or(&0.0);
    t.add(
        "P at slow: eases before the depth (share of the fastest)",
        0.4,
        if at + 1 < rates.len() {
            last / fastest
        } else {
            1.0
        },
        0.4,
    );
    let first = r.until(400.0, |r| (r.keel() - p.depths.periscope).abs() < 0.5);
    println!("P from the surface: first within 0.5 m of 12 m after {first:.0} s");
    t.add(
        "P from the surface: keel at 120 s (m)",
        12.0,
        r.to(120.0).keel(),
        1.0,
    );

    // P at 58 m in a crash dive from 10 kn (the agent's run, `notes/observed/handling/diving.md`): sinks another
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
    // Open (`documentation/open-values.md`): the record's crash dive had all but stopped at
    // 58 m (58, 58 m at 56 and 61 s) while ours still sinks 1.1 m/s there on its way to the
    // 70 m crash depth, so ours runs on about 12 m. Printed, not asserted.
    println!(
        "P from 58 m (open): sinks further {:.1} m (observed 7)",
        deepest - from
    );
    t.add(
        "P from 58 m: rise 35-45 s (m/s)",
        1.2,
        (rise.0 - rise.1) / 10.0,
        0.25,
    );
    t.spec("P from 58 m: at 13-14 m (s)", 70.0, near);

    // S from 43 m: holds about 10 s, rises about 1 m/s, surfaced in about 65 s. The speed
    // is not given: ahead standard (6 kn; at flank the planes give 1.2 m/s).
    let std = p.ship.telegraph.fraction(EngineOrder::Standard) * p.electric.max_speed / KNOT;
    let mut r = Run::new(&class, &p, 43.0, std);
    r.order(Command::Depth(0.0));
    let rises = r.until(60.0, |r| r.keel() < 42.5);
    t.spec("S from 43 m: starts up (s)", 10.0, rises);
    let (a, b) = (r.to(25.0).keel(), r.to(35.0).keel());
    t.spec("S from 43 m: rise 25-35 s (m/s)", 1.0, (a - b) / 10.0);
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
    t.spec("S from 145 m: sinks further (m)", 15.0, h.deepest - from);
    t.check("depth");
}

/// Crash dives of a clean surfaced VIIC recorded by an agent playing the original stock
/// game (2026-12-12, `notes/observed/handling/diving.md`, "Crash dives from speed"; whole
/// metres and knots on the gauge, shots about every 5 s, hence ±4 m and ±2 kn): from
/// flank (16 kn, 25 s after ahead flank from rest) the depth 5, 6, 8, 14, 25, 36 m and the
/// speed 16, 15, 11, 6, 6, 6 kn at 0, 10, 20, 31, 41, 51 s; from ahead standard (13 kn)
/// 5, 5, 5, 6, 7, 9, 14, 19, 25, 31, 37, 43, 49 m every 5 s, then on to `CrashDepth` (70 m
/// on the gauge) and settled there (the observer, 2026-12-13). The quicker crash dive of the
/// first recorded run (10 kn, 65 s after surfacing: 6, 7, 8, 13, 18 m every 5 s) started
/// with the tanks not yet blown dry (the gauge read 6 m, a fresh boat 5): printed. The
/// IXC and IIA from flank are asserted in `real_handling_observed_classes`.
#[test]
#[ignore]
fn real_handling_response_crash_dive() {
    let Some(vfs) = stock() else { return };
    let mut t = Table::default();
    let (class, p) = boat(&vfs, "SSTypeVIIC").expect("VIIC");
    let mut r = Run::new(&class, &p, p.depths.surface, 0.0);
    r.order(Command::Telegraph(EngineOrder::Flank));
    r.to(25.0);
    r.order(Command::CrashDive);
    for (at, depth, kn) in [
        (0.0f64, 5.0, 16.0),
        (10.0, 6.0, 15.0),
        (20.0, 8.0, 11.0),
        (31.0, 14.0, 6.0),
        (41.0, 25.0, 6.0),
        (51.0, 36.0, 6.0),
    ] {
        r.to(at.max(DT));
        // The crash dive's course follows twoteam/diving_spec_two_team.md 1.2, 3.1, 4.1, 4.4
        // (A) (flank rung with the order, plane power, resistance) over the recorded run
        // (instructions/sources.md): printed against it, not asserted.
        t.spec(
            format!("VIIC crash from flank: keel at {at} s (m)"),
            depth,
            r.keel(),
        );
        t.spec(format!("VIIC crash from flank: kn at {at} s"), kn, r.kt());
    }
    let std = p.ship.telegraph.fraction(EngineOrder::Standard) * p.ship.max_speed() / KNOT;
    let mut r = Run::new(&class, &p, p.depths.surface, std);
    r.order(Command::Telegraph(EngineOrder::Standard));
    r.to(30.0);
    r.order(Command::CrashDive);
    for (i, depth) in [
        5.0, 5.0, 5.0, 6.0, 7.0, 9.0, 14.0, 19.0, 25.0, 31.0, 37.0, 43.0, 49.0,
    ]
    .into_iter()
    .enumerate()
    {
        let at = 5.0 * i as f64;
        r.to(at.max(DT));
        t.spec(
            format!("VIIC crash from standard: keel at {at} s (m)"),
            depth,
            r.keel(),
        );
    }
    let h = watch(&mut r, 60.0);
    t.add(
        "VIIC crash from standard: deepest (m)",
        p.depths.crash,
        h.deepest,
        1.0,
    );
    t.add(
        "VIIC crash from standard: at 240 s (m)",
        p.depths.crash,
        r.keel(),
        1.0,
    );
    // From flank, every 5 s: keel, speed and the main tanks.
    let mut at75 = Vec::new();
    let mut under = Vec::new();
    for name in ["SSTypeVIIC", "SSTypeIXC", "SSTypeIIA"] {
        let (c, q) = boat(&vfs, name).expect("boat");
        let mut r = Run::new(&c, &q, q.depths.surface, q.ship.max_speed() / KNOT);
        r.order(Command::CrashDive);
        let mut line = Vec::new();
        let mut gone = f64::NAN;
        while r.t < 75.0 - 1e-9 {
            r.tick();
            if gone.is_nan() && r.keel() >= q.depths.datum() + q.tower_height() {
                gone = r.t;
            }
            if ((r.t / 5.0).round() * 5.0 - r.t).abs() < DT / 2.0 {
                line.push(format!(
                    "{:.0}/{:.0}/{:.2}",
                    r.keel(),
                    r.kt(),
                    r.s.physics.main_flooded(r.id)
                ));
            }
        }
        println!(
            "{name} crash from flank ({:.1} kn, flood time {:.1} s): keel m / kn / tanks \
             every 5 s: {}; fully under {gone:.1} s",
            q.ship.max_speed() / KNOT,
            q.handling.flood_time,
            line.join(" ")
        );
        at75.push(r.keel());
        under.push(gone);
    }
    println!(
        "from flank at 75 s: VIIC {:.1} m, IXC {:.1} m, IIA {:.1} m; fully under after {under:.1?} s",
        at75[0], at75[1], at75[2]
    );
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

/// One periscope-depth (or other depth) order followed tick by tick: what the observer's
/// account of the dive sequence names (`notes/observed/handling/dive-sequence.md`).
#[derive(Debug, Default)]
struct Timeline {
    /// The deck under (the reference point past [`vertical::AWASH_DEPTH`]) (s).
    deck_under: f64,
    /// Fully submerged: the tower top under (s).
    submerged: f64,
    /// The keel past `SurfaceDepth` (s).
    below: f64,
    /// The keel past the engines' line (`SubmarineParams::engines_line`) (s).
    engines: f64,
    /// The motors engaged (s).
    motors: f64,
    /// First within 0.5 m of the ordered depth (s).
    reached: f64,
    /// Furthest past the ordered depth after reaching it (m).
    overshoot: f64,
    /// Settled: within 0.3 m of the ordered depth from then on (s).
    settled: f64,
    /// Keel depth at the end (m).
    end_keel: f64,
    /// Speed when the depth is reached (kn).
    kt_at_depth: f64,
    /// The dive tank's fill at 10 s and at the end.
    dive_tank: (f64, f64),
    /// The stern planes at 10 s and the bow planes' rigging at 4 s and 8.5 s.
    planes: (f64, f64, f64),
    /// Both planes' largest angle in the last 10 s (rad).
    planes_end: f64,
    /// Least main-tank fill seen (a blow empties them) and HP air used (share).
    least_flooded: f64,
    air_used: f64,
}

impl std::fmt::Display for Timeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "deck under {:.1} s, submerged {:.1} s, below SurfaceDepth {:.1} s, past the \
             engines' line {:.1} s, motors {:.1} s, \
             reached {:.1} s at {:.1} \
             kn, overshoot {:.2} m, settled {:.0} s; stern planes at 10 s {:.0}°, bow planes \
             out at 4/8.5 s {:.2}/{:.2}; dive tank at 10 s / end {:.2}/{:.2}",
            self.deck_under,
            self.submerged,
            self.below,
            self.engines,
            self.motors,
            self.reached,
            self.kt_at_depth,
            self.overshoot,
            self.settled,
            self.planes.0.to_degrees(),
            self.planes.1,
            self.planes.2,
            self.dive_tank.0,
            self.dive_tank.1,
        )
    }
}

/// Gives `Depth(to)` and follows the boat for `limit` seconds.
fn timeline(r: &mut Run, to: f64, limit: f64) -> Timeline {
    let id = r.id;
    let down = to > r.keel();
    let tower = r.p.depths.datum() + r.p.tower_height();
    let mut tl = Timeline {
        deck_under: f64::NAN,
        submerged: f64::NAN,
        below: f64::NAN,
        engines: f64::NAN,
        motors: f64::NAN,
        reached: f64::NAN,
        settled: f64::NAN,
        kt_at_depth: f64::NAN,
        least_flooded: 1.0,
        ..Timeline::default()
    };
    r.order(Command::Depth(to));
    let air0 = r.s.physics.air(id);
    let mut past = 0.0f64;
    while r.t < limit {
        r.tick();
        let (k, t, ph) = (r.keel(), r.t, &r.s.physics);
        let at = |s: f64| (t - s).abs() < DT / 2.0;
        if tl.deck_under.is_nan() && r.body().depth() >= vertical::AWASH_DEPTH {
            tl.deck_under = t;
        }
        if tl.submerged.is_nan() && k >= tower {
            tl.submerged = t;
        }
        if tl.below.is_nan() && !SubmarineParams::surfaced(&r.body()) {
            tl.below = t;
        }
        if tl.engines.is_nan() && k > r.p.engines_line() {
            tl.engines = t;
        }
        if tl.motors.is_nan() && ph.motors_engaged(id) {
            tl.motors = t;
        }
        if tl.reached.is_nan() && (k - to).abs() < 0.5 {
            tl.reached = t;
            tl.kt_at_depth = r.kt();
        }
        if !tl.reached.is_nan() {
            past = past.max(if down { k - to } else { to - k });
        }
        if (k - to).abs() > 0.3 {
            tl.settled = f64::NAN;
        } else if tl.settled.is_nan() {
            tl.settled = t;
        }
        if at(10.0) {
            tl.dive_tank.0 = ph.dive_tank(id);
            tl.planes.0 = ph.planes(id)[1];
        }
        if at(4.0) {
            tl.planes.1 = ph.bow_planes_out(id);
        }
        if at(8.5) {
            tl.planes.2 = ph.bow_planes_out(id);
        }
        if t > limit - 10.0 {
            let [b, s] = ph.planes(id);
            tl.planes_end = tl.planes_end.max(b.abs()).max(s.abs());
        }
        tl.least_flooded = tl.least_flooded.min(ph.main_flooded(id));
        tl.air_used = tl.air_used.max(air0 - ph.air(id));
    }
    tl.overshoot = past;
    tl.end_keel = r.keel();
    tl.dive_tank.1 = r.s.physics.dive_tank(id);
    tl
}

/// A surfaced boat at the telegraph `order` given P.
fn periscope_from_surface(class: &UnitClass, p: &SubmarineParams, order: EngineOrder) -> Timeline {
    let kt = p.ship.telegraph.fraction(order) * p.ship.max_speed() / KNOT;
    let mut r = Run::new(class, p, p.depths.surface, kt);
    r.order(Command::Telegraph(order));
    r.to(1.0);
    timeline(&mut r, p.depths.periscope, 240.0)
}

/// The make-depth sequence of a periscope-depth order (the observer's account, 2026-12-13,
/// `notes/observed/handling/dive-sequence.md`), on every set: the VIIC from the surface at standard
/// reaches periscope depth in 40-60 s, faster at flank, much slower stopped; IID, IIA,
/// VIIC and IXC in that order; overshoot at most 1.5 m; the stern planes at
/// their 30° stop by about 10 s and the bow planes rigged out in about 8 s; the dive tank
/// full early and back at half at the depth; the motors engaged 13 s after the keel passes
/// `SurfaceDepth` (the observer's estimate, 2026-12-14, `dive::step_changeover`); from 50 m up in 1-2 min without blowing; the exact `PeriscopeDepth` of each
/// boat's data.
#[test]
#[ignore]
fn real_handling_response_dive_sequence() {
    use opensh_sim::physics::{MAX_PLANE_ANGLE, dive};
    // The observer's reading of `PeriscopeDepth` (IID, IIA, VIIC, IXC), checked against the
    // data.
    let expected = [
        ("stock", [10.5, 10.5, 12.0, 12.0]),
        ("oae", [10.5, 10.5, 13.0, 12.0]),
        ("gwx", [10.5, 11.0, 11.0, 13.0]),
    ];
    let sets = sets();
    if sets.is_empty() {
        eprintln!("skipped: set OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX");
    }
    for (label, vfs) in sets {
        let want = expected.iter().find(|(l, _)| *l == label).expect("set").1;
        let mut reach = Vec::new();
        for (name, depth) in ["SSTypeIID", "SSTypeIIA", "SSTypeVIIC", "SSTypeIXC"]
            .into_iter()
            .zip(want)
        {
            let (class, p) = boat(&vfs, name).expect("boat");
            assert_eq!(p.depths.periscope, depth, "{label} {name} PeriscopeDepth");
            let tl = periscope_from_surface(&class, &p, EngineOrder::Standard);
            println!("{label} {name} P from the surface at Standard: {tl}");
            assert!(
                tl.overshoot <= 1.5,
                "{label} {name}: overshoot {:.2}",
                tl.overshoot
            );
            // Within the depth keeping's dead band, about 0.6 m at 10 m or shallower
            // (twoteam/answers_round6_keeping.md DIV 2.4 (A)); the II boats stop 0.5-0.9 m
            // short at Standard: the stern planes hold the hull against the resistance
            // ahead's bow-up moment and the bow planes' proportional angle against them
            // leaves the error, the dive tank's signal inside the band at speed (round 6;
            // asked, r6dive).
            assert!((tl.end_keel - depth).abs() < 1.0, "{label} {name}: {tl}");
            // The motors 13 s after the keel passes the engines' line (the changeover clock,
            // twoteam/diving_spec_two_team.md 4.1 (A)). The observer's estimate counted the
            // 13 s from `SurfaceDepth`: printed against it.
            println!(
                "{label} {name}: motors after SurfaceDepth: observed (estimate) {:.1} s, model \
                 {:.1} s",
                dive::SUBMERGE_TIME + dive::MOTOR_WAIT,
                tl.motors - tl.below
            );
            assert!(
                (tl.motors - tl.engines - dive::SUBMERGE_TIME - dive::MOTOR_WAIT).abs() < 0.2,
                "{label} {name}: motors {:.1} s after the order, {:.1} s past the engines' line",
                tl.motors,
                tl.engines,
            );
            // The observer's "full dive by about 10 s": within 5° (the recorded ordinary dives,
            // `notes/observed/handling/diving.md`, rank first: a quicker flooding than the
            // account's leaves the helmsman less to ask of the planes on a small boat).
            // The stern planes follow the spec's easing (angle gap and pitch rate,
            // twoteam/diving_spec_two_team.md 3.3 (A), round 4) over the account: printed,
            // and asserted only to be well over to dive.
            println!(
                "{label} {name}: stern planes at 10 s: observed {:.0}°, model {:.1}°",
                -MAX_PLANE_ANGLE.to_degrees(),
                tl.planes.0.to_degrees()
            );
            assert!(
                tl.planes.0 < -0.5 * MAX_PLANE_ANGLE,
                "{label} {name}: stern planes at 10 s {:.1}°",
                tl.planes.0.to_degrees()
            );
            assert!(tl.planes.1 > 0.4 && tl.planes.1 < 0.6 && tl.planes.2 == 1.0);
            // The account's dive tank full early: the order's full lasts one step and the
            // ordinary depth keeping sets the fill from then on (twoteam/diving_spec_two_team.md
            // 2.4, 3.5 (A), round 4): printed.
            println!(
                "{label} {name}: dive tank at 10 s: observed full, model {:.2}",
                tl.dive_tank.0
            );
            assert!((tl.dive_tank.1 - dive::DIVE_TANK_TRIM).abs() < 0.05);
            // Eased; the II boats hold 4-7° of bow plane at the end against the stern planes
            // (the standing error above; round 6; asked, r6dive).
            assert!(
                tl.planes_end < 8f64.to_radians(),
                "{label} {name}: planes eased ({:.1}°)",
                tl.planes_end.to_degrees()
            );
            reach.push(tl.reached);
            if name == "SSTypeVIIC" {
                // The account's 40-60 s is the stock boat's; the pace follows the spec's
                // depth keeping and tanks (twoteam/diving_spec_two_team.md 2.4, 3.5 (A),
                // round 4): printed, bounded only against a boat that does not get there.
                println!(
                    "{label} VIIC at Standard: periscope depth after: observed 40-60 s, model \
                     {:.1} s",
                    tl.reached
                );
                assert!(
                    tl.reached < 120.0,
                    "{label} VIIC at Standard: periscope depth after {:.1} s",
                    tl.reached
                );
                // The account's 20-30 s is the stock boat's (an estimate); the packs' VIIC is
                // printed (OAE: a smaller flood rate and a slower Standard). Round 6's band
                // from the data's surfaced draught puts the deck under at about 19 s.
                assert!(
                    label != "stock" || (15.0..=30.0).contains(&tl.deck_under),
                    "{label} VIIC: deck under after {:.1} s",
                    tl.deck_under
                );
                let flank = periscope_from_surface(&class, &p, EngineOrder::Flank);
                let stop = periscope_from_surface(&class, &p, EngineOrder::Stop);
                println!("{label} VIIC P from the surface at Flank: {flank}");
                println!("{label} VIIC P from the surface stopped: {stop}");
                // Faster at flank (the observer's account).
                assert!(flank.reached < tl.reached && flank.overshoot <= 1.5);
                // Stopped, the ordinary depth keeping's dead band (twoteam/diving_spec_two_team.md
                // 2.4, 3.5 (A), round 4: a signal under 0.05 of 12 m counts as nothing) may
                // leave her up to 0.6 m short of the order, short of "reached" (0.5 m).
                let band = dive::KEEPING_DEAD_BAND * dive::ORDINARY_ERROR + 0.05;
                assert!(
                    (stop.reached.is_nan() || stop.reached > 1.3 * tl.reached)
                        && (stop.end_keel - depth).abs() <= band
                        && stop.overshoot <= 1.5,
                    "{label} VIIC stopped: {stop}, end keel {:.2} m",
                    stop.end_keel
                );
                // From 50 m at standard: up on the planes and the dive tank, no blow.
                let kt =
                    p.ship.telegraph.fraction(EngineOrder::Standard) * p.electric.max_speed / KNOT;
                let mut r = Run::new(&class, &p, 50.0, kt);
                r.order(Command::Telegraph(EngineOrder::Standard));
                r.to(1.0);
                let up = timeline(&mut r, depth, 240.0);
                println!("{label} VIIC P from 50 m at Standard: {up}");
                assert!(
                    (60.0..=120.0).contains(&up.reached),
                    "{label} VIIC from 50 m: {:.1} s",
                    up.reached
                );
                assert!(
                    up.least_flooded == 1.0 && up.air_used == 0.0,
                    "{label}: blew"
                );
                assert!(up.overshoot <= 1.5);
            }
        }
        // The order at the helm (the observer, 2026-12-13): IID, IIA, VIIC, the IXs; in OAE
        // the VIIC (96 t / 8 000) and the IXC (112 t / 9 000) about even.
        let ordered = if label == "oae" {
            reach[0] < reach[1]
                && reach[1] < reach[2].min(reach[3])
                && (reach[2] - reach[3]).abs() <= 6.0
        } else {
            reach.windows(2).all(|w| w[0] < w[1])
        };
        // The spec's tanks and depth keeping (twoteam/diving_spec_two_team.md 2.4, 3.5 (A),
        // round 4) set the pace over the observed order: printed.
        println!(
            "{label}: IID / IIA / VIIC / IXC reach periscope depth after {reach:.1?} s; the \
             observed order holds: {ordered}"
        );
        for name in ["SSTypeXXI"] {
            if let Some((class, p)) = boat(&vfs, name) {
                let tl = periscope_from_surface(&class, &p, EngineOrder::Standard);
                println!("{label} {name} P from the surface at Standard (printed): {tl}");
            }
        }
    }
}

/// The hull's attitude going down (the observer, 2026-12-13, `notes/observed/handling/dive-sequence.md`):
/// a crash dive puts her at most about 14° bow down while she sinks bodily, the angle
/// building as the bow planes unfold (about 8 s) and the stern planes reach full (about
/// 10 s). From flank a quick nose-down may lift the screw tips out for a moment; from slow
/// she goes down level on her tanks and the screws stay under; never the screws in the air
/// for seconds. On every set, VIIC, IIA, IXC and XXI, crash dive and periscope depth from
/// flank and from slow: at most 15° bow down; the screws' hub (from the model) above the
/// calm surface at most 1 s at a time from flank, never from slow.
#[test]
#[ignore]
fn real_handling_response_dive_attitude() {
    for (label, vfs) in sets() {
        for name in ["SSTypeVIIC", "SSTypeIIA", "SSTypeIXC", "SSTypeXXI"] {
            let Some((class, p)) = boat(&vfs, name) else {
                continue;
            };
            let [aft, height] = p.screws.expect("screws in the model");
            for (speed, order) in [("flank", EngineOrder::Flank), ("slow", EngineOrder::Slow)] {
                for (what, command) in [
                    ("crash dive", Command::CrashDive),
                    ("periscope depth", Command::Depth(p.depths.periscope)),
                ] {
                    let kt = p.ship.telegraph.fraction(order) * p.ship.max_speed() / KNOT;
                    let mut r = Run::new(&class, &p, p.depths.surface, kt);
                    r.order(Command::Telegraph(order));
                    r.to(1.0);
                    r.order(command);
                    let (mut steepest, mut out, mut longest, mut highest) =
                        (0.0f64, 0.0f64, 0.0f64, f64::MIN);
                    while r.t < 120.0 {
                        r.to(r.t + DT);
                        let b = r.body();
                        let up = b.position.y + height * b.pitch.cos() - aft * b.pitch.sin();
                        highest = highest.max(up);
                        steepest = steepest.max(-b.pitch);
                        out = if up > 0.0 { out + DT } else { 0.0 };
                        longest = longest.max(out);
                    }
                    println!(
                        "{label:5} {name:11} {what:15} from {speed:5}: steepest {:.1}° bow \
                         down, screws highest {highest:+.2} m, out of the water {longest:.2} s",
                        steepest.to_degrees()
                    );
                    // 14° is ordered, not a cap; the bow planes' moment at their node carries
                    // a crash dive past it (3.3 (A), round 6: stock VIIC from flank 16.1°).
                    assert!(
                        steepest <= 17f64.to_radians(),
                        "{label} {name} {what} from {speed}: {:.1}° bow down",
                        steepest.to_degrees()
                    );
                    let allowed = if order == EngineOrder::Flank {
                        1.0
                    } else {
                        0.0
                    };
                    assert!(
                        longest <= allowed + 1e-9,
                        "{label} {name} {what} from {speed}: screws out {longest:.2} s"
                    );
                }
            }
        }
    }
}

/// The largest pitch angles and the blow (the observer, 2026-12-13, screenshots of the stock
/// game, `notes/observed/handling/dive-sequence.md`): a VIIC crash-diving from flank about 13°
/// bow-down at 51 m; ballast blown at 60 m, about 15° bow-up rising through 47 m and 18 m;
/// the bow breaks the surface first, steeply, and she is about level some 7 s later; up
/// within about a minute.
#[test]
#[ignore = "needs real data"]
fn real_handling_response_crash_and_blow_angles() {
    let Some(vfs) = stock() else {
        return;
    };
    let (class, p) = boat(&vfs, "SSTypeVIIC").expect("VIIC");
    let kt = p.ship.max_speed() / KNOT;
    let mut r = Run::new(&class, &p, p.depths.surface, kt);
    r.order(Command::CrashDive);
    let mut down: f64 = 0.0;
    // The bow planes as the keel passes 12, 41 and 60 m (the observer, 2026-12-13,
    // screenshots: hard over at 12 and 41 m, much flatter at 57 m, straight at 60 m).
    let mut bow_at = [f64::NAN; 3];
    r.until(240.0, |r| {
        down = down.max(-r.body().pitch);
        for (at, depth) in bow_at.iter_mut().zip([12.0, 41.0, 60.0]) {
            if at.is_nan() && r.keel() >= depth {
                *at = -r.s.physics.planes(r.id)[0].to_degrees();
            }
        }
        r.keel() >= 61.3
    });
    let (deep, kt_deep) = (r.keel(), r.kt());
    r.order(Command::BlowBallast);
    let start = r.t;
    let mut up: f64 = 0.0;
    // The screenshots' gauge: 47 m, 18 m 19 s later, 9 m (the bow breaking, about 15°
    // up) 6 s after that, nearly level 7 s later. The gauge read against our keel depth.
    let mut broke = (f64::NAN, 0.0);
    let mut level = f64::NAN;
    let mut passed = [f64::NAN; 2];
    r.until(start + 240.0, |r| {
        let b = r.body();
        up = up.max(b.pitch);
        for (at, depth) in passed.iter_mut().zip([47.0, 18.0]) {
            if at.is_nan() && r.keel() <= depth {
                *at = r.t - start;
            }
        }
        if broke.0.is_nan() && r.keel() <= 9.0 {
            broke = (r.t - start, b.pitch);
        }
        if !broke.0.is_nan() && level.is_nan() && b.pitch.abs() < 3f64.to_radians() {
            level = r.t - start - broke.0;
        }
        !level.is_nan() && r.keel() <= p.depths.surface + 0.5
    });
    let surfaced = r.t - start;
    println!(
        "crash dive from flank: steepest {:.1}° bow down; blown from {deep:.0} m at {kt_deep:.1} kn: \
         steepest {:.1}° bow up, 9 m after {:.1} s at {:.1}°, level {level:.1} s later, up \
         after {surfaced:.1} s",
        down.to_degrees(),
        up.to_degrees(),
        broke.0,
        broke.1.to_degrees()
    );
    println!("crash dive: bow planes at 12 / 41 / 60 m {bow_at:.1?}° dive");
    // No crash dive from below `CrashDepth` (the observer, 2026-12-13): the order is ignored.
    let below = p.depths.crash + 10.0;
    let mut deep_run = Run::new(&class, &p, below, 5.0);
    deep_run.order(Command::CrashDive);
    deep_run.to(30.0);
    assert!(
        (deep_run.keel() - below).abs() < 2.0 && !deep_run.s.physics.crash_diving(deep_run.id),
        "a crash dive from {below} m: keel {:.1} m",
        deep_run.keel()
    );
    let mut t = Table::default();
    t.add(
        "crash dive: bow planes at 12 m (° dive)",
        27.5,
        bow_at[0],
        2.5,
    );
    t.add(
        "crash dive: bow planes at 41 m (° dive)",
        27.5,
        bow_at[1],
        2.5,
    );
    // Round 6: the bow planes already rise at 60 m (sinking faster than a sixteenth of the
    // 10 m left a second, 3.2 (A)), and their moment at their node carries the hull past
    // the ordered 14° (3.3 (A), twoteam/answers_round6_hull.md; asked, r6dive).
    t.spec("crash dive: bow planes at 60 m (° dive)", 0.0, bow_at[2]);
    t.spec(
        "crash dive from flank: steepest bow down (°)",
        14.0,
        down.to_degrees(),
    );
    // The hull's angle is the stern planes' ordered 14° at most, settled short of it, and
    // the planes go level at the submerged draught (twoteam/diving_spec_two_team.md 3.3,
    // 1.5 (A)).
    t.spec("blow from 60 m: steepest bow up (°)", 15.0, up.to_degrees());
    t.spec(
        "blow from 60 m: the bow breaks first (pitch at 9 m, °)",
        15.0,
        broke.1.to_degrees(),
    );
    t.add("blow from 60 m: level after 9 m (s)", 5.0, level, 5.0);
    t.add("blow: 47 m to 18 m (s)", 19.0, passed[1] - passed[0], 4.0);
    t.add("blow: 18 m to 9 m (s)", 6.0, broke.0 - passed[1], 3.0);
    t.check("crash and blow");
}

/// Periscope depth ordered during a crash dive (the observer's report, 2026-12-13, playing
/// OpenSH: she hung bow-down at the surface with the screws out, then took ages to level;
/// in shallow water she stuck on the bottom). The VIIC of every set from flank and slow, P
/// ordered 5, 10, 20 and 40 s after the crash dive, in deep water and over a flat floor at
/// 25 m: never steeper than the crash dive's cap and the screws' hub at least most of
/// [`vertical::SCREW_COVER`] under (the blades' tips under the calm surface) from the
/// order on. Level (within 1°) at periscope depth (within 1 m): in the packs, whose fix sets
/// the dive tank to half when the order ends the crash dive (twoteam/diving_spec_two_team.md
/// 4.4 (A), `Tuning::crash_tank_fix`, set here as the packs' profiles set it), within 80 s
/// of an order given up to 20 s into the dive (*our limit*: the recorded boat ordered to
/// periscope depth from 58 m was at 13-14 m about 70 s later,
/// `notes/observed/handling/diving.md`) and within 120 s from deeper (40 s into the dive,
/// some 40 m down), off the floor too. In stock the order ends the fast mode with the dive
/// tank still flooded and only the pumps empty it (4.4 (A), "the stock fault"): she hangs
/// a metre or two deep, as the recorded boat did at 13-14 m; printed, and asserted only to
/// be within 2.5 m of the depth after 150 s.
#[test]
#[ignore = "needs real data"]
fn real_handling_response_crash_then_periscope() {
    let mut slow = Vec::new();
    for (label, vfs) in sets() {
        let (class, p) = boat(&vfs, "SSTypeVIIC").expect("VIIC");
        let fix = label != "stock";
        let [aft, height] = p.screws.expect("screws in the model");
        println!(
            "| set | floor | speed | P after (s) | steepest bow down (°) | screws' hub highest (m) | deepest keel (m) | keel at 150 s (m) | level at P after (s) |"
        );
        println!("|---|---|---|---:|---:|---:|---:|---:|---:|");
        for floor in [None, Some(25.0)] {
            for order in [EngineOrder::Flank, EngineOrder::Slow] {
                for wait in [5.0, 10.0, 20.0, 40.0] {
                    let kt = p.ship.telegraph.fraction(order) * p.ship.max_speed() / KNOT;
                    let mut r = Run::new(&class, &p, p.depths.surface, kt);
                    r.s.tuning.crash_tank_fix = fix;
                    if let Some(f) = floor {
                        r.s.set_seabed(Some(Arc::new(FlatSeabed(f))));
                    }
                    r.order(Command::Telegraph(order));
                    r.to(1.0);
                    r.order(Command::CrashDive);
                    let (mut steepest, mut hub, mut deepest) = (0.0f64, f64::MIN, 0.0f64);
                    let mut watch = |r: &Run| {
                        let b = r.body();
                        deepest = deepest.max(r.keel());
                        steepest = steepest.max(-b.pitch);
                        hub = hub.max(b.position.y + height * b.pitch.cos() - aft * b.pitch.sin());
                    };
                    while r.t < wait {
                        r.tick();
                        watch(&r);
                    }
                    r.order(Command::Depth(p.depths.periscope));
                    let mut level = f64::NAN;
                    while r.t < 150.0 {
                        r.tick();
                        watch(&r);
                        let b = r.body();
                        if b.pitch.abs() < 1f64.to_radians()
                            && (r.keel() - p.depths.periscope).abs() < 1.0
                        {
                            if level.is_nan() {
                                level = r.t;
                            }
                        } else {
                            level = f64::NAN;
                        }
                    }
                    let end = r.keel();
                    let at = floor.map_or("deep".to_string(), |f| format!("{f} m"));
                    println!(
                        "| {label} | {at} | {order:?} | {wait} | {:.1} | {hub:+.2} | {deepest:.1} | {end:.1} | {level:.1} |",
                        steepest.to_degrees()
                    );
                    let what = format!("{label}, {at}, {order:?}, P after {wait} s");
                    // 14° is ordered, not a cap (3.3 (A), round 6: up to about 16°).
                    assert!(
                        steepest <= 17f64.to_radians(),
                        "{what}: {:.1}° bow down",
                        steepest.to_degrees()
                    );
                    assert!(
                        hub <= -0.8 * vertical::SCREW_COVER,
                        "{what}: the screws' hub up to {hub:+.2} m"
                    );
                    let limit = if wait > 20.0 { 120.0 } else { 80.0 };
                    if fix && (level.is_nan() || level > limit) {
                        slow.push(format!(
                            "{what}: level at periscope depth after {level:.1} s"
                        ));
                    }
                    if !fix && (end - p.depths.periscope).abs() > 2.5 {
                        slow.push(format!("{what}: keel {end:.1} m after 150 s"));
                    }
                }
            }
        }
    }
    assert!(slow.is_empty(), "{slow:#?}");
}

/// The sea floor, recorded by an agent playing the original stock game (2026-12-12,
/// `notes/observed/handling/sea-floor.md`) on a VIIC in a calm sea: ahead standard from a
/// standstill and D 3 s later onto a 58 m floor, on the bottom 93-98 s after D (whole
/// metres, 5 s shots; printed), 97 % hull integrity, 4 kn along the bottom; ahead flank from a standstill and
/// a crash dive 25 s later onto 39 m, 93 %; run aground at ahead one third (10 kn) on a
/// beach, lost ("destroyed by collision") 130-140 s after the impact. Integrity in whole
/// per cent on the damage page: ±1.5 %.
#[test]
#[ignore]
fn real_handling_response_sea_floor() {
    let Some(vfs) = stock() else { return };
    let (class, p) = boat(&vfs, "SSTypeVIIC").expect("VIIC");
    let mut t = Table::default();
    let integrity = |r: &Run| r.s.damage.integrity(r.id) * 100.0;

    let mut r = Run::new(&class, &p, p.depths.surface, 0.0);
    r.s.set_seabed(Some(Arc::new(FlatSeabed(58.5))));
    r.order(Command::Telegraph(EngineOrder::Standard));
    r.to(3.0);
    r.order(Command::Depth(p.depths.max));
    let bottom = r.until(200.0, |r| r.keel() >= 57.5);
    // Open (`documentation/open-values.md`): ours sinks 0.89 m/s at standard against the
    // record's 0.8-0.85 and touches about 5 s early; slower, the A-at-42 m overshoot
    // (`real_handling_response_depth`) falls out. Printed, not asserted.
    println!(
        "settle onto 58 m at standard (open): keel 57.5 m {bottom:.1} s after D (touch observed 93-98 s)"
    );
    r.to(150.0);
    t.add("settle onto 58 m: integrity (%)", 97.0, integrity(&r), 1.5);
    t.add("settle onto 58 m: along the bottom (kn)", 4.0, r.kt(), 1.0);

    // The same session's first try at ahead slow (the same start: stopped, D 3 s after the
    // telegraph): 4 kn surfaced falling to 2 kn submerged, 6 m at 30 s, 16 m at 78 s,
    // 32 m at 156 s after D, about 0.2 m/s below periscope depth (whole metres from shots
    // about every 5 s: ±2 m). Below periscope depth the planes alone give a slow boat
    // about half of that; the rest is the diving tank flooded while she descends
    // (`dive::ordinary_tank_wanted`).
    let mut r = Run::new(&class, &p, p.depths.surface, 0.0);
    r.order(Command::Telegraph(EngineOrder::Slow));
    r.to(3.0);
    r.order(Command::Depth(p.depths.max));
    let keels = [30.0, 78.0, 156.0].map(|at| r.to(at).keel());
    println!(
        "slow dive: keel {keels:.1?} m at 30 / 78 / 156 s, {:.2} kn, {:.2} m/s",
        r.kt(),
        -r.body().vertical_speed
    );
    for ((at, observed), keel) in [(30.0, 6.0), (78.0, 16.0), (156.0, 32.0)]
        .into_iter()
        .zip(keels)
    {
        // Past the first half minute the ordinary depth keeping of
        // twoteam/diving_spec_two_team.md 3.5 (A) sets the pace: printed, not asserted.
        if at < 60.0 {
            t.add(
                format!("slow dive: keel at {at} s (m)"),
                observed,
                keel,
                2.0,
            );
        } else {
            t.spec(format!("slow dive: keel at {at} s (m)"), observed, keel);
        }
    }
    t.add(
        "slow dive: 78-156 s (m/s)",
        16.0 / 78.0,
        (keels[2] - keels[1]) / 78.0,
        0.04,
    );

    let mut r = Run::new(&class, &p, p.depths.surface, 0.0);
    r.s.set_seabed(Some(Arc::new(FlatSeabed(39.5))));
    r.order(Command::Telegraph(EngineOrder::Flank));
    r.to(25.0);
    r.order(Command::CrashDive);
    r.to(120.0);
    // The speed onto the floor follows the spec's crash dive (see the crash dive test).
    t.spec(
        "crash dive onto 39 m from flank: integrity (%)",
        93.0,
        integrity(&r),
    );

    let third = p.ship.telegraph.fraction(EngineOrder::OneThird) * p.ship.max_speed() / KNOT;
    let mut r = Run::new(&class, &p, p.depths.surface, third);
    r.s.set_seabed(Some(Arc::new(SlopedSeabed {
        depth: 17.0,
        gradient: DVec2::new(0.0, 0.05),
    })));
    r.order(Command::Telegraph(EngineOrder::OneThird));
    let (mut hit, mut lost) = (f64::NAN, f64::NAN);
    let mut events = Vec::new();
    while r.t < 600.0 && lost.is_nan() {
        events.clear();
        step(&mut r.s, &[], &mut events);
        r.t += DT;
        for e in &events {
            match e.kind {
                SimEventKind::SeabedContact { .. } if hit.is_nan() => hit = r.t,
                SimEventKind::Sunk { .. } => lost = r.t,
                _ => {}
            }
        }
    }
    // The push onto the beach follows the spec's resistance (diving 4.1, 6.2 (A)).
    t.spec(
        "aground at 10 kn: lost after the impact (s)",
        135.0,
        lost - hit,
    );
    t.check("sea floor");
}
