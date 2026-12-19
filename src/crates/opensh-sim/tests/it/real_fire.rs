//! Real-data tests for fires (ADR 0004): the burn zones of every ship class from
//! `Zones.cfg` and the `.zon` boxes, and a tanker torpedoed in a stock convoy mission.
//! Ignored by default; run from `src/` with
//! `cargo test -p opensh-sim --release --test real_fire -- --ignored --nocapture`.

use glam::DVec3;
use opensh_sim::data::UnitCatalog;
use opensh_sim::fire::{self, FireKind, ZoneCargo, ZoneTable};
use opensh_sim::state::ClassParams;
use opensh_sim::{SimEvent, SimEventKind, UnitKind, step};
use opensh_testkit::data_sets;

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
            "{label}: Zones.cfg {} zones, {burnable} burnable ({with_fire} with a fire effect, fuel {}, ammo {}, custom {}); cargo explosion range {} m",
            table.zones.len(),
            by(ZoneCargo::Fuel),
            by(ZoneCargo::Ammo),
            by(ZoneCargo::Custom),
            table.cargo_explosion_range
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

/// One seed's run: (burned, oil, lost, still burning, first fire time, fire kinds, tanker name),
/// or why the mission has no tanker.
enum Run {
    NoMission,
    NoTanker,
    Done {
        burned: bool,
        oil: bool,
        lost: bool,
        still: bool,
        first: Option<f64>,
        kinds: Vec<String>,
        name: String,
    },
}

#[test]
#[ignore]
fn real_fire_slow_tanker_torpedoed_in_a_convoy() {
    let seeds: Vec<u64> = (1..=20).collect();
    let sets = opensh_testkit::par_sets(|label, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let runs = opensh_testkit::par_map(&seeds, |&seed| {
            let Ok(mut s) = opensh_sim::mission::load_mission_with(vfs, &catalog, CONVOY, seed)
            else {
                return Run::NoMission;
            };
            let state = &mut s.state;
            let Some(t) = state.ids().find(|id| {
                matches!(&state.class_of(*id).params, ClassParams::Ship(p) if p.unit_type == 101)
            }) else {
                return Run::NoTanker;
            };
            let name = state.class_of(t).name.clone();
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
            // Burning oil lasts `fire::OIL_LIFE`: note a patch while it burns.
            let mut spilled = false;
            for n in 0..(30 * 60 * 20) {
                step(state, &[], &mut events);
                if n % 20 == 0 {
                    spilled |= !state.fire.oil_of(t).is_empty();
                }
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
            Run::Done {
                burned: !fires.is_empty(),
                oil: oil_fire && spilled,
                lost: !state.units[t.index()].alive,
                still: state.fire.burning(t),
                first: fires.first().map(|f| f.0),
                kinds: fires.iter().map(|(_, k)| format!("{k:?}")).collect(),
                name,
            }
        });
        // Merged in seed order; the first seed without a mission or tanker ends the set.
        let (mut burned, mut oil, mut lost, mut still, mut nruns) = (0, 0, 0, 0, 0);
        let mut first_fire = Vec::new();
        let mut kinds = std::collections::BTreeMap::new();
        let mut name = String::new();
        let mut out = String::new();
        for run in runs {
            match run {
                Run::NoMission => {
                    out.push_str(&format!("{label}: no convoy mission\n"));
                    break;
                }
                Run::NoTanker => {
                    out.push_str(&format!("{label}: no tanker in the mission\n"));
                    break;
                }
                Run::Done {
                    burned: b,
                    oil: o,
                    lost: l,
                    still: s,
                    first,
                    kinds: ks,
                    name: n,
                } => {
                    name = n;
                    nruns += 1;
                    burned += usize::from(b);
                    first_fire.extend(first);
                    for k in ks {
                        *kinds.entry(k).or_insert(0usize) += 1;
                    }
                    oil += usize::from(o);
                    lost += usize::from(l);
                    still += usize::from(s);
                }
            }
        }
        if nruns > 0 {
            out.push_str(&format!(
                "{label}: tanker `{name}`, one torpedo amidships, 30 min, {nruns} seeds: caught fire {burned}, burning oil on the sea {oil}, lost {lost}, still burning {still}; first fire at {first_fire:?} s; fires started by kind {kinds:?}\n"
            ));
            assert!(burned > 0, "{label}: a torpedoed tanker burns in some runs");
        }
        out
    });
    for out in sets {
        print!("{out}");
    }
}
