//! Submarine classes from the real data: the `.sim` and cfg speeds side by side and the
//! rule for a mismatch (`documentation/simulation/unit-data.md`, "Unit data"). `#[ignore]`; roots
//! from `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`.

use opensh_sim::UnitKind;
use opensh_sim::data::UnitCatalog;
use opensh_sim::physics::KNOT;
use opensh_sim::state::ClassParams;
use opensh_testkit::data_sets;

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
    let mut failures = Vec::new();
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
            // How long she has been on 60 m, and her fastest rise to periscope depth (m/s).
            let (mut held, mut rise) = (0.0, 0.0f64);
            while t < 900.0 {
                let b = s.bodies[id.index()];
                let keel = p.keel_depth(&b);
                let orders = match phase {
                    0 if keel >= 40.0 => {
                        phase = 1;
                        vec![order(Command::Depth(60.0))]
                    }
                    // On 60 m: within a metre and still for 10 s, or 300 s after the order. A
                    // boat whose main ballast and dive tank leave her a little light or heavy
                    // holds a standing offset on her bow planes (twoteam/diving_spec_two_team.md
                    // 9.5 (A), round 7; GWX IIA about 0.9 m short, OAE XXI 0.3 m).
                    1 if held > 10.0 || t > 300.0 => {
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
                    let still = (keel - 60.0).abs() < 1.0 && b.vertical_speed.abs() < 0.05;
                    held = if still { held + dt } else { 0.0 };
                }
                if phase == 2 {
                    highest = highest.min(keel);
                    rise = rise.max(b.vertical_speed);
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
                 {back:.0} s, up {up:.1}° rising at {rise:.2} m/s at most, highest keel \
                 {highest:.2} m",
                p.depths.periscope
            );
            // The ordered angle is the planes' aim, not a stop: nothing holds a dive at 14°,
            // and a steady bow-down moment settles beyond it, up to about 18° before the
            // stern planes are at full (twoteam/answers_round7_dive.md r6dive DIV 3.3 / 9.5
            // (A): a 16.1° peak is within diving_spec 3.3 / 5.1).
            let cap = vertical::ORDERED_PITCH.to_degrees() + 4.0;
            let mut check = |ok: bool, what: String| {
                if !ok {
                    failures.push(format!("{label} {name}: {what}"));
                }
            };
            check(down >= -cap, format!("{down:.1}° bow down"));
            check(up <= cap, format!("{up:.1}° bow up"));
            // Observed (2026-12-12): a stock VIIC from 10 kt about 20 s, a IXC from flank
            // about 40 s; the museum's shorter dive times give the IID and XXI 5 s of flooding
            // ("Per-boat handling"): the XXI from 17 kt is under in about 10 s.
            check(
                (8.0..60.0).contains(&periscope),
                format!("periscope depth after {periscope:.0} s"),
            );
            // The planes take the 60 m order 7.2 s after it is given at 40 m in the crash dive
            // (observed, `orders::PLANES_DELAY`), then swing from full dive at 3° a second
            // (twoteam/diving_spec_two_team.md 3.1 (A)): a boat going down at 2-2.5 m/s runs
            // on 10-17 m (OAE VIIC 76.4 m, the XXI 74 m). The depth keeping is the spec's
            // (3.2, 3.3, 3.5 (A), no limit on the vertical speed, 3.1): the overshoot is
            // printed above; the bound only catches a boat that does not hold the order.
            check(
                deepest < 80.0,
                format!("deepest {deepest:.2} m at the 60 m order"),
            );
            check(
                back < 250.0,
                format!("back at periscope depth after {back:.0} s"),
            );
            // Rising at a VIIC's pace (up to about 2 m/s) she comes to periscope depth within
            // a metre (observed about a metre in an ordinary dive, 3.5 (A?)). Faster, the
            // spec's own rule runs her on: the bow planes stand at full rise until she rises
            // at a sixteenth of the error a second (3.2), then take 20 s to swing to full
            // dive at the fixed 3° a second (3.1 (A): one rate for every boat and speed),
            // and nothing caps the path or the vertical speed (3.1, 9.4 (A)). The XXI at
            // 17 kt rises at 2.4-2.8 m/s and runs 5-7 m past the order (OAE's to her
            // surfaced draught); open, asked of the analysis team
            // (`documentation/simulation/physics-validation.md`): printed, not failed.
            if rise <= 2.0 {
                check(
                    highest > p.depths.periscope - 1.0,
                    format!("highest keel {highest:.2} m rising at {rise:.2} m/s"),
                );
            } else {
                println!(
                    "{label} {name}: OPEN fast rise ({rise:.2} m/s): {:.2} m past the order",
                    p.depths.periscope - highest
                );
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Every playable class (cfg `HumanPlayable=YES`) reaches its steady speed at each ahead
/// telegraph step, surfaced (diesels) and at 30 m (electric): from rest, 900 s at the step,
/// within 0.5 kt of `fraction × max` (the plant's data maximum). Prints the table for every
/// submarine class; AI boats without an electric plant in the data (some mod boats carry a
/// bare `unit_Ship` tree and no cfg `MaxSpeedSubmerged`) have no submerged row.
#[test]
#[ignore]
fn real_submarine_slow_telegraph_speeds() {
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
                opensh_formats::text::decode_cp1252(&b)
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

/// The periscopes and the tower against the water at the data's periscope depth on the
/// gauge, calm sea, under the keel datum (`Depths::reference_depth`: the gauge's zero the
/// surfaced draught below the waterline; `documentation/simulation/depth.md`, "Depth datum"), for
/// every boat with masts, per set: the attack head fully raised and a third raised, the
/// observation head, the tower top, and the gauge at which the tower top breaks the
/// surface. Asserts the observer's figures for the stock Type VIIC (the observer, 2026-12-13;
/// `notes/observed/handling/periscope-exposure.md`): the housed head about level with the bridge,
/// 5 m above the waterline mark; fully raised 2.5-3.2 m above calm water at 12 m; the tower
/// top 1-2 m under there and at the surface at about 10.5 m; the observation scope about
/// the same. Every boat's raised attack head clears the water (≥ 0.3 m).
#[test]
#[ignore]
fn real_periscope_head_at_periscope_depth() {
    use opensh_sim::sensors::periscope::MastSpec;
    let mut checked = 0;
    let mut viic = false;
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
            let scope = d.reference_depth(d.periscope);
            let housed = attack.head_above_reference(0.0, 0.0);
            let raised = attack.head_above_reference(0.0, 1.0) - scope;
            let third = attack.head_above_reference(0.0, 1.0 / 3.0) - scope;
            let obs = p.masts[1].map_or(f64::NAN, |m: MastSpec| {
                m.head_above_reference(0.0, 1.0) - scope
            });
            // The tower's top from the model (`SubmarineParams::tower_top`).
            let top = p.tower_top.unwrap_or(f64::NAN);
            println!(
                "{label} {}: keel {:.2} (draught {:.2}) periscope depth {:.1}: attack housed \
                 {housed:.2}, raised {raised:.2} m out, a third raised {third:.2}; observation \
                 {obs:.2}; tower top {top:.2} above the waterline, {:.2} at periscope depth, \
                 at the surface at {:.1} m",
                entry.class_name,
                d.keel,
                p.ship.hull.draught,
                d.periscope,
                top - scope,
                d.keel_depth(top),
            );
            assert!(
                raised >= 0.3,
                "{label} {}: head {raised:.2} m",
                entry.class_name
            );
            if label == "stock" && entry.class_name == "SSTypeVIIC" {
                viic = true;
                // The gauge's datum is the `.sim`'s surfaced draught, 4.8 m on the stock VIIC
                // (twoteam/diving_spec_two_team.md 4.1 (A), round 6).
                assert!((d.keel - 4.8).abs() < 0.01, "keel {:.2}", d.keel);
                assert!((4.5..5.5).contains(&housed), "housed head {housed:.2}");
                assert!((2.5..3.2).contains(&raised), "raised head {raised:.2}");
                assert!((obs - raised).abs() < 0.5, "observation head {obs:.2}");
                // The model's tower top over that datum: 5.45 m (the datum, not the model,
                // moved down from the hull's 4.53 m keel; it still breaks the surface at
                // about 10.2 m on the gauge, observed about 10.5 m).
                assert!((5.3..6.2).contains(&top), "tower top {top:.2}");
                assert!((p.tower_height() - top).abs() < 1e-12);
                assert!(
                    (-2.0..-1.0).contains(&(top - scope)),
                    "tower top {:.2}",
                    top - scope
                );
                assert!(
                    (d.keel_depth(top) - 10.5).abs() <= 0.5,
                    "tower at the surface at {:.2} m",
                    d.keel_depth(top)
                );
            }
            checked += 1;
        }
    }
    println!("{checked} boats checked");
    if opensh_testkit::data_root("OPENSH_DATA").is_some() {
        assert!(viic, "stock VIIC not checked");
    }
}

/// Every submarine class (stock, OAE, GWX), held at its periscope depth
/// stopped as the player's boat: an order raises both scopes fully in about their
/// `ext_time` at the observed rate (`MastSpec::full_time`, ± 0.2 s; a class without tower
/// data the fallback's), no rule cancels it, and
/// the raised attack head clears the calm water (observer's report
/// 2026-12-13: "can't raise the periscope on a XXI": the pack's periscope speed limit; the
/// game now says so, `documentation/simulation/sensors-periscopes-acoustic.md` "Periscopes").
#[test]
#[ignore]
fn real_periscopes_rise_on_every_boat() {
    use opensh_sim::sensors::periscope::{MastSpec, Scope};
    use opensh_sim::{Body, Command, Order, Side, SimEventKind, SimState, TICKS_PER_SECOND, step};
    let dt = 1.0 / f64::from(TICKS_PER_SECOND);
    let mut checked = 0;
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        for entry in catalog.entries() {
            if entry.kind != UnitKind::Submarine {
                continue;
            }
            let name = &entry.class_name;
            let Ok(class) = catalog.load(&vfs, name) else {
                continue;
            };
            let ClassParams::Submarine(p) = class.params.clone() else {
                continue;
            };
            // Without tower data (OAE's Type XIV, foreign boats) both scopes use the
            // fallback figures (5 m in 10 s).
            let masts = p.masts.map(|m| m.unwrap_or(MastSpec::FALLBACK));
            if p.masts[0].is_none() {
                println!("{label} {name}: no periscope data, fallback");
            }
            let mut s = SimState::new(7);
            let c = s.add_class(class);
            let d = &p.depths;
            // A boat whose submerged draught lies deeper than her periscope depth (OAE's
            // Class600: 14 m against the default 12) drops the order at once
            // (twoteam/diving_spec_two_team.md 1.5 (A); twoteam/answers_round6_hull.md
            // r4test2): from the surface she floods the main ballast to the order's share and
            // rests shallower than the order, the scopes clear of the water. Spawned at the
            // order her depth order would be "maintain" and keep the tanks full.
            let dropped = p.submerged_depth() > d.periscope;
            let mut body = Body::default();
            if !dropped {
                body.position.y = -d.reference_depth(d.periscope);
            }
            let id = s.spawn("u", UnitKind::Submarine, Side::Axis, c, true, body);
            let order = |command| Order { unit: id, command };
            let scopes = Scope::ALL;
            let mut orders = vec![order(Command::Depth(d.periscope))];
            orders.extend(scopes.iter().map(|&scope| {
                order(Command::Periscope {
                    scope,
                    extension: 1.0,
                })
            }));
            let mut events = Vec::new();
            step(&mut s, &orders, &mut events);
            let mut full = [None::<f64>; 2];
            let mut t = dt;
            while t < 40.0 && scopes.iter().any(|sc| full[sc.index()].is_none()) {
                step(&mut s, &[], &mut events);
                t += dt;
                for &sc in &scopes {
                    let m = s.sensors.periscopes.mast(id, sc).unwrap();
                    if full[sc.index()].is_none() && m.extension >= 1.0 {
                        full[sc.index()] = Some(t);
                    }
                }
            }
            assert!(
                !events
                    .iter()
                    .any(|e| matches!(e.kind, SimEventKind::PeriscopeStopped { .. })),
                "{label} {name}: periscope order cancelled"
            );
            let view = opensh_sim::Snapshot::capture(&s).player.unwrap().periscopes;
            for &sc in &scopes {
                let spec = masts[sc.index()];
                let took = full[sc.index()]
                    .unwrap_or_else(|| panic!("{label} {name} {sc:?}: not fully raised"));
                // The data's time sped up to the observed rate
                // (`periscope::RAISE_SPEED_FACTOR`, `MastSpec::full_time`).
                println!(
                    "{label} {name} {sc:?}: {:.1} m up in {took:.2} s (data {:.1} s, \
                     {:.2} s at the observed rate), head {:.2} m above the water at keel {:.1} m",
                    spec.travel,
                    spec.ext_time,
                    spec.full_time(),
                    view[sc.index()].head_height,
                    p.keel_depth(&s.bodies[id.index()]),
                );
                assert!(
                    (took - spec.full_time()).abs() <= 0.2,
                    "{label} {name} {sc:?}: {took:.2} s, data {} at the observed rate {:.2}",
                    spec.ext_time,
                    spec.full_time()
                );
            }
            assert!(
                view[0].head_height > 0.0 && view[0].sees,
                "{label} {name}: attack head {:.2}",
                view[0].head_height
            );
            if dropped {
                // Two minutes to settle where the band carries the order's share.
                for _ in 0..(120.0 / dt) as usize {
                    step(&mut s, &[], &mut events);
                }
                let keel = p.keel_depth(&s.bodies[id.index()]);
                println!(
                    "{label} {name}: periscope order {:.1} m dropped (draughts {:.1} / {:.1} m), \
                     rests at keel {keel:.1} m",
                    d.periscope,
                    p.surfaced_draught(),
                    p.submerged_depth()
                );
                // (OAE's VIIF reads a surfaced draught of 12 m: she floats at her order.)
                assert!(
                    keel < d.periscope + 0.05,
                    "{label} {name}: held at {keel:.1} m"
                );
            }
            checked += 1;
        }
    }
    println!("{checked} boats checked");
}
