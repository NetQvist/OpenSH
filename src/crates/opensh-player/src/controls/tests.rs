use super::*;

fn player() -> PlayerView {
    PlayerView {
        id: opensh_sim::UnitId(0),
        telegraph: EngineOrder::Stop,
        ordered_course: None,
        ordered_depth: 20.0,
        rudder: 0.0,
        tubes: Vec::new(),
        ..PlayerView::default()
    }
}

#[test]
fn cycle_tube_selects_next_bow_or_stern() {
    // Four bow tubes and one stern tube.
    let sterns = [false, false, false, false, true];
    let mut f = FireControl::default();
    let seq: Vec<u8> = (0..6)
        .map(|_| {
            f.cycle_tube(&sterns, None);
            f.tube
        })
        .collect();
    assert_eq!(seq, vec![1, 2, 3, 4, 0, 1]);
    f.cycle_tube(&sterns, Some(true));
    assert_eq!(f.tube, 4, "Ctrl+Y: the stern tube");
    f.cycle_tube(&sterns, Some(true));
    assert_eq!(f.tube, 4, "only one stern tube");
    f.cycle_tube(&sterns, Some(false));
    assert_eq!(f.tube, 0, "Shift+Y: next bow tube, wrapping");
    f.cycle_tube(&[false; 4], Some(true));
    assert_eq!(f.tube, 0, "no stern tube: unchanged");
}

#[test]
fn tdc_fire_sends_settings_bearing_then_fire() {
    use opensh_sim::tdc::{Tdc, TdcView};
    let view = |lock| TdcView {
        tdc: Tdc {
            lock,
            ..Tdc::default()
        },
        aob: 0.0,
        solution: None,
        torpedo_speed: None,
        salvo_presets: Default::default(),
    };
    let mut p = player();
    let fc = FireControl::default();
    let at = |p: &PlayerView| {
        tdc_fire_commands(
            &Instruments {
                player: p,
                heading: 0.0,
                depth: 0.0,
                periscope_depth: opensh_sim::orders::PERISCOPE_DEPTH,
                view_bearing: 1.0,
            },
            &fc,
        )
    };
    assert!(at(&p).is_empty(), "no TDC, no orders");
    p.tdc = Some(view(None));
    let c = at(&p);
    assert_eq!(c.len(), 5);
    assert_eq!(c[3], Command::Tdc(TdcCommand::Bearing(1.0)));
    assert_eq!(c[4], Command::Tdc(TdcCommand::Fire));
    p.tdc = Some(view(Some(opensh_sim::UnitId(1))));
    assert!(
        !at(&p).contains(&Command::Tdc(TdcCommand::Bearing(1.0))),
        "lock aims"
    );
    // The optic input off: the bearing set by hand stands.
    let mut by_hand = view(None);
    by_hand.tdc.optic_input = false;
    p.tdc = Some(by_hand);
    let c = at(&p);
    assert_eq!(c.last(), Some(&Command::Tdc(TdcCommand::Fire)));
    assert!(
        !c.iter()
            .any(|c| matches!(c, Command::Tdc(TdcCommand::Bearing(_)))),
        "set by hand"
    );
}

/// The torpedo settings start as the TDC of the player's boat stands (its depth dial from
/// the carried torpedoes), so the fire key changes none of its dials.
#[test]
fn the_fire_settings_start_as_the_tdc_stands() {
    use opensh_sim::physics::SubmarineParams;
    use opensh_sim::state::{ClassParams, UnitClass};
    use opensh_sim::tdc::Tdc;
    let start = FireControl::default();
    let tdc = Tdc::default();
    assert_eq!(
        (start.tube, start.depth, start.speed),
        (tdc.tube, tdc.depth, tdc.speed_setting)
    );
    let mut state = SimState::new(1);
    assert_eq!(FireControl::of_player(&state), start, "no boat yet");
    let class = state.add_class(UnitClass {
        name: "boat".into(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams::default()),
    });
    let boat = state.spawn(
        "boat",
        opensh_sim::UnitKind::Submarine,
        opensh_sim::Side::Axis,
        class,
        true,
        opensh_sim::Body::default(),
    );
    state.tdc.set_start_depth(boat, 6.0);
    let mut events = Vec::new();
    let orders = [TdcCommand::Tube(2), TdcCommand::SpeedSetting(1)].map(|c| opensh_sim::Order {
        unit: boat,
        command: Command::Tdc(c),
    });
    opensh_sim::step(&mut state, &orders, &mut events);
    let set = FireControl {
        tube: 2,
        depth: 6.0,
        speed: 1,
    };
    assert_eq!(FireControl::of_player(&state), set);
}

#[test]
fn telegraph_steps_clamp() {
    assert_eq!(step_telegraph(EngineOrder::Stop, 1), EngineOrder::Slow);
    assert_eq!(step_telegraph(EngineOrder::Flank, 3), EngineOrder::Flank);
    assert_eq!(
        step_telegraph(EngineOrder::Slow, -9),
        EngineOrder::EmergencyAstern
    );
}

#[test]
fn relative_orders_use_the_instruments() {
    let p = player();
    let at = Instruments {
        player: &p,
        heading: 350f64.to_radians(),
        depth: 18.0,
        periscope_depth: opensh_sim::orders::PERISCOPE_DEPTH,
        view_bearing: 1.0,
    };
    let fc = FireControl::default();
    let Some(Command::Course(c)) = to_command(Action::CourseStep(20.0), &at, &fc) else {
        panic!("course expected");
    };
    assert!((c.to_degrees() - 10.0).abs() < 1e-9);
    assert_eq!(
        to_command(Action::DepthStep(-30.0), &at, &fc),
        Some(Command::Depth(0.0))
    );
    assert_eq!(
        to_command(Action::MaintainDepth, &at, &fc),
        Some(Command::Depth(18.0))
    );
    assert_eq!(
        to_command(Action::Fire(FireSpec::default()), &at, &fc),
        Some(Command::Fire {
            tube: 0,
            course: 1.0,
            depth: opensh_sim::tdc::DEFAULT_DEPTH,
            speed_setting: 0
        })
    );
}

#[test]
fn the_room_switches_act_on_the_radar_and_the_tubes() {
    use opensh_sim::sensors::radar::RadarView;
    use opensh_sim::weapons::{TubeView, WeaponsCommand};
    let mut p = player();
    p.tubes = vec![
        TubeView::default(),
        TubeView {
            door_open: true,
            ..TubeView::default()
        },
    ];
    let fc = FireControl::default();
    let run = |p: &PlayerView, a: Action| {
        let at = Instruments {
            player: p,
            heading: 0.0,
            depth: 0.0,
            periscope_depth: opensh_sim::orders::PERISCOPE_DEPTH,
            view_bearing: 1.0,
        };
        to_command(a, &at, &fc)
    };
    let door = |tube, open| Some(Command::Weapons(WeaponsCommand::TubeDoor { tube, open }));
    assert_eq!(run(&p, Action::TubeDoorToggle(0)), door(0, true));
    assert_eq!(run(&p, Action::TubeDoorToggle(1)), door(1, false));
    assert_eq!(run(&p, Action::TubeDoorToggle(5)), None, "no such tube");
    // No radar: nothing.
    assert_eq!(run(&p, Action::RadarFocusToggle), None);
    p.radar = Some(RadarView {
        name: String::new(),
        on: true,
        working: true,
        beam: 0.5,
        previous_beam: 0.5,
        beam_width: 0.1,
        mode: RadarMode::Sweep,
        max_range: 10_000.0,
        windows: Vec::new(),
        revolving: true,
        contacts: Vec::new(),
        clutter: Default::default(),
        clutter_range: 0.0,
    });
    let focus = |bearing: f64| Some(Command::Radar(RadarCommand::Focus { bearing }));
    assert_eq!(run(&p, Action::RadarFocusToggle), focus(0.5));
    assert_eq!(run(&p, Action::RadarTurn(0.25)), focus(0.75));
    p.radar.as_mut().unwrap().mode = RadarMode::Focus { bearing: 2.0 };
    assert_eq!(
        run(&p, Action::RadarFocusToggle),
        Some(Command::Radar(RadarCommand::Sweep))
    );
    assert_eq!(run(&p, Action::RadarTurn(-0.5)), focus(1.5));
}

#[test]
fn fire_control_cycles() {
    let mut fc = FireControl::default();
    fc.next_tube(4);
    fc.next_tube(4);
    assert_eq!(fc.tube, 2);
    fc.next_tube(0);
    assert_eq!(fc.tube, 0);
    fc.change_depth(-10.0);
    assert_eq!(fc.depth, TORPEDO_DEPTH_RANGE.0);
}
