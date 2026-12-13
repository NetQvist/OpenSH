//! Real-data group `real_asw`: depth charges, launchers, acoustic sets and escort fits of
//! every data set, and the slice escort scenario. Run: `OPENSH_DATA=../assets/stock
//! OPENSH_DATA_OAE=../assets/oae OPENSH_DATA_GWX=../assets/gwx cargo test -p opensh-sim
//! --release --test real_asw -- --ignored --nocapture`.

use std::path::{Path, PathBuf};

use opensh_sim::asw::{self, AswLibrary, LauncherKind};
use opensh_sim::sensors::acoustic::{AcousticConfig, AcousticKind};
use opensh_sim::{SimEventKind, step};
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
fn real_asw_library() {
    for (label, vfs) in data_sets() {
        let lib = AswLibrary::load(&vfs);
        let hydro = lib
            .sets
            .values()
            .filter(|s| s.kind == AcousticKind::Hydrophone)
            .count();
        let sonar = lib.sets.len() - hydro;
        println!(
            "{label}: {} charges, {} launchers, {hydro} hydrophones, {sonar} sonars",
            lib.charges.len(),
            lib.launchers.len()
        );
        for c in lib.charges.values() {
            println!(
                "  charge {}: fall {} m/s, depth {} ± {} m, range {} m, impulse {}",
                c.name,
                c.fall_speed,
                c.default_depth,
                c.depth_precision,
                c.explosion_range,
                c.impulse
            );
        }
        for l in lib.launchers.values() {
            println!(
                "  launcher {} {:?}: {} charges, ranges {:?}, reload {} s",
                l.name, l.kind, l.ammo, l.ranges, l.reload
            );
        }
        for s in lib.sets.values() {
            println!(
                "  set {} {:?}: {}..{} m, bearings {:.0}..{:.0}°, elevations {:.0}..{:.0}°",
                s.name,
                s.kind,
                s.min_range,
                s.max_range,
                s.bearings.0.to_degrees(),
                s.bearings.1.to_degrees(),
                s.elevations.0.to_degrees(),
                s.elevations.1.to_degrees()
            );
        }
        assert!(!lib.charges.is_empty() && !lib.launchers.is_empty() && hydro > 0 && sonar > 0);
        let acoustic = AcousticConfig::load(&vfs);
        println!("  acoustic config {acoustic:?}");
        if label == "stock" {
            let dc = lib.charges.values().next().unwrap();
            assert_eq!(
                (
                    dc.fall_speed,
                    dc.default_depth,
                    dc.depth_precision,
                    dc.explosion_range,
                    dc.impulse
                ),
                (3.0, 25.0, 5.0, 40.0, 1000.0)
            );
            let k = &lib.launchers["kgun"];
            assert_eq!(k.kind, LauncherKind::Thrower);
            assert_eq!(k.ranges, vec![50.0, 75.0, 120.0]);
            assert_eq!(lib.launchers["dcrack"].ammo, 40);
            assert_eq!(lib.sets["ai_sonar"].max_range, 4000.0);
            assert_eq!(lib.sets["type128a"].max_range, 1500.0);
            assert_eq!(lib.sets["ghg"].max_range, 20000.0);
            assert_eq!(acoustic, AcousticConfig::default());
        }
    }
}

#[test]
#[ignore]
fn real_asw_slice_escort() {
    for (label, vfs) in data_sets() {
        let scenario = asw::slice_escort_scenario(&vfs, 7).expect("slice escort scenario");
        let mut state = scenario.state;
        let escort = state.ids().last().unwrap();
        let h = state
            .sensors
            .acoustic
            .hydrophone(escort)
            .map(|s| s.name.clone());
        let s = state
            .sensors
            .acoustic
            .sonar_set(escort)
            .map(|s| s.name.clone());
        let launchers: Vec<String> = state
            .asw
            .launchers(escort)
            .iter()
            .map(|l| l.name.clone())
            .collect();
        let class = state.class_of(escort);
        println!(
            "{label}: escort {} ({}) hydrophone {h:?} sonar {s:?} launchers {launchers:?}",
            class.name, class.model
        );
        // A corvette of the data set, never the stand-in whose model another set lacks
        // (OAE has the corvette under another class id; the stand-in drew a placeholder box).
        assert!(
            vfs.exists(&class.model),
            "{label}: escort model {}",
            class.model
        );
        assert!(
            !launchers.is_empty(),
            "{label}: the escort carries depth charges"
        );
        if label == "stock" {
            assert_eq!(h.as_deref(), Some("Type123P"));
            assert_eq!(s.as_deref(), Some("Type128A"));
            assert_eq!(launchers.iter().filter(|n| *n == "KGun").count(), 2);
            assert_eq!(launchers.iter().filter(|n| *n == "DCRack").count(), 2);
        }
        let mut events = Vec::new();
        for _ in 0..20 * 600 {
            step(&mut state, &[], &mut events);
        }
        let sound = events
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::SoundContact { .. }))
            .count();
        println!(
            "{label}: 10 min run, {sound} sound reports, {} events",
            events.len()
        );
    }
}

/// The observed night attack on a convoy (observed by an agent playing the original stock
/// game (2026-12-12)): calm sea, no moon; a destroyer 2.5 km north of a surfaced Type VIIC
/// and another 5.5 km north, both steaming east at 6 kn; the boat comes north at one third
/// (9–10 kn). In the original the first star shell rose about 64 s after the start,
/// "We're under attack" came at 70–76 s, hits from about 80 s, a searchlight at about
/// 150 s and the boat was lost after 190–240 s in each of three tries. Prints OpenSH's
/// timeline on the stock data; checks the sighting, the star shell, the gunfire and the
/// hunt against it.
#[test]
#[ignore]
fn real_asw_night_surfaced_boat() {
    use glam::DVec3;
    use opensh_sim::ai::{Route, Waypoint};
    use opensh_sim::data::UnitCatalog;
    use opensh_sim::physics::KNOT;
    use opensh_sim::sensors::SensorEnvironment;
    use opensh_sim::state::ClassParams;
    use opensh_sim::{Body, Command, Order, Side, UnitKind};

    let Some((_, vfs)) = data_sets().into_iter().find(|(l, _)| *l == "stock") else {
        return;
    };
    const DATE: u32 = 19410115;
    // The observed night: clear, no moon: the sensors' daylight 0 (hulls are seen by
    // `sensors::SILHOUETTE_NIGHT_LIGHT`). The first runs print a scan over daylight.
    const STARLIGHT: f64 = 0.0;
    let catalog = UnitCatalog::build(&vfs);
    // The first destroyer class with a surface gun carrying star shells on the date.
    let mut chosen = None;
    for entry in catalog.entries() {
        if entry.kind != UnitKind::Ship {
            continue;
        }
        let Ok(class) = catalog.load(&vfs, &entry.class_name) else {
            continue;
        };
        let ClassParams::Ship(p) = &class.params else {
            continue;
        };
        if p.unit_type != 4 {
            continue;
        }
        let mut s = opensh_sim::SimState::new(1);
        let c = s.add_class(class.clone());
        let id = s.spawn("d", UnitKind::Ship, Side::Allies, c, false, Body::default());
        opensh_sim::guns::equip_units(&vfs, &mut s, DATE, &[id]);
        let stars = s.guns.mounts(id).iter().any(|m| {
            m.gun.role == opensh_sim::guns::GunRole::Surface
                && m.gun
                    .ammo
                    .iter()
                    .any(|a| a.kind == opensh_sim::guns::data::AmmoKind::Star)
        });
        if stars {
            chosen = Some(class);
            break;
        }
    }
    let class = chosen.expect("a destroyer with star shells");
    println!("destroyer class {}", class.name);

    let mut tries = Vec::new();
    let mut runs: Vec<(f64, u64)> = [0.0, 0.2, 0.5, 0.7, 1.0].iter().map(|&d| (d, 1)).collect();
    runs.extend((1..=3u64).map(|seed| (STARLIGHT, seed)));
    for (daylight, seed) in runs {
        let mut state = opensh_sim::mission::slice_scenario(&vfs, seed)
            .expect("slice scenario")
            .state;
        let boat = state.player().expect("boat");
        // The slice's merchant goes far away (the convoy's merchants play no part).
        for id in state.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
            state.bodies[id.index()].position = DVec3::new(0.0, 0.0, 80_000.0);
        }
        let speed = 9.5 * KNOT;
        state.bodies[boat.index()].position = DVec3::ZERO;
        state.bodies[boat.index()].heading = 0.0;
        state.bodies[boat.index()].speed = speed;
        let c = state.add_class(class.clone());
        let mut escorts = Vec::new();
        for north in [2500.0, 5500.0] {
            let at = DVec3::new(0.0, 0.0, -north);
            let id = state.spawn(
                "destroyer",
                UnitKind::Ship,
                Side::Allies,
                c,
                false,
                Body {
                    position: at,
                    heading: std::f64::consts::FRAC_PI_2,
                    speed: 6.0 * KNOT,
                    ..Body::default()
                },
            );
            state.ai.set_route(
                id,
                Route::new(
                    vec![Waypoint::new(
                        at + DVec3::new(60_000.0, 0.0, 0.0),
                        6.0 * KNOT,
                    )],
                    6.0 * KNOT,
                ),
            );
            escorts.push(id);
        }
        opensh_sim::guns::equip_units(&vfs, &mut state, DATE, &escorts);
        asw::equip_units(&vfs, &mut state, DATE, &escorts);
        // The light by hand: no mission clock (the slice's is a June noon).
        state.sensors.sky = None;
        state.sensors.environment = SensorEnvironment {
            daylight,
            visibility: 20_000.0,
            sea_state: 0.0,
        };
        if seed == 1 && daylight == 0.0 {
            let v = state.asw.escort(escorts[0]).expect("escort");
            let h = state
                .sensors
                .acoustic
                .hydrophone(escorts[0])
                .map(|s| s.name.clone());
            println!(
                "destroyer fit on {DATE}: radar {:?}, hydrophone {h:?}, skill {}",
                v.radar, v.skill
            );
        }
        let mut events = Vec::new();
        step(
            &mut state,
            &[Order {
                unit: boat,
                command: Command::Speed(speed),
            }],
            &mut events,
        );
        let (mut seen, mut hunting, mut star, mut fired, mut hit, mut lost) =
            (None, None, None, None, None, None);
        let mut range_seen = 0.0;
        for _ in 0..20 * 600 {
            let first = events.len();
            step(&mut state, &[], &mut events);
            let t = state.tick.seconds();
            for &e in &escorts {
                if seen.is_none() && state.sensors.holds(e, boat) {
                    seen = Some(t);
                    let d = state.bodies[e.index()].position - state.bodies[boat.index()].position;
                    range_seen = d.x.hypot(d.z);
                }
                if hunting.is_none()
                    && asw::EscortMode::Patrol
                        != state
                            .asw
                            .escort(e)
                            .map_or(asw::EscortMode::Patrol, |v| v.mode)
                {
                    hunting = Some(t);
                }
            }
            for ev in &events[first..] {
                match ev.kind {
                    SimEventKind::StarShell { .. } if star.is_none() => star = Some(t),
                    SimEventKind::GunFired { unit, .. }
                        if fired.is_none() && escorts.contains(&unit) =>
                    {
                        fired = Some(t)
                    }
                    SimEventKind::ShellHit { target, .. } if hit.is_none() && target == boat => {
                        hit = Some(t)
                    }
                    _ => {}
                }
            }
            if lost.is_none() && !state.units[boat.index()].alive {
                lost = Some(t);
                break;
            }
        }
        let hits = events
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::ShellHit { target, .. } if target == boat))
            .count();
        println!(
            "daylight {daylight}, seed {seed}: seen {seen:?} s at {range_seen:.0} m, hunting {hunting:?} s, star \
             shell {star:?} s, first round {fired:?} s, first hit {hit:?} s, {hits} hits, \
             boat lost {lost:?} s, integrity {:.2}, rammer {:?}",
            state.damage.integrity(boat),
            escorts.iter().find_map(|&e| state.ram.target(e).map(|_| e))
        );
        if daylight == STARLIGHT {
            tries.push((seen, star, fired, hit, lost));
        }
    }
    for (seen, star, fired, hit, lost) in tries {
        // The original's sequence: sighted within the first minute and a half, a star
        // shell and gunfire within two minutes (observed: shell 64 s, "under attack" 70–76
        // s), hits within two minutes of the first round, the boat lost within five minutes
        // (observed: 190–240 s).
        let seen = seen.expect("the escorts sight the surfaced boat");
        let fired = fired.expect("the escorts open fire");
        assert!(seen <= 90.0, "seen {seen}");
        assert!(star.is_some_and(|t| t <= 120.0), "star shell {star:?}");
        assert!(fired <= 120.0, "gunfire {fired}");
        assert!(hit.is_some_and(|t| t - fired <= 120.0), "hit {hit:?}");
        assert!(lost.is_some_and(|t| t <= 300.0), "lost {lost:?}");
    }
}
