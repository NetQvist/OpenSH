//! Attack stations end to end through the scripted loop (`tdc …` orders): lock, notepad,
//! stadimeter, speed clock, send and fire along the TDC's solution, on a synthetic scenario
//! (no data needed); `real_attack_*` play the built-in slice scenario on the stock data.

use std::f64::consts::PI;

use glam::DVec3;
use opensh::script;
use opensh::session::{Session, load_scenario, open_vfs};
use opensh_hud::recognition_ui::{RecognitionBook, ShipPage};
use opensh_sim::mission::Scenario;
use opensh_sim::physics::{HullDims, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::weapons::{Guidance, KNOT, SubmarineFit, TorpedoParams};
use opensh_sim::{Body, Side, SimEventKind, SimState, Snapshot, UnitClass, UnitId, UnitKind};
use opensh_testkit::stock_root;

const MAST: f64 = 25.0;

fn torpedo_class() -> UnitClass {
    UnitClass {
        name: "G7e".into(),
        model: String::new(),
        params: ClassParams::Torpedo(TorpedoParams {
            speeds: vec![(30.0 * KNOT, 5000.0)],
            guidance: Guidance::Straight,
            ..TorpedoParams::default()
        }),
    }
}

/// The boat at the origin heading north, stopped; a merchant 1.6 km off the starboard bow
/// steaming west at 8 kn.
fn scenario() -> Scenario {
    let mut state = SimState::new(5);
    let mut sub = SubmarineParams::default();
    sub.ship.hull = HullDims {
        length: 67.0,
        beam: 6.0,
        draught: 4.8,
    };
    let boat = state.add_class(UnitClass {
        name: "TestBoat".into(),
        model: String::new(),
        params: ClassParams::Submarine(sub),
    });
    state.weapons.register_fit(
        "TestBoat",
        SubmarineFit {
            unit: "boat".into(),
            class_name: "TestBoat".into(),
            fore_tubes: 4,
            aft_tubes: 1,
            kinds: vec![torpedo_class()],
            tubes: vec![Some(0); 5],
            fore_reserve: vec![0; 6],
            aft_reserve: vec![0],
            fore_external: vec![],
            aft_external: vec![],
            fore_reload_seconds: 600.0,
            aft_reload_seconds: 600.0,
            transfer_seconds: 396.0,
            eject_seconds: opensh_sim::weapons::EJECT_SECONDS,
            salvos: Vec::new(),
            slots: Default::default(),
        },
    );
    let ship = state.add_class(UnitClass {
        name: "Freighter".into(),
        model: String::new(),
        params: ClassParams::Ship(ShipParams {
            hull: HullDims {
                length: 120.0,
                beam: 16.0,
                draught: 7.0,
            },
            mast: Some(MAST),
            ..ShipParams::default()
        }),
    });
    state.spawn(
        "Boat",
        UnitKind::Submarine,
        Side::Axis,
        boat,
        true,
        Body::default(),
    );
    state.spawn(
        "Merchant",
        UnitKind::Ship,
        Side::Allies,
        ship,
        false,
        Body {
            position: DVec3::new(900.0, 0.0, -1300.0),
            heading: 1.5 * PI,
            speed: 8.0 * KNOT,
            ..Body::default()
        },
    );
    Scenario {
        state,
        start_utc: (1941, 6, 1, 12, 0, 0),
        clock_offset_h: 0,
        origin_lat_lon: (50.0, -20.0),
        title: String::new(),
        weather: Default::default(),
        report: Default::default(),
    }
}

fn book() -> RecognitionBook {
    RecognitionBook::from_pages(vec![ShipPage {
        class: "Freighter".into(),
        merchant: true,
        length: 120.0,
        beam: 16.0,
        draught: 7.0,
        mast: MAST,
        mast_estimated: false,
        tonnage: 5000.0,
        max_speed: 6.0,
        silhouette: String::new(),
        source: String::new(),
    }])
}

/// The entries of `script` still to come at the session's tick: a second `Session::run` with
/// the whole script would give the entries already done again at once.
fn rest(session: &Session, script: &[script::ScriptEntry]) -> Vec<script::ScriptEntry> {
    script
        .iter()
        .filter(|e| e.at >= session.state.tick)
        .cloned()
        .collect()
}

fn hit(session: &Session, target: UnitId) -> bool {
    session
        .events
        .iter()
        .any(|e| matches!(e.kind, SimEventKind::TorpedoHit { target: t, .. } if t == target))
}

/// Holds the merchant's speed and course (no AI route in the synthetic scenario).
fn keep_going(session: &mut Session) {
    use opensh_sim::{Command, Order};
    let orders = [
        Order {
            unit: UnitId(1),
            command: Command::Speed(8.0 * KNOT),
        },
        Order {
            unit: UnitId(1),
            command: Command::Course(1.5 * PI),
        },
    ];
    let mut events = Vec::new();
    opensh_sim::step(&mut session.state, &orders, &mut events);
}

/// Assisted targeting (the default realism): the lock gives the bearing; the card's tick
/// (`tdc send`) feeds the crew's estimate to the TDC (observed by an agent playing the
/// original stock game, 2026-12-12: shots aimed with the lock alone missed).
#[test]
fn attack_assisted_lock_tick_and_fire_hits() {
    let mut session = Session::new(scenario()).unwrap();
    keep_going(&mut session);
    let s = script::parse("t=30:tdc lock; t=30:tdc send; t=31:tdc fire").unwrap();
    session.run(&s, 300 * 20, |_| 0.0);
    assert!(hit(&session, UnitId(1)), "{}", session.dump());
}

/// The boat stopped heading north; a merchant crossing 500 m ahead from left to right at
/// 7 kn (the observed sinking run). Ticked card: hit; lock without the tick (the TDC keeps
/// its zero inputs and fires along the lock bearing): miss.
fn crossing_at_500m() -> Scenario {
    let mut sc = scenario();
    let b = &mut sc.state.bodies[1];
    b.position = DVec3::new(-60.0, 0.0, -500.0);
    b.heading = 0.5 * PI;
    b.speed = 7.0 * KNOT;
    sc
}

fn keep_crossing(session: &mut Session) {
    use opensh_sim::{Command, Order};
    let orders = [
        Order {
            unit: UnitId(1),
            command: Command::Speed(7.0 * KNOT),
        },
        Order {
            unit: UnitId(1),
            command: Command::Course(0.5 * PI),
        },
    ];
    let mut events = Vec::new();
    opensh_sim::step(&mut session.state, &orders, &mut events);
}

#[test]
fn attack_ticked_card_hits_a_7_knot_crossing_ship_at_500_m() {
    let mut session = Session::new(crossing_at_500m()).unwrap();
    keep_crossing(&mut session);
    let s = script::parse("t=10:tdc lock; t=11:tdc send; t=12:tdc fire").unwrap();
    session.run(&s, 120 * 20, |_| 0.0);
    assert!(hit(&session, UnitId(1)), "{}", session.dump());
}

#[test]
fn attack_unticked_card_misses_a_7_knot_crossing_ship_at_500_m() {
    let mut session = Session::new(crossing_at_500m()).unwrap();
    keep_crossing(&mut session);
    let s = script::parse("t=10:tdc lock; t=12:tdc fire").unwrap();
    session.run(&s, 120 * 20, |_| 0.0);
    let fired = session
        .events
        .iter()
        .any(|e| matches!(e.kind, SimEventKind::TorpedoFired { .. }));
    assert!(fired, "{}", session.dump());
    assert!(!hit(&session, UnitId(1)), "{}", session.dump());
}

#[test]
fn attack_manual_stadimeter_clock_send_fire_hits() {
    let mut scenario = scenario();
    scenario.state.tdc.config.manual_targeting = true;
    let mut session = Session::new(scenario).unwrap();
    session.attack.book = book();
    keep_going(&mut session);
    let s = script::parse(
        "t=29:tdc lock; \
         t=30:tdc page 0; t=30:tdc identify; t=30:tdc stadimeter; t=30:tdc clock; \
         t=60:tdc stadimeter; t=60:tdc clock; \
         t=61:tdc send; t=62:tdc fire",
    )
    .unwrap();
    session.run(&s, 61 * 20 + 5, |_| 0.0);
    let tdc = Snapshot::capture(&session.state)
        .player
        .unwrap()
        .tdc
        .unwrap();
    let note = session.attack.notepad;
    assert!((note.mast.unwrap() - MAST).abs() < 1e-9);
    assert!(
        (note.speed.unwrap() / KNOT - 8.0).abs() < 0.3,
        "clock speed {:?}",
        note.speed.map(|s| s / KNOT)
    );
    assert!((tdc.tdc.target_speed / KNOT - 8.0).abs() < 0.3, "{tdc:?}");
    assert!(tdc.solution.is_some_and(|s| s.gyro_ok && s.range_ok));
    let s = rest(&session, &s);
    session.run(&s, 240 * 20, |_| 0.0);
    assert!(hit(&session, UnitId(1)), "{}", session.dump());
}

/// The slice scenario with manual targeting: identify the merchant in the recognition
/// manual, stadimeter, clock its speed, send, and fire the electric torpedo of tube index 2.
/// The solution sent is within about 1° of the true intercept course. The electric torpedo
/// leaves no visible wake: a steam torpedo's wake can be sighted by the merchant's lookouts
/// and dodged (`simulation/ai.md`), which would test the dodge rather than the TDC chain.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_attack_slice_manual_hits_the_merchant() {
    use opensh_sim::tdc::solve::{self, Track};
    /// The tube (index) holding the electric torpedo.
    const TUBE: u8 = 2;
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let mut scenario = load_scenario(&vfs, None, "slice", 1).unwrap();
    scenario.state.tdc.config.manual_targeting = true;
    let mut session = Session::new(scenario).unwrap();
    session.attack.book = RecognitionBook::load(&vfs, "en");
    let snap = Snapshot::capture(&session.state);
    let merchant = snap
        .units
        .iter()
        .find(|u| u.kind == UnitKind::Ship)
        .unwrap();
    let page = session
        .attack
        .book
        .find(&merchant.class)
        .expect("merchant in the manual");
    let target = merchant.id;
    let s = script::parse(&format!(
        "t=0:telegraph stop; t=58:tdc lock; t=60:tdc page {page}; t=60:tdc identify; \
         t=60:tdc stadimeter; t=60:tdc clock; t=120:tdc stadimeter; t=120:tdc clock; \
         t=121:tdc tube {TUBE}; t=121:tdc send; t=122:tdc fire"
    ))
    .unwrap();
    let view_bearing = |_: &Snapshot| 45f64.to_radians();
    // Just after the send: the sent solution against the true intercept from the same tube.
    let sent_at = 121 * 20 + 10;
    session.run(&s, sent_at, view_bearing);
    let boat = session.state.player().expect("boat");
    let tube = &session.state.weapons.tubes(boat)[usize::from(TUBE)];
    println!("tube {TUBE}: {:?}", tube.loaded);
    assert!(
        tube.loaded.as_deref().is_some_and(|c| c.starts_with("G7e")),
        "an electric torpedo in tube {TUBE}: {:?}",
        tube.loaded
    );
    let view = opensh_sim::tdc::view(&session.state, boat).expect("TDC");
    let sent = view.solution.expect("a solution");
    let launch = opensh_sim::tdc::launch(&session.state, boat, TUBE, view.tdc.speed_setting)
        .expect("a loaded tube");
    let body = session.state.bodies[target.index()];
    let truth = solve::solve(
        &launch,
        &Track {
            position: solve::plane(body.position),
            velocity: solve::direction(body.heading) * body.speed,
        },
    )
    .expect("an intercept");
    let off = opensh_core::angle::wrap_pi(sent.course - truth.course).to_degrees();
    println!(
        "solution course {:.2}° (run {:.0} m), true intercept {:.2}° (run {:.0} m)",
        sent.course.to_degrees(),
        sent.run_distance,
        truth.course.to_degrees(),
        truth.run_distance
    );
    assert!(
        off.abs() <= 1.0,
        "the sent course is {off:.2}° off the intercept"
    );
    let s = rest(&session, &s);
    session.run(&s, 600 * 20 - sent_at, view_bearing);
    let dump = session.dump();
    println!("{dump}");
    assert!(hit(&session, target), "no hit:\n{dump}");
}

/// The card's tick on the stations: assisted, the crew's estimate of the contact under the
/// crosshair goes to the TDC as `TdcCommand::Estimate` (the card is filled before any
/// lock); manual, the notepad goes instead.
#[test]
fn attack_card_tick_sends_the_estimate_or_the_notepad() {
    use opensh::controls::FireControl;
    use opensh_hud::tdc_panel::{AttackAction, AttackContext, AttackUi, TargetPick};
    use opensh_sim::Command;
    use opensh_sim::tdc::TdcCommand;
    let mut session = Session::new(crossing_at_500m()).unwrap();
    keep_crossing(&mut session);
    session.run(&[], 5 * 20, |_| 0.0);
    let mut snap = Snapshot::capture(&session.state);
    let own = snap.unit(opensh_sim::UnitId(0)).unwrap().position;
    let t = snap.unit(opensh_sim::UnitId(1)).unwrap().position;
    let bearing = (t.x - own.x).atan2(own.z - t.z).rem_euclid(2.0 * PI);
    let ctx = AttackContext {
        snap: &snap,
        view_bearing: bearing,
        pick: TargetPick::Crosshair(Some(0.1)),
    };
    let mut ui = AttackUi::default();
    let mut fire = FireControl::default();
    let card = ui.card(&ctx);
    assert_eq!(card.target, Some(UnitId(1)), "{card:?}");
    let range = card.range.unwrap();
    assert!((range - (t - own).length()).abs() < 1.0, "{card:?}");
    assert!((card.speed.unwrap() - 7.0 * KNOT).abs() < 0.05, "{card:?}");
    let out = ui.apply(AttackAction::Send, &ctx, &mut fire);
    assert_eq!(
        out.commands,
        vec![Command::Tdc(TdcCommand::Estimate(UnitId(1)))]
    );
    // Manual targeting: the card is the notepad, the tick sends it.
    snap.player.as_mut().unwrap().realism.manual_targeting = true;
    let ctx = AttackContext {
        snap: &snap,
        view_bearing: bearing,
        pick: TargetPick::Crosshair(Some(0.1)),
    };
    ui.apply(AttackAction::SetRange(800.0), &ctx, &mut fire);
    assert_eq!(ui.card(&ctx).range, Some(800.0));
    let out = ui.apply(AttackAction::Send, &ctx, &mut fire);
    assert!(
        out.commands
            .contains(&Command::Tdc(TdcCommand::Range(800.0))),
        "{:?}",
        out.commands
    );
    assert!(
        !out.commands
            .iter()
            .any(|c| matches!(c, Command::Tdc(TdcCommand::Estimate(_)))),
        "{:?}",
        out.commands
    );
}
