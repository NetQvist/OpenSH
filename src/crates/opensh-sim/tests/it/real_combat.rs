//! Real-data tests for aircraft and guns: every aircraft class loads, the gun
//! library and unit gun fits load, missions spawn their aircraft, and two stock scenarios:
//! a surfaced Type VIIC attacked by a patrol aircraft, and a deck-gun action against a lone
//! merchant. Ignored by default; run from `src/` with
//! `cargo test -p opensh-sim --release --test real_combat -- --ignored --nocapture`.

use glam::DVec3;
use opensh_sim::air::{self, AirLibrary, AircraftParams};
use opensh_sim::data::UnitCatalog;
use opensh_sim::guns::{self, FireMode, GunCommand, GunLibrary, GunRole, GunStation};
use opensh_sim::mission::{self, SLICE_MERCHANT_CLASS, SLICE_PLAYER_CLASS};
use opensh_sim::physics::KNOT;
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimEvent, SimEventKind, SimState, UnitId, UnitKind, step,
};
use opensh_testkit::data_sets;
use opensh_vfs::Vfs;

/// Date of the scenarios: mid-1942 (ASV Mark II era radars, Type VIIC with 8.8 cm and
/// one 2 cm).
const DATE: u32 = 19420701;

fn aircraft(vfs: &Vfs, catalog: &UnitCatalog) -> Vec<(String, AircraftParams)> {
    catalog
        .entries()
        .iter()
        .filter(|e| e.kind == UnitKind::Aircraft)
        .filter_map(|e| match catalog.load(vfs, &e.class_name).ok()?.params {
            ClassParams::Aircraft(p) => Some((e.class_name.clone(), p)),
            _ => None,
        })
        .collect()
}

#[test]
#[ignore]
fn real_combat_aircraft_classes_and_libraries() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let planes = aircraft(&vfs, &catalog);
        let guns = GunLibrary::load(&vfs);
        let lib = AirLibrary::load(&vfs, &guns);
        let asw = planes
            .iter()
            .filter(|(_, p)| p.asw_loadout().is_some())
            .count();
        let radar = planes.iter().filter(|(_, p)| !p.radars.is_empty()).count();
        println!(
            "{label}: {} aircraft classes ({asw} with bombs or depth charges, {radar} with \
             radar); {} gun mounts, {} shells, {} damage records; {} stores, {} radars",
            planes.len(),
            guns.guns.len(),
            guns.shells.len(),
            guns.damage.len(),
            lib.stores.len(),
            lib.radars.len()
        );
        for (name, p) in &planes {
            println!(
                "  {name}: type {}, {:.0}/{:.0}/{:.0} kn, radius {:.0} km, {:.1} x {:.1} m, \
                 {:.0} hp, min height {:.0} m, level bomber {}, ASW load {:?}, radars {:?}",
                p.unit_type,
                p.min_speed / KNOT,
                p.cruise_speed / KNOT,
                p.max_speed / KNOT,
                p.radius / 1000.0,
                p.length,
                p.span,
                p.hit_points,
                p.min_height,
                p.level_bomber,
                p.asw_loadout().map(|l| (&l.name, l.stores.len())),
                p.radars.iter().map(|r| &r.link).collect::<Vec<_>>()
            );
            assert!(p.max_speed > p.min_speed && p.radius > 0.0, "{name}");
        }
        for s in lib.stores.values() {
            println!(
                "  store {}: fall {:.1} m/s, depth {:.0} m, contact fuse {}, damage {:?}",
                s.name, s.charge.fall_speed, s.charge.default_depth, s.contact_fuse, s.damage
            );
        }
        for r in lib.radars.values() {
            println!(
                "  radar {}: {:.0} m, min surface {:.2} m², vs surfaced VIIC {:.0} m, \
                 snorkel {:.0} m",
                r.name,
                r.max_range,
                r.min_surface,
                air::radar_range(r, 67.0 * 2.5),
                air::radar_range(r, opensh_sim::sensors::radar::SNORKEL_ECHO)
            );
        }
        assert!(!planes.is_empty());
        let deck = guns
            .guns
            .values()
            .find(|g| g.name.eq_ignore_ascii_case("88mm_UDeck_Gun_High"));
        if let Some(g) = deck {
            println!(
                "  {}: {:.0} m/s, max range {:.0} m, 2 km in {:.1} s, a round every {:.1} s, ammo {:?}",
                g.name,
                g.muzzle_speed,
                g.table.max_range(),
                g.table.time_to(2000.0),
                g.mean_round_time(),
                g.ammo
                    .iter()
                    .map(|a| (
                        a.kind,
                        a.amount,
                        a.shell.as_ref().map(|s| s.damage.mean_effect())
                    ))
                    .collect::<Vec<_>>()
            );
        }
        // The Type VIIC fit at the date.
        let viic = catalog.load(&vfs, SLICE_PLAYER_CLASS).expect("VIIC");
        let fit = guns.unit_guns(&vfs, &viic.model, DATE, None);
        println!(
            "  {SLICE_PLAYER_CLASS} guns {DATE}: {:?}",
            fit.iter().map(|g| (&g.name, g.role)).collect::<Vec<_>>()
        );
        assert!(fit.iter().any(|g| g.role == GunRole::Surface), "deck gun");
        assert!(fit.iter().any(|g| g.role == GunRole::AntiAircraft), "flak");
    }
}

/// The aircraft fly at their flight model's top speed: the patrol flying boat, which one
/// mod's unit list rewrites to 350 kn, keeps the under 200 kn of its `.sim` in every set.
#[test]
#[ignore]
fn real_combat_aircraft_fly_at_their_flight_models_top_speed() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let planes = aircraft(&vfs, &catalog);
        let Some((name, p)) = planes
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case("LBSPBYCatalina"))
        else {
            println!("{label}: no patrol flying boat");
            continue;
        };
        let knots = p.max_speed / KNOT;
        println!("{label}: {name} {knots:.0} kn");
        assert!(
            (150.0..200.0).contains(&knots),
            "{label}: {name} {knots:.0} kn"
        );
    }
}

#[test]
#[ignore]
fn real_combat_slow_missions_spawn_aircraft() {
    opensh_testkit::par_sets(|label, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let (mut missions, mut planes, mut bases, mut with_mounts, mut units) = (0, 0, 0, 0, 0);
        let paths: Vec<String> = vfs
            .files_in("data/SingleMissions")
            .into_iter()
            .filter(|e| e.extension() == "mis")
            .map(|e| e.path.clone())
            .collect();
        let per_mission = opensh_testkit::par_map(&paths, |path| {
            let Ok(sc) = mission::load_mission_with(vfs, &catalog, path, 1) else {
                return None;
            };
            let st = &sc.state;
            let n = st
                .units
                .iter()
                .filter(|u| u.kind == UnitKind::Aircraft)
                .count();
            let bases = st.air.bases.len();
            let (mut units, mut with_mounts) = (0, 0);
            for id in st.ids() {
                units += 1;
                with_mounts += usize::from(!st.guns.mounts(id).is_empty());
            }
            // A minute of the mission runs with the aircraft in it.
            let mut line = None;
            if n > 0 {
                let mut st = sc.state.clone();
                let mut events = Vec::new();
                for _ in 0..1200 {
                    step(&mut st, &[], &mut events);
                }
                let flying = st
                    .ids()
                    .filter(|&id| {
                        st.units[id.index()].kind == UnitKind::Aircraft
                            && st.bodies[id.index()].position.y > 10.0
                    })
                    .count();
                line = Some(format!(
                    "  {label} {}: {n} aircraft, {flying} airborne after a minute",
                    path.rsplit('/').next().unwrap_or("")
                ));
            }
            Some((n, bases, units, with_mounts, line))
        });
        for (n, b, u, w, line) in per_mission.into_iter().flatten() {
            missions += 1;
            planes += n;
            bases += b;
            units += u;
            with_mounts += w;
            if let Some(line) = line {
                println!("{line}");
            }
        }
        println!(
            "{label}: {missions} missions, {planes} aircraft, {bases} air bases, \
             {with_mounts}/{units} units with guns"
        );
        // Every set's single missions load, put aircraft in the air and arm most units.
        assert!(missions > 0, "{label}: no single mission loaded");
        assert!(planes > 0, "{label}: no mission spawned an aircraft");
        assert!(
            with_mounts * 2 > units,
            "{label}: {with_mounts}/{units} armed"
        );
    });
}

struct Scenario {
    state: SimState,
    boat: UnitId,
    other: UnitId,
    events: Vec<SimEvent>,
}

impl Scenario {
    fn run_until(&mut self, seconds: f64, f: impl Fn(&Scenario) -> bool) -> Option<f64> {
        let start = self.state.tick.seconds();
        for _ in 0..(seconds * 20.0).round() as u64 {
            step(&mut self.state, &[], &mut self.events);
            if f(self) {
                return Some(self.state.tick.seconds() - start);
            }
        }
        None
    }

    fn order(&mut self, unit: UnitId, command: Command) {
        step(
            &mut self.state,
            &[Order { unit, command }],
            &mut self.events,
        );
    }

    fn count(&self, f: impl Fn(&SimEventKind) -> bool) -> usize {
        self.events.iter().filter(|e| f(&e.kind)).count()
    }
}

/// A surfaced data Type VIIC (the player, crew-less, guns fitted for [`DATE`]) at the
/// origin heading east at 10 kn, and a data unit of `class` (Allies) at `position`.
fn scenario(vfs: &Vfs, catalog: &UnitCatalog, seed: u64, class: &str, body: Body) -> Scenario {
    let mut state = SimState::new(seed);
    let b = state.add_class(catalog.load(vfs, SLICE_PLAYER_CLASS).expect("VIIC"));
    let c = catalog.load(vfs, class).expect("class");
    let kind = match c.params {
        ClassParams::Aircraft(_) => UnitKind::Aircraft,
        _ => UnitKind::Ship,
    };
    let o = state.add_class(c);
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        b,
        true,
        Body {
            heading: 90f64.to_radians(),
            speed: 10.0 * KNOT,
            ..Body::default()
        },
    );
    let other = state.spawn("other", kind, Side::Allies, o, false, body);
    guns::equip(vfs, &mut state, DATE);
    air::equip(vfs, &mut state, DATE);
    let mut s = Scenario {
        state,
        boat,
        other,
        events: Vec::new(),
    };
    s.order(boat, Command::Speed(10.0 * KNOT));
    s
}

#[test]
#[ignore]
fn real_combat_slow_patrol_aircraft_attacks_surfaced_boat() {
    let Some((label, vfs)) = data_sets().into_iter().next() else {
        return;
    };
    let catalog = UnitCatalog::build(&vfs);
    // The data's patrol aircraft with depth charges and radar, longest range first.
    let mut planes = aircraft(&vfs, &catalog);
    planes.retain(|(_, p)| {
        p.asw_loadout()
            .is_some_and(|l| l.stores.iter().any(|s| s.to_lowercase().contains("depth")))
    });
    planes.sort_by(|a, b| b.1.radius.total_cmp(&a.1.radius));
    let Some((name, _)) = planes.first().cloned() else {
        panic!("{label}: no aircraft with depth charges");
    };
    for (flak, plane_guns) in [(false, false), (false, true), (true, true)] {
        let (mut attacked, mut sunk, mut damaged, mut downed, mut hit) = (0, 0, 0, 0, 0);
        let (mut strafe_hits, mut charges) = (0, 0);
        let mut announce_lag = Vec::new();
        let mut first_attack = Vec::new();
        let runs = 20;
        let seeds: Vec<u64> = (0..runs).collect();
        let per_seed = opensh_testkit::par_map(&seeds, |&seed| {
            let mut s = scenario(
                &vfs,
                &catalog,
                seed,
                &name,
                Body {
                    position: DVec3::new(0.0, 300.0, -12_000.0),
                    heading: std::f64::consts::PI,
                    speed: 60.0,
                    ..Body::default()
                },
            );
            let boat = s.boat;
            if !plane_guns {
                let plane = s.other;
                s.state.guns.set_mounts(plane, Vec::new());
            }
            if flak {
                for command in [
                    GunCommand::Man {
                        station: GunStation::Flak,
                        manned: true,
                    },
                    GunCommand::Mode {
                        station: GunStation::Flak,
                        mode: FireMode::FireAtWill,
                    },
                ] {
                    s.order(boat, Command::Guns(command));
                }
            }
            let plane = s.other;
            let t = s.run_until(1200.0, |s| {
                s.count(|k| matches!(k, SimEventKind::StoreReleased { .. })) > 0
            });
            s.run_until(600.0, |_| false);
            let mut first = None;
            let mut lag = None;
            if let Some(t) = s.events.iter().find_map(|e| match e.kind {
                SimEventKind::AircraftAttacking { .. } => Some(e.tick.seconds()),
                _ => None,
            }) {
                first = Some(t.round());
                // The boat is told only once it could know: it holds the aircraft, or the
                // first store falls.
                let seen = s.events.iter().find_map(|e| match e.kind {
                    SimEventKind::ContactGained { observer, target }
                        if observer == boat && target == plane =>
                    {
                        Some(e.tick.seconds())
                    }
                    _ => None,
                });
                let dropped = s.events.iter().find_map(|e| match e.kind {
                    SimEventKind::StoreReleased { .. } => Some(e.tick.seconds()),
                    _ => None,
                });
                let known = seen
                    .into_iter()
                    .chain(dropped)
                    .fold(f64::INFINITY, f64::min);
                assert!(
                    t >= known - 1e-9,
                    "attack announced at {t} s, boat knew at {known} s"
                );
                lag = Some((seen.map(f64::round), t.round()));
            }
            let strafe =
                s.count(|k| matches!(k, SimEventKind::ShellHit { target, .. } if *target == boat));
            let charges = s.count(|k| matches!(k, SimEventKind::DepthChargeDetonated { .. }));
            let sunk = !s.state.units[boat.index()].alive;
            let damaged = s.state.damage.integrity(boat) < 0.99;
            let hit = s.count(
                |k| matches!(k, SimEventKind::AircraftDamaged { unit, .. } if *unit == plane),
            ) > 0;
            let downed = s.count(
                |k| matches!(k, SimEventKind::AircraftDestroyed { unit, .. } if *unit == plane),
            ) > 0;
            (
                t.is_some(),
                first,
                lag,
                strafe,
                charges,
                sunk,
                damaged,
                hit,
                downed,
            )
        });
        for (att, first, lag, strafe, ch, snk, dmg, h, dn) in per_seed {
            attacked += usize::from(att);
            first_attack.extend(first);
            announce_lag.extend(lag);
            strafe_hits += strafe;
            charges += ch;
            sunk += usize::from(snk);
            damaged += usize::from(dmg);
            hit += usize::from(h);
            downed += usize::from(dn);
        }
        println!(
            "{label} {name} vs surfaced VIIC (flak {flak}, aircraft guns {plane_guns}), {runs} runs: {attacked} attacked \
             (first attack at {first_attack:?} s; boat's sighting vs announcement {announce_lag:?}), boat damaged {damaged}, sunk {sunk}; \
             aircraft hit {hit}, shot down {downed}; {charges} charges, {strafe_hits} gun hits on the boat"
        );
        assert!(attacked > runs as usize / 2);
    }
}

#[test]
#[ignore]
fn real_combat_deck_gun_vs_lone_merchant() {
    let Some((label, vfs)) = data_sets().into_iter().next() else {
        return;
    };
    let catalog = UnitCatalog::build(&vfs);
    for range in [1500.0, 3000.0] {
        let mut times = Vec::new();
        let mut rounds = Vec::new();
        let mut hits = Vec::new();
        for seed in 0..5 {
            let mut s = scenario(
                &vfs,
                &catalog,
                seed,
                SLICE_MERCHANT_CLASS,
                Body {
                    position: DVec3::new(0.0, 0.0, -range),
                    heading: 90f64.to_radians(),
                    ..Body::default()
                },
            );
            let (boat, ship) = (s.boat, s.other);
            s.order(boat, Command::Speed(0.0));
            // The merchant's own guns (if any) are taken off: a lone unarmed merchant.
            s.state.guns.set_mounts(ship, Vec::new());
            for command in [
                GunCommand::Man {
                    station: GunStation::Deck,
                    manned: true,
                },
                GunCommand::Target {
                    station: GunStation::Deck,
                    target: Some(ship),
                },
                GunCommand::Mode {
                    station: GunStation::Deck,
                    mode: FireMode::FireAtWill,
                },
            ] {
                s.order(boat, Command::Guns(command));
            }
            let t = s.run_until(3.0 * 3600.0, |s| !s.state.units[ship.index()].alive);
            times.push(t.map(|t| (t / 60.0).round()));
            rounds.push(
                s.count(|k| matches!(k, SimEventKind::GunFired { unit, .. } if *unit == boat)),
            );
            hits.push(
                s.count(|k| matches!(k, SimEventKind::ShellHit { target, .. } if *target == ship)),
            );
        }
        let left: Vec<u32> = guns::station_views(
            &{
                let s = scenario(&vfs, &catalog, 0, SLICE_MERCHANT_CLASS, Body::default());
                s.state
            },
            UnitId(0),
        )
        .iter()
        .flat_map(|v| v.rounds.iter().map(|(_, n)| *n))
        .collect();
        println!(
            "{label} deck gun vs {SLICE_MERCHANT_CLASS} at {range:.0} m: sunk after {times:?} min, \
             rounds {rounds:?}, hits {hits:?} (ready ammunition {left:?})"
        );
        // The unarmed merchant goes down to the deck gun within three hours at both ranges,
        // every seed (stock: 11-12 min at 1500 m; at 3000 m the gun's 200 ready rounds run
        // out with 124-144 hits and she sinks of her flooding 66-121 min in).
        assert!(
            times.iter().all(Option::is_some),
            "{label} {range} m: not sunk in every run: {times:?}"
        );
        assert!(
            hits.iter().all(|&h| h > 0),
            "{label} {range} m: hits {hits:?}"
        );
    }
}

/// The slice boat: manning the deck gun from the gun page works (or the gun is already
/// manned), and the gun only fires with men at it.
#[test]
#[ignore]
fn real_combat_slice_man_the_deck_gun() {
    use opensh_sim::crew::Compartment;
    for (label, vfs) in data_sets() {
        let Ok(mut s) = opensh_sim::mission::slice_scenario(&vfs, 1) else {
            continue;
        };
        let state = &mut s.state;
        let boat = state.player().unwrap();
        let at_gun = |state: &opensh_sim::SimState| {
            state
                .crew
                .get(boat)
                .map_or(0, |c| c.members_in(Compartment::DeckGun).len())
        };
        let before = at_gun(state);
        let mut events = Vec::new();
        opensh_sim::step(
            state,
            &[Order {
                unit: boat,
                command: Command::Guns(GunCommand::Man {
                    station: GunStation::Deck,
                    manned: true,
                }),
            }],
            &mut events,
        );
        let refusal = state.crew.get(boat).and_then(|c| c.last_refusal());
        let after = at_gun(state);
        let view = guns::station_views(state, boat);
        println!(
            "{label}: deck gun men before {before}, after Man {after}, refusal {refusal:?}, stations {view:?}"
        );
        assert!(after > 0, "{label}: the deck gun is manned");
        assert!(
            refusal.is_none(),
            "{label}: manning is not refused: {refusal:?}"
        );
    }
}

/// The aircraft's own torpedoes: the `T` pylons of their loadouts (GWX's torpedo bombers;
/// stock and OAE carry none). A link that is a gun mount (GWX's `AiR_torp_rack` and
/// `_FIDO`, whose library file beside the `.sim` holds their `wpn_Cannon`) is a gun; any
/// other (`AirTorpedo`) is a bomb-type store with the torpedo's record, the release dropping
/// only bomb-type stores (twoteam/behaviour_spec_two_team.md 11.5 (A?, as read)). Then each
/// torpedo bomber of the data against a stopped merchant: no torpedo runs; the stores are
/// let go as bombs and the racks are mounted as guns.
#[test]
#[ignore]
fn real_combat_aircraft_torpedoes() {
    opensh_testkit::par_sets(|label, vfs| {
        let vfs: &Vfs = vfs;
        let catalog = UnitCatalog::build(vfs);
        let planes = aircraft(vfs, &catalog);
        let guns = GunLibrary::load(vfs);
        let lib = AirLibrary::load(vfs, &guns);
        let bombers: Vec<_> = planes
            .iter()
            .filter(|(_, p)| p.loadouts.iter().any(|l| !l.torpedoes.is_empty()))
            .collect();
        println!(
            "{label}: {} aircraft torpedoes {:?}; {} torpedo bombers {:?}",
            lib.torpedoes.len(),
            lib.torpedoes.keys().collect::<Vec<_>>(),
            bombers.len(),
            bombers.iter().map(|(n, _)| n).collect::<Vec<_>>()
        );
        if label != "gwx" {
            assert!(bombers.is_empty(), "{label}: no torpedo pylons in this set");
            return;
        }
        assert!(bombers.len() >= 4, "{label}: the torpedo bombers");
        let (mut racks, mut stores) = (0, 0);
        for (name, p) in &bombers {
            for l in p.loadouts.iter().filter(|l| !l.torpedoes.is_empty()) {
                for t in &l.torpedoes {
                    if guns.is_gun(t) {
                        racks += 1;
                        continue;
                    }
                    stores += 1;
                    let store = lib.torpedo_store(t, &l.name);
                    assert!(
                        store.contact_fuse && store.torpedo.is_none(),
                        "{label} {name}: {t} a bomb-type store"
                    );
                    assert!(store.damage.is_some_and(|d| d.max_effect > 0.0));
                }
            }
        }
        println!("  {label}: {racks} torpedo links are gun mounts, {stores} bomb-type stores");
        assert!(racks > 0 && stores > 0, "{label}: both kinds");
        let cases: Vec<(&String, &AircraftParams, u64)> = bombers
            .iter()
            .flat_map(|(name, p)| (0..3).map(move |seed| (name, p, seed)))
            .collect();
        let per_case = opensh_testkit::par_map(&cases, |&(name, p, seed)| {
            // The mission's loadout: the class's torpedo loadout.
            let torpedo_loadout = p
                .loadouts
                .iter()
                .find(|l| !l.torpedoes.is_empty())
                .map(|l| l.name.clone())
                .filter(|n| !n.is_empty());
            let mut state = SimState::new(seed);
            let m = state.add_class(catalog.load(vfs, SLICE_MERCHANT_CLASS).unwrap());
            let ship = state.spawn(
                "ship",
                UnitKind::Ship,
                Side::Axis,
                m,
                false,
                Body::default(),
            );
            let c = state.add_class(catalog.load(vfs, name).unwrap());
            let plane = state.spawn(
                "plane",
                UnitKind::Aircraft,
                Side::Allies,
                c,
                false,
                Body {
                    position: DVec3::new(6000.0, 300.0, 0.0),
                    heading: 270f64.to_radians(),
                    speed: 60.0,
                    ..Body::default()
                },
            );
            state.units[plane.index()].loadout = torpedo_loadout;
            guns::equip(vfs, &mut state, 19430601);
            air::equip(vfs, &mut state, 19430601);
            assert!(
                state.air.stores(plane).iter().all(|s| s.torpedo.is_none()),
                "{label} {name}: no running torpedo fitted"
            );
            let mut s = Scenario {
                state,
                boat: ship,
                other: plane,
                events: Vec::new(),
            };
            s.run_until(600.0, |_| false);
            let released = s.count(|k| matches!(k, SimEventKind::StoreReleased { .. })) > 0;
            let struck = s
                .count(|k| matches!(k, SimEventKind::StoreHit { target, .. } if *target == ship))
                > 0;
            let fired =
                s.count(|k| matches!(k, SimEventKind::GunFired { unit, .. } if *unit == plane)) > 0;
            let runs = s.count(|k| {
                matches!(
                    k,
                    SimEventKind::AirTorpedoDropped { .. }
                        | SimEventKind::HomingTorpedoDropped { .. }
                )
            });
            (released, struck, fired, runs)
        });
        let (mut attacks, mut released, mut struck, mut fired, mut runs) = (0, 0, 0, 0, 0);
        for (r, st, f, n) in per_case {
            attacks += 1;
            released += usize::from(r);
            struck += usize::from(st);
            fired += usize::from(f);
            runs += n;
        }
        println!(
            "  {label}: {attacks} attacks on a stopped merchant: {released} let stores go, \
             {struck} struck her with one, {fired} fired a gun mount; {runs} torpedo runs"
        );
        assert_eq!(runs, 0, "{label}: no aircraft torpedo runs");
        assert!(released > 0, "{label}: the bomb-type torpedoes are let go");
    });
}

/// GWX's dated torpedo rack: a torpedo bomber's `T` pylons change rack on the date in its
/// equipment file, the fit date choosing (`documentation/simulation/aircraft.md`).
#[test]
#[ignore]
fn real_combat_aircraft_torpedo_racks_follow_the_fit_date() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let mut dated = 0;
        for e in catalog
            .entries()
            .iter()
            .filter(|e| e.kind == UnitKind::Aircraft)
        {
            let Ok(c) = catalog.load(&vfs, &e.class_name) else {
                continue;
            };
            let Some(eqp) = c
                .model
                .strip_suffix(".dat")
                .and_then(|s| vfs.read(&format!("{s}.eqp")).ok())
            else {
                continue;
            };
            let ClassParams::Aircraft(p) = &c.params else {
                continue;
            };
            for l in &p.loadouts {
                let early = air::data::torpedo_links(&eqp, &l.name, Some(19400101));
                let late = air::data::torpedo_links(&eqp, &l.name, Some(19450101));
                if early != late {
                    dated += 1;
                    println!("  {label} {}: {early:?} -> {late:?}", e.class_name);
                    assert_eq!(early.len(), late.len());
                }
            }
        }
        println!("{label}: {dated} loadouts with dated torpedo racks");
        if label == "gwx" {
            assert!(dated > 0, "{label}: a dated rack");
        } else {
            assert_eq!(dated, 0);
        }
    }
}

/// OAE's underwing (`T`) pylons: dated bombs are carried as stores on the fit date, and
/// the rocket rails that replace them fire as guns, never dropped (`simulation/aircraft.md`,
/// "Underwing stores").
#[test]
#[ignore]
fn real_combat_aircraft_underwing_stores_follow_the_fit_date() {
    for (label, vfs) in data_sets() {
        let catalog = UnitCatalog::build(&vfs);
        let guns = opensh_sim::guns::data::GunLibrary::shared(&vfs);
        let lib = air::AirLibrary::shared(&vfs, &guns);
        let (mut dated, mut rocket_classes) = (0, 0);
        for e in catalog
            .entries()
            .iter()
            .filter(|e| e.kind == UnitKind::Aircraft)
        {
            let Ok(c) = catalog.load(&vfs, &e.class_name) else {
                continue;
            };
            let Some(eqp) = c
                .model
                .strip_suffix(".dat")
                .and_then(|s| vfs.read(&format!("{s}.eqp")).ok())
            else {
                continue;
            };
            let ClassParams::Aircraft(p) = &c.params else {
                continue;
            };
            let stores = |name: &str, date: u32| -> Vec<String> {
                air::data::store_links(&eqp, name, Some(date))
                    .into_iter()
                    .filter(|l| air::data::is_store_link(l, &lib, |g| guns.is_gun(g)))
                    .collect()
            };
            for l in &p.loadouts {
                let (early, late) = (stores(&l.name, 19410101), stores(&l.name, 19440101));
                assert!(
                    early.iter().chain(&late).all(|s| !guns.is_gun(s)),
                    "{label} {}: a gun carried as a store",
                    e.class_name
                );
                if early != late {
                    dated += 1;
                    println!(
                        "  {label} {} {}: {early:?} -> {late:?}",
                        e.class_name, l.name
                    );
                }
            }
            let rockets = guns
                .unit_guns(&vfs, &c.model, 19440101, None)
                .iter()
                .any(|g| g.name.to_ascii_lowercase().contains("rocket"));
            rocket_classes += usize::from(rockets);
        }
        println!(
            "{label}: {dated} loadouts with dated stores, {rocket_classes} classes with rockets in 1944"
        );
        if label == "oae" {
            assert!(
                dated > 0 && rocket_classes > 0,
                "{label}: OAE dates its underwing stores"
            );
        }
    }
}
