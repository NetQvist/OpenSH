//! Crew: compartment efficiency, fatigue, automatic moves, crew orders and determinism, on
//! synthetic rules and rosters (no original data).

use opensh_sim::crew::data::RosterEntry;
use opensh_sim::crew::{
    self, BoatLayout, Compartment, Crew, CrewCommand, CrewMember, CrewRefusal, CrewRules, CrewType,
    EfficiencyLevel, EfficiencyRow, FatigueRates, Health, Qualification, RankParams, System,
};
use opensh_sim::physics::SubmarineParams;
use opensh_sim::state::ClassParams;
use opensh_sim::{
    Body, Command, Order, Side, SimState, Snapshot, UnitClass, UnitId, UnitKind, step,
};

/// Rules of our own: three ranks (effect 1, 2, 3), thresholds 0.5 n / 0.7 n / 1.3 n for
/// n = 1..15 slots, fatigue 0.1 regular and 0.2 working per 10 min everywhere, quarters −0.5 per 10 min.
fn rules() -> CrewRules {
    let rank = |qual_effect: f64| RankParams {
        qual_effect,
        fatigue_max: 0.8,
        coef_fatigue: 0.5,
        // Morale keeps the full worth (the worth's morale factor is
        // `(1 − CoefMorale)·morale + CoefMorale`).
        coef_morale: 1.0,
        // Resting in the quarters recovers one `FatigueStep` per 10 min.
        fatigue_step: 0.5,
        morale_min: 0.2,
        morale_max: 0.8,
        wounded: -0.1,
        dead: -0.2,
        torpedo_hit: 0.05,
        ..RankParams::default()
    };
    let mut fatigue = [FatigueRates {
        regular: [Some(0.1), Some(0.1)],
        specific: [Some(0.2), Some(0.2)],
        bad_weather: 0.4,
    }; 12];
    for q in [Compartment::BowQuarters, Compartment::SternQuarters] {
        fatigue[q.id()] = FatigueRates {
            regular: [None, None],
            specific: [Some(-0.5), Some(-0.5)],
            bad_weather: 0.0,
        };
    }
    CrewRules {
        ranks: vec![rank(1.0), rank(2.0), rank(3.0)],
        efficiency: (1..=15)
            .map(|n| EfficiencyRow {
                crew: n,
                intervals: [0.5 * n as f64, 0.7 * n as f64, 1.3 * n as f64],
            })
            .collect(),
        fatigue,
        exposure: Default::default(),
    }
}

fn man(rules: &CrewRules, grade: u8, qual: Option<Qualification>, at: i64) -> RosterEntry {
    let kind = if grade == 0 {
        CrewType::Sailor
    } else {
        CrewType::PettyOfficer
    };
    let mut member = CrewMember::new("m", kind, grade, &rules.rank(grade));
    if let Some(q) = qual {
        member.add_qualification(q);
    }
    RosterEntry {
        member,
        compartment: at,
    }
}

/// A Type VII layout (bridge 6, radio 2, command 6, diesel 10, electric 10, bow torpedo 15,
/// quarters 14 + 7, stern torpedo 6, deck gun 3, flak 4) with a working start crew (also
/// the crews of the multiplayer tests).
pub(crate) fn crew() -> Crew {
    let r = rules();
    let mut roster = Vec::new();
    let mut add = |n: usize, grade: u8, q: Option<Qualification>, c: Compartment| {
        for _ in 0..n {
            roster.push(man(&r, grade, q, c.id() as i64));
        }
    };
    add(4, 0, None, Compartment::Bridge);
    add(2, 0, None, Compartment::RadioRoom);
    add(5, 0, None, Compartment::CommandRoom);
    add(
        2,
        1,
        Some(Qualification::Machinist),
        Compartment::DieselEngines,
    );
    add(5, 0, None, Compartment::DieselEngines);
    add(11, 0, None, Compartment::BowTorpedo);
    add(4, 0, None, Compartment::SternTorpedo);
    add(8, 0, None, Compartment::BowQuarters);
    roster.push(man(&r, 0, None, -1));
    Crew::new(r, layout(), roster)
}

/// A boat layout of our own (slot counts are test inputs, not the data's table).
fn layout() -> BoatLayout {
    BoatLayout {
        type_index: 1,
        label: "VII".into(),
        capacity: [6, 2, 6, 10, 10, 15, 14, 7, 6, 3, 4, 9],
        labels: Vec::new(),
    }
}

struct World {
    state: SimState,
    boat: UnitId,
}

fn world() -> World {
    let mut state = SimState::new(7);
    let class = state.add_class(UnitClass {
        name: "TestBoat".into(),
        model: "boat.dat".into(),
        params: ClassParams::Submarine(SubmarineParams::default()),
    });
    let boat = state.spawn(
        "boat",
        UnitKind::Submarine,
        Side::Axis,
        class,
        true,
        Body::default(),
    );
    state.crew.assign(boat, crew());
    World { state, boat }
}

fn run(w: &mut World, ticks: u64) {
    let mut events = Vec::new();
    for _ in 0..ticks {
        step(&mut w.state, &[], &mut events);
    }
}

/// Puts the boat at a depth and holds it there (physics keeps the ordered depth).
fn set_depth(w: &mut World, depth: f64) {
    let order = Order {
        unit: w.boat,
        command: Command::Depth(depth),
    };
    w.state.bodies[w.boat.index()].position.y = -depth;
    step(&mut w.state, &[order], &mut Vec::new());
}

fn c(w: &World) -> &Crew {
    w.state.crew.get(w.boat).unwrap()
}

fn level(w: &World, at: Compartment) -> EfficiencyLevel {
    c(w).status(at).level
}

#[test]
fn placement_from_roster() {
    let crew = crew();
    assert_eq!(crew.members.len(), 41);
    assert_eq!(crew.ashore, 1);
    assert_eq!(crew.status(Compartment::Bridge).men, 4);
    assert_eq!(crew.status(Compartment::DieselEngines).men, 7);
    // A boat without a stern room puts its men in the quarters.
    let r = rules();
    let mut layout = BoatLayout::full(0);
    layout.capacity[Compartment::SternTorpedo.id()] = 0;
    let crew = Crew::new(
        r.clone(),
        layout,
        vec![man(&r, 0, None, Compartment::SternTorpedo.id() as i64)],
    );
    assert_eq!(crew.status(Compartment::BowQuarters).men, 1);
}

#[test]
fn efficiency_states() {
    let r = rules();
    // Radio room: 2 slots, one a leader seat, so the row of 1 place: thresholds 0.5 / 0.7 /
    // 1.3 (the men's places without the seats).
    let radio = |men: Vec<RosterEntry>| {
        Crew::new(r.clone(), BoatLayout::full(1), men).status(Compartment::RadioRoom)
    };
    let at = Compartment::RadioRoom.id() as i64;
    assert_eq!(radio(vec![]).level, EfficiencyLevel::None);
    assert_eq!(
        radio(vec![man(&r, 0, None, at)]).level,
        EfficiencyLevel::Normal
    );
    // A worn-out man (fatigue 0.8: worth 1 - 0.5 x 0.8 = 0.6) only reaches Minimal.
    let mut tired = man(&r, 0, None, at);
    tired.member.fatigue = 0.8;
    assert_eq!(radio(vec![tired]).level, EfficiencyLevel::Minimal);
    assert_eq!(
        radio(vec![man(&r, 0, None, at), man(&r, 0, None, at)]).level,
        EfficiencyLevel::High
    );
    // A qualified petty officer counts his worth times his rank's effect (3), an
    // unqualified one 1.
    let s = radio(vec![
        man(&r, 2, Some(Qualification::Radio), at),
        man(&r, 0, None, at),
    ]);
    assert_eq!((s.effect, s.level), (4.0, EfficiencyLevel::High));
    let s = radio(vec![man(&r, 2, Some(Qualification::Gunner), at)]);
    assert_eq!((s.effect, s.level), (1.0, EfficiencyLevel::Normal));
    assert_eq!(EfficiencyLevel::Normal.factor(), 1.0);
    assert_eq!(EfficiencyLevel::None.factor(), 0.0);
}

/// A holder of the German Cross or the Knight's Cross has fatigue 0 and morale 1.0 whatever
/// his rank; the others tire.
#[test]
fn a_decorated_man_keeps_fatigue_zero_and_full_morale() {
    let mut w = world();
    let men = c(&w).members_in(Compartment::CommandRoom);
    let (held, plain) = (usize::from(men[0]), usize::from(men[1]));
    {
        let crew = w.state.crew.get_mut(w.boat).unwrap();
        crew.members[held].fatigue_immune = true;
        crew.members[held].morale = 0.2;
    }
    run(&mut w, 60 * 20);
    let crew = c(&w);
    assert_eq!(
        (crew.members[held].fatigue, crew.members[held].morale),
        (0.0, 1.0)
    );
    assert!(crew.members[plain].fatigue > 0.0);
}

#[test]
fn efficiency_for_systems() {
    let w = world();
    // Diesel: 2 × 2 + 5 = 9 vs the 9-place row's 4.5 / 6.3 / 11.7 → Normal, so it works (on or
    // off); electric empty → None, off; the lookouts: the bridge's bar, 4 men over the 5-place
    // row's `Interval3` 6.5.
    assert_eq!(crew::efficiency(&w.state, w.boat, System::Propulsion), 1.0);
    assert_eq!(
        crew::efficiency(&w.state, w.boat, System::ElectricEngines),
        0.0
    );
    assert!((crew::efficiency(&w.state, w.boat, System::Lookouts) - 4.0 / 6.5).abs() < 1e-9);
    // A unit without a crew is unaffected.
    assert_eq!(
        crew::efficiency(&w.state, UnitId(9), System::BowReload),
        1.0
    );
}

#[test]
fn fatigue_rates_and_recovery() {
    let mut w = world();
    let seconds = 60; // 0.1 unit of 10 min
    run(&mut w, seconds * 20);
    let crew = c(&w);
    let at = |cmp: Compartment| crew.members[usize::from(crew.members_in(cmp)[0])].fatigue;
    // Every station but the quarters tires by its specific rate (0.2 per 10 min) whether it
    // works or not; the regular rate is not added.
    assert!((at(Compartment::CommandRoom) - 0.02).abs() < 1e-9);
    assert!((at(Compartment::BowTorpedo) - 0.02).abs() < 1e-9);
    assert!((at(Compartment::DieselEngines) - 0.02).abs() < 1e-9);
    // Quarters: recovery, never below the minimum.
    assert_eq!(at(Compartment::BowQuarters), 0.0);
    // Fatigue lowers the effect: 1 − 0.5 × 0.02 per man.
    let s = crew.status(Compartment::CommandRoom);
    assert!((s.effect - 5.0 * (1.0 - 0.5 * 0.02)).abs() < 1e-9);
    // Clamped at the rank's maximum.
    run(&mut w, 3600 * 20);
    let crew = c(&w);
    let m = &crew.members[usize::from(crew.members_in(Compartment::CommandRoom)[0])];
    assert_eq!(m.fatigue, 0.8);
}

#[test]
fn rest_in_quarters() {
    let mut w = world();
    let tired = c(&w).members_in(Compartment::BowQuarters)[0];
    w.state.crew.get_mut(w.boat).unwrap().members[usize::from(tired)].fatigue = 0.5;
    run(&mut w, 60 * 20);
    let f = c(&w).members[usize::from(tired)].fatigue;
    assert!((f - 0.45).abs() < 1e-9, "{f}");
}

/// Real timing from the stock rank table: hard station 0.05 per 10 min wears a man out
/// (0.5) in 100 min; resting recovers one `FatigueStep` per 10 min.
#[test]
#[ignore = "slow: 200 simulated minutes of a crew"]
fn stress_crew_fatigue_timing_per_ten_minutes() {
    let mut w = world();
    let mut r = w.state.crew.get(w.boat).unwrap().rules.clone();
    for rk in &mut r.ranks {
        rk.fatigue_max = 0.5;
    }
    r.ranks[0].fatigue_step = 0.2;
    r.ranks[1].fatigue_step = 0.05;
    for cmp in [Compartment::CommandRoom, Compartment::BowTorpedo] {
        r.fatigue[cmp.id()] = FatigueRates {
            regular: [Some(0.01), Some(0.01)],
            specific: [Some(0.05), Some(0.05)],
            bad_weather: 0.0,
        };
    }
    w.state.crew.get_mut(w.boat).unwrap().rules = r;
    let t = c(&w).members_in(Compartment::CommandRoom)[0];
    run(&mut w, 99 * 60 * 20);
    assert!(c(&w).members[usize::from(t)].fatigue < 0.5);
    run(&mut w, 2 * 60 * 20);
    assert_eq!(c(&w).members[usize::from(t)].fatigue, 0.5);
    // A seaman (step 0.2) rests from 0.5 to 0 in 3 units; the grade-1 man (0.05) in 10.
    let q = c(&w).members_in(Compartment::BowQuarters);
    let (a, b) = (q[0], q[1]);
    for (i, g) in [(a, 0u8), (b, 1u8)] {
        let m = &mut w.state.crew.get_mut(w.boat).unwrap().members[usize::from(i)];
        m.grade = g;
        m.fatigue = 0.5;
    }
    run(&mut w, 30 * 60 * 20 + 20);
    assert_eq!(c(&w).members[usize::from(a)].fatigue, 0.0);
    assert!(c(&w).members[usize::from(b)].fatigue > 0.0);
    run(&mut w, 70 * 60 * 20);
    assert_eq!(c(&w).members[usize::from(b)].fatigue, 0.0);
}

#[test]
fn diving_and_surfacing_move_the_crew() {
    let mut w = world();
    let diesel = c(&w).members_in(Compartment::DieselEngines);
    set_depth(&mut w, 30.0);
    assert!(!SubmarineParams::surfaced(&w.state.bodies[w.boat.index()]));
    // Engine crew to the electric room, the watch below.
    assert_eq!(c(&w).members_in(Compartment::ElectricEngines), diesel);
    assert_eq!(c(&w).status(Compartment::DieselEngines).men, 0);
    assert_eq!(c(&w).status(Compartment::Bridge).men, 0);
    assert_eq!(c(&w).status(Compartment::BowQuarters).men, 12);
    assert_eq!(crew::efficiency(&w.state, w.boat, System::Propulsion), 1.0);
    // No one may go on deck submerged.
    assert_eq!(
        crew::apply_command(&mut w.state, w.boat, CrewCommand::Man(Compartment::Bridge)),
        Err(CrewRefusal::Submerged)
    );
    set_depth(&mut w, 0.0);
    assert!(SubmarineParams::surfaced(&w.state.bodies[w.boat.index()]));
    assert_eq!(c(&w).members_in(Compartment::DieselEngines), diesel);
    // A watch from the quarters, enough to work (5 places → Normal at 3.5: 4 men).
    assert_eq!(c(&w).status(Compartment::Bridge).men, 4);
    assert_eq!(level(&w, Compartment::Bridge), EfficiencyLevel::Normal);
}

#[test]
fn starting_submerged_sends_the_watch_below() {
    let mut w = world();
    w.state.bodies[w.boat.index()].position.y = -30.0;
    let order = Order {
        unit: w.boat,
        command: Command::Depth(30.0),
    };
    step(&mut w.state, &[order], &mut Vec::new());
    assert_eq!(c(&w).status(Compartment::Bridge).men, 0);
    assert_eq!(c(&w).status(Compartment::ElectricEngines).men, 7);
}

#[test]
fn manning_the_guns_sends_the_watch_below_and_back() {
    let mut w = world();
    let watch = c(&w).members_in(Compartment::Bridge);
    crew::apply_command(&mut w.state, w.boat, CrewCommand::Man(Compartment::DeckGun)).unwrap();
    assert_eq!(c(&w).status(Compartment::DeckGun).men, 3);
    run(&mut w, 1);
    assert_eq!(c(&w).status(Compartment::Bridge).men, 0);
    crew::apply_command(
        &mut w.state,
        w.boat,
        CrewCommand::ToQuarters(Compartment::DeckGun),
    )
    .unwrap();
    run(&mut w, 1);
    assert_eq!(c(&w).members_in(Compartment::Bridge), watch);
}

#[test]
fn the_watch_comes_back_to_an_officer_left_on_the_bridge() {
    // The officer stays up and leads the guns: with him there the bridge is never empty, so
    // only the men remembered from the watch come back to it.
    for gun in [Compartment::DeckGun, Compartment::Flak] {
        let mut w = world();
        let mut led = crew();
        let officer = led.members_in(Compartment::Bridge)[0];
        led.members[usize::from(officer)].crew_type = CrewType::Officer;
        w.state.crew.assign(w.boat, led);
        let watch = c(&w).members_in(Compartment::Bridge);
        assert_eq!(watch.len(), 4);
        crew::apply_command(&mut w.state, w.boat, CrewCommand::Man(gun)).unwrap();
        run(&mut w, 5);
        assert_eq!(c(&w).members_in(Compartment::Bridge), vec![officer]);
        crew::apply_command(&mut w.state, w.boat, CrewCommand::ToQuarters(gun)).unwrap();
        run(&mut w, 1);
        assert_eq!(c(&w).members_in(Compartment::Bridge), watch);
    }
}

#[test]
fn bridge_and_guns_can_be_manned_together_by_hand() {
    let mut w = world();
    crew::apply_command(&mut w.state, w.boat, CrewCommand::Man(Compartment::DeckGun)).unwrap();
    run(&mut w, 1);
    crew::apply_command(&mut w.state, w.boat, CrewCommand::Man(Compartment::Bridge)).unwrap();
    run(&mut w, 2);
    assert!(c(&w).status(Compartment::Bridge).men > 0);
    assert_eq!(c(&w).status(Compartment::DeckGun).men, 3);
}

#[test]
fn rough_sea_keeps_the_guns_unmanned() {
    let mut w = world();
    w.state
        .set_sea_state(opensh_ocean::SeaState::wind(20.0, glam::DVec2::X));
    assert_eq!(
        crew::apply_command(&mut w.state, w.boat, CrewCommand::Man(Compartment::Flak)),
        Err(CrewRefusal::FlakRoughSea)
    );
    assert_eq!(
        crew::apply_command(&mut w.state, w.boat, CrewCommand::Man(Compartment::DeckGun)),
        Err(CrewRefusal::DeckGunRoughSea)
    );
}

#[test]
fn crew_orders() {
    let mut w = world();
    // Compartment to quarters and back to a full room.
    crew::apply_command(
        &mut w.state,
        w.boat,
        CrewCommand::ToQuarters(Compartment::RadioRoom),
    )
    .unwrap();
    assert_eq!(level(&w, Compartment::RadioRoom), EfficiencyLevel::None);
    crew::apply_command(
        &mut w.state,
        w.boat,
        CrewCommand::Man(Compartment::RadioRoom),
    )
    .unwrap();
    // The radio room's row is the one-place row: one man works it.
    assert_eq!(c(&w).status(Compartment::RadioRoom).men, 1);
    // Ordered again it already works: nothing more is taken; with both slots taken by hand
    // the order is refused.
    let extra = c(&w).members_in(Compartment::CommandRoom)[1];
    crew::apply_command(
        &mut w.state,
        w.boat,
        CrewCommand::MoveMember {
            member: extra,
            to: Compartment::RadioRoom,
        },
    )
    .unwrap();
    assert_eq!(
        crew::apply_command(
            &mut w.state,
            w.boat,
            CrewCommand::Man(Compartment::RadioRoom)
        ),
        Err(CrewRefusal::CompartmentFull)
    );
    // Compartment to compartment: as many as needed (stern room, 6 slots, 5 places: Normal
    // at 3.5 → 4 men; it works already with its 4, so it is emptied first).
    crew::apply_command(
        &mut w.state,
        w.boat,
        CrewCommand::ToQuarters(Compartment::SternTorpedo),
    )
    .unwrap();
    crew::apply_command(
        &mut w.state,
        w.boat,
        CrewCommand::MoveCompartment {
            from: Compartment::BowTorpedo,
            to: Compartment::SternTorpedo,
        },
    )
    .unwrap();
    assert_eq!(c(&w).status(Compartment::SternTorpedo).men, 4);
    assert_eq!(c(&w).status(Compartment::BowTorpedo).men, 7);
    // One man.
    let m = c(&w).members_in(Compartment::CommandRoom)[0];
    let order = CrewCommand::MoveMember {
        member: m,
        to: Compartment::ElectricEngines,
    };
    crew::apply_command(&mut w.state, w.boat, order).unwrap();
    assert_eq!(
        c(&w).members[usize::from(m)].compartment,
        Some(Compartment::ElectricEngines)
    );
    assert_eq!(
        crew::apply_command(&mut w.state, w.boat, order),
        Err(CrewRefusal::SameCompartment)
    );
    assert_eq!(c(&w).last_refusal(), Some(CrewRefusal::SameCompartment));
}

/// Damage to a room hits its men: the rise in its damage × its exposure × its zone hit
/// points (stock 200), one hit point each, round-robin; wounded at 0, dead at −1.
#[test]
fn damage_hits_men_one_hit_point_at_a_time() {
    let mut w = world();
    let crew = w.state.crew.get_mut(w.boat).unwrap();
    let men = crew.members_in(Compartment::RadioRoom);
    // A wrecked enclosed room (exposure 0.1): 20 hits over its two men, ten each.
    assert_eq!(
        crew.hit_by_damage(Compartment::RadioRoom, 1.0, |_| 0.99),
        men.len() as u32
    );
    assert!(men.iter().all(|&m| {
        let m = &crew.members[usize::from(m)];
        m.health == Health::Wounded && m.hit_points == 0.0
    }));
    // A tenth of the room more: two hits, one each, kills them.
    crew.hit_by_damage(Compartment::RadioRoom, 0.1, |_| 0.99);
    assert!(
        men.iter()
            .all(|&m| crew.members[usize::from(m)].health == Health::Dead)
    );
}

/// Above the compression that holds fatigue the wounded go to free bunks.
#[test]
fn the_wounded_go_to_the_bunks_while_fatigue_is_held() {
    let mut w = world();
    let crew = w.state.crew.get_mut(w.boat).unwrap();
    let m = crew.members_in(Compartment::BowTorpedo)[0];
    crew.wound(m, 10.0);
    run(&mut w, 2);
    assert_eq!(
        c(&w).members[usize::from(m)].compartment,
        Some(Compartment::BowTorpedo)
    );
    let hold = Order {
        unit: w.boat,
        command: Command::HoldFatigue(true),
    };
    step(&mut w.state, &[hold], &mut Vec::new());
    assert!(
        c(&w).members[usize::from(m)]
            .compartment
            .is_some_and(Compartment::is_quarters)
    );
}

#[test]
fn wounds_deaths_and_burial() {
    let mut w = world();
    let crew = w.state.crew.get_mut(w.boat).unwrap();
    let m = crew.members_in(Compartment::RadioRoom)[0];
    let morale = crew.members[0].morale;
    // Four hit points of ten leave him healthy; his tenth wounds him.
    assert_eq!(crew.wound(m, 4.0), Some(Health::Healthy));
    assert_eq!(crew.members[0].morale, morale);
    assert_eq!(crew.wound(m, 6.0), Some(Health::Wounded));
    assert!((crew.members[0].morale - (morale - 0.1)).abs() < 1e-12);
    // A wounded man counts for nothing.
    assert_eq!(crew.status(Compartment::RadioRoom).effect, 1.0);
    assert_eq!(crew.kill(m), Some(Health::Dead));
    // The dead keep their slot until buried.
    assert_eq!(crew.status(Compartment::RadioRoom).men, 2);
    assert_eq!(crew.status(Compartment::RadioRoom).effect, 1.0);
    crew::apply_command(&mut w.state, w.boat, CrewCommand::BuryDead).unwrap();
    assert_eq!(c(&w).status(Compartment::RadioRoom).men, 1);
    // A wounded man heals in a quarters with a medic (a petty officer holding the
    // qualification): 1 hit point per 10 minutes.
    let crew = w.state.crew.get_mut(w.boat).unwrap();
    let quarters = crew.members_in(Compartment::BowQuarters);
    let (q, medic) = (quarters[0], quarters[1]);
    let medic = &mut crew.members[usize::from(medic)];
    medic.crew_type = CrewType::PettyOfficer;
    medic.add_qualification(Qualification::Medic);
    crew.wound(q, 10.0);
    crew.members[usize::from(q)].hit_points = 9.5;
    run(&mut w, 3 * 60 * 10 * 20 + 20);
    assert_eq!(c(&w).members[usize::from(q)].health, Health::Healthy);
}

#[test]
fn snapshot_shows_the_crew() {
    let w = world();
    let snap = Snapshot::capture(&w.state);
    let view = snap.player.unwrap().crew.unwrap();
    assert_eq!(view.members.len(), 41);
    let bridge = &view.compartments[0];
    assert_eq!(bridge.compartment, Compartment::Bridge);
    assert_eq!((bridge.capacity, bridge.crew.len()), (6, 4));
    assert_eq!(bridge.level, EfficiencyLevel::Normal);
    assert!((bridge.bar - 4.0 / 6.5).abs() < 1e-9);
    assert_eq!(bridge.fatigue, 0.0);
}

#[test]
fn deterministic() {
    let play = || {
        let mut w = world();
        let mut events = Vec::new();
        for t in 0..4000u32 {
            let orders: Vec<Order> = match t {
                100 => vec![Order {
                    unit: w.boat,
                    command: Command::Depth(40.0),
                }],
                3000 => vec![Order {
                    unit: w.boat,
                    command: Command::Depth(0.0),
                }],
                _ => vec![],
            };
            if t == 50 {
                let _ =
                    crew::apply_command(&mut w.state, w.boat, CrewCommand::Man(Compartment::Flak));
            }
            step(&mut w.state, &orders, &mut events);
        }
        (Snapshot::capture(&w.state), events)
    };
    assert_eq!(play(), play());
}

#[test]
fn held_fatigue_is_an_order_and_replays() {
    let play = || {
        let mut w = world();
        let mut events = Vec::new();
        let worker = |w: &World| {
            let crew = c(w);
            crew.members[usize::from(crew.members_in(Compartment::CommandRoom)[0])].fatigue
        };
        let mut at_hold = 0.0;
        for t in 0..1600u32 {
            let held = match t {
                200 => Some(true),
                800 => Some(false),
                _ => None,
            };
            let orders: Vec<Order> = held
                .map(|h| Order {
                    unit: w.boat,
                    command: Command::HoldFatigue(h),
                })
                .into_iter()
                .collect();
            step(&mut w.state, &orders, &mut events);
            if t == 200 {
                assert!(w.state.crew.fatigue_held);
                at_hold = worker(&w);
            }
            if t == 799 {
                assert_eq!(worker(&w), at_hold, "held fatigue moved");
            }
        }
        assert!(!w.state.crew.fatigue_held);
        assert!(worker(&w) > at_hold, "fatigue runs again");
        let fatigue: Vec<f64> = c(&w).members.iter().map(|m| m.fatigue).collect();
        (Snapshot::capture(&w.state), fatigue)
    };
    assert_eq!(play(), play());
}

#[test]
fn crew_orders_go_through_the_order_stream() {
    let mut w = world();
    let order = |command| Order {
        unit: w.boat,
        command: Command::Crew(command),
    };
    let man = order(CrewCommand::Man(Compartment::DeckGun));
    step(&mut w.state, &[man], &mut Vec::new());
    assert_eq!(c(&w).status(Compartment::DeckGun).men, 3);
    // A refused order is recorded on the crew, not an error.
    let again = order(CrewCommand::Man(Compartment::Bridge));
    step(&mut w.state, &[again], &mut Vec::new());
    assert_eq!(c(&w).last_refusal(), None);
    let sub = order(CrewCommand::Man(Compartment::BowQuarters));
    step(&mut w.state, &[sub], &mut Vec::new());
    assert_eq!(c(&w).last_refusal(), Some(CrewRefusal::AlreadyInQuarters));
}

/// A world with the data's thresholds for the top stations (bridge 5, casing 3, flak 1
/// places, as on a stock VIIC: `[COMPARTMENT]` rows 7 / 8 / 12) and a watch officer.
fn top_world(officer: bool) -> World {
    top_world_with(officer, &[])
}

/// [`top_world`] with extra men in the bow quarters (grade, qualification).
fn top_world_with(officer: bool, extra: &[(u8, Qualification)]) -> World {
    let mut r = rules();
    for (n, intervals) in [
        (1, [0.5, 0.7, 1.1]),
        (3, [1.6, 2.3, 4.65]),
        (5, [2.7, 3.5, 7.3]),
    ] {
        r.efficiency[n - 1] = EfficiencyRow {
            crew: n as u32,
            intervals,
        };
    }
    let mut roster = Vec::new();
    if officer {
        let rank = r.rank(2);
        roster.push(RosterEntry {
            member: CrewMember::new("o", CrewType::Officer, 2, &rank),
            compartment: Compartment::Bridge.id() as i64,
        });
    }
    for _ in 0..8 {
        roster.push(man(&r, 0, None, Compartment::BowQuarters.id() as i64));
    }
    for &(grade, q) in extra {
        roster.push(man(
            &r,
            grade,
            Some(q),
            Compartment::BowQuarters.id() as i64,
        ));
    }
    let mut w = world();
    let layout = BoatLayout {
        capacity: [5, 2, 6, 10, 10, 15, 14, 7, 6, 3, 1, 11],
        ..layout()
    };
    w.state.crew.assign(w.boat, Crew::new(r, layout, roster));
    w.state.guns.set_mounts(
        w.boat,
        vec![
            std::sync::Arc::new(opensh_sim::guns::GunParams::stand_in_deck_gun()),
            std::sync::Arc::new(opensh_sim::guns::GunParams::stand_in_flak()),
        ],
    );
    run(&mut w, 1);
    w
}

fn drag(w: &mut World, member: u16, to: Compartment) -> Result<(), CrewRefusal> {
    let r = crew::apply_command(&mut w.state, w.boat, CrewCommand::MoveMember { member, to });
    run(w, 1);
    r
}

fn station(w: &World, s: opensh_sim::guns::GunStation) -> opensh_sim::guns::StationView {
    opensh_sim::guns::station_views(&w.state, w.boat)
        .into_iter()
        .find(|v| v.station == s)
        .expect("gun station")
}

#[test]
fn a_man_moved_to_the_casing_crews_the_deck_gun() {
    use opensh_sim::guns::GunStation::{Deck, Flak};
    // The observer, 2026-12-13, confirmed in play: the bridge officer plus one man of the
    // gun's own works the deck gun; the officer alone (the flak's bar ~3/4 green) works
    // no gun.
    let mut w = top_world(true);
    let men = c(&w).members_in(Compartment::BowQuarters);
    assert!(
        !station(&w, Deck).manned && !station(&w, Flak).manned,
        "the officer alone"
    );
    assert!(
        c(&w).status(Compartment::Flak).effect > 0.5,
        "his share fills the flak's bar"
    );
    drag(&mut w, men[0], Compartment::DeckGun).unwrap();
    assert!(station(&w, Deck).manned, "one man + the bridge officer");
    assert!(
        station(&w, Deck).ready,
        "surfaced, calm sea: the gun can fire"
    );
    assert_eq!(
        c(&w).members_in(Compartment::Bridge).len(),
        1,
        "the officer stays on the bridge"
    );
    drag(&mut w, men[1], Compartment::Flak).unwrap();
    assert!(station(&w, Flak).manned, "flak: one man + the officer");
    drag(&mut w, men[0], Compartment::BowQuarters).unwrap();
    assert!(!station(&w, Deck).manned, "back below: unmanned");

    // Without the officer: one man alone is no deck-gun crew (1 < 1.6), two are (per the
    // data); the flak's single place passes with one man (1 > 0.5, per the data).
    let mut w = top_world(false);
    let men = c(&w).members_in(Compartment::BowQuarters);
    drag(&mut w, men[0], Compartment::DeckGun).unwrap();
    assert!(!station(&w, Deck).manned, "one man without the officer");
    drag(&mut w, men[1], Compartment::DeckGun).unwrap();
    assert!(station(&w, Deck).manned, "two men without the officer");
    drag(&mut w, men[2], Compartment::Flak).unwrap();
    assert!(
        station(&w, Flak).manned,
        "flak: one man without the officer"
    );
    // Not when dived.
    set_depth(&mut w, 30.0);
    assert_eq!(
        drag(&mut w, men[3], Compartment::DeckGun),
        Err(CrewRefusal::Submerged)
    );
}

/// Steps with orders and returns the refusals the crew reported.
fn order(w: &mut World, command: Command) -> Vec<CrewRefusal> {
    let mut events = Vec::new();
    let order = Order {
        unit: w.boat,
        command,
    };
    step(&mut w.state, &[order], &mut events);
    events
        .into_iter()
        .filter_map(|e| match e.kind {
            opensh_sim::SimEventKind::OrderRefused { reason, .. } => Some(reason),
            _ => None,
        })
        .collect()
}

#[test]
fn orders_need_their_officer_at_his_post() {
    use opensh_sim::command::EngineOrder;
    use opensh_sim::crew::Post;
    // The observer's screenshot of 2026-12-13 and statement of 2026-12-14: with the chief
    // away, speed, course, rudder and depth orders are refused with the helm's line (from
    // any control), as are his other orders; another officer's orders still work.
    let r = rules();
    let mut roster = Vec::new();
    for post in [Post::Helm, Post::Navigation, Post::Weapons] {
        let mut member = CrewMember::new("o", CrewType::Officer, 2, &r.rank(2));
        member.post = post.index().unwrap();
        roster.push(RosterEntry {
            member,
            compartment: Compartment::CommandRoom.id() as i64,
        });
    }
    let mut w = world();
    w.state.crew.assign(w.boat, Crew::new(r, layout(), roster));
    run(&mut w, 1);
    let ce = (0..3u16)
        .find(|&i| Some(c(&w).members[usize::from(i)].post) == Post::Helm.index())
        .unwrap();
    assert!(c(&w).at_post(Post::Helm));
    drag(&mut w, ce, Compartment::DieselEngines).unwrap();
    assert!(!c(&w).at_post(Post::Helm) && c(&w).at_post(Post::Navigation));
    let telegraph = |w: &World| w.state.physics.helm(w.boat).telegraph;
    let before = telegraph(&w);
    // Every order of the chief: refused with the helm's line, nothing changes.
    for command in [
        Command::Telegraph(EngineOrder::Full),
        Command::Speed(3.0),
        Command::Course(1.0),
        Command::Rudder(0.3),
        Command::Depth(20.0),
        Command::CrashDive,
        Command::SilentRunning(true),
    ] {
        assert_eq!(order(&mut w, command), [CrewRefusal::PostEmpty(Post::Helm)]);
    }
    assert!(!w.state.sensors.acoustic.silent_running(w.boat));
    assert_eq!(telegraph(&w), before);
    // The navigator's echo sounder works: his post is held.
    assert!(order(&mut w, Command::EchoSounding).is_empty());
    // Back at his post: obeyed.
    drag(&mut w, ce, Compartment::CommandRoom).unwrap();
    assert!(order(&mut w, Command::Telegraph(EngineOrder::Full)).is_empty());
    assert_eq!(telegraph(&w), EngineOrder::Full);
    assert!(order(&mut w, Command::SilentRunning(true)).is_empty());
    assert!(w.state.sensors.acoustic.silent_running(w.boat));
}

#[test]
fn the_radio_room_holds_the_radioman_and_the_sound_man() {
    use opensh_sim::crew::Post;
    // The data's radio room (compartment 1, two places, two radiomen in every roster):
    // its first man the sound man, the second the radioman (A?); each post empty
    // without its man or with him dead, and his orders refused with his own line.
    let r = rules();
    let roster = (0..2)
        .map(|_| RosterEntry {
            member: CrewMember::new("r", CrewType::PettyOfficer, 4, &r.rank(4)),
            compartment: Compartment::RadioRoom.id() as i64,
        })
        .collect();
    let mut w = world();
    w.state.crew.assign(w.boat, Crew::new(r, layout(), roster));
    run(&mut w, 1);
    assert!(c(&w).at_post(Post::Radio) && c(&w).at_post(Post::Sonar));
    let men = c(&w).members_in(Compartment::RadioRoom);
    drag(&mut w, men[1], Compartment::BowQuarters).unwrap();
    assert!(c(&w).at_post(Post::Sonar) && !c(&w).at_post(Post::Radio));
    let view = opensh_sim::crew::view(&w.state, w.boat).unwrap();
    assert_eq!(view.away, [Post::Radio]);
    assert_eq!(
        order(
            &mut w,
            Command::Report(opensh_sim::command::RadioReport::Weather)
        ),
        [CrewRefusal::PostEmpty(Post::Radio)]
    );
    // The sound man killed: his post empty too.
    w.state.crew.get_mut(w.boat).unwrap().kill(men[0]);
    assert!(!c(&w).at_post(Post::Sonar));
    assert_eq!(
        order(&mut w, Command::SonarPing { bearing: 0.0 }),
        [CrewRefusal::PostEmpty(Post::Sonar)]
    );
}

#[test]
fn guns_fire_only_when_crewed() {
    use opensh_sim::guns::{FireMode, GunCommand, GunStation};
    // The observer, 2026-12-13, confirmed in play: fire orders to an uncrewed gun are
    // refused (too few deck gun crew, flak not manned).
    let mut w = top_world(true);
    let fire = |station| {
        Command::Guns(GunCommand::Mode {
            station,
            mode: FireMode::FireAtWill,
        })
    };
    assert_eq!(
        order(&mut w, fire(GunStation::Deck)),
        [CrewRefusal::DeckGunNotCrewed]
    );
    assert_eq!(
        order(&mut w, fire(GunStation::Flak)),
        [CrewRefusal::FlakNotActive],
        "the officer's share alone does not work the flak"
    );
    assert_eq!(
        station(&w, GunStation::Deck).mode,
        FireMode::Hold,
        "unchanged"
    );
    assert_eq!(station(&w, GunStation::Flak).mode, FireMode::Hold);
    let men = c(&w).members_in(Compartment::BowQuarters);
    drag(&mut w, men[0], Compartment::Flak).unwrap();
    // A man there but too few to work it (a flak needing more than one man's share):
    // "Not enough crew for managing this flak, sir!" (661; the observer, 2026-12-14).
    let one = w.state.crew.get(w.boat).unwrap().rules.efficiency[0].intervals;
    w.state.crew.get_mut(w.boat).unwrap().rules.efficiency[0].intervals = [5.0, 6.0, 7.0];
    run(&mut w, 1);
    assert_eq!(
        order(&mut w, fire(GunStation::Flak)),
        [CrewRefusal::FlakCrewShort]
    );
    w.state.crew.get_mut(w.boat).unwrap().rules.efficiency[0].intervals = one;
    run(&mut w, 1);
    assert!(order(&mut w, fire(GunStation::Flak)).is_empty());
    assert_eq!(station(&w, GunStation::Flak).mode, FireMode::FireAtWill);
}

#[test]
fn a_fire_order_given_with_the_order_to_man_the_gun_stands() {
    use opensh_sim::guns::{FireMode, GunCommand, GunStation};
    // "Engage" from the spotting dialog mans the flak, targets and fires at will in one
    // batch: the fire order waits for the men instead of being refused.
    let mut w = top_world(true);
    let batch = |station| {
        [
            GunCommand::Man {
                station,
                manned: true,
            },
            GunCommand::Mode {
                station,
                mode: FireMode::FireAtWill,
            },
        ]
        .map(|g| Order {
            unit: w.boat,
            command: Command::Guns(g),
        })
    };
    let mut events = Vec::new();
    let orders = batch(GunStation::Flak);
    step(&mut w.state, &orders, &mut events);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, opensh_sim::SimEventKind::OrderRefused { .. })),
        "{events:?}"
    );
    assert_eq!(station(&w, GunStation::Flak).mode, FireMode::FireAtWill);
    // A fire order alone, the gun not sent for, is still refused.
    let fire = Command::Guns(GunCommand::Mode {
        station: GunStation::Deck,
        mode: FireMode::FireAtWill,
    });
    assert_eq!(order(&mut w, fire), [CrewRefusal::DeckGunNotCrewed]);
}

#[test]
fn a_double_click_mans_a_deck_station_from_the_quarters() {
    // The observer, 2026-12-13, screenshots: a double-click on "bridge" fills the bridge
    // (officer + every place, the watch-qualified man first) and sends the casing's crew
    // below; on "flak" one man goes to the flak and the watch goes below, the officer
    // staying.
    let mut w = top_world_with(
        true,
        &[(1, Qualification::Watch), (1, Qualification::Gunner)],
    );
    let quals = |w: &World, at: Compartment, q: Qualification| {
        c(w).members_in(at)
            .into_iter()
            .filter(|&i| c(w).members[usize::from(i)].has(q))
            .count()
    };
    let station = |w: &mut World, at: Compartment| {
        let r = crew::apply_command(&mut w.state, w.boat, CrewCommand::Station(at));
        run(w, 1);
        r
    };
    station(&mut w, Compartment::DeckGun).unwrap();
    assert_eq!(c(&w).status(Compartment::DeckGun).men, 3, "every place");
    assert_eq!(
        quals(&w, Compartment::DeckGun, Qualification::Gunner),
        1,
        "the gunner first"
    );
    assert_eq!(
        c(&w).members_in(Compartment::Bridge).len(),
        1,
        "the officer stays"
    );

    station(&mut w, Compartment::Bridge).unwrap();
    assert_eq!(c(&w).status(Compartment::Bridge).men, 5, "officer + four");
    assert_eq!(quals(&w, Compartment::Bridge, Qualification::Watch), 1);
    assert_eq!(
        c(&w).status(Compartment::DeckGun).men,
        0,
        "the casing's crew went below"
    );

    station(&mut w, Compartment::Flak).unwrap();
    assert_eq!(c(&w).status(Compartment::Flak).men, 1);
    assert_eq!(
        c(&w).members_in(Compartment::Bridge).len(),
        1,
        "the watch went below"
    );
    let officer = c(&w).members_in(Compartment::Bridge)[0];
    assert_eq!(
        c(&w).members[usize::from(officer)].crew_type,
        CrewType::Officer
    );

    // Not when dived.
    set_depth(&mut w, 30.0);
    assert_eq!(
        crew::apply_command(
            &mut w.state,
            w.boat,
            CrewCommand::Station(Compartment::Bridge)
        ),
        Err(CrewRefusal::Submerged)
    );
}

#[test]
fn the_watch_officer_holds_his_post_below_and_goes_back_up() {
    use opensh_sim::crew::Post;
    // The watch officer goes below with the watch on a dive and keeps his post (his
    // portrait stays lit in the original, the observer, 2026-12-14); surfaced he goes
    // back up first.
    let r = rules();
    let mut member = CrewMember::new("wo", CrewType::Officer, 2, &r.rank(2));
    member.post = Post::Watch.index().unwrap();
    let mut roster = vec![RosterEntry {
        member,
        compartment: Compartment::Bridge.id() as i64,
    }];
    for _ in 0..8 {
        roster.push(RosterEntry {
            member: CrewMember::new("s", CrewType::Sailor, 0, &r.rank(0)),
            compartment: Compartment::BowQuarters.id() as i64,
        });
    }
    let mut w = world();
    w.state.crew.assign(w.boat, Crew::new(r, layout(), roster));
    run(&mut w, 1);
    let wo = c(&w)
        .members
        .iter()
        .position(|m| Some(m.post) == Post::Watch.index())
        .unwrap();
    assert!(c(&w).at_post(Post::Watch));
    set_depth(&mut w, 30.0);
    assert_ne!(c(&w).members[wo].compartment, Some(Compartment::Bridge));
    assert!(c(&w).at_post(Post::Watch), "below, still at his post");
    set_depth(&mut w, 0.0);
    assert_eq!(c(&w).members[wo].compartment, Some(Compartment::Bridge));
    assert!(c(&w).at_post(Post::Watch));
}

#[test]
fn silent_running_caps_at_ahead_slow_and_stops_reloads() {
    use opensh_sim::command::EngineOrder;
    // The stock manual, p. 29: rigging for silent running sets Ahead Slow, which stays the
    // maximum; torpedo loading stops (repairs: `damage` tests).
    let mut w = world();
    let telegraph = |w: &World| w.state.physics.helm(w.boat).telegraph;
    assert!(order(&mut w, Command::Telegraph(EngineOrder::Flank)).is_empty());
    assert_eq!(telegraph(&w), EngineOrder::Flank);
    assert!(opensh_sim::weapons::reload_rates(&w.state, w.boat)[0] > 0.0);
    assert!(order(&mut w, Command::SilentRunning(true)).is_empty());
    assert_eq!(telegraph(&w), EngineOrder::Slow, "rigging rings Ahead Slow");
    assert!(order(&mut w, Command::Telegraph(EngineOrder::Full)).is_empty());
    assert_eq!(telegraph(&w), EngineOrder::Slow, "nothing above Ahead Slow");
    assert!(order(&mut w, Command::Telegraph(EngineOrder::FullAstern)).is_empty());
    assert_eq!(telegraph(&w), EngineOrder::SlowAstern);
    assert_eq!(
        opensh_sim::weapons::reload_rates(&w.state, w.boat),
        [0.0; 2]
    );
    // Secured: the telegraph free again, the reloads going.
    assert!(order(&mut w, Command::SilentRunning(false)).is_empty());
    assert!(order(&mut w, Command::Telegraph(EngineOrder::Full)).is_empty());
    assert_eq!(telegraph(&w), EngineOrder::Full);
    assert!(opensh_sim::weapons::reload_rates(&w.state, w.boat)[0] > 0.0);
}

#[test]
fn recharge_and_the_snorkel_need_their_depth() {
    // The stock manual, p. 28: recharge mode only surfaced or snorkelling, the snorkel at
    // its depth or shallower (the class's `SnorkelDepth`, here 10 m; the keel 1 m below it
    // still counts).
    let mut w = world();
    assert!(order(&mut w, Command::Propulsion { recharge: true }).is_empty());
    set_depth(&mut w, 30.0);
    assert_eq!(
        order(&mut w, Command::Propulsion { recharge: true }),
        [CrewRefusal::RechargeSubmerged]
    );
    assert!(order(&mut w, Command::Propulsion { recharge: false }).is_empty());
    assert_eq!(
        order(&mut w, Command::Snorkel(true)),
        [CrewRefusal::SnorkelNotAvailable]
    );
    assert!(
        order(&mut w, Command::Snorkel(false)).is_empty(),
        "lowering"
    );
    // At snorkel depth (keel 10.5 m): raised.
    let datum = SubmarineParams::default().depths.keel;
    set_depth(&mut w, 10.5 - datum);
    assert!(order(&mut w, Command::Snorkel(true)).is_empty());
    // A fit without a snorkel: not available at any depth.
    w.state.fit = Some(opensh_sim::fit::BoatFit::default());
    assert_eq!(
        order(&mut w, Command::Snorkel(true)),
        [CrewRefusal::SnorkelNotAvailable]
    );
}

/// A crash dive with men at the guns and on the bridge is not held (the dive itself and
/// its timing: `air::a_crash_dive_with_gun_crews_on_deck_starts_at_once`,
/// `physics::the_recorded_crash_dive_with_and_without_guns_manned`); as she goes under
/// they all go below with no loss, their places empty, and nobody may be sent up again
/// while she is down (the data's line 715; the observer, 2026-12-14).
#[test]
fn a_crash_dive_takes_the_deck_crews_below_as_she_goes_under() {
    let mut w = top_world(true);
    let men = c(&w).members_in(Compartment::BowQuarters);
    drag(&mut w, men[0], Compartment::DeckGun).unwrap();
    drag(&mut w, men[1], Compartment::DeckGun).unwrap();
    drag(&mut w, men[2], Compartment::Flak).unwrap();
    let alive = |w: &World| c(w).members.iter().filter(|m| m.alive()).count();
    let before = alive(&w);
    let below = c(&w).status(Compartment::BowQuarters).men;
    let on_deck = |w: &World| {
        [Compartment::Bridge, Compartment::DeckGun, Compartment::Flak].map(|at| c(w).status(at).men)
    };
    assert_eq!(on_deck(&w), [1, 2, 1]);
    assert!(order(&mut w, Command::CrashDive).is_empty(), "not held");
    // Still up: the men stay at their posts until she goes under.
    run(&mut w, 20);
    assert!(SubmarineParams::surfaced(&w.state.bodies[w.boat.index()]));
    assert_eq!(on_deck(&w), [1, 2, 1]);
    // Under: everyone below at once.
    w.state.bodies[w.boat.index()].position.y = -3.0;
    run(&mut w, 1);
    assert_eq!(on_deck(&w), [0, 0, 0], "everyone below");
    assert_eq!(alive(&w), before, "no loss");
    assert_eq!(c(&w).status(Compartment::BowQuarters).men, below + 4);
    for at in [Compartment::DeckGun, Compartment::Flak, Compartment::Bridge] {
        assert_eq!(
            crew::apply_command(&mut w.state, w.boat, CrewCommand::Station(at)),
            Err(CrewRefusal::Submerged),
            "{at:?}"
        );
    }
}

#[test]
fn the_crew_on_deck_are_men_of_the_quarters() {
    use opensh_sim::fittings::{DECK_MEN_WITHOUT_FIGURES, Fitting};
    let mut w = world();
    let boat = w.boat;
    let order = |up| Order {
        unit: boat,
        command: Command::Fitting {
            fitting: Fitting::CrewOnDeck,
            up,
        },
    };
    let up = order(true);
    step(&mut w.state, &[up], &mut Vec::new());
    run(&mut w, 2);
    let deck = c(&w).on_deck().to_vec();
    // No officer in the quarters: only the men come up.
    assert_eq!(deck.len(), usize::from(DECK_MEN_WITHOUT_FIGURES[1]));
    for &m in &deck {
        assert_eq!(
            c(&w).members[usize::from(m)].compartment,
            Some(Compartment::BowQuarters)
        );
    }
    let down = order(false);
    step(&mut w.state, &[down], &mut Vec::new());
    run(&mut w, 2);
    assert!(c(&w).on_deck().is_empty());
}
