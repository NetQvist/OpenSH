//! Systems wired together: crew efficiency and boat damage on propulsion, diving, steering,
//! reloads, lookouts, hydrophone and repairs; flooding weight; the snapshot additions for the
//! screens (per-tube solutions, guidance, salvo, realism, unit categories, torpedo
//! launcher) and the new events. Synthetic rules, rosters and classes (no original data).

use std::f64::consts::{FRAC_PI_2, PI};

use glam::DVec3;
use opensh_sim::crew::data::RosterEntry;
use opensh_sim::crew::{
    BoatLayout, Compartment, Crew, CrewCommand, CrewMember, CrewRules, CrewType, EfficiencyRow,
    FatigueRates, RankParams,
};
use opensh_sim::damage::BoatSystem;
use opensh_sim::physics::{HullDims, KNOT, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::weapons::{Guidance, GuidanceKind, SubmarineFit, TorpedoParams};
use opensh_sim::{
    Body, Command, EngineOrder, Order, Realism, ShipCategory, Side, SimEvent, SimEventKind,
    SimState, Snapshot, TdcCommand, UnitClass, UnitId, UnitKind, step,
};

/// One rank (effect 1, no fatigue or morale effects) and thresholds 0.5 (n + 1) / 0.7 (n + 1) /
/// 1.3 (n + 1) for the row of n men's places: a station's row is chosen by its places without
/// its leader seat, so a compartment with all its slots filled (n + 1 men) is Normal (factor 1).
fn rules() -> CrewRules {
    let rank = RankParams {
        qual_effect: 1.0,
        fatigue_max: 1.0,
        // No fatigue or morale effect: each keeps the full worth.
        coef_fatigue: 1.0,
        coef_morale: 1.0,
        morale_min: 0.5,
        morale_max: 0.5,
        ..RankParams::default()
    };
    CrewRules {
        ranks: vec![rank],
        efficiency: (1..=40)
            .map(|n| EfficiencyRow {
                crew: n,
                intervals: [
                    0.5 * (n + 1) as f64,
                    0.7 * (n + 1) as f64,
                    1.3 * (n + 1) as f64,
                ],
            })
            .collect(),
        fatigue: [FatigueRates {
            regular: [Some(0.0), Some(0.0)],
            specific: [Some(0.0), Some(0.0)],
            bad_weather: 0.0,
        }; 12],
        exposure: Default::default(),
    }
}

/// Slots: bridge 4, radio 2, command 3, diesel 4, electric 4, bow torpedo 4, quarters 30
/// and 10, stern torpedo 2, deck gun 3, flak 4, damage-control team 4.
const SLOTS: [u32; 12] = [4, 2, 3, 4, 4, 4, 30, 10, 2, 3, 4, 4];

/// Every working compartment full (Normal), guns empty, 10 men off watch.
fn crew() -> Crew {
    let r = rules();
    let mut roster = Vec::new();
    for c in Compartment::ALL {
        let n = match c {
            Compartment::DeckGun | Compartment::Flak | Compartment::SternQuarters => 0,
            Compartment::BowQuarters => 10,
            _ => SLOTS[c.id()],
        };
        for _ in 0..n {
            roster.push(RosterEntry {
                member: CrewMember::new("m", CrewType::Sailor, 0, &r.rank(0)),
                compartment: c.id() as i64,
            });
        }
    }
    let layout = BoatLayout {
        type_index: 1,
        label: "VII".into(),
        capacity: SLOTS,
        labels: Vec::new(),
    };
    Crew::new(r, layout, roster)
}

fn torpedo(name: &str, guidance: Guidance) -> UnitClass {
    UnitClass {
        name: name.into(),
        model: String::new(),
        params: ClassParams::Torpedo(TorpedoParams {
            speeds: vec![(30.0 * KNOT, 12_500.0), (44.0 * KNOT, 5000.0)],
            guidance,
            ..TorpedoParams::default()
        }),
    }
}

/// Four bow tubes (straight, straight, FaT, acoustic) and one stern tube; 600 s reloads.
fn fit() -> SubmarineFit {
    SubmarineFit {
        unit: "boat".into(),
        class_name: "TestBoat".into(),
        fore_tubes: 4,
        aft_tubes: 1,
        kinds: vec![
            torpedo("G7a", Guidance::Straight),
            torpedo(
                "FaT",
                Guidance::Pattern {
                    legs: vec![800.0, 1600.0],
                },
            ),
            torpedo(
                "Acoustic",
                Guidance::Acoustic {
                    straight_run: 400.0,
                },
            ),
        ],
        tubes: vec![Some(0), Some(0), Some(1), Some(2), Some(0)],
        fore_reserve: vec![0; 4],
        aft_reserve: vec![0],
        fore_external: vec![],
        aft_external: vec![],
        fore_reload_seconds: 400.0,
        aft_reload_seconds: 400.0,
        transfer_seconds: 396.0,
        eject_seconds: opensh_sim::weapons::EJECT_SECONDS,
        salvos: Vec::new(),
        slots: Default::default(),
    }
}

fn boat_class() -> UnitClass {
    let mut sub = SubmarineParams::default();
    sub.ship.hull = HullDims {
        length: 67.0,
        beam: 6.2,
        draught: 4.7,
    };
    sub.ship.mass = 770.0e3;
    sub.submerged_mass = 870.0e3;
    sub.ship.propulsion.max_speed = 17.0 * KNOT;
    sub.electric.max_speed = 7.6 * KNOT;
    sub.depths.max = 220.0;
    sub.depths.crash = 70.0;
    // The planes push at their model nodes' places (none: at the centre of gravity, no
    // moment): the stock VIIC's.
    sub.plane_places = [Some([24.5, -2.52]), Some([-28.9, -2.23])];
    // Historical Type VIIC: 80 nm at 4 kt submerged.
    sub.range_submerged.range = 80.0 * 1852.0;
    sub.range_submerged.speed = 4.0 * KNOT;
    UnitClass {
        name: "TestBoat".into(),
        model: "boat.dat".into(),
        params: ClassParams::Submarine(sub),
    }
}

fn merchant_class() -> UnitClass {
    UnitClass {
        name: "merchant".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 78.3,
                beam: 10.6,
                draught: 6.8,
            },
            mass: 2.325e6,
            unit_type: 102,
            ..ShipParams::default()
        }),
    }
}

struct World {
    state: SimState,
    boat: UnitId,
    ship: UnitId,
    events: Vec<SimEvent>,
}

impl World {
    /// The player's boat at the origin heading north at `depth` (keel = depth + surface
    /// keel), with or without the crew; a stopped merchant `range` m north, broadside.
    fn new(with_crew: bool, depth: f64, range: f64) -> Self {
        let mut state = SimState::new(11);
        let b = state.add_class(boat_class());
        state.weapons.register_fit("TestBoat", fit());
        let m = state.add_class(merchant_class());
        let boat = state.spawn(
            "boat",
            UnitKind::Submarine,
            Side::Axis,
            b,
            true,
            Body {
                position: DVec3::new(0.0, -depth, 0.0),
                ..Body::default()
            },
        );
        state.weapons.open_doors_at_once(boat);
        let ship = state.spawn(
            "merchant",
            UnitKind::Ship,
            Side::Allies,
            m,
            false,
            Body {
                position: DVec3::new(0.0, 0.0, -range),
                heading: FRAC_PI_2,
                ..Body::default()
            },
        );
        if with_crew {
            state.crew.assign(boat, crew());
        }
        Self {
            state,
            boat,
            ship,
            events: Vec::new(),
        }
    }

    fn order(&mut self, command: Command) {
        let o = Order {
            unit: self.boat,
            command,
        };
        step(&mut self.state, &[o], &mut self.events);
    }

    fn crew_order(&mut self, command: CrewCommand) {
        self.order(Command::Crew(command));
        let refusal = self.state.crew.get(self.boat).unwrap().last_refusal();
        assert!(refusal.is_none(), "{command:?} refused: {refusal:?}");
    }

    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds * 20.0).round() as u64 {
            step(&mut self.state, &[], &mut self.events);
        }
    }

    fn body(&self) -> Body {
        self.state.bodies[self.boat.index()]
    }

    fn view(&self) -> opensh_sim::snapshot::PlayerView {
        Snapshot::capture(&self.state).player.unwrap()
    }
}

/// Speed after 120 s at full ahead on the surface.
fn surface_speed(w: &mut World) -> f64 {
    w.order(Command::Telegraph(EngineOrder::Full));
    w.run(120.0);
    w.body().speed
}

#[test]
fn engines_need_their_crew_and_machinery() {
    let normal = surface_speed(&mut World::new(true, 0.0, 30_000.0));
    let no_crew = surface_speed(&mut World::new(false, 0.0, 30_000.0));
    let mut w = World::new(true, 0.0, 30_000.0);
    w.crew_order(CrewCommand::ToQuarters(Compartment::DieselEngines));
    let unmanned = surface_speed(&mut w);
    let mut w = World::new(true, 0.0, 30_000.0);
    // The packs' slow equipment repairs keep the diesels damaged through the run (at the
    // stock pace the engine room repairs them within it, `damage::repair`).
    w.state.set_tuning(opensh_sim::tuning::Tuning {
        equipment_repair_factor: 60.0,
        ..Default::default()
    });
    w.state
        .damage
        .set_system_health(w.boat, BoatSystem::Diesels, 0.5);
    let half = surface_speed(&mut w);
    eprintln!(
        "full ahead 120 s: Normal crew {normal:.2} m/s, no crew model {no_crew:.2}, diesel room \
         empty {unmanned:.2}, diesels at 50 % {half:.2}"
    );
    assert_eq!(normal, no_crew, "Normal efficiency = the unmodified boat");
    assert!(unmanned < 0.01, "{unmanned}");
    assert!(half < 0.8 * normal && half > 0.2 * normal, "{half}");
}

/// Keel depth after `seconds` of a dive to 60 m from periscope depth at ahead standard.
fn dive(w: &mut World, seconds: f64) -> f64 {
    w.order(Command::Telegraph(EngineOrder::Standard));
    w.order(Command::Depth(60.0));
    w.run(seconds);
    w.body().depth()
}

/// The extra `crew_efficiency_diving_steering` on (`documentation/simulation/fidelity.md`).
fn crew_scaled(w: &mut World) {
    let mut f = opensh_sim::fidelity::Fidelity::default();
    f.set(
        opensh_sim::fidelity::Switch::CrewEfficiencyDivingSteering,
        true,
    );
    w.state.set_fidelity(f);
}

/// By default the command room's crew does not scale diving: an empty control room dives as
/// a manned one. With the extra `crew_efficiency_diving_steering` it hardly dives.
#[test]
fn diving_rate_follows_the_control_room_and_the_planes() {
    let normal = dive(&mut World::new(true, 10.0, 30_000.0), 60.0);
    let mut w = World::new(true, 10.0, 30_000.0);
    w.crew_order(CrewCommand::ToQuarters(Compartment::CommandRoom));
    let emptied = dive(&mut w, 60.0);
    assert!((emptied - normal).abs() < 1e-9, "{emptied} vs {normal}");
    let mut w = World::new(true, 10.0, 30_000.0);
    crew_scaled(&mut w);
    w.crew_order(CrewCommand::ToQuarters(Compartment::CommandRoom));
    let unmanned = dive(&mut w, 60.0);
    let mut w = World::new(true, 10.0, 30_000.0);
    w.state
        .damage
        .set_system_health(w.boat, BoatSystem::BowPlanes, 0.0);
    w.state
        .damage
        .set_system_health(w.boat, BoatSystem::SternPlanes, 0.0);
    let no_planes = dive(&mut w, 60.0);
    eprintln!(
        "dive from 10 m for 60 s: Normal {normal:.1} m, control room empty {unmanned:.1} m, \
         planes wrecked {no_planes:.1} m"
    );
    // From rest the planes bite as the speed builds (∝ u²); a boat without planes or without
    // a planesman goes down only slowly on the dive tank the pumps fill for the ordered
    // depth (was: she stayed at 10 m): about 5.6 m in the minute against 37.7 m on the planes.
    assert!(normal > 14.0, "{normal}");
    assert!(unmanned - 10.0 < 0.25 * (normal - 10.0), "{unmanned}");
    assert!(no_planes - 10.0 < 0.25 * (normal - 10.0), "{no_planes}");
}

/// Rudder angle 2 s after a hard-starboard order.
/// The rudder 2 s after the helmsman acknowledged the order (`physics::orders`).
fn rudder_after_2s(w: &mut World) -> f64 {
    w.order(Command::Rudder(0.5));
    w.run(2.0 + opensh_sim::physics::orders::ACK_HELM);
    w.view().rudder
}

/// By default the command room's crew does not scale the rudder: an empty control room
/// steers as a manned one. With the extra `crew_efficiency_diving_steering` the rudder stays.
#[test]
fn rudder_rate_follows_the_helmsman_and_the_rudder_health() {
    let normal = rudder_after_2s(&mut World::new(true, 0.0, 30_000.0));
    let mut w = World::new(true, 0.0, 30_000.0);
    w.crew_order(CrewCommand::ToQuarters(Compartment::CommandRoom));
    assert_eq!(rudder_after_2s(&mut w), normal);
    let mut w = World::new(true, 0.0, 30_000.0);
    crew_scaled(&mut w);
    w.crew_order(CrewCommand::ToQuarters(Compartment::CommandRoom));
    let unmanned = rudder_after_2s(&mut w);
    let mut w = World::new(true, 0.0, 30_000.0);
    w.state
        .damage
        .set_system_health(w.boat, BoatSystem::Rudder, 0.5);
    // The damage-control team stands down: it would mend the rudder while it swings.
    w.crew_order(CrewCommand::ToQuarters(Compartment::DamageControl));
    let half = rudder_after_2s(&mut w);
    eprintln!(
        "rudder after 2 s: Normal {:.1}°, unmanned {:.1}°, rudder at 50 % {:.1}°",
        normal.to_degrees(),
        unmanned.to_degrees(),
        half.to_degrees()
    );
    assert!(normal > 0.1);
    assert_eq!(unmanned, 0.0);
    assert!((half - normal / 2.0).abs() < 0.01, "{half} vs {normal}");
}

fn fire_tube(w: &mut World, tube: u8) {
    w.order(Command::Fire {
        tube,
        course: 0.0,
        depth: 4.0,
        speed_setting: 0,
    });
}

#[test]
fn reload_runs_at_the_torpedo_rooms_rate_and_reports_the_tube() {
    // Normal crew (2/3 of the fresh speed): 400 s of fresh work take 600 s; the event comes
    // once.
    let mut w = World::new(true, 0.0, 30_000.0);
    w.state.realism.realistic_reload = false;
    fire_tube(&mut w, 0);
    // The room starts once the door has shut after the shot (1.2 s open, 5 s shutting).
    w.run(605.0);
    assert!(w.view().tubes[0].loaded.is_none());
    w.run(2.5);
    assert!(w.view().tubes[0].loaded.is_some());
    let done: Vec<_> = w
        .events
        .iter()
        .filter_map(|e| match e.kind {
            SimEventKind::TubeReloaded { unit, tube } => Some((unit, tube, e.tick.seconds())),
            _ => None,
        })
        .collect();
    assert_eq!(done.len(), 1, "{done:?}");
    assert_eq!((done[0].0, done[0].1), (w.boat, 0));
    eprintln!("bow tube reloaded after {:.2} s", done[0].2);

    // Empty bow room: the reload stops; the stern room still works.
    let mut w = World::new(true, 0.0, 30_000.0);
    w.state.realism.realistic_reload = false;
    w.crew_order(CrewCommand::ToQuarters(Compartment::BowTorpedo));
    fire_tube(&mut w, 0);
    fire_tube(&mut w, 4);
    w.run(300.0);
    let tubes = w.view().tubes;
    assert!(tubes[0].reload_stopped && tubes[0].loaded.is_none());
    assert_eq!(tubes[0].reload_seconds, 400.0, "{:?}", tubes[0]);
    assert!(!tubes[4].reload_stopped);
    // 6.1 s of the 300 the stern door was held open and shutting after the shot: no work.
    assert!(
        (tubes[4].reload_seconds - 306.05).abs() < 0.01,
        "{:?}",
        tubes[4]
    );

    // Bow tubes at half health: twice the time (1200 s) while damaged; the room's own men
    // and the damage-control team repair them meanwhile (`damage::repair`: every job at
    // once, within minutes), so the reload ends close to the undamaged time, but later.
    let mut w = World::new(true, 0.0, 30_000.0);
    w.state.realism.realistic_reload = false;
    w.state
        .damage
        .set_system_health(w.boat, BoatSystem::BowTubes, 0.5);
    fire_tube(&mut w, 0);
    let mut took = None;
    for s in 1..=1300 {
        w.run(1.0);
        if w.view().tubes[0].loaded.is_some() {
            took = Some(s);
            break;
        }
    }
    let took = took.expect("reloaded");
    eprintln!("damaged bow tube reloaded after {took} s");
    assert!((607..1200).contains(&took), "{took}");
}

fn detected_after(w: &mut World, seconds: f64) -> Option<f64> {
    w.run(seconds);
    let (boat, ship) = (w.boat, w.ship);
    w.events.iter().find_map(|e| match e.kind {
        SimEventKind::ContactGained { observer, target } if observer == boat && target == ship => {
            Some(e.tick.seconds())
        }
        _ => None,
    })
}

#[test]
fn lookouts_need_a_watch() {
    let seen = detected_after(&mut World::new(true, 0.0, 4000.0), 60.0);
    let mut w = World::new(true, 0.0, 4000.0);
    w.crew_order(CrewCommand::ToQuarters(Compartment::Bridge));
    let unmanned = detected_after(&mut w, 300.0);
    eprintln!("merchant at 4 km: watch on the bridge {seen:?} s, bridge empty {unmanned:?}");
    // The command room's bar over two still gives a half-strength lookout with the bridge
    // empty: later than with the watch, not never. (Both runs draw the same numbers, so one
    // draw may serve both; the mean time tells them apart.)
    assert!(seen.is_some_and(|s| unmanned.is_some_and(|t| t >= s)));
    let mean = |empty: bool| {
        let mut w = World::new(true, 0.0, 4000.0);
        if empty {
            w.crew_order(CrewCommand::ToQuarters(Compartment::Bridge));
        }
        w.run(5.0);
        let t = w.state.sensors.time_to_detect(w.boat, w.ship);
        t.expect("in reach")
    };
    let (manned, empty) = (mean(false), mean(true));
    assert!(manned > 0.0 && empty > 1.5 * manned, "{manned} {empty}");
    // Without the command room too, nobody sees anything.
    let mut w = World::new(true, 0.0, 4000.0);
    w.crew_order(CrewCommand::ToQuarters(Compartment::Bridge));
    w.crew_order(CrewCommand::ToQuarters(Compartment::CommandRoom));
    assert!(detected_after(&mut w, 300.0).is_none());
}

#[test]
fn hydrophone_needs_its_operator() {
    let heard = |radio: bool| {
        let mut w = World::new(true, 30.0, 2500.0);
        if !radio {
            w.crew_order(CrewCommand::ToQuarters(Compartment::RadioRoom));
        }
        let ship = w.ship;
        // Abeam (the boat's hydrophone is deaf within 10° of the bow), steaming south.
        w.state.bodies[ship.index()] = Body {
            position: DVec3::new(2500.0, 0.0, 0.0),
            heading: PI,
            speed: 6.0 * KNOT,
            ..Body::default()
        };
        let hold = Order {
            unit: ship,
            command: Command::Speed(6.0 * KNOT),
        };
        step(&mut w.state, &[hold], &mut w.events);
        w.run(120.0);
        w.view().sound_contacts.iter().any(|c| c.target == ship)
    };
    assert!(heard(true));
    assert!(!heard(false));
}

/// Opens a leak in the command room, sends the team there if `send`, and returns when the
/// leak was stopped.
fn leak_stopped_after(w: &mut World, send: bool) -> Option<f64> {
    w.state.damage.add_leak(w.boat, 4, 0.1);
    if send {
        w.crew_order(CrewCommand::Repair(Some(Compartment::CommandRoom)));
    }
    w.run(4.0 * 3600.0);
    w.events.iter().find_map(|e| match e.kind {
        SimEventKind::LeakStopped { unit, compartment } if unit == w.boat => {
            assert_eq!(compartment, 4);
            Some(e.tick.seconds())
        }
        _ => None,
    })
}

#[test]
#[ignore = "slow: three runs of 1.5 simulated hours or more"]
fn stress_wiring_leaks_are_stopped_faster_by_a_manned_team_and_not_while_silent() {
    let team = leak_stopped_after(&mut World::new(true, 0.0, 30_000.0), true).unwrap();
    let mut w = World::new(true, 0.0, 30_000.0);
    w.crew_order(CrewCommand::ToQuarters(Compartment::DamageControl));
    let local = leak_stopped_after(&mut w, false).unwrap();
    let mut w = World::new(true, 0.0, 30_000.0);
    w.order(Command::SilentRunning(true));
    let silent = leak_stopped_after(&mut w, false);
    eprintln!(
        "leak of 0.1 m³/s stopped: team {team:.0} s, local crew {local:.0} s, silent {silent:?}"
    );
    // ln(0.1 / 1e-5) × the repair pace's leak time (150 s, leaks shrink at the repair pace) ≈ 1382
    // s with the team; twice that by the local crew.
    let expected =
        (0.1 / opensh_sim::damage::LEAK_STOPPED).ln() * opensh_sim::damage::LEAK_REPAIR_TIME;
    assert!((team - expected).abs() < 5.0, "{team} vs {expected:.0}");
    assert!((local / team - 2.0).abs() < 0.01, "{local}");
    assert!(silent.is_none());
}

#[test]
fn flood_water_does_not_put_a_surfaced_boat_under() {
    // Her tanks blown and her engines on the air, she rides low with the water in her: her
    // decks are awash but she is on the surface, for her crew, guns, sensors and orders.
    let mut w = World::new(false, 0.0, 30_000.0);
    let reserve = w.state.damage.reserve_buoyancy(w.boat);
    w.state
        .damage
        .set_system_health(w.boat, opensh_sim::damage::BoatSystem::Pumps, 0.0);
    w.run(1.0);
    let mut low = 0;
    for _ in 0..120 {
        let n = w.state.damage.compartments(w.boat).len();
        let short = 0.35 - w.state.damage.flooding(w.boat);
        for k in 0..n {
            let water = short.max(0.0) * reserve / n as f64;
            w.state.damage.add_water(w.boat, k, water);
        }
        w.run(1.0);
        low += u32::from(!SubmarineParams::surfaced(&w.body()));
        assert!(w.state.on_surface(w.boat), "depth {:.2}", w.body().depth());
    }
    eprintln!(
        "flooded to {:.2} of the reserve: depth {:.2} m, below the surfaced trim for {low} s",
        w.state.damage.flooding(w.boat),
        w.body().depth()
    );
    assert!(low > 30, "{low}");
    // Ordered down she is a submerged boat like any other, at once below the line.
    w.order(Command::Depth(30.0));
    w.run(60.0);
    assert!(!w.state.on_surface(w.boat));
}

#[test]
fn flooding_makes_the_boat_heavy() {
    // Hold 40 m with `water` of the reserve buoyancy flooded at `telegraph` for 300 s: the
    // keel depth then and the deepest on the way. The pumps clear the water within the
    // run and the dive tank then helps her back up (`documentation/simulation/depth/dive-sequence.md`),
    // so how heavy she was shows in the deepest point, not the last.
    let hold = |water: f64, telegraph: EngineOrder| {
        let mut w = World::new(false, 40.0 - 4.7, 30_000.0);
        let reserve = w.state.damage.reserve_buoyancy(w.boat);
        w.state.damage.add_water(w.boat, 4, water * reserve);
        w.order(Command::Telegraph(telegraph));
        w.order(Command::Depth(40.0));
        let mut deepest = 0.0_f64;
        for _ in 0..300 {
            w.run(1.0);
            deepest = deepest.max(w.view().keel_depth);
        }
        (w.view().keel_depth, deepest)
    };
    let (dry, dry_deepest) = hold(0.0, EngineOrder::Slow);
    // 10 % of a 104 t reserve is about the 10 t the planes carry at 6 kt.
    let (fast, fast_deepest) = hold(0.1, EngineOrder::Standard);
    let (_, slow_deepest) = hold(0.1, EngineOrder::Slow);
    eprintln!(
        "depth hold at 40 m for 300 s (end / deepest): dry {dry:.1} / {dry_deepest:.1} m; \
         10 % of the reserve flooded: standard {fast:.1} / {fast_deepest:.1} m, slow deepest \
         {slow_deepest:.1} m"
    );
    assert!(
        (dry - 40.0).abs() < 1.0 && dry_deepest < 41.0,
        "{dry} {dry_deepest}"
    );
    assert!((fast - 40.0).abs() < 3.0, "{fast}");
    // Slower, the planes carry less (their force grows with the flow times one plus it:
    // about 3.7 m deeper at Slow; was 5 m
    // and more with the planes' squared flow).
    assert!(
        slow_deepest > fast_deepest + 2.5,
        "{slow_deepest} {fast_deepest}"
    );
    // Blowing the tanks still brings a heavy boat up from 40 m, but later than a dry one.
    // One emergency order blows the first tenth of the main ballast at any depth, the
    // ordinary blow the rest only near the surface, and the crew clears the room's water
    // meanwhile (`documentation/simulation/depth/dive-sequence.md`): with 20 % of her
    // reserve flooded a stopped boat goes down to about 65 m before she turns. Room 4 holds
    // about 30 % of the reserve; wholly flooded it is not cleared at sea, and that one tenth
    // does not lift her, so a heavier case shows no surfacing time.
    let surface = |water: f64| {
        let mut w = World::new(false, 40.0 - 4.7, 30_000.0);
        let reserve = w.state.damage.reserve_buoyancy(w.boat);
        w.state.damage.add_water(w.boat, 4, water * reserve);
        // The emergency blow: an ordinary surfacing order blows nothing deeper than about 20 m.
        w.order(Command::Depth(0.0));
        w.order(Command::BlowBallast);
        for t in 0..20 * 600 {
            step(&mut w.state, &[], &mut w.events);
            if w.body().depth() <= 0.5 {
                assert!(w.state.units[w.boat.index()].alive);
                return Some(t as f64 / 20.0);
            }
        }
        None
    };
    let (dry_up, heavy_up) = (surface(0.0), surface(0.2));
    eprintln!(
        "surfacing from 40 m (stopped, blowing at once): dry {dry_up:?} s, 20 % flooded {heavy_up:?} s"
    );
    assert!(heavy_up.unwrap() > dry_up.unwrap());
}

#[test]
fn snapshot_shows_tubes_salvo_realism_and_units() {
    let mut w = World::new(true, 0.0, 3000.0);
    w.order(Command::Tdc(TdcCommand::Bearing(0.0)));
    w.order(Command::Tdc(TdcCommand::Range(3000.0)));
    w.order(Command::Tdc(TdcCommand::TargetSpeed(4.0)));
    w.order(Command::Tdc(TdcCommand::TargetCourse(FRAC_PI_2)));
    let p = w.view();
    let tdc = p.tdc.unwrap();
    assert!((tdc.tdc.target_course - FRAC_PI_2).abs() < 1e-12);
    // Target ahead steaming east: the boat is on its starboard... AOB = 0 + 180 − 90 = 90°.
    assert!((tdc.aob - FRAC_PI_2).abs() < 1e-9, "{}", tdc.aob);
    let t = &p.tubes;
    assert_eq!(t.len(), 5);
    assert_eq!(t[0].guidance, Some(GuidanceKind::Straight));
    assert_eq!(t[2].guidance, Some(GuidanceKind::Fat));
    assert_eq!(t[2].pattern_legs, vec![800.0, 1600.0]);
    assert_eq!(t[3].guidance, Some(GuidanceKind::Acoustic));
    assert!(t[3].pattern_legs.is_empty());
    assert!((t[0].torpedo_speed.unwrap() - 30.0 * KNOT).abs() < 1e-9);
    // Every bow tube has a valid solution; the stern tube faces away: a large gyro angle.
    let bow = t[0].solution.unwrap();
    assert!(t[0].solution_valid() && bow.gyro.abs() < 0.5, "{bow:?}");
    assert_eq!(t[1].solution, t[0].solution);
    let stern = t[4].solution.unwrap();
    assert!(stern.gyro.abs() > 2.0, "{stern:?}");
    assert!(!t[4].solution_valid(), "beyond the gyro limit");
    assert_eq!(p.salvo_pending, 0);
    assert_eq!(p.reserves, (4, 1));
    assert_eq!(p.realism, Realism::default());

    // A salvo of three: two still pending after the first launch.
    w.order(Command::Tdc(TdcCommand::SalvoTubes(0b0011)));
    w.order(Command::Tdc(TdcCommand::Salvo(true)));
    w.order(Command::Tdc(TdcCommand::Fire));
    assert_eq!(w.view().salvo_pending, 1);
    w.run(3.0);
    assert_eq!(w.view().salvo_pending, 0);

    let snap = Snapshot::capture(&w.state);
    let boat = snap.unit(w.boat).unwrap();
    assert_eq!(boat.category, ShipCategory::Submarine);
    assert_eq!((boat.length, boat.beam), (67.0, 6.2));
    let ship = snap.unit(w.ship).unwrap();
    assert_eq!(ship.category, ShipCategory::Merchant);
    assert_eq!((ship.length, ship.beam), (78.3, 10.6));
    let torpedoes: Vec<_> = snap
        .units
        .iter()
        .filter(|u| u.kind == UnitKind::Torpedo)
        .collect();
    assert_eq!(torpedoes.len(), 2);
    assert!(torpedoes.iter().all(|u| u.launcher == Some(w.boat)));
    assert_eq!(torpedoes[0].category, ShipCategory::Other);
    assert!(ship.launcher.is_none());
}

#[test]
fn realism_switches_reach_the_systems() {
    let mut w = World::new(false, 30.0, 30_000.0);
    let r = Realism {
        manual_targeting: true,
        limited_batteries: false,
        ..Realism::default()
    };
    w.state.set_realism(r);
    assert!(w.state.tdc.config.manual_targeting);
    assert_eq!(w.view().realism, r);
    w.order(Command::Telegraph(EngineOrder::Full));
    w.run(600.0);
    assert_eq!(w.view().battery, 1.0, "no drain with unlimited batteries");
    let mut d = World::new(false, 30.0, 30_000.0);
    d.order(Command::Telegraph(EngineOrder::Full));
    d.run(600.0);
    assert!(d.view().battery < 1.0);
}

#[test]
fn wired_systems_are_deterministic() {
    let run = || {
        let mut w = World::new(true, 10.0, 3000.0);
        w.state.damage.add_leak(w.boat, 2, 0.05);
        w.state
            .damage
            .set_system_health(w.boat, BoatSystem::Rudder, 0.7);
        w.order(Command::Telegraph(EngineOrder::Standard));
        w.order(Command::Course(PI / 3.0));
        w.order(Command::Depth(50.0));
        fire_tube(&mut w, 1);
        w.run(900.0);
        (Snapshot::capture(&w.state), w.events)
    };
    assert_eq!(run(), run());
}
