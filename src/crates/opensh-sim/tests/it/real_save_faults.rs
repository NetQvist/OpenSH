//! Patrol saves over real data, one test per load fault OpenSH guards against
//! (`documentation/game/fixes-saves-multiplayer.md`, "Saves and robustness"; `documentation/saves.md`). Each
//! test brings a scenario to the moment the fault would strike, saves it to text, restores it
//! into the same scenario rebuilt, and holds two things: the restored state equals the one
//! that goes on and its save is the same text; after both run on, they are still one state
//! (every table and the whole save text), and the behaviour the test names is the
//! uninterrupted run's. Ignored by default; run from `src/` with
//! `cargo test -p opensh-sim --profile realtest --test it -- --ignored real_save_faults`
//! (`OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`; a set without data is skipped).

use std::sync::atomic::{AtomicBool, Ordering};

use glam::DVec3;
use opensh_save::SaveDoc;
use opensh_sim::air::{self, AircraftParams};
use opensh_sim::command::{Command, EngineOrder, Order};
use opensh_sim::data::UnitCatalog;
use opensh_sim::guns::{self, GunCommand, GunStation};
use opensh_sim::mission::{self, SLICE_PLAYER_CLASS, mis};
use opensh_sim::physics::KNOT;
use opensh_sim::save::{self, RestoreData};
use opensh_sim::sensors::periscope::Scope;
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Side, SimEvent, SimEventKind, SimState, Snapshot, TdcCommand, UnitId, UnitKind, step,
};
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

const TPS: u64 = opensh_sim::TICKS_PER_SECOND as u64;

/// The player's orders by second in the escort scenario (as `real_save`): ahead standard, a
/// turn, periscope depth with the attack periscope up, a torpedo at the merchant, flank
/// speed, a crash dive. The escort hears the boat and hunts her.
fn escort_orders(second: u64, boat: UnitId) -> Vec<Order> {
    let c = match second {
        1 => vec![Command::Telegraph(EngineOrder::Standard)],
        20 => vec![Command::Course(1.0)],
        40 => vec![Command::Depth(12.0)],
        90 => vec![Command::Periscope {
            scope: Scope::Attack,
            extension: 1.0,
        }],
        120 => vec![Command::Fire {
            tube: 0,
            course: 0.8,
            depth: 3.0,
            speed_setting: 0,
        }],
        150 => vec![Command::Telegraph(EngineOrder::Flank)],
        200 => vec![Command::CrashDive],
        _ => Vec::new(),
    };
    c.into_iter()
        .map(|command| Order {
            unit: boat,
            command,
        })
        .collect()
}

/// The orders of a run: scripted by second (`escort_orders`) or none.
#[derive(Clone, Copy)]
enum Script {
    None,
    Escort,
}

impl Script {
    fn orders(self, state: &SimState) -> Vec<Order> {
        match (self, state.player()) {
            (Script::Escort, Some(boat)) if state.tick.0.is_multiple_of(TPS) => {
                escort_orders(state.tick.0 / TPS, boat)
            }
            _ => Vec::new(),
        }
    }
}

/// One tick with the script's orders and `extra`; the tick's events.
fn tick(state: &mut SimState, script: Script, extra: &[Order]) -> Vec<SimEvent> {
    let mut orders = script.orders(state);
    orders.extend_from_slice(extra);
    let mut events = Vec::new();
    step(state, &orders, &mut events);
    events
}

/// Runs `seconds` with the script; every event.
fn run(state: &mut SimState, script: Script, seconds: u64) -> Vec<SimEvent> {
    let end = state.tick.0 + seconds * TPS;
    let mut all = Vec::new();
    while state.tick.0 < end {
        all.extend(tick(state, script, &[]));
    }
    all
}

/// The whole state as save text.
fn save_text(state: &SimState) -> String {
    let mut doc = SaveDoc::new();
    save::save(state, &mut doc);
    doc.to_text()
}

/// Saves `a` to text and restores it into `rebuild()`: the restored state equals `a` (past
/// the load's own resets, `documentation/saves.md`) table by table, and a save of it is the
/// same text as a save of `a`. Returns the loaded state.
fn reload(
    label: &str,
    a: &mut SimState,
    rebuild: impl FnOnce() -> SimState,
    data: &RestoreData,
) -> SimState {
    let text = save_text(a);
    let mut b = rebuild();
    let doc = SaveDoc::parse(&text).unwrap();
    save::restore(&mut b, &doc, Some(data)).unwrap_or_else(|e| panic!("{label}: {e}"));
    a.apply_load_resets();
    let diff = save::differences(a, &b);
    assert!(
        diff.is_empty(),
        "{label}: restored state differs:\n{}",
        diff.join("\n")
    );
    assert!(
        save_text(&b) == save_text(a),
        "{label}: a save of the loaded state is not the same text"
    );
    b
}

/// The run that went on and the loaded one are one state: every table, the snapshot and the
/// whole save text.
fn assert_same(label: &str, a: &SimState, b: &SimState) {
    let diff = save::differences(a, b);
    assert!(
        diff.is_empty(),
        "{label}: the runs part after the load:\n{}",
        diff.join("\n")
    );
    assert_eq!(
        format!("{:?}", Snapshot::capture(a)),
        format!("{:?}", Snapshot::capture(b)),
        "{label}: snapshots differ"
    );
    assert!(
        save_text(a) == save_text(b),
        "{label}: the save texts differ after the runs"
    );
}

/// Runs `a` (uninterrupted) and `b` (loaded) `seconds` side by side with the script; after
/// every tick `each` sees both and their events. Ends with [`assert_same`].
fn side_by_side(
    label: &str,
    a: &mut SimState,
    b: &mut SimState,
    script: Script,
    seconds: u64,
    mut each: impl FnMut(&SimState, &SimState, &[SimEvent], &[SimEvent]),
) {
    let end = a.tick.0 + seconds * TPS;
    while a.tick.0 < end {
        let ea = tick(a, script, &[]);
        let eb = tick(b, script, &[]);
        each(a, b, &ea, &eb);
    }
    assert_same(label, a, b);
}

fn single_missions(vfs: &Vfs) -> Vec<String> {
    let mut v: Vec<String> = vfs
        .files_in("data/SingleMissions")
        .into_iter()
        .filter(|e| e.extension() == "mis")
        .map(|e| e.path.clone())
        .collect();
    v.sort();
    v
}

/// What a ship is ordered to do: the helm as ordered (course, speed, telegraph), her
/// helmsman's place on its route, her convoy's station and the route ahead, her escort
/// state, whether she is alerted, and what her guns are laid on.
fn ship_orders(state: &SimState, id: UnitId) -> String {
    let helm = state.physics.helm(id);
    let route = state
        .ai
        .helmsman(id)
        .map(|h| (h.next, h.finished, h.reached, h.target()));
    let convoy = state.convoy.convoy_of(id).map(|c| {
        (
            state.convoy.member_state(id),
            state.convoy.route_ahead(c).len(),
            state.convoy.view(c).map(|v| (v.zigzag, v.reaction)),
        )
    });
    let escort = state.asw.escort(id);
    let guns: Vec<_> = state
        .guns
        .mounts(id)
        .iter()
        .map(|m| (m.target(), m.site()))
        .collect();
    format!(
        "{helm:?} {route:?} {convoy:?} {escort:?} {:?} {guns:?}",
        state.ai.alerted_since(id)
    )
}

/// Every live AI ship.
fn ai_ships(state: &SimState) -> Vec<UnitId> {
    state
        .ids()
        .filter(|&id| {
            let u = &state.units[id.index()];
            u.alive && !u.removed && !u.player && u.kind == UnitKind::Ship
        })
        .collect()
}

/// The busiest single mission with a player (a convoy in every set), its groups joined at
/// once, saved at 360 s: every ship keeps her orders. After a load she still steers her
/// route (waypoints, zig-zag, convoy station), keeps her lookouts' contacts, her alert, her
/// guns' targets and any hunt; 120 s on, every ship's helm order and route index equal the
/// uninterrupted run's, second by second.
#[test]
#[ignore]
fn real_save_faults_ships_near_the_start_keep_their_orders_after_a_load() {
    par_sets(|set, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let Some((path, file)) = single_missions(vfs)
            .into_iter()
            .filter_map(|p| {
                let f = mis::parse(&vfs.read(&p).ok()?).ok()?;
                let player = f.all_units().any(|u| u.commander);
                player.then_some((p, f))
            })
            .max_by_key(|(_, f)| f.all_units().count())
        else {
            eprintln!("{set}: no single mission with a player");
            return;
        };
        let date = u32::try_from(file.header.date_code()).unwrap_or(0);
        let build = || {
            mission::load_mission_with(vfs, &catalog, &path, 7)
                .unwrap()
                .state
        };
        let mut a = build();
        for g in &file.groups {
            mission::spawn_group(&mut a, vfs, &catalog, g, date);
        }
        run(&mut a, Script::None, 360);
        let ships = ai_ships(&a);
        let steered = ships
            .iter()
            .filter(|&&id| a.ai.helmsman(id).is_some() || a.convoy.convoy_of(id).is_some())
            .count();
        eprintln!(
            "{set} {path}: {} AI ships at the save, {steered} on a route or in a convoy",
            ships.len()
        );
        assert!(steered > 0, "{set}: no ship has orders to keep");
        let data = RestoreData {
            vfs,
            catalog: &catalog,
            date,
        };
        let label = format!("{set} {path}");
        let mut b = reload(&label, &mut a, build, &data);
        for &id in &ships {
            assert_eq!(
                ship_orders(&a, id),
                ship_orders(&b, id),
                "{label}: at the load"
            );
        }
        let mut second = 0;
        side_by_side(&label, &mut a, &mut b, Script::None, 120, |a, b, _, _| {
            if a.tick.0.is_multiple_of(TPS) {
                second += 1;
                for &id in &ships {
                    assert_eq!(
                        ship_orders(a, id),
                        ship_orders(b, id),
                        "{label}: {second} s after the load"
                    );
                }
            }
        });
    });
}

/// The escort scenario saved at 360 s with the boat deep and the escort hunting her: every
/// pending order survives the load (the escort's hunt and attack run with its datum and
/// partner, the helmsmen's go-to and zig-zag routes, the merchant's alert and flight, the
/// AI's helm overrides), second by second for 180 s, and both runs end as one state.
#[test]
#[ignore]
fn real_save_faults_pending_ai_orders_survive_a_load() {
    let hunted = AtomicBool::new(false);
    par_sets(|set, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let build = || {
            opensh_sim::asw::slice_escort_scenario(vfs, 11)
                .unwrap()
                .state
        };
        let mut a = build();
        run(&mut a, Script::Escort, 360);
        let units = ai_ships(&a);
        let hunting = units.iter().any(|&id| {
            a.asw
                .escort(id)
                .is_some_and(|e| e.mode != opensh_sim::asw::EscortMode::Patrol)
        });
        eprintln!("{set}: escort hunting at the save: {hunting}");
        if hunting {
            hunted.store(true, Ordering::Relaxed);
        }
        let data = RestoreData {
            vfs,
            catalog: &catalog,
            date: 19410601,
        };
        let label = format!("{set} escort");
        let mut b = reload(&label, &mut a, build, &data);
        side_by_side(&label, &mut a, &mut b, Script::Escort, 180, |a, b, _, _| {
            if a.tick.0.is_multiple_of(TPS) {
                for &id in &units {
                    assert_eq!(ship_orders(a, id), ship_orders(b, id), "{label}");
                }
            }
        });
    });
    if opensh_testkit::first_set().is_some() {
        assert!(
            hunted.load(Ordering::Relaxed),
            "no set's escort was hunting at the save"
        );
    }
}

/// The data's aircraft classes.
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

/// The date of the air scenario: mid-1942.
const AIR_DATE: u32 = 19420701;

/// The boat's order on the air scenario's first tick: hold 10 kn.
const AIR_SPEED: [Order; 1] = [Order {
    unit: UnitId(0),
    command: Command::Speed(10.0 * KNOT),
}];

/// A surfaced data Type VIIC (the player, crew-less, fitted for [`AIR_DATE`]) at the origin
/// heading east at 10 kn, and an aircraft of `class` (Allies) 12 km south flying north; at
/// tick 0 (a load rebuilds the scenario before it runs), the boat's 10 kn order is the
/// caller's first tick ([`AIR_SPEED`]).
fn air_scenario(vfs: &Vfs, catalog: &UnitCatalog, seed: u64, class: &str) -> SimState {
    let mut state = SimState::new(seed);
    let b = state.add_class(catalog.load(vfs, SLICE_PLAYER_CLASS).expect("VIIC"));
    let o = state.add_class(catalog.load(vfs, class).expect("class"));
    state.spawn(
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
    state.spawn(
        "plane",
        UnitKind::Aircraft,
        Side::Allies,
        o,
        false,
        Body {
            position: DVec3::new(0.0, 300.0, -12_000.0),
            heading: std::f64::consts::PI,
            speed: 60.0,
            ..Body::default()
        },
    );
    guns::equip(vfs, &mut state, AIR_DATE);
    air::equip(vfs, &mut state, AIR_DATE);
    state
}

/// An aircraft saved with its stick half released: the stores left are counted once. The
/// data's patrol aircraft with the most depth charges attacks the surfaced boat; the game is
/// saved on the tick its first store falls. After the load it has the stores the
/// uninterrupted run has, second by second; the stores it lets go after the load and those
/// left at the end add up to what it held at the save; both runs end as one state.
#[test]
#[ignore]
fn real_save_faults_a_bomber_mid_stick_counts_its_bombs_once() {
    par_sets(|set, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let mut planes = aircraft(vfs, &catalog);
        planes.retain(|(_, p)| {
            p.asw_loadout()
                .is_some_and(|l| l.stores.iter().any(|s| s.to_lowercase().contains("depth")))
        });
        planes.sort_by(|a, b| {
            let n = |p: &AircraftParams| p.asw_loadout().map_or(0, |l| l.stores.len());
            n(&b.1).cmp(&n(&a.1)).then(a.0.cmp(&b.0))
        });
        let Some((class, _)) = planes.first().cloned() else {
            panic!("{set}: no aircraft with depth charges");
        };
        let plane = UnitId(1);
        // The first seed whose aircraft releases within 20 minutes.
        let found = (0..20u64).find_map(|seed| {
            let mut a = air_scenario(vfs, &catalog, seed, &class);
            let held = a.air.view(plane)?.stores;
            for i in 0..1200 * TPS {
                let ev = tick(&mut a, Script::None, if i == 0 { &AIR_SPEED } else { &[] });
                if ev.iter().any(|e| {
                    matches!(e.kind, SimEventKind::StoreReleased { aircraft, .. } if aircraft == plane)
                }) {
                    return Some((seed, a, held));
                }
            }
            None
        });
        let Some((seed, mut a, held)) = found else {
            panic!("{set}: {class} never released a store");
        };
        let at_save = a.air.view(plane).expect("the aircraft").stores;
        eprintln!("{set}: {class} (seed {seed}) held {held} stores, {at_save} left at the save");
        assert!(at_save < held, "{set}: the save is after the first release");
        let data = RestoreData {
            vfs,
            catalog: &catalog,
            date: AIR_DATE,
        };
        let label = format!("{set} {class}");
        let mut b = reload(
            &label,
            &mut a,
            || air_scenario(vfs, &catalog, seed, &class),
            &data,
        );
        let released = |ev: &[SimEvent]| {
            ev.iter()
                .filter(|e| {
                    matches!(e.kind, SimEventKind::StoreReleased { aircraft, .. } if aircraft == plane)
                })
                .count()
        };
        let (mut after_a, mut after_b) = (0, 0);
        side_by_side(&label, &mut a, &mut b, Script::None, 300, |a, b, ea, eb| {
            after_a += released(ea);
            after_b += released(eb);
            let stores = |s: &SimState| s.air.view(plane).map(|v| v.stores);
            assert_eq!(stores(a), stores(b), "{label}: stores left");
        });
        assert_eq!(after_a, after_b, "{label}: stores released after the load");
        let left = b.air.view(plane).map_or(0, |v| v.stores);
        // A store released while the aircraft is shot down still counts as released.
        assert_eq!(
            after_b + left,
            at_save,
            "{label}: the stores at the save are counted once"
        );
        eprintln!("{label}: {after_b} released after the load, {left} left");
    });
}

/// Tops `id`'s flooding up to `share` of her reserve buoyancy, spread evenly over every
/// compartment (water in all of them puts her out of the fight).
fn flood(state: &mut SimState, id: UnitId, share: f64) {
    let n = state.damage.compartments(id).len().max(1);
    let volume = (share - state.damage.flooding(id)).max(0.0) * state.damage.reserve_buoyancy(id);
    for k in 0..n {
        state.damage.add_water(id, k, volume / n as f64);
    }
}

/// A ship out of the fight keeps that state over a load. Whether a ship is out of the fight
/// is read from her hull every tick (her attitude, the water in her), never booked apart, so
/// a ship flooded out of the fight and saved stays out after the load exactly as in the
/// uninterrupted run: her drop-out, helm, escort state and hull, second by second for 120 s,
/// and both runs end as one state.
#[test]
#[ignore]
fn real_save_faults_a_ship_out_of_the_fight_keeps_her_state_after_a_load() {
    let out = AtomicBool::new(false);
    par_sets(|set, vfs| {
        let catalog = UnitCatalog::build(vfs);
        // The corvette: the scenario's last ship (it is added after the slice's units).
        let escort_of = |s: &SimState| ai_ships(s).last().copied();
        let build = || {
            opensh_sim::asw::slice_escort_scenario(vfs, 5)
                .unwrap()
                .state
        };
        let mut a = build();
        run(&mut a, Script::Escort, 60);
        let Some(ship) = escort_of(&a) else {
            eprintln!("{set}: no escort");
            return;
        };
        flood(&mut a, ship, 0.3);
        run(&mut a, Script::Escort, 30);
        let dropped = opensh_sim::asw::dropped_out(&a, ship);
        eprintln!(
            "{set}: escort flooded {:.2} of her reserve, out of the fight: {dropped}",
            a.damage.flooding(ship)
        );
        if dropped {
            out.store(true, Ordering::Relaxed);
        }
        let data = RestoreData {
            vfs,
            catalog: &catalog,
            date: 19410601,
        };
        let label = format!("{set} flooded escort");
        let mut b = reload(&label, &mut a, build, &data);
        assert_eq!(
            opensh_sim::asw::dropped_out(&b, ship),
            dropped,
            "{label}: at the load"
        );
        side_by_side(&label, &mut a, &mut b, Script::Escort, 120, |a, b, _, _| {
            assert_eq!(
                opensh_sim::asw::dropped_out(a, ship),
                opensh_sim::asw::dropped_out(b, ship),
                "{label}"
            );
            if a.tick.0.is_multiple_of(TPS) {
                assert_eq!(ship_orders(a, ship), ship_orders(b, ship), "{label}");
            }
        });
    });
    if opensh_testkit::first_set().is_some() {
        assert!(
            out.load(Ordering::Relaxed),
            "no set's flooded escort was out of the fight"
        );
    }
}

/// A contact that lapsed before the save stays lapsed after the load: the TDC refuses to
/// lock it and the guns ordered at it never fire on it. The escort scenario runs on to the
/// first ship or boat the player's boat held and lost (the boat deep after her attack);
/// saved, loaded, the lock and the engage orders go to both runs: neither locks, neither
/// fires, and both runs end as one state.
#[test]
#[ignore]
fn real_save_faults_an_expired_contact_cannot_be_locked_or_engaged_after_a_load() {
    let tried = AtomicBool::new(false);
    par_sets(|set, vfs| {
        let catalog = UnitCatalog::build(vfs);
        let build = || {
            opensh_sim::asw::slice_escort_scenario(vfs, 3)
                .unwrap()
                .state
        };
        let mut a = build();
        let boat = a.player().expect("the player's boat");
        // To the first contact lost (and not held again) by 600 s.
        let mut lost = None;
        let end = 600 * TPS;
        while a.tick.0 < end {
            for e in tick(&mut a, Script::Escort, &[]) {
                if let SimEventKind::ContactLost { observer, target } = e.kind
                    && observer == boat
                    && matches!(
                        a.units[target.index()].kind,
                        UnitKind::Ship | UnitKind::Submarine
                    )
                {
                    lost = Some(target);
                }
            }
            if let Some(t) = lost {
                if a.sensors.holds(boat, t) {
                    lost = None;
                } else {
                    break;
                }
            }
        }
        let Some(contact) = lost else {
            eprintln!("{set}: the boat lost no contact by 600 s");
            return;
        };
        tried.store(true, Ordering::Relaxed);
        eprintln!(
            "{set}: contact {} lost at {:.0} s",
            a.units[contact.index()].name,
            a.tick.seconds()
        );
        let data = RestoreData {
            vfs,
            catalog: &catalog,
            date: 19410601,
        };
        let label = format!("{set} lapsed contact");
        let mut b = reload(&label, &mut a, build, &data);
        let orders: Vec<Order> = [
            Command::Tdc(TdcCommand::Lock(Some(contact))),
            Command::Guns(GunCommand::Target {
                station: GunStation::Deck,
                target: Some(contact),
            }),
        ]
        .into_iter()
        .map(|command| Order {
            unit: boat,
            command,
        })
        .collect();
        // Not held, not in plain sight: the lock is refused in both.
        let in_sight = opensh_sim::tdc::sight::in_plain_sight(&a, boat, contact);
        let ea = tick(&mut a, Script::Escort, &orders);
        let eb = tick(&mut b, Script::Escort, &orders);
        let locked = |s: &SimState| s.tdc.get(boat).and_then(|t| t.lock);
        assert_eq!(locked(&a), locked(&b), "{label}");
        if !in_sight {
            assert_eq!(locked(&b), None, "{label}: locked on a lapsed contact");
        }
        let fired_on = |ev: &[SimEvent]| {
            ev.iter().any(|e| {
                matches!(e.kind, SimEventKind::GunFired { unit, target, .. }
                    if unit == boat && target == Some(contact))
            })
        };
        assert!(!fired_on(&ea) && !fired_on(&eb), "{label}");
        let held = |s: &SimState| s.sensors.holds(boat, contact);
        side_by_side(
            &label,
            &mut a,
            &mut b,
            Script::Escort,
            60,
            |a, b, ea, eb| {
                assert_eq!(locked(a), locked(b), "{label}");
                if !held(b) {
                    assert!(!fired_on(eb), "{label}: fired on a contact nobody holds");
                }
                assert_eq!(fired_on(ea), fired_on(eb), "{label}");
            },
        );
    });
    if opensh_testkit::first_set().is_some() {
        assert!(
            tried.load(Ordering::Relaxed),
            "no set's boat lost a contact"
        );
    }
}
