//! Real-data tests for fires (ADR 0004): the burn zones of every ship class from
//! `Zones.cfg` and the `.zon` boxes, and a tanker torpedoed in a stock convoy mission.
//! Ignored by default; run from `src/` with
//! `cargo test -p opensh-sim --release --test real_fire -- --ignored --nocapture`.

use std::path::{Path, PathBuf};

use glam::DVec3;
use opensh_sim::data::UnitCatalog;
use opensh_sim::fire::{self, FireKind, ZoneCargo, ZoneTable};
use opensh_sim::state::ClassParams;
use opensh_sim::{SimEvent, SimEventKind, UnitKind, step};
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

/// The convoy mission with tankers present in all three sets.
const CONVOY: &str = "data/SingleMissions/English/Happy Times/happy times.mis";

#[test]
#[ignore]
fn real_fire_zones_survey() {
    for (label, vfs) in data_sets() {
        let table = ZoneTable::load(&vfs);
        let burnable = table.zones.values().filter(|z| z.burnable()).count();
        let with_fire = table.zones.values().filter(|z| z.fire.is_some()).count();
        let by = |c| table.zones.values().filter(|z| z.cargo == c).count();
        println!(
            "{label}: Zones.cfg {} zones, {burnable} burnable ({with_fire} with a fire effect, fuel {}, ammo {}, custom {}); cargo explosion range {} m, ammo x{}, fuel x{}",
            table.zones.len(),
            by(ZoneCargo::Fuel),
            by(ZoneCargo::Ammo),
            by(ZoneCargo::Custom),
            table.cargo_explosion_range,
            table.ammo_force,
            table.fuel_force
        );
        assert!(burnable > 0, "{label}");
        let catalog = UnitCatalog::build(&vfs);
        let (mut ships, mut from_data, mut zones, mut tankers, mut tankers_oil) = (0, 0, 0, 0, 0);
        let mut ratios = Vec::new();
        for e in catalog
            .entries()
            .iter()
            .filter(|e| e.kind == UnitKind::Ship)
        {
            let Ok(class) = catalog.load(&vfs, &e.class_name) else {
                continue;
            };
            let ClassParams::Ship(p) = &class.params else {
                continue;
            };
            ships += 1;
            let z = fire::data::zones_of(&vfs, &table, &class.model);
            if z.is_empty() {
                continue;
            }
            from_data += 1;
            zones += z.len();
            let reach = z
                .iter()
                .map(|b| b.centre.z.abs() + b.half.z)
                .fold(0.0, f64::max);
            if p.hull.length > 0.0 {
                ratios.push(2.0 * reach / p.hull.length);
            }
            if p.unit_type == 101 {
                tankers += 1;
                tankers_oil += usize::from(
                    z.iter()
                        .any(|b| matches!(b.cargo, ZoneCargo::Custom | ZoneCargo::Fuel)),
                );
            }
        }
        ratios.sort_by(f64::total_cmp);
        let median = ratios.get(ratios.len() / 2).copied().unwrap_or(0.0);
        println!(
            "{label}: {ships} ship classes, {from_data} with burn zones from their .zon ({:.1} zones each), the rest fallback zones; zone span / hull length median {median:.2}; tankers with fuel or cargo zones {tankers_oil}/{tankers}",
            zones as f64 / from_data.max(1) as f64
        );
        assert!(
            from_data * 2 >= ships,
            "{label}: most ships have data zones"
        );
        assert!(
            (0.6..=1.3).contains(&median),
            "{label}: zones lie along the hull"
        );
    }
}

#[test]
#[ignore]
fn real_fire_tanker_torpedoed_in_a_convoy() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let (mut burned, mut oil, mut lost, mut still, mut runs) = (0, 0, 0, 0, 0);
        let mut first_fire = Vec::new();
        let mut kinds = std::collections::BTreeMap::new();
        let mut name = String::new();
        for seed in 1..=20u64 {
            let Ok(mut s) = opensh_sim::mission::load_mission_with(&vfs, &catalog, CONVOY, seed)
            else {
                println!("{label}: no convoy mission");
                break;
            };
            let state = &mut s.state;
            let Some(t) = state.ids().find(|id| {
                matches!(&state.class_of(*id).params, ClassParams::Ship(p) if p.unit_type == 101)
            }) else {
                println!("{label}: no tanker in the mission");
                break;
            };
            name = state.class_of(t).name.clone();
            runs += 1;
            let body = state.bodies[t.index()];
            let (_, beam) = state.class_of(t).length_beam();
            let right = DVec3::new(body.heading.cos(), 0.0, body.heading.sin());
            let at = body.position + right * (beam / 2.0) + DVec3::new(0.0, -4.0, 0.0);
            let mut events = vec![
                SimEvent {
                    tick: state.tick,
                    kind: SimEventKind::TorpedoHit {
                        torpedo: t,
                        target: t,
                        position: at,
                    },
                },
                SimEvent {
                    tick: state.tick,
                    kind: SimEventKind::Explosion {
                        position: at,
                        strength: 2000.0,
                    },
                },
            ];
            for _ in 0..(30 * 60 * 20) {
                step(state, &[], &mut events);
            }
            let fires: Vec<(f64, FireKind)> = events
                .iter()
                .filter_map(|e| match e.kind {
                    SimEventKind::FireStarted { unit, kind, .. } if unit == t => {
                        Some((e.tick.seconds(), kind))
                    }
                    _ => None,
                })
                .collect();
            let oil_fire = events.iter().any(|e| {
                matches!(e.kind, SimEventKind::FireStarted { unit, kind: FireKind::Oil, .. } if unit == t)
            });
            burned += usize::from(!fires.is_empty());
            if let Some((f, _)) = fires.first() {
                first_fire.push(*f);
            }
            for (_, k) in &fires {
                *kinds.entry(format!("{k:?}")).or_insert(0usize) += 1;
            }
            oil += usize::from(oil_fire && !state.fire.oil_of(t).is_empty());
            lost += usize::from(!state.units[t.index()].alive);
            still += usize::from(state.fire.burning(t));
        }
        if runs > 0 {
            println!(
                "{label}: tanker `{name}`, one torpedo amidships, 30 min, {runs} seeds: caught fire {burned}, burning oil on the sea {oil}, lost {lost}, still burning {still}; first fire at {first_fire:?} s; fires started by kind {kinds:?}"
            );
            assert!(burned > 0, "{label}: a torpedoed tanker burns in some runs");
        }
    }
}
