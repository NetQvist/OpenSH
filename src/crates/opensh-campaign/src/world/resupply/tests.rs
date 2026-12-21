use super::*;
use crate::layers::GroupCategory;
use crate::route::MotionState;
use crate::spawn::{GroupKey, SpawnUnit};

/// The per-type tables' index of a boat (0 II, 1 VII, 2 IX, 3 XXI).
const II: usize = 0;
const VII: usize = 1;
const IX: usize = 2;
const XXI: usize = 3;

fn june_1942() -> CampaignTime {
    CampaignTime::from_codes(19420601, 1200).unwrap()
}

#[test]
fn stock_tankers_refill_everything_but_repair_in_any_weather() {
    let rules = ResupplyRules::default();
    let mut s = ResupplyState::new(5);
    let t = june_1942();
    assert_eq!(s.tanker_check(&rules, t, 20.0, 3, II), Ok(()));
    let got = s.take_tanker(&rules, t);
    assert_eq!(
        got,
        TankerSupply {
            torpedoes: None,
            fuel: 1.0,
            hull: 0.0,
            ammunition: true
        }
    );
    assert_eq!(got.fuel_after(0.2), 1.0);
    assert_eq!(
        s.tanker_check(&rules, t.plus_minutes(60.0), 0.0, 0, VII),
        Ok(())
    );
    assert_eq!(
        (DockKind::SupplyShip.range_m(), rules.max_speed_kn),
        (300.0, 2.0)
    );
}

#[test]
fn a_supply_takes_its_time_and_is_interrupted() {
    let mut s = ResupplyState::new(1);
    let t = june_1942();
    assert_eq!(
        s.operation_step(Some("UT-1"), false, t),
        OperationStep::Idle
    );
    s.docked_at = Some("UT-1".into());
    s.start_operation("UT-1", t);
    assert_eq!(
        s.operation_step(Some("UT-1"), false, t.plus_minutes(10.0)),
        OperationStep::Going
    );
    assert_eq!(
        s.operation_step(Some("UT-1"), false, t.plus_minutes(SUPPLY_MINUTES as f64)),
        OperationStep::Completed("UT-1".into())
    );
    s.start_operation("UT-1", t);
    assert_eq!(
        s.operation_step(None, false, t.plus_minutes(5.0)),
        OperationStep::Interrupted
    );
    assert!(s.docked_at.is_none());
    s.start_operation("UT-1", t);
    assert_eq!(
        s.operation_step(Some("UT-1"), true, t.plus_minutes(5.0)),
        OperationStep::Interrupted,
        "an enemy breaks it off"
    );
    assert!(s.ask_beside(Some("UT-1"), false));
    assert!(!s.ask_beside(Some("UT-1"), false), "once");
    assert!(!s.ask_beside(None, false));
    assert!(s.ask_beside(Some("UT-1"), false));
}

/// The packs' refusals come in their order: the boat's type, then the days since the last
/// supply, then the weather (the heaviest fog or the wind rounded to whole m/s above 10).
#[test]
fn tanker_refusals_come_in_order() {
    let rules = ResupplyRules::pack();
    let t = june_1942();
    let mut s = ResupplyState::new(5);
    s.last_tanker = Some(t.plus_minutes(-3.0 * 1440.0));
    // Every refusal at once: the type comes first, then the days, then the weather.
    assert_eq!(
        s.tanker_check(&rules, t, 20.0, 3, II),
        Err(DockRefusal::BoatType)
    );
    assert_eq!(
        s.tanker_check(&rules, t, 20.0, 3, VII),
        Err(DockRefusal::Repeated)
    );
    s.last_tanker = None;
    assert_eq!(
        s.tanker_check(&rules, t, 20.0, 3, VII),
        Err(DockRefusal::Weather)
    );
    // Types: only VII and IX.
    assert_eq!(
        s.tanker_check(&rules, t, 0.0, 0, XXI),
        Err(DockRefusal::BoatType)
    );
    assert_eq!(s.tanker_check(&rules, t, 0.0, 0, IX), Ok(()));
    assert_eq!(s.tanker_check(&rules, t, 0.0, 0, VII), Ok(()));
    // Weather: the heaviest fog, or more than 10 m/s once rounded.
    let weather = |wind, fog| s.tanker_check(&rules, t, wind, fog, VII);
    assert_eq!(weather(2.0, TANKER_FOG_LEVEL), Err(DockRefusal::Weather));
    assert_eq!(weather(10.0, TANKER_FOG_LEVEL - 1), Ok(()));
    assert_eq!(weather(10.4, 0), Ok(()));
    assert_eq!(weather(10.5, 0), Err(DockRefusal::Weather));
    assert_eq!(weather(11.0, 0), Err(DockRefusal::Weather));
    // The lines are the data's.
    let texts = WorldTexts::from_table(opensh_formats::menu::StringTable::parse(
        b"[STRINGS]\n4831=Weather\n4832=Again\n4833=Type\n",
    ));
    let lines: Vec<String> = [
        DockRefusal::BoatType,
        DockRefusal::Repeated,
        DockRefusal::Weather,
    ]
    .iter()
    .map(|r| r.text(&texts))
    .collect();
    assert_eq!(lines, ["Type", "Again", "Weather"]);
}

/// Thirteen calendar days after a supply the U-tanker refuses; fourteen days on it supplies
/// again (a leap-year February counts its 29th).
#[test]
fn thirteen_days_refused_fourteen_allowed() {
    let rules = ResupplyRules::pack();
    let t = CampaignTime::from_codes(19440220, 1200).unwrap();
    let mut s = ResupplyState::new(2);
    s.take_tanker(&rules, t);
    let on = |date| CampaignTime::from_codes(date, 1200).unwrap();
    assert_eq!(
        s.tanker_check(&rules, on(19440304), 0.0, 0, VII),
        Err(DockRefusal::Repeated),
        "13 days"
    );
    assert_eq!(
        s.tanker_check(&rules, on(19440304).plus_minutes(1439.0), 0.0, 0, VII),
        Err(DockRefusal::Repeated),
        "a minute short of 14 days"
    );
    assert_eq!(s.tanker_check(&rules, on(19440305), 0.0, 0, VII), Ok(()));
    // The profile's own days.
    let week = ResupplyRules {
        tanker_min_days: 7.0,
        ..rules
    };
    assert_eq!(s.tanker_check(&week, on(19440227), 0.0, 0, VII), Ok(()));
}

/// Fuel is added (30 % of the tanks), capped at full, never a floor: 50 % becomes 80 %, 90 %
/// becomes 100 %.
#[test]
fn tanker_fuel_is_added_and_capped() {
    let rules = ResupplyRules::pack();
    let mut s = ResupplyState::new(3);
    let got = s.take_tanker(&rules, june_1942());
    assert_eq!(got.fuel, 0.3);
    assert!((got.fuel_after(0.5) - 0.8).abs() < 1e-12);
    assert_eq!(got.fuel_after(0.9), 1.0);
    assert!((got.fuel_after(0.0) - 0.3).abs() < 1e-12);
    assert_eq!(got.fuel_after(1.0), 1.0);
    assert!(!got.ammunition);
}

/// The hull share is a whole percent from 5 to 20 of the maximum and the torpedoes 1 to 4,
/// each drawn evenly; the same seed and time give the same draws.
#[test]
fn tanker_draws_cover_their_ranges() {
    let rules = ResupplyRules::pack();
    let t = june_1942();
    let mut hull = std::collections::BTreeSet::new();
    let mut torpedoes = std::collections::BTreeSet::new();
    for seed in 0..400 {
        let got = ResupplyState::new(seed).take_tanker(&rules, t.plus_minutes(seed as f64));
        let percent = got.hull * 100.0;
        assert!((percent - percent.round()).abs() < 1e-9, "{percent}");
        hull.insert(percent.round() as u32);
        torpedoes.insert(got.torpedoes.unwrap());
    }
    assert_eq!(hull, (5..=20).collect());
    assert_eq!(torpedoes, (1..=4).collect());
    let a = ResupplyState::new(9).take_tanker(&rules, t);
    let b = ResupplyState::new(9).take_tanker(&rules, t);
    assert_eq!(a, b);
}

/// A U-tanker's torpedoes go only into empty places among the first four of the bow room's
/// store: a full place keeps its torpedo, the fifth place and the stern room stay empty.
#[test]
fn tanker_torpedoes_fill_only_empty_places_one_to_four() {
    use opensh_sim::UnitId;
    use opensh_sim::state::{ClassParams, UnitClass};
    use opensh_sim::weapons::{StoreSlots, SubmarineFit, TANKER_PLACES, WeaponsState};
    let torpedo = |name: &str, type_index| UnitClass {
        name: name.into(),
        model: String::new(),
        params: ClassParams::Torpedo(opensh_sim::weapons::TorpedoParams {
            type_index,
            ..Default::default()
        }),
    };
    let fit = SubmarineFit {
        unit: "boat".into(),
        class_name: "Boat".into(),
        fore_tubes: 1,
        aft_tubes: 0,
        kinds: vec![torpedo("Steam", 1), torpedo("Electric", 2)],
        tubes: vec![Some(1)],
        // Place 1 holds an electric torpedo; places 2 to 5 are empty.
        fore_reserve: vec![1],
        aft_reserve: vec![],
        fore_external: vec![],
        aft_external: vec![],
        fore_reload_seconds: 600.0,
        aft_reload_seconds: 600.0,
        transfer_seconds: 396.0,
        eject_seconds: 1.0,
        salvos: Vec::new(),
        slots: StoreSlots {
            fore_intern: 5,
            aft_intern: 2,
            ..Default::default()
        },
    };
    let mut w = WeaponsState::default();
    w.register_fit("Boat", fit);
    w.on_spawn(
        UnitId(0),
        &UnitClass {
            name: "Boat".into(),
            model: String::new(),
            params: ClassParams::Submarine(Default::default()),
        },
    );
    let before = w.stores(UnitId(0)).fore_reserve;
    let full = before[..TANKER_PLACES]
        .iter()
        .filter(|p| p.is_some())
        .count();
    assert_eq!(full, 1);
    // Four handed over, three empty places among the first four: three go in.
    assert_eq!(
        w.restock_tanker(UnitId(0), 4, Some("steam")),
        TANKER_PLACES - full
    );
    let after = w.stores(UnitId(0));
    for (i, (b, a)) in before.iter().zip(&after.fore_reserve).enumerate() {
        match i {
            _ if b.is_some() => assert_eq!(a, b, "place {} keeps its torpedo", i + 1),
            0..TANKER_PLACES => assert_eq!(*a, Some(1), "place {}", i + 1),
            _ => assert_eq!(*a, None, "place {} stays empty", i + 1),
        }
    }
    assert!(after.aft_reserve.iter().all(Option::is_none));
    assert_eq!(
        w.restock_tanker(UnitId(0), 4, None),
        0,
        "no empty place left"
    );
}

fn unit(name: &str, class: &str, type_code: i64, kind: UnitKind, side: i64) -> SpawnUnit {
    SpawnUnit {
        name: name.into(),
        class: class.into(),
        type_code,
        kind,
        origin: "German".into(),
        side,
        file_side: side,
        escort: false,
        docked: false,
        position: WorldPos::from_mission(0.0, 0.0, -200.0),
        heading_deg: 0.0,
        speed_kn: 0.0,
        crew_rating: 3,
        cfg_date: 19380101,
        cargo_ext: -1,
        cargo_int: -1,
        loadout: None,
        station: (0.0, 0.0),
    }
}

fn standalone(layer: Layer, index: u32, u: SpawnUnit, east: f64) -> SpawnGroup {
    let position = WorldPos::from_mission(east, 0.0, u.position.0.y);
    SpawnGroup {
        key: GroupKey {
            layer,
            index,
            instance: 0,
        },
        name: u.name.clone(),
        standalone: true,
        category: GroupCategory::Sea,
        started: june_1942(),
        position,
        course_deg: 0.0,
        speed_kn: 0.0,
        state: MotionState::Stopped,
        command: 0,
        units: vec![SpawnUnit { position, ..u }],
        route: Vec::new(),
        delete_on_last_waypoint: false,
        report_pos: (-1, 0),
        unresolved_units: 0,
    }
}

/// A U-tanker is known by its class and type alone: the scripted layer's `NavalBase` units of
/// `Type` 407 and the U-tanker submarine classes, whatever their names and whatever the dock
/// line reads in the player's language. A land base is no U-tanker.
#[test]
fn tankers_are_known_by_class_in_every_language() {
    let groups = [
        standalone(
            Layer::Land,
            0,
            unit("Lorient", SUPPLY_SHIP_CLASS, 407, UnitKind::Land, 2),
            5000.0,
        ),
        standalone(
            Layer::Scripted,
            7,
            unit("U-459", SUPPLY_SHIP_CLASS, 407, UnitKind::Land, 2),
            9000.0,
        ),
        // Named without the usual prefix: still a U-tanker by class and type.
        standalone(
            Layer::Scripted,
            8,
            unit("Milch Cow", SUPPLY_SHIP_CLASS, 407, UnitKind::Land, 2),
            12_000.0,
        ),
        standalone(
            Layer::Scripted,
            9,
            unit("UT-461", "SSTypeXIV", 200, UnitKind::Submarine, 2),
            14_000.0,
        ),
        // The base class with another type: no supply unit, whatever its name.
        standalone(
            Layer::Scripted,
            10,
            unit("U-Other", SUPPLY_SHIP_CLASS, 0, UnitKind::Land, 2),
            15_000.0,
        ),
    ];
    assert!(is_tanker("Resupply Uboat") && is_tanker("sstypexiv") && !is_tanker("SSTypeVIIC"));
    let points = supply_points(&groups, 2, "German");
    let kinds: Vec<(&str, DockKind, bool)> = points
        .iter()
        .map(|p| (p.name.as_str(), p.kind, p.kind.tanker()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("Lorient", DockKind::Base, false),
            ("U-459", DockKind::SupplyShip, true),
            ("Milch Cow", DockKind::SupplyShip, true),
            ("UT-461", DockKind::Tanker, true),
        ]
    );
    // The end page names the scripted U-tanker before the land base in reach.
    let base = end_page_base(&points, WorldPos::ORIGIN, 25_000.0).unwrap();
    assert_eq!((base.name.as_str(), base.kind.tanker()), ("U-459", true));
    // The dock line in English, German and French: the same U-tanker, the same supply.
    let rules = ResupplyRules::pack();
    for (line, prompt) in [
        (&b"151=Dock at: %s\n"[..], "Dock at: U-459"),
        (&b"151=Anlegen in: %s\n"[..], "Anlegen in: U-459"),
        (&b"151=Accoster \xe0 : %s\n"[..], "Accoster \u{e0} : U-459"),
    ] {
        let mut table = b"[STRINGS]\n575=C\n576=R\n".to_vec();
        table.extend_from_slice(line);
        let texts = WorldTexts::from_table(opensh_formats::menu::StringTable::parse(&table));
        assert!(dock_prompt(&texts, &base.name).starts_with(prompt));
        let mut s = ResupplyState::new(4);
        let outcome = s.end_page_tanker(
            &rules,
            Some(&base.name)
                .filter(|_| base.kind.tanker())
                .map(|n| n.as_str()),
            june_1942(),
            (4.0, 0),
            VII,
        );
        assert!(matches!(outcome, TankerOutcome::Supplied(_)), "{prompt}");
    }
    // Out of reach of every base: none.
    assert!(
        end_page_base(
            &points,
            WorldPos::from_mission(0.0, 60_000.0, 0.0),
            25_000.0
        )
        .is_none()
    );
}

/// The end page's U-tanker supplies once in each reach; a refusal is said once and the checks
/// run again (the weather clears: it supplies); out of reach and back again within the days:
/// refused for the days.
#[test]
fn the_end_page_tanker_supplies_once_and_says_a_refusal_once() {
    let rules = ResupplyRules::pack();
    let t = june_1942();
    let mut s = ResupplyState::new(6);
    let at = |s: &mut ResupplyState, name, minutes: f64, wind| {
        s.end_page_tanker(&rules, name, t.plus_minutes(minutes), (wind, 0), VII)
    };
    assert_eq!(at(&mut s, None, 0.0, 0.0), TankerOutcome::Quiet);
    assert_eq!(
        at(&mut s, Some("U-459"), 1.0, 14.0),
        TankerOutcome::Refused(DockRefusal::Weather)
    );
    assert_eq!(
        at(&mut s, Some("U-459"), 2.0, 14.0),
        TankerOutcome::Quiet,
        "once"
    );
    let TankerOutcome::Supplied(got) = at(&mut s, Some("U-459"), 3.0, 6.0) else {
        panic!("the wind dropped: supplied");
    };
    assert!((1..=4).contains(&got.torpedoes.unwrap()));
    assert_eq!(s.last_tanker, Some(t.plus_minutes(3.0)));
    assert_eq!(at(&mut s, Some("U-459"), 4.0, 6.0), TankerOutcome::Quiet);
    // Another U-tanker in reach the next day: the days rule.
    assert_eq!(
        at(&mut s, Some("UT-461"), 1440.0, 6.0),
        TankerOutcome::Refused(DockRefusal::Repeated)
    );
    assert_eq!(at(&mut s, None, 1500.0, 6.0), TankerOutcome::Quiet);
    assert!(s.tanker.is_none());
    assert_eq!(s.supplies, 1);
}

/// Faithful (the extra `mid_patrol_refit` off): a port's dock prompt only ends the patrol or
/// lets it go on, unrefitted; a supply ship alongside and a U-tanker submarine are no docking
/// at all (a U-tanker supplies from the end page). OpenSH+ (on): a port or a supply ship
/// refits the boat in full and the patrol goes on.
#[test]
fn faithful_docking_ends_the_patrol_and_the_extra_refits() {
    use DockKind::*;
    let faithful: Vec<(DockKind, bool, bool, bool)> = [Base, ForeignPort, SupplyShip, Tanker]
        .iter()
        .map(|&k| (k, k.docks(false), k.refits(false), k.ends_patrol()))
        .collect();
    assert_eq!(
        faithful,
        [
            (Base, true, false, true),
            (ForeignPort, true, false, true),
            (SupplyShip, false, false, false),
            (Tanker, false, false, false),
        ]
    );
    let plus: Vec<(DockKind, bool, bool)> = [Base, ForeignPort, SupplyShip, Tanker]
        .iter()
        .map(|&k| (k, k.docks(true), k.refits(true)))
        .collect();
    assert_eq!(
        plus,
        [
            (Base, true, true),
            (ForeignPort, true, true),
            (SupplyShip, true, true),
            (Tanker, false, false),
        ]
    );
}

/// After a patrol ended at a foreign port, and after one that met a U-tanker, the next
/// patrol's orders are sensible: a grid of the flotilla's and its base.
#[test]
fn the_next_patrol_after_a_foreign_port_has_the_flotillas_orders() {
    use crate::career::PatrolTracker;
    use crate::career::tests::data;
    use crate::radio::RadioSchedule;
    let d = data();
    let mut c = d.new_career("K", 0, 0, vec![true; 17], 3).unwrap();
    let orders = c.orders.clone().unwrap();
    let flotilla_grids = |o: &crate::career::PatrolOrders| !o.grid.is_empty();
    for ended_at in ["Cadiz", "U-459"] {
        let mut t = PatrolTracker::new(c.orders.clone().unwrap(), RadioSchedule::default());
        // "Dock at" the port: the patrol's base is the port (as the career's request sets it).
        t.orders.base_name = ended_at.into();
        let end = t.orders.start.plus_minutes(20.0 * 1440.0);
        let rec = d.finish_patrol(&mut c, &t, end, 0.8, false);
        assert_eq!(rec.base, ended_at);
        let next = c.orders.clone().expect("the next patrol's orders");
        assert!(flotilla_grids(&next), "{ended_at}: {next:?}");
        assert_eq!(next.base_name, orders.base_name, "{ended_at}");
        assert!(next.number > rec.number);
    }
}

#[test]
fn the_prompt_comes_after_a_minute_beside_and_once() {
    let mut s = ResupplyState::new(1);
    let t = june_1942();
    assert!(!s.beside(Some("UT-461"), t));
    assert!(
        !s.beside(Some("U-461"), t),
        "another point starts the wait again"
    );
    assert!(!s.beside(Some("UT-461"), t));
    assert!(s.beside(Some("UT-461"), t.plus_minutes(1.0)));
    s.docked_at = Some("UT-461".into());
    assert!(!s.beside(Some("UT-461"), t.plus_minutes(5.0)));
    assert!(!s.beside(None, t.plus_minutes(6.0)));
    assert!(s.docked_at.is_none() && s.alongside.is_none());
}

#[test]
fn texts_use_the_data_or_ours() {
    let texts = WorldTexts::from_table(opensh_formats::menu::StringTable::parse(
        b"[STRINGS]\n151=Alongside %s\n575=Go on\n576=Home\n4830=Supplied, %s torpedoes\n",
    ));
    assert_eq!(
        dock_prompt(&texts, "Cadiz"),
        "Alongside Cadiz (Go on / Home)"
    );
    let s = TankerSupply {
        torpedoes: Some(3),
        fuel: 0.3,
        hull: 0.1,
        ammunition: false,
    };
    assert_eq!(s.text(&texts, 2), "Supplied, 2 torpedoes");
    assert_eq!(DockRefusal::Repeated.text(&texts), "#4832");
}

/// The days between two U-tanker supplies run across patrols: a supply on day 10 of one
/// patrol is in the career's save, so the next patrol's U-tanker refuses before day 24.
#[test]
fn the_tanker_days_run_across_patrols() {
    let rules = ResupplyRules::pack();
    let t = june_1942();
    let day = |d: f64| t.plus_minutes(d * 24.0 * 60.0);
    let mut career = None;
    let mut first = ResupplyState::new(1);
    first.carry_last_tanker(&mut career);
    assert_eq!(career, None);
    assert!(matches!(
        first.end_page_tanker(&rules, Some("U-459"), day(10.0), (4.0, 0), VII),
        TankerOutcome::Supplied(_)
    ));
    first.carry_last_tanker(&mut career);
    assert_eq!(career, Some(day(10.0)));
    // The next patrol starts with a fresh state and the career's day.
    let mut second = ResupplyState::new(2);
    second.carry_last_tanker(&mut career);
    assert_eq!(
        second.end_page_tanker(&rules, Some("U-460"), day(20.0), (4.0, 0), VII),
        TankerOutcome::Refused(DockRefusal::Repeated)
    );
    assert_eq!(
        second.end_page_tanker(&rules, None, day(21.0), (4.0, 0), VII),
        TankerOutcome::Quiet
    );
    assert!(matches!(
        second.end_page_tanker(&rules, Some("U-460"), day(25.0), (4.0, 0), VII),
        TankerOutcome::Supplied(_)
    ));
    second.carry_last_tanker(&mut career);
    assert_eq!(career, Some(day(25.0)));
    // A later patrol state is not set back by an older career day.
    let mut older = Some(day(1.0));
    second.carry_last_tanker(&mut older);
    assert_eq!(
        (second.last_tanker, older),
        (Some(day(25.0)), Some(day(25.0)))
    );
}
