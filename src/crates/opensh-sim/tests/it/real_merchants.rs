//! Merchant ships on the real data (`documentation/simulation/physics.md`, "Physics" and "AI"):
//! how fast every merchant class picks up speed from cruise to full and from a stop, with
//! the owner's rule of thumb as the check (the owner, 2026-12-12, from play: a convoy
//! visibly picks up within 1–2 min but reaches full speed only after 3–5 min, longer for
//! big tankers). `#[ignore]`; roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX`. Run from `src/` with `cargo test -p opensh-sim --release --test
//! real_merchants -- --ignored --nocapture`.

use std::path::{Path, PathBuf};

use opensh_sim::data::UnitCatalog;
use opensh_sim::physics::{KNOT, ShipParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimState, TICKS_PER_SECOND, UnitClass, UnitKind, step,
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
            if p.mass >= 1_000.0e3 {
                assert!(full > 60.0, "{label} {name}: full after {full} s");
            }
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
        // The owner's rule of thumb: visible within 1–2 min, full after 3–5 min (our
        // "full" is within 0.5 kn of the top speed: a little margin above 5 min).
        if let (Some(full), Some(pick)) = (full, pick) {
            assert!(pick <= 120.0, "{label}: visible pick-up after {pick} s");
            assert!(
                (180.0..=330.0).contains(&full),
                "{label}: full after {full} s"
            );
            if let Some(tanker) = tanker {
                assert!(tanker >= full, "{label}: tankers {tanker} s vs {full} s");
            }
        }
    }
}
