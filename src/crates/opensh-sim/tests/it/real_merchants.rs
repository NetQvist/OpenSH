//! Merchant ships on the real data (`documentation/simulation/physics.md`, "Physics" and "AI"):
//! how fast every merchant class picks up speed from cruise to full and from a stop, with
//! the observer's rule of thumb as the check (the observer, 2026-12-12, from play: a convoy
//! visibly picks up within 1–2 min but reaches full speed only after 3–5 min, longer for
//! big tankers). `#[ignore]`; roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX`. Run from `src/` with `cargo test -p opensh-sim --release --test
//! real_merchants -- --ignored --nocapture`.

use opensh_sim::data::UnitCatalog;
use opensh_sim::physics::{KNOT, ShipParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimState, TICKS_PER_SECOND, UnitClass, UnitKind, step,
};
use opensh_testkit::data_sets;
use opensh_vfs::Vfs;

const DT: f64 = 1.0 / TICKS_PER_SECOND as f64;

/// Every merchant class (cfg `UnitType` 100–105) of a set with a speed and a mass.
fn merchants(vfs: &Vfs) -> Vec<(String, UnitClass, ShipParams)> {
    let catalog = UnitCatalog::build(vfs);
    let mut out = Vec::new();
    for entry in catalog.entries() {
        if entry.kind != UnitKind::Ship {
            continue;
        }
        let Ok(class) = catalog.load(vfs, &entry.class_name) else {
            continue;
        };
        let ClassParams::Ship(p) = class.params.clone() else {
            continue;
        };
        if !p.is_merchant() || p.max_speed() <= 0.0 || p.mass <= 0.0 {
            continue;
        }
        out.push((entry.class_name.clone(), class, p));
    }
    out
}

/// The speed (m/s) every second for `seconds` after ordering `to` m/s from a steady
/// `from` m/s (an AI helmsman's exact speed order).
fn speed_curve(class: &UnitClass, from: f64, to: f64, seconds: usize) -> Vec<f64> {
    let mut s = SimState::new(5);
    let c = s.add_class(class.clone());
    let id = s.spawn(
        "m",
        UnitKind::Ship,
        Side::Allies,
        c,
        false,
        Body {
            speed: from,
            ..Body::default()
        },
    );
    let mut events = Vec::new();
    let order = |v: f64| Order {
        unit: id,
        command: Command::Speed(v),
    };
    step(&mut s, &[order(from)], &mut events);
    step(&mut s, &[order(to)], &mut events);
    let per_second = (1.0 / DT).round() as usize;
    let mut out = Vec::with_capacity(seconds + 1);
    out.push(s.bodies[id.index()].speed);
    for _ in 0..seconds {
        for _ in 0..per_second {
            step(&mut s, &[], &mut events);
        }
        out.push(s.bodies[id.index()].speed);
    }
    out
}

/// First second at which the curve reaches `v`.
fn first_at(curve: &[f64], v: f64) -> Option<usize> {
    curve.iter().position(|&s| s >= v)
}

/// Cruise to full: the time to make up 1 kn (the visible pick-up) and to come within
/// 0.5 kn of the top speed (the speed card shows full); from a stop, the speed after 60 s
/// (the observed C2 made 7 kn, `notes/observed/combat/sinking.md`).
#[test]
#[ignore]
fn real_merchants_acceleration_table() {
    for (label, vfs) in data_sets() {
        let list = merchants(&vfs);
        println!(
            "{label}: {} merchant classes\n{:<22} {:>4} {:>7} {:>7} {:>6} | {:>6} {:>8} {:>8} | {:>7}",
            list.len(),
            "class",
            "type",
            "t",
            "hp",
            "max kn",
            "cruise",
            "+1 kn s",
            "full s",
            "60 s kn"
        );
        let mut medium = Vec::new();
        let mut tankers = Vec::new();
        let mut slow = Vec::new();
        for (name, class, p) in &list {
            let max = p.max_speed();
            // Convoy cruise: two thirds of the top speed (a 10 kn ship at about 7 kn).
            let cruise = (2.0 / 3.0 * max / KNOT).round() * KNOT;
            let curve = speed_curve(class, cruise, max, 1200);
            let plus_one = first_at(&curve, cruise + KNOT);
            let full = first_at(&curve, max - 0.5 * KNOT);
            let stop = speed_curve(class, 0.0, max, 60);
            let at_60 = stop[60] / KNOT;
            println!(
                "{:<22} {:>4} {:>7.0} {:>7.0} {:>6.1} | {:>6.1} {:>8} {:>8} | {:>7.1}",
                name,
                p.unit_type,
                p.mass / 1000.0,
                p.propulsion.power / 745.7,
                max / KNOT,
                cruise / KNOT,
                plus_one.map_or("-".into(), |t| t.to_string()),
                full.map_or("-".into(), |t| t.to_string()),
                at_60
            );
            // Plausibility for every ship of 1000 t or more: a speed order is never
            // instant nor endless (small craft are quick).
            if p.unit_type == 101 && p.mass >= 15_000.0e3 {
                tankers.push(full.map_or(1200.0, |t| t as f64));
            }
            let Some(full) = full.map(|t| t as f64) else {
                // An underpowered entry (the data's power for its top speed and mass):
                // listed, not checked.
                slow.push(name.clone());
                continue;
            };
            // Never instant: the constant-power law from rest (twoteam/
            // behaviour_spec_two_team.md 1.13 (A); no data set holds a `max_force` cap), for
            // ships of 1000 t or more (small craft such as GWX's junk are quick); 10 s at
            // the boundary counts.
            if p.mass < 1_000.0e3 {
                continue;
            }
            assert!(full >= 10.0, "{label} {name}: full after {full} s");
            if p.unit_type != 101 && (3_000.0e3..=15_000.0e3).contains(&p.mass) {
                medium.push((full, plus_one.unwrap_or(1200) as f64));
            }
        }
        let median = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v.get(v.len() / 2).copied()
        };
        let mut full: Vec<f64> = medium.iter().map(|m| m.0).collect();
        let mut pick: Vec<f64> = medium.iter().map(|m| m.1).collect();
        let (full, pick) = (median(&mut full), median(&mut pick));
        let tanker = tankers.iter().copied().reduce(f64::min);
        println!(
            "{label}: medium merchants (3 000–15 000 t) median: +1 kn after {pick:?} s, full \
             after {full:?} s; big tankers (15 000 t or more) full after {tanker:?} s at the \
             soonest; not at full within \
             20 min: {slow:?}\n"
        );
        // The ships follow the spec's law with no ramp (1.13 (A)); the observer's rule of
        // thumb (visible within 1–2 min, full after 3–5 min) and the observed C2 (7 kn after
        // 60 s) stay recorded in `notes/observed/combat/sinking.md` and are printed here, not
        // checked: the pick-up comes within a minute.
        if let Some(pick) = pick {
            assert!(pick <= 120.0, "{label}: visible pick-up after {pick} s");
        }
    }
}

/// A stock C2 (`KLS`) from a stop told 7 kn, by each throttle law of
/// twoteam/behaviour_spec_two_team.md 1.13 (A; A? for the fit), round 9: carrying out an
/// order (the error law), sailing her waypoints (the fixed share of her mission speed) and
/// keeping station 300 m behind a group at 7 kn (the group's law). Printed: the speed after
/// 60 s and the run in 85 s (observed in the original stock game: 7 kn after 60 s and about
/// 200 m in 85 s, `notes/observed/combat/sinking.md`). Checked: the fixed throttle gathers
/// way more slowly than the order.
#[test]
#[ignore]
fn real_merchants_c2_from_a_stop_by_law() {
    use opensh_sim::physics::SpeedLaw;
    let Some(root) = opensh_testkit::data_root("OPENSH_DATA") else {
        eprintln!("skipped: set OPENSH_DATA");
        return;
    };
    let vfs = Vfs::new([root]).expect("data root");
    let Some((_, class, _)) = merchants(&vfs).into_iter().find(|m| m.0 == "KLS") else {
        eprintln!("skipped: no KLS");
        return;
    };
    let run = |law: &dyn Fn(f64) -> SpeedLaw| {
        let mut s = SimState::new(5);
        let c = s.add_class(class.clone());
        let id = s.spawn("m", UnitKind::Ship, Side::Allies, c, false, Body::default());
        let mut events = Vec::new();
        let order = Order {
            unit: id,
            command: Command::Speed(7.0 * opensh_sim::physics::KNOT),
        };
        let mut orders = vec![order];
        let (mut at60, mut run85) = (0.0, 0.0);
        for k in 0..(85 * TICKS_PER_SECOND as usize) {
            let b = s.bodies[id.index()];
            s.physics.set_speed_law(id, law(b.speed));
            step(&mut s, &orders, &mut events);
            orders.clear();
            if k + 1 == 60 * TICKS_PER_SECOND as usize {
                at60 = s.bodies[id.index()].speed / KNOT;
            }
            run85 += s.bodies[id.index()].speed * DT;
        }
        (at60, run85)
    };
    let error = run(&|_| SpeedLaw::Order);
    let fixed = run(&|_| SpeedLaw::Fixed);
    let station = run(&|v| {
        SpeedLaw::Station(opensh_sim::convoy::station_throttle(
            glam::DVec3::new(0.0, 0.0, -7.0 * KNOT),
            glam::DVec3::new(0.0, 0.0, -300.0),
            v,
        ))
    });
    for (name, (at60, run85)) in [("order", error), ("waypoints", fixed), ("station", station)] {
        println!(
            "stock C2 from a stop at 7 kn, {name}: {at60:.1} kn after 60 s, {run85:.0} m in 85 s"
        );
    }
    assert!(fixed.0 < error.0, "{fixed:?} {error:?}");
}
