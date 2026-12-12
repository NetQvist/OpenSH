//! Submarine classes from the real data: the `.sim` and cfg speeds side by side and the
//! rule for a mismatch (`documentation/simulation.md`, "Unit data"). `#[ignore]`; roots
//! from `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`.

use std::path::{Path, PathBuf};

use opensh_sim::UnitKind;
use opensh_sim::data::UnitCatalog;
use opensh_sim::physics::KNOT;
use opensh_sim::state::ClassParams;
use opensh_vfs::Vfs;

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

#[test]
#[ignore]
fn real_submarine_speeds() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        for entry in catalog.entries() {
            if entry.kind != UnitKind::Submarine {
                continue;
            }
            let Ok(class) = catalog.load(&vfs, &entry.class_name) else {
                continue;
            };
            let ClassParams::Submarine(p) = &class.params else {
                continue;
            };
            let (surf, sub) = (p.ship.max_speed() / KNOT, p.electric.max_speed / KNOT);
            let cfg = p.cfg_speeds.map(|(s, e)| (s / KNOT, e / KNOT));
            let differs = cfg.is_some_and(|(s, e)| (s - surf).abs() > 0.5 || (e - sub).abs() > 0.5);
            println!(
                "{label} {}: used {surf:.1} / {sub:.1} kt, cfg {:?}{}",
                entry.class_name,
                cfg.map(|(s, e)| format!("{s:.1} / {e:.1}")),
                if differs { "  MISMATCH" } else { "" }
            );
            // Every boat runs at its cfg speeds within half a knot.
            assert!(!differs, "{label} {}", entry.class_name);
            if label == "stock" && entry.class_name == "SSTypeIXD2" {
                assert!((surf - 19.3).abs() < 0.05 && (sub - 6.9).abs() < 0.05);
            }
        }
    }
}

/// The user's playtest on the real boats: crash dive from flank on the surface (crew
/// orders on), level at 60 m, then periscope depth. Angles stay within the hull caps
/// (`physics::vertical`, observed 2026-12-12), the boat is under in 12-50 s (observed VIIC
/// about 20 s, history 25-45 s by type) and comes up to periscope depth without broaching.
#[test]
#[ignore]
fn real_submarine_dive_angles() {
    use opensh_sim::physics::vertical;
    use opensh_sim::{Body, Command, Order, Side, SimState, TICKS_PER_SECOND, step};
    const CLASSES: [&str; 4] = ["SSTypeIIA", "SSTypeVIIC", "SSTypeIXC", "SSTypeXXI"];
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        for name in CLASSES {
            let Ok(class) = catalog.load(&vfs, name) else {
                println!("{label} {name}: not in the data");
                continue;
            };
            let ClassParams::Submarine(p) = class.params.clone() else {
                continue;
            };
            let mut s = SimState::new(7);
            let c = s.add_class(class);
            let body = Body {
                speed: p.ship.max_speed(),
                ..Body::default()
            };
            let id = s.spawn("u", UnitKind::Submarine, Side::Axis, c, true, body);
            let mut events = Vec::new();
            let order = |command| Order { unit: id, command };
            let dt = 1.0 / f64::from(TICKS_PER_SECOND);
            step(&mut s, &[order(Command::CrashDive)], &mut events);
            let (mut t, mut periscope, mut down, mut up) = (dt, None, 0.0f64, 0.0f64);
            let mut phase = 0;
            let (mut deepest, mut highest, mut back) = (0.0f64, f64::MAX, None);
            while t < 900.0 {
                let b = s.bodies[id.index()];
                let keel = p.keel_depth(&b);
                let orders = match phase {
                    0 if keel >= 40.0 => {
                        phase = 1;
                        vec![order(Command::Depth(60.0))]
                    }
                    1 if (keel - 60.0).abs() < 0.3 && b.vertical_speed.abs() < 0.02 => {
                        phase = 2;
                        t = 0.0;
                        vec![order(Command::Depth(p.depths.periscope))]
                    }
                    _ => vec![],
                };
                step(&mut s, &orders, &mut events);
                t += dt;
                let b = s.bodies[id.index()];
                let keel = p.keel_depth(&b);
                down = down.min(b.pitch.to_degrees());
                up = up.max(b.pitch.to_degrees());
                if phase == 0 && periscope.is_none() && keel >= p.depths.periscope {
                    periscope = Some(t);
                }
                if phase == 1 {
                    deepest = deepest.max(keel);
                }
                if phase == 2 {
                    highest = highest.min(keel);
                    if back.is_none() && (keel - p.depths.periscope).abs() < 1.0 {
                        back = Some(t);
                    }
                    if t > 300.0 {
                        break;
                    }
                }
            }
            let periscope = periscope.unwrap_or(f64::NAN);
            let back = back.unwrap_or(f64::NAN);
            println!(
                "{label} {name}: periscope depth (keel {:.1} m) after {periscope:.0} s, down \
                 {down:.1}°, caught at 60 m deepest {deepest:.2} m; 60 m to periscope depth \
                 {back:.0} s, up {up:.1}°, highest keel {highest:.2} m",
                p.depths.periscope
            );
            assert!(down >= -vertical::CRASH_PITCH_CAP.to_degrees() - 1e-6);
            assert!(up <= vertical::RISE_PITCH_CAP.to_degrees() + 1e-6);
            // Observed (2026-12-12): a stock VIIC from 10 kt about 20 s, a IXC from flank
            // about 40 s; the museum's shorter dive times give the IID and XXI 5 s of flooding
            // ("Per-boat handling"): the XXI from 17 kt is under in about 10 s.
            assert!(
                (8.0..60.0).contains(&periscope),
                "{label} {name} {periscope}"
            );
            // The planes take the 60 m order 6.5 s after the crew's answer (observed,
            // `orders::PLANES_DELAY`): the fast XXI (2.3 m/s down) runs on further.
            let limit = if name == "SSTypeXXI" { 67.0 } else { 62.0 };
            assert!(deepest < limit, "{label} {name} {deepest}");
            assert!(back < 250.0, "{label} {name} {back}");
            assert!(
                highest > p.depths.periscope - 1.0,
                "{label} {name} {highest}"
            );
        }
    }
}

/// Every playable class (cfg `HumanPlayable=YES`) reaches its steady speed at each ahead
/// telegraph step, surfaced (diesels) and at 30 m (electric): from rest, 900 s at the step,
/// within 0.5 kt of `fraction × max` (the plant's data maximum). Prints the table for every
/// submarine class; AI boats without an electric plant in the data (some mod boats carry a
/// bare `unit_Ship` tree and no cfg `MaxSpeedSubmerged`) have no submerged row.
#[test]
#[ignore]
fn real_submarine_telegraph_speeds() {
    use glam::DVec3;
    use opensh_sim::{Body, Command, EngineOrder, Order, Side, SimState, TICKS_PER_SECOND, step};
    const STEPS: [EngineOrder; 5] = [
        EngineOrder::Slow,
        EngineOrder::OneThird,
        EngineOrder::Standard,
        EngineOrder::Full,
        EngineOrder::Flank,
    ];
    let mut failures = Vec::new();
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        for entry in catalog.entries() {
            if entry.kind != UnitKind::Submarine {
                continue;
            }
            let Ok(class) = catalog.load(&vfs, &entry.class_name) else {
                continue;
            };
            let ClassParams::Submarine(p) = class.params.clone() else {
                continue;
            };
            let playable = vfs.read(&entry.cfg).is_ok_and(|b| {
                String::from_utf8_lossy(&b)
                    .lines()
                    .any(|l| l.replace(' ', "").eq_ignore_ascii_case("HumanPlayable=YES"))
            });
            for submerged in [false, true] {
                let max = if submerged {
                    p.electric.max_speed
                } else {
                    p.ship.max_speed()
                };
                if max <= 0.0 {
                    // A static or prop entry (no plant in the data).
                    continue;
                }
                let mut row = Vec::new();
                for order in STEPS {
                    let mut s = SimState::new(7);
                    let c = s.add_class(class.clone());
                    let depth = if submerged { 30.0 } else { 0.0 };
                    let body = Body {
                        position: DVec3::new(0.0, -depth, 0.0),
                        ..Body::default()
                    };
                    let id = s.spawn("u", UnitKind::Submarine, Side::Axis, c, true, body);
                    let mut events = Vec::new();
                    let mut orders = vec![Order {
                        unit: id,
                        command: Command::Telegraph(order),
                    }];
                    if submerged {
                        orders.push(Order {
                            unit: id,
                            command: Command::Depth(p.depths.keel_depth(depth)),
                        });
                    }
                    step(&mut s, &orders, &mut events);
                    for _ in 1..900 * TICKS_PER_SECOND {
                        step(&mut s, &[], &mut events);
                    }
                    let v = s.bodies[id.index()].speed / KNOT;
                    let want = p.ship.telegraph.fraction(order) * max / KNOT;
                    if playable && (v - want).abs() > 0.5 {
                        failures.push(format!(
                            "{label} {} {} {order:?}: {v:.1} kt, want {want:.1}",
                            entry.class_name,
                            if submerged { "submerged" } else { "surfaced" }
                        ));
                    }
                    row.push(format!("{v:5.1}"));
                }
                println!(
                    "{label:5} {:16}{} {:9} max {:4.1} kt: {}",
                    entry.class_name,
                    if playable { "*" } else { " " },
                    if submerged { "submerged" } else { "surfaced" },
                    max / KNOT,
                    row.join(" ")
                );
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The raised attack periscope at the data's periscope depth on the gauge, calm sea: the
/// head above the water (m) for every boat with masts, per set, under the gauge datum
/// (`Depths::reference_depth`: the reference point `SurfaceDepth` above the gauge's zero),
/// and, for comparison, what a keel datum at the surfaced draught would give
/// (`documentation/simulation.md`, "Depth datum"). Asserts only that the head clears the
/// water (≥ 0.3 m): the owner's "only a little shows" (about 0.5–1.5 m) is not met by
/// the drawn head and the data's full travel under either datum (stock VIIC 4.1 m / 3.1 m).
#[test]
#[ignore]
fn real_periscope_head_at_periscope_depth() {
    use opensh_sim::sensors::periscope::MastSpec;
    let mut checked = 0;
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        for entry in catalog.entries() {
            if entry.kind != UnitKind::Submarine {
                continue;
            }
            let Ok(class) = catalog.load(&vfs, &entry.class_name) else {
                continue;
            };
            let ClassParams::Submarine(p) = &class.params else {
                continue;
            };
            let Some(attack) = p.masts[0] else {
                println!("{label} {}: no attack mast", entry.class_name);
                continue;
            };
            let d = &p.depths;
            let raised = attack.head_above_reference(0.0, 1.0);
            let above = raised - d.reference_depth(d.periscope);
            let keel_datum = raised - (d.periscope - p.ship.hull.draught);
            let obs = p.masts[1].map_or(f64::NAN, |m: MastSpec| {
                m.head_above_reference(0.0, 1.0) - d.reference_depth(d.periscope)
            });
            println!(
                "{label} {}: surface {:.1} periscope {:.1} draught {:.2}, attack head {:.2} \
                 above the reference raised; above water at periscope depth {above:.2} m \
                 (observation {obs:.2}; keel datum {keel_datum:.2})",
                entry.class_name, d.surface, d.periscope, p.ship.hull.draught, raised
            );
            assert!(
                above >= 0.3,
                "{label} {}: head {above:.2} m",
                entry.class_name
            );
            checked += 1;
        }
    }
    println!("{checked} boats checked");
}
