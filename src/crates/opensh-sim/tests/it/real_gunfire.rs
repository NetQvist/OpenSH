//! Real-data group `real_gunfire`: every escort class of each data set (destroyers and
//! destroyer escorts, cfg `UnitType` 3–4) stopped broadside 900 m from a surfaced, stopped
//! Type VIIC, firing for up to two minutes. Each mount's rounds are counted and checked
//! against the most its data allows (`wpn_Cannon` `recoil_time`, `clip_size`,
//! `reload_time`; `documentation/simulation/guns.md`, "Guns"); fittings that fire nothing (the
//! mods' directors, range finders and torpedo-tube props, mounts without a shell) must stay
//! silent. Prints rounds per minute per weapon per ship. `#[ignore]`; roots from
//! `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative roots resolved against
//! `src/`). Run from `src/` with `cargo test -p opensh-sim --release --test real_gunfire --
//! --ignored --nocapture`.

use std::collections::BTreeMap;

use glam::DVec3;
use opensh_sim::data::UnitCatalog;
use opensh_sim::guns::GunParams;
use opensh_sim::state::ClassParams;
use opensh_sim::{Body, Command, Order, Side, SimEventKind, UnitKind, step};
use opensh_testkit::{data_sets, par_map, par_sets};
use opensh_vfs::Vfs;

const DATE: u32 = 19420601;
/// Seconds simulated per class.
const SECONDS: f64 = 120.0;

/// The most rounds a mount can fire in `window` seconds by its data: clips of `clip`
/// rounds `round_interval` apart, a clip's reload between clips, plus one clip (the first
/// is loaded at the start).
/// The longest time one ready-use load takes under the rate model: its rounds `round_interval` apart, the reload, and
/// the crew's longest pause before each volley of at most `VOLLEY_MAX` rounds (`wait`, the
/// set's `Max fire wait`, times the green crew's factor).
fn longest_cycle(g: &GunParams, wait: f64) -> f64 {
    let clip = g.clip.max(1);
    let own = if g.clip <= 1 {
        g.reload.max(g.round_interval)
    } else {
        g.round_interval + g.reload
    };
    let volleys = clip.div_ceil(opensh_sim::guns::VOLLEY_MAX);
    f64::from(clip - 1) * g.round_interval
        + own
        + f64::from(volleys) * wait * opensh_sim::guns::skill_pause_factor(0.2)
}

fn data_ceiling(g: &GunParams, window: f64) -> f64 {
    let clip = f64::from(g.clip.max(1));
    let own = if g.clip <= 1 {
        g.reload.max(g.round_interval)
    } else {
        g.round_interval + g.reload
    };
    let cycle = (clip - 1.0) * g.round_interval + own;
    (window / cycle).floor() * clip + clip
}

/// What one escort class adds to the set's totals and its printed lines.
struct EscortLines {
    rounds: usize,
    end: f64,
    peak: usize,
    text: String,
}

/// One escort class's run: `Ok(None)` when it has no mounts, `Err` when the slice scenario
/// is missing.
type EscortRun = Result<Option<EscortLines>, ()>;

#[test]
#[ignore]
fn real_gunfire_slow_escort_rates() {
    let outs = par_sets(|label, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let classes: Vec<_> = catalog
            .entries()
            .iter()
            .filter(|entry| entry.kind == UnitKind::Ship)
            .filter_map(|entry| catalog.load(vfs, &entry.class_name).ok())
            .filter(|class| {
                matches!(&class.params, ClassParams::Ship(p) if (3..=4).contains(&p.unit_type))
            })
            .collect();
        // Every class runs in a simulation of its own: all at once, merged in class order.
        let runs: Vec<EscortRun> = par_map(&classes, |class| escort_run(label, vfs, class));
        let mut out = String::new();
        let mut total_rounds = 0usize;
        let mut total_seconds = 0.0;
        let mut peak_per_second = 0usize;
        let mut counted = 0;
        for run in runs {
            let Ok(run) = run else {
                out.push_str(&format!("{label}: no slice scenario\n"));
                break;
            };
            let Some(run) = run else { continue };
            counted += 1;
            total_rounds += run.rounds;
            total_seconds += run.end;
            peak_per_second = peak_per_second.max(run.peak);
            out.push_str(&run.text);
        }
        out.push_str(&format!(
            "{label}: {counted} escort classes, {total_rounds} rounds in {total_seconds:.0} s \
             ({:.1} rounds/s), peak {peak_per_second} rounds in one second from one ship\n",
            total_rounds as f64 / total_seconds.max(1.0)
        ));
        out
    });
    for out in outs {
        print!("{out}");
    }
}

/// One escort class stopped broadside 900 m from the boat for [`SECONDS`]: checks its mounts
/// against the data and returns what it prints.
fn escort_run(label: &str, vfs: &Vfs, class: &opensh_sim::state::UnitClass) -> EscortRun {
    use std::fmt::Write as _;
    let Ok(scenario) = opensh_sim::mission::slice_scenario(vfs, 1) else {
        return Err(());
    };
    let mut state = scenario.state;
    let boat = state.player().expect("boat");
    for id in state.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
        state.bodies[id.index()].position = DVec3::new(0.0, 0.0, 80_000.0);
    }
    state.bodies[boat.index()].position = DVec3::ZERO;
    state.bodies[boat.index()].heading = 0.0;
    state.bodies[boat.index()].speed = 0.0;
    let c = state.add_class(class.clone());
    let ship = state.spawn(
        "escort",
        UnitKind::Ship,
        Side::Allies,
        c,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, -900.0),
            heading: std::f64::consts::FRAC_PI_2,
            ..Body::default()
        },
    );
    state
        .ai
        .set_route(ship, opensh_sim::ai::Route::new(Vec::new(), 0.0));
    opensh_sim::guns::equip_units(vfs, &mut state, DATE, &[ship]);
    let mounts: Vec<_> = state
        .guns
        .mounts(ship)
        .iter()
        .map(|m| m.gun.clone())
        .collect();
    if mounts.is_empty() {
        return Ok(None);
    }
    let mut events = Vec::new();
    let orders = [
        Order {
            unit: ship,
            command: Command::Speed(0.0),
        },
        Order {
            unit: boat,
            command: Command::Speed(0.0),
        },
    ];
    step(&mut state, &orders, &mut events);
    // Per mount: first and last round's times and the rounds; per second: rounds of
    // the ship.
    let mut fired: BTreeMap<u8, (f64, usize)> = BTreeMap::new();
    let mut last: BTreeMap<u8, f64> = BTreeMap::new();
    let ai = state.guns.ai;
    let mut per_second: BTreeMap<u64, usize> = BTreeMap::new();
    let mut end = 0.0;
    for _ in 0..(SECONDS * f64::from(opensh_sim::TICKS_PER_SECOND)) as u64 {
        let first = events.len();
        step(&mut state, &[], &mut events);
        // Hold the escort stopped broadside on its station: an escort that sees a surfaced
        // boat closes on her, and her turns would take mounts out of their arcs.
        let body = &mut state.bodies[ship.index()];
        body.position = DVec3::new(0.0, 0.0, -900.0);
        body.heading = std::f64::consts::FRAC_PI_2;
        body.speed = 0.0;
        let t = state.tick.seconds();
        end = t;
        for e in &events[first..] {
            if let SimEventKind::GunFired { unit, mount, .. } = e.kind
                && unit == ship
            {
                let f = fired.entry(mount).or_insert((t, 0));
                f.1 += 1;
                last.insert(mount, t);
                *per_second.entry(t as u64).or_default() += 1;
            }
        }
        if !state.units[boat.index()].alive {
            break;
        }
    }
    let rounds: usize = fired.values().map(|f| f.1).sum();
    let peak = per_second.values().copied().max().unwrap_or(0);
    let mut text = String::new();
    writeln!(
        text,
        "{label} {}: {rounds} rounds in {end:.0} s ({:.0}/min), peak {peak} in one second",
        class.name,
        rounds as f64 * 60.0 / end.max(1.0),
    )
    .unwrap();
    for (mi, g) in mounts.iter().enumerate() {
        let (since, n) = fired.get(&(mi as u8)).copied().unwrap_or((end, 0));
        let window = (end - since).max(0.0);
        let ceiling = data_ceiling(g, window);
        let shells = g.ammo.iter().any(|a| a.shell.is_some());
        let wait = ai.class(g.role).max_fire_wait;
        let slowest = longest_cycle(g, wait);
        writeln!(
            text,
            "    {mi:>2} {:<26} {:<12} {:>5.2} s/round (data) {n:>5} rounds {:>6.1}/min \
             (model {:.1}..{:.1}){}",
            g.name,
            format!("{:?}", g.role),
            g.mean_round_time(),
            if window > 0.0 {
                n as f64 * 60.0 / window
            } else {
                0.0
            },
            60.0 * f64::from(g.clip.max(1)) / slowest,
            60.0 / g.mean_round_time(),
            if shells { "" } else { "  (no shell: a prop)" }
        )
        .unwrap();
        // At least the complete loads the slowest crew would fire between the first
        // and the last round.
        if n > 1 {
            let span = last[&(mi as u8)] - since;
            let floor = (span / slowest).floor() * f64::from(g.clip.max(1));
            assert!(
                n as f64 >= floor,
                "{label} {} mount {mi} {}: {n} rounds in {span:.1} s, the model's \
                 slowest crew fires {floor}",
                class.name,
                g.name
            );
        }
        assert!(
            n as f64 <= ceiling,
            "{label} {} mount {mi} {}: {n} rounds in {window:.1} s, data allows {ceiling}",
            class.name,
            g.name
        );
        if !shells {
            assert_eq!(n, 0, "{label} {}: prop {} fired", class.name, g.name);
        }
    }
    Ok(Some(EscortLines {
        rounds,
        end,
        peak,
        text,
    }))
}

/// One escort of `class` stopped broadside `distance` m north of the surfaced boat
/// for `seconds`: its mounts and every round (time, mount).
#[allow(clippy::type_complexity)]
fn engage(
    vfs: &Vfs,
    class: &opensh_sim::state::UnitClass,
    distance: f64,
    seconds: f64,
    moving: bool,
) -> (
    opensh_sim::guns::AiGunnery,
    Vec<std::sync::Arc<GunParams>>,
    Vec<(f64, u8)>,
    bool,
) {
    let mut state = opensh_sim::mission::slice_scenario(vfs, 1)
        .expect("slice scenario")
        .state;
    let boat = state.player().expect("boat");
    for id in state.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
        state.bodies[id.index()].position = DVec3::new(0.0, 0.0, 80_000.0);
    }
    state.bodies[boat.index()].position = DVec3::ZERO;
    // `moving`: the boat steams east at 6 kn, held on its spot (a stopped boat shows no
    // bow wave and is seen from less far); else stopped, bow north.
    let boat_speed = if moving { 3.0 } else { 0.0 };
    state.bodies[boat.index()].heading = if moving {
        std::f64::consts::FRAC_PI_2
    } else {
        0.0
    };
    state.bodies[boat.index()].speed = boat_speed;
    let c = state.add_class(class.clone());
    let ship = state.spawn(
        "escort",
        UnitKind::Ship,
        Side::Allies,
        c,
        false,
        Body {
            position: DVec3::new(0.0, 0.0, -distance),
            heading: std::f64::consts::FRAC_PI_2,
            ..Body::default()
        },
    );
    state
        .ai
        .set_route(ship, opensh_sim::ai::Route::new(Vec::new(), 0.0));
    opensh_sim::guns::equip_units(vfs, &mut state, DATE, &[ship]);
    opensh_sim::asw::equip_units(vfs, &mut state, DATE, &[ship]);
    // Clear daylight: the escort must see the boat at the flak's distance (GWX 3.5 km).
    state.sensors.sky = None;
    state.sensors.environment = opensh_sim::sensors::SensorEnvironment {
        daylight: 1.0,
        visibility: 20_000.0,
        sea_state: 0.0,
    };
    let mounts = state
        .guns
        .mounts(ship)
        .iter()
        .map(|m| m.gun.clone())
        .collect();
    let mut events = Vec::new();
    let orders = [
        Order {
            unit: ship,
            command: Command::Speed(0.0),
        },
        Order {
            unit: boat,
            command: Command::Speed(boat_speed),
        },
    ];
    step(&mut state, &orders, &mut events);
    let mut rounds = Vec::new();
    for _ in 0..(seconds * f64::from(opensh_sim::TICKS_PER_SECOND)) as u64 {
        events.clear();
        step(&mut state, &[], &mut events);
        // Hold the escort on its station (no route; it may still drift).
        state.bodies[ship.index()].position = DVec3::new(0.0, 0.0, -distance);
        let y = state.bodies[boat.index()].position.y;
        state.bodies[boat.index()].position = DVec3::new(0.0, y, 0.0);
        for e in &events {
            if let SimEventKind::GunFired { unit, mount, .. } = e.kind
                && unit == ship
            {
                rounds.push((state.tick.seconds(), mount));
            }
        }
        if !state.units[boat.index()].alive {
            break;
        }
    }
    let held = state.sensors.holds(ship, boat);
    (state.guns.ai, mounts, rounds, held)
}

/// Light flak opens fire at
/// `[AI AA guns] Max fire range` (stock 1 km, OAE 2.5 km, GWX 3.5 km) at a surfaced boat as
/// at aircraft, main guns at `[AI Cannons] Max fire range` (6 / 20 / 31 km); spread 5° and
/// the longest pause between flak bursts 7 / 4 / 6 s. Per set: the block as read, and the
/// first destroyer with surface guns and flak 300 m inside and 400 m outside the flak's
/// distance (stock also at 1.5 km: main guns only), the boat making 6 kn. Ships fire only at
/// what their lookouts hold, so the same runs with the boat stopped are printed, not
/// asserted (the fire range is an upper limit).
/// The boat's crews' range bands and selection ranges are each set's `CrewAI.cfg`.
#[test]
#[ignore]
fn real_gunfire_crew_ranges_from_data() {
    use opensh_sim::guns::{CrewGunnery, DECK_ENGAGE_RANGES, GunStation};
    for (label, vfs) in data_sets() {
        let g = CrewGunnery::load(&vfs);
        let (deck, flak, sel) = match label {
            "stock" => (
                [1000.0, 3000.0, 5000.0],
                [500.0, 1000.0, 1500.0],
                (8000.0, 2000.0),
            ),
            "oae" => (
                [2000.0, 4000.0, 9000.0],
                [1000.0, 2000.0, 3000.0],
                (10_000.0, 4000.0),
            ),
            _ => (
                [1500.0, 5000.0, 10_000.0],
                [1000.0, 3000.0, 4000.0],
                (15_000.0, 6000.0),
            ),
        };
        assert_eq!(g.deck_bands, deck, "{label} cannon ranges");
        assert_eq!(g.flak_bands, flak, "{label} AA ranges");
        assert_eq!(
            (g.deck_selection, g.flak_selection),
            sel,
            "{label} selection"
        );
        assert_eq!(
            g.engage_range(GunStation::Deck, DECK_ENGAGE_RANGES[2]),
            sel.0,
            "{label} long range order: the selection range"
        );
        let recommended = match label {
            "stock" => (2000.0, 2000.0),
            "oae" => (5000.0, 10_000.0),
            _ => (5000.0, 15_000.0),
        };
        assert_eq!(
            (g.torpedo_recommended, g.deck_recommended),
            recommended,
            "{label} recommended targets"
        );
    }
}

#[test]
#[ignore]
fn real_gunfire_open_fire_distances() {
    use opensh_sim::guns::GunRole;
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let (cannons, aa) = match label {
            "stock" => ((3.0, 6000.0, 12.0), (5.0, 1000.0, 7.0)),
            "oae" => ((4.0, 20_000.0, 6.0), (5.0, 2500.0, 4.0)),
            _ => ((3.0, 31_000.0, 6.0), (5.0, 3500.0, 6.0)),
        };
        let ai = opensh_sim::guns::AiGunnery::load(&vfs);
        let triple =
            |c: &opensh_sim::guns::AiGunClass| (c.max_error_deg, c.max_fire_range, c.max_fire_wait);
        assert_eq!(triple(&ai.cannons), cannons, "{label} [AI Cannons]");
        assert_eq!(triple(&ai.aa), aa, "{label} [AI AA guns]");
        let class = catalog
            .entries()
            .iter()
            .filter(|e| e.kind == UnitKind::Ship)
            .filter_map(|e| catalog.load(&vfs, &e.class_name).ok())
            .find(|c| {
                let ClassParams::Ship(p) = &c.params else {
                    return false;
                };
                if p.unit_type != 4 {
                    return false;
                }
                let (lib, _) = catalog.combat_libraries(&vfs);
                let guns = lib.unit_guns(&vfs, &c.model, DATE, None);
                let has = |r: GunRole| guns.iter().any(|g| g.role == r && g.fires());
                has(GunRole::Surface) && has(GunRole::AntiAircraft)
            })
            .expect("a destroyer with guns and flak");
        let mut distances = vec![(aa.1 - 300.0, true), (aa.1 + 400.0, false)];
        if label == "stock" {
            distances.push((1500.0, false));
        }
        for (distance, flak_expected) in distances {
            let stopped = engage(&vfs, &class, distance, 60.0, false);
            let main_stopped = stopped
                .2
                .iter()
                .filter(|(_, m)| stopped.1[usize::from(*m)].role == GunRole::Surface)
                .count();
            println!(
                "{label} {} at {distance:.0} m, boat stopped: {main_stopped} main-gun rounds, {} \
                 flak rounds in 60 s (boat held: {})",
                class.name,
                stopped.2.len() - main_stopped,
                stopped.3
            );
            let (ai, mounts, rounds, held) = engage(&vfs, &class, distance, 60.0, true);
            let count = |r: GunRole| {
                rounds
                    .iter()
                    .filter(|(_, m)| mounts[usize::from(*m)].role == r)
                    .count()
            };
            let (main, flak) = (count(GunRole::Surface), count(GunRole::AntiAircraft));
            println!(
                "{label} {} at {distance:.0} m, boat at 6 kn: {main} main-gun rounds, {flak} flak \
                 rounds in 60 s (boat held: {held})",
                class.name
            );
            assert!(main > 0, "{label}: main guns fire at {distance} m");
            if flak_expected {
                assert!(flak > 0, "{label}: flak opens fire at {distance} m");
            } else {
                assert_eq!(flak, 0, "{label}: no flak at {distance} m");
            }
            // The longest pause between a flak mount's bursts: its reload and the default
            // (veteran) crew's longest pause, 0.4 × `Max fire wait`.
            for (mi, g) in mounts.iter().enumerate() {
                if g.role != GunRole::AntiAircraft {
                    continue;
                }
                let times: Vec<f64> = rounds
                    .iter()
                    .filter(|(_, m)| usize::from(*m) == mi)
                    .map(|(t, _)| *t)
                    .collect();
                let own = if g.clip <= 1 {
                    g.reload.max(g.round_interval)
                } else {
                    g.round_interval + g.reload
                };
                let limit = own
                    + ai.aa.max_fire_wait
                        * opensh_sim::guns::skill_pause_factor(opensh_sim::guns::DEFAULT_SKILL)
                    + 0.25;
                let gap = times.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
                assert!(
                    gap <= limit,
                    "{label} {} {}: pause {gap:.2} s > {limit:.2} s",
                    class.name,
                    g.name
                );
            }
        }
    }
}

/// Ships' searchlights (`opensh_sim::searchlight`; the observer, 2026-12-13): the `L` mounts of
/// every ship class's `.eqp` are counted, and the first escort with one is set at night
/// 1500 m from the surfaced boat: once her lookouts hold the boat the light burns on her,
/// and by day it stays dark.
#[test]
#[ignore]
fn real_gunfire_escort_searchlights() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let Ok(scenario) = opensh_sim::mission::slice_scenario(&vfs, 1) else {
            eprintln!("{label}: no slice scenario");
            continue;
        };
        let mut lit_classes = Vec::new();
        let mut classes = 0;
        for entry in catalog.entries() {
            if entry.kind != UnitKind::Ship {
                continue;
            }
            let Ok(class) = catalog.load(&vfs, &entry.class_name) else {
                continue;
            };
            classes += 1;
            let mut state = scenario.state.clone();
            let c = state.add_class(class.clone());
            let ship = state.spawn(
                "ship",
                UnitKind::Ship,
                Side::Allies,
                c,
                false,
                Body::default(),
            );
            opensh_sim::guns::equip_units(&vfs, &mut state, DATE, &[ship]);
            let n = state
                .searchlights
                .lights
                .iter()
                .filter(|l| l.unit == Some(ship.0))
                .count();
            let escort =
                matches!(&class.params, ClassParams::Ship(p) if (3..=4).contains(&p.unit_type));
            if n > 0 {
                lit_classes.push((class.name.clone(), n, escort));
            }
        }
        println!(
            "{label}: {} of {classes} ship classes carry searchlights: {:?}",
            lit_classes.len(),
            lit_classes
                .iter()
                .map(|(c, n, _)| format!("{c} {n}"))
                .collect::<Vec<_>>()
        );
        assert!(
            !lit_classes.is_empty(),
            "{label}: no ship carries a searchlight"
        );
        // A destroyer if the set has one with a light (her lookouts are the escorts' best).
        let Some((name, _, _)) = lit_classes
            .iter()
            .find(|c| c.2 && c.0.starts_with("DD"))
            .or_else(|| lit_classes.iter().find(|c| c.2))
        else {
            continue;
        };
        for night in [true, false] {
            let class = catalog.load(&vfs, name).expect("class");
            let mut state = scenario.state.clone();
            let boat = state.player().expect("boat");
            for id in state.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
                state.bodies[id.index()].position = DVec3::new(0.0, 0.0, 80_000.0);
            }
            state.bodies[boat.index()].position = DVec3::ZERO;
            state.bodies[boat.index()].speed = 0.0;
            state.sensors.sky = None;
            // Night: the sky clock's clear moonless night (0.14); at 0 the eyes see nothing
            // by the detection rule and
            // the surfaced boat is not heard, so no light would ever have a contact.
            state.sensors.environment.daylight = if night { 0.14 } else { 1.0 };
            state.sensors.environment.visibility = 20_000.0;
            let c = state.add_class(class);
            let ship = state.spawn(
                "escort",
                UnitKind::Ship,
                Side::Allies,
                c,
                false,
                Body {
                    position: DVec3::new(0.0, 0.0, -400.0),
                    heading: std::f64::consts::FRAC_PI_2,
                    ..Body::default()
                },
            );
            state
                .ai
                .set_route(ship, opensh_sim::ai::Route::new(Vec::new(), 0.0));
            opensh_sim::guns::equip_units(&vfs, &mut state, DATE, &[ship]);
            let mut events = Vec::new();
            let mut lit_at = None;
            // By night the escort spots the stopped boat at 400 m within a few minutes
            // (stock 35 s, OAE 27 s, GWX 168 s); by day two minutes show no light.
            let seconds = if night { 600 } else { 120 };
            for _ in 0..(seconds * opensh_sim::TICKS_PER_SECOND) {
                step(&mut state, &[], &mut events);
                if lit_at.is_some() {
                    break;
                }
                let on = opensh_sim::searchlight::beams(&state)
                    .iter()
                    .any(|b| b.unit == Some(ship) && b.target == boat);
                if on && lit_at.is_none() {
                    lit_at = Some(state.tick.seconds());
                    assert!(
                        state.sensors.holds(ship, boat),
                        "{label}: lit before spotted"
                    );
                }
            }
            println!(
                "{label} {name} at 400 m, {}: light on at {lit_at:?} s",
                if night { "night" } else { "day" }
            );
            assert_eq!(lit_at.is_some(), night, "{label} {name}: night {night}");
        }
    }
}

/// The boat's own flak against an attacking aircraft, on every set: the slice's Type VIIC
/// with its set's flak for [`DATE`], surfaced and stopped; the set's longest-ranged patrol
/// aircraft with depth charges comes in from 8 km at 300 m. The flak is manned and set to
/// fire at will in one order batch (as the spotting dialog's "engage" gives them): the fire
/// order must stand while the men go up, and the flak must fire at the aircraft once it is
/// within the flak's selection range.
#[test]
#[ignore]
fn real_gunfire_boat_flak_at_aircraft() {
    use opensh_sim::guns::{FireMode, GunCommand, GunRole, GunStation};
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let plane_class = catalog
            .entries()
            .iter()
            .filter(|e| e.kind == UnitKind::Aircraft)
            .filter_map(|e| {
                let class = catalog.load(&vfs, &e.class_name).ok()?;
                let ClassParams::Aircraft(p) = &class.params else {
                    return None;
                };
                let charges = p.asw_loadout().is_some_and(|l| {
                    l.stores
                        .iter()
                        .any(|s| s.to_ascii_lowercase().contains("depth"))
                });
                charges.then_some((p.radius, class))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, c)| c)
            .unwrap_or_else(|| panic!("{label}: an aircraft with depth charges"));
        let mut state = opensh_sim::mission::slice_scenario(&vfs, 1)
            .expect("slice scenario")
            .state;
        let boat = state.player().expect("boat");
        for id in state.ids().filter(|&id| id != boat).collect::<Vec<_>>() {
            state.bodies[id.index()].position = DVec3::new(0.0, 0.0, 90_000.0);
        }
        let c = state.add_class(plane_class.clone());
        let plane = state.spawn(
            "Aircraft",
            UnitKind::Aircraft,
            Side::Allies,
            c,
            false,
            Body {
                position: DVec3::new(0.0, 300.0, -8000.0),
                heading: std::f64::consts::PI,
                speed: 60.0,
                ..Body::default()
            },
        );
        opensh_sim::guns::equip_units(&vfs, &mut state, DATE, &[plane, boat]);
        opensh_sim::air::equip_units(&vfs, &mut state, DATE, &[plane]);
        let flak = state
            .guns
            .mounts(boat)
            .iter()
            .filter(|m| m.gun.role == GunRole::AntiAircraft)
            .count();
        assert!(flak > 0, "{label}: the boat has flak in {DATE}");
        let orders: Vec<Order> = [
            GunCommand::Man {
                station: GunStation::Flak,
                manned: true,
            },
            GunCommand::Mode {
                station: GunStation::Flak,
                mode: FireMode::FireAtWill,
            },
        ]
        .into_iter()
        .map(|g| Order {
            unit: boat,
            command: Command::Guns(g),
        })
        .collect();
        let mut events = Vec::new();
        step(&mut state, &orders, &mut events);
        let refused = events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::OrderRefused { unit, .. } if unit == boat));
        assert!(!refused, "{label}: the fire order stands");
        assert_eq!(
            state.guns.mode(boat, GunStation::Flak),
            FireMode::FireAtWill,
            "{label}"
        );
        let selection = state.guns.crew.flak_selection;
        let (mut closest, mut in_reach_at, mut fired_at) = (f64::INFINITY, None, None);
        for _ in 0..(240 * opensh_sim::TICKS_PER_SECOND) {
            events.clear();
            step(&mut state, &[], &mut events);
            let t = state.tick.seconds();
            let d = (state.bodies[plane.index()].position - state.bodies[boat.index()].position)
                .length();
            closest = closest.min(d);
            if d <= selection && in_reach_at.is_none() {
                in_reach_at = Some(t);
            }
            let fired = events.iter().any(|e| {
                matches!(e.kind, SimEventKind::GunFired { unit, target, .. }
                    if unit == boat && target == Some(plane))
            });
            if fired && fired_at.is_none() {
                fired_at = Some(t);
            }
        }
        println!(
            "{label}: {} flak mount(s); aircraft {} closest {closest:.0} m, within {selection:.0} m \
             at {in_reach_at:?} s; first round at it {fired_at:?} s",
            flak, plane_class.name
        );
        assert!(
            in_reach_at.is_some(),
            "{label}: the aircraft comes within reach"
        );
        assert!(
            fired_at.is_some(),
            "{label}: the flak fires at the aircraft"
        );
    }
}
