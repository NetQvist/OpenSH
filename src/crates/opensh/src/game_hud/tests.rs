use super::*;

#[test]
fn changed_rows_finds_and_merges_the_bands_that_differ() {
    let (w, h) = (3usize, 40usize);
    let old = vec![0u8; w * 4 * h];
    let mut new = old.clone();
    assert!(changed_rows(&old, &new, w * 4, 16).is_empty());
    // A pixel in row 2 and one in row 17: the first two bands, merged.
    new[2 * w * 4 + 1] = 9;
    new[17 * w * 4] = 9;
    assert_eq!(changed_rows(&old, &new, w * 4, 16), vec![0..32]);
    // Only the last, short band (rows 32..40).
    let mut last = old.clone();
    last[39 * w * 4 + 5] = 1;
    assert_eq!(changed_rows(&old, &last, w * 4, 16), vec![32..40]);
    // Two bands apart stay apart.
    let mut apart = old.clone();
    apart[0] = 1;
    apart[33 * w * 4] = 1;
    assert_eq!(changed_rows(&old, &apart, w * 4, 16), vec![0..16, 32..40]);
}
use glam::Vec3;

#[test]
fn salvo_labels_keep_the_data_order() {
    use opensh_sim::weapons::SalvoPreset;
    assert_eq!(
        salvo_label(&SalvoPreset::new(&[0, 2, 1, 3])),
        "I, III, II, IV"
    );
    assert_eq!(salvo_label(&SalvoPreset::default()), "");
}

#[test]
fn an_unworked_station_still_shows_the_officers_share() {
    use opensh_sim::crew::{Compartment, CompartmentView, EfficiencyLevel};
    let v = CompartmentView {
        compartment: Compartment::Flak,
        capacity: 1,
        crew: Vec::new(),
        level: EfficiencyLevel::None,
        efficiency: 0.0,
        bar: 0.76,
        fatigue: 0.0,
    };
    assert!(
        (crew_bar(&v) - 0.76).abs() < 1e-6,
        "the empty flak: the officer's share"
    );
}

#[test]
fn periscope_cover_only_when_lowered_or_broken() {
    use opensh_sim::sensors::periscope::PeriscopeView;
    let up = PeriscopeView {
        extension: 1.0,
        ordered: 1.0,
        head_height: 1.0,
        working: true,
        sees: true,
        ..PeriscopeView::default()
    };
    assert!(mast_shows(&up));
    // A raised head under the water still shows (the under-water view), also while
    // the scope is still rising.
    assert!(mast_shows(&PeriscopeView {
        head_height: -1.5,
        sees: false,
        ..up
    }));
    assert!(mast_shows(&PeriscopeView {
        extension: 0.25,
        head_height: -2.0,
        sees: false,
        ..up
    }));
    assert!(!mast_shows(&PeriscopeView {
        extension: 0.0,
        ..up
    }));
    assert!(!mast_shows(&PeriscopeView {
        working: false,
        ..up
    }));
}

#[test]
fn roles_split_off_log_lines() {
    assert_eq!(split_role("CE: Ahead flank"), ("CE", "Ahead flank"));
    assert_eq!(split_role("Sound off"), ("", "Sound off"));
    assert_eq!(split_role("Note: x"), ("", "Note: x"));
    assert_eq!(boat_type("SSTypeVIIC"), 1);
    assert_eq!(boat_type("SSTypeIXB"), 2);
    assert_eq!(boat_type("SSTypeXXI"), 3);
    assert_eq!(boat_type("SSTypeIIA"), 0);
}

#[test]
fn telegraph_round_trips() {
    for t in Telegraph::ALL {
        assert_eq!(telegraph_of(engine_order(t)), t);
    }
}

#[test]
fn hud_commands_map_to_orders() {
    assert_eq!(
        ops(&HudCommand::Telegraph(Telegraph::Full)),
        vec![HudOp::Order(Action::Telegraph(EngineOrder::Full))]
    );
    assert_eq!(
        ops(&HudCommand::Depth(20.0)),
        vec![HudOp::Order(Action::Depth(20.0))]
    );
    assert_eq!(
        ops(&HudCommand::Station(Station::NavigationMap)),
        vec![HudOp::Game(GameOp::Station(Station::NavigationMap))]
    );
    assert_eq!(
        ops(&HudCommand::OfficerOrder {
            officer: Officer::ChiefEngineer,
            order: "Rise snorkel".into()
        }),
        vec![HudOp::Order(Action::Snorkel(Some(true)))]
    );
    let Some(HudOp::Order(Action::Tdc(TdcCommand::TargetSpeed(v)))) =
        ops(&HudCommand::Tdc(TdcSetting::TargetSpeed(10.0)))
            .first()
            .cloned()
    else {
        panic!("target speed");
    };
    assert!((v - 10.0 / MS_TO_KNOTS).abs() < 1e-9);
}

#[test]
fn supply_and_request_orders() {
    let op = |officer, order: &str| {
        ops(&HudCommand::OfficerOrder {
            officer,
            order: order.into(),
        })
    };
    assert_eq!(
        op(Officer::ChiefEngineer, "Fuel Level"),
        vec![HudOp::Game(GameOp::EngineerReport(SupplyReport::Fuel))]
    );
    assert_eq!(
        op(Officer::Radio, "Abandon"),
        vec![HudOp::Game(GameOp::Request {
            request: PatrolRequest::AbandonShip,
            order: "Abandon".into()
        })]
    );
    assert_eq!(
        op(Officer::Radio, "Send patrol report"),
        vec![HudOp::Game(GameOp::Request {
            request: PatrolRequest::StatusReport,
            order: "Send patrol report".into()
        })]
    );
    assert_eq!(
        op(Officer::Weapons, "WP Target nearest ship"),
        vec![HudOp::Game(GameOp::OfficerSolution)]
    );
    // The chief's propulsion modes, the officers' reports, the identification.
    assert_eq!(
        op(Officer::ChiefEngineer, "Recharge"),
        vec![HudOp::Game(GameOp::Propulsion(true))]
    );
    assert_eq!(
        op(Officer::ChiefEngineer, "Standard"),
        vec![HudOp::Game(GameOp::Propulsion(false))]
    );
    assert_eq!(
        op(Officer::Navigator, "Weather"),
        vec![HudOp::Game(GameOp::ReportWeather)]
    );
    assert_eq!(
        op(Officer::Watch, "WA Nearest visual contact"),
        vec![HudOp::Game(GameOp::NearestVisual)]
    );
    assert_eq!(
        op(Officer::Weapons, "WP Identify target"),
        vec![HudOp::Game(GameOp::IdentifyTarget)]
    );
}

#[test]
fn menu_entries_and_their_commands() {
    use crate::keymap::{Resolved, command_resolved, implemented};
    use crate::tdc_panel::AttackAction;
    use opensh_gamesound::gramophone::GramophoneOrder;
    let op = |officer, order: &str| {
        ops(&HudCommand::OfficerOrder {
            officer,
            order: order.into(),
        })
    };
    let game = |g| vec![HudOp::Game(g)];
    assert_eq!(
        op(Officer::Navigator, "Time to turn"),
        game(GameOp::Navigator(crate::map::NavAsk::MaxRange))
    );
    assert_eq!(
        op(Officer::Navigator, "Pattern 2"),
        game(GameOp::SearchPattern(2))
    );
    assert_eq!(
        op(Officer::Navigator, "NO Plot course"),
        game(GameOp::PlotCourse)
    );
    assert_eq!(
        op(Officer::Radio, "Next"),
        game(GameOp::Gramophone(GramophoneOrder::Next))
    );
    assert_eq!(
        op(Officer::Radio, "Turn off"),
        game(GameOp::Command("radar_turn_off"))
    );
    assert_eq!(
        op(Officer::ChiefEngineer, "Leave decoys"),
        game(GameOp::Command("deploy_decoys"))
    );
    assert_eq!(
        op(Officer::Sonar, "Precise range to contact"),
        game(GameOp::SonarRange { precise: true })
    );
    assert_eq!(
        op(Officer::Watch, "Watch crew"),
        vec![HudOp::Order(Action::Crew(
            opensh_sim::crew::CrewCommand::Station(opensh_sim::crew::Compartment::Bridge)
        ))]
    );
    assert_eq!(
        op(Officer::Watch, "Man the deck and flak guns").len(),
        2,
        "both stations"
    );
    for c in [
        "set_torpedo_pistol",
        "set_tdc_target_range",
        "search_pattern_2",
        "gramophone_next",
        "dguns_aim_waterline",
        "aaguns_closing_targets",
        "select_salvo_tube_index",
        "report_time_to_course_end",
        "wp_solution_on_map",
    ] {
        assert!(implemented(c), "{c}");
    }
    assert_eq!(
        command_resolved("Set_salvo_mode"),
        Some(Resolved::Orders(vec![Action::Attack(
            AttackAction::ToggleSalvo
        )]))
    );
}

#[test]
fn sonar_orders_and_fitting_buttons() {
    use crate::sonar_watch::SonarOrder;
    use opensh_sim::fittings::Fitting;
    let sonar = |order: &str| {
        ops(&HudCommand::OfficerOrder {
            officer: Officer::Sonar,
            order: order.into(),
        })
    };
    assert_eq!(
        sonar("Follow nearest sound warship contact"),
        vec![HudOp::Game(GameOp::Sonar(SonarOrder::Follow {
            warship: true
        }))]
    );
    assert_eq!(
        sonar("Repeat last report"),
        vec![HudOp::Game(GameOp::Sonar(SonarOrder::Repeat))]
    );
    assert_eq!(
        ops(&HudCommand::Shortcut("DF Antenna Down".into())),
        vec![HudOp::Order(Action::Fitting(Fitting::Aerial, false))]
    );
    assert!(matches!(
        ops(&HudCommand::Shortcut("UZO Up ".into()))[..],
        [HudOp::Game(GameOp::Unavailable(_))]
    ));
}

#[test]
fn stations_and_views_agree() {
    for s in Station::ALL {
        if let Some((mode, zoomed)) = station_view(s) {
            let view = View {
                mode,
                zoomed,
                ..View::default()
            };
            assert_eq!(station_of_view(&view, s), s);
            let other = if mode == ViewMode::External {
                Station::Bridge
            } else {
                Station::RadioRoom
            };
            let derived = station_of_view(&view, other);
            assert_eq!(station_view(derived), Some((mode, zoomed)), "{s:?}");
        }
    }
    assert_eq!(parse_station("nav-map"), Some(Station::NavigationMap));
    // F12 is the free camera, F2 the command room (the original's keys).
    use winit::keyboard::KeyCode as K;
    assert_eq!(station_key(K::F12), Some(Station::FreeCamera));
    assert_eq!(station_key(K::F2), Some(Station::CommandRoom));
    assert_eq!(
        station_view(Station::FreeCamera),
        Some((ViewMode::Free, false))
    );
    let free = View {
        mode: ViewMode::Free,
        ..View::default()
    };
    assert_eq!(station_of_view(&free, Station::Bridge), Station::FreeCamera);
    assert_eq!(parse_station("nonsense"), None);
}

#[test]
fn deck_stations_need_the_bridge_above_water() {
    use opensh_sim::physics::Depths;
    let depths = Depths::default();
    let at = |keel: f64| PlayerView {
        keel_depth: keel,
        depths,
        ..PlayerView::default()
    };
    // Surfaced (the gauge reads the draught), a little deeper in a seaway's squat,
    // at the surfaced tolerance: the bridge is out.
    for keel in [depths.keel, depths.keel + 0.3, depths.keel + 0.5] {
        assert!(bridge_above_water(&at(keel)), "{keel}");
    }
    // Going down, at periscope depth, deep: under.
    for keel in [depths.keel + 0.6, 8.0, depths.periscope, depths.crash] {
        let p = at(keel);
        assert!(!bridge_above_water(&p), "{keel}");
        for s in Station::ALL {
            assert_eq!(
                station_available(s, Some(&p)),
                !on_deck(s),
                "{s:?} at {keel}"
            );
        }
    }
    let deck = [
        Station::Bridge,
        Station::Binoculars,
        Station::Uzo,
        Station::DeckGun,
        Station::FlakGun,
    ];
    assert_eq!(Station::ALL.into_iter().filter(|&s| on_deck(s)).count(), 5);
    assert!(deck.into_iter().all(on_deck));
    // No boat: nothing is refused; a ship (no depths) floats.
    assert!(Station::ALL.into_iter().all(|s| station_available(s, None)));
    assert!(station_available(
        Station::Bridge,
        Some(&PlayerView::default())
    ));
}

#[test]
fn diving_moves_the_player_off_the_deck() {
    use opensh_sim::physics::Depths;
    let depths = Depths::default();
    let surfaced = PlayerView {
        keel_depth: depths.keel,
        depths,
        ..PlayerView::default()
    };
    let dived = PlayerView {
        keel_depth: depths.periscope,
        ..surfaced.clone()
    };
    for s in Station::ALL {
        assert_eq!(available_station(s, Some(&surfaced)), s);
        let want = if on_deck(s) { Station::CommandRoom } else { s };
        assert_eq!(available_station(s, Some(&dived)), want, "{s:?}");
    }
    // The disabled buttons of the HUD model follow the same rule.
    let unavailable: Vec<Station> = Station::ALL
        .into_iter()
        .filter(|&s| !station_available(s, Some(&dived)))
        .collect();
    assert_eq!(unavailable.len(), 5);
    assert!(!unavailable.contains(&Station::AttackPeriscope));
}

#[test]
fn aiming_puts_the_view_direction_at_the_opening() {
    let mut cam = Camera::look_at(Vec3::ZERO, Vec3::NEG_Z, 0.5, 0.1, 100.0);
    let forward = cam.forward();
    let (w, h) = (1920, 1080);
    let area = Rect {
        x: 300.0,
        y: 100.0,
        w: 800.0,
        h: 800.0,
    };
    aim_camera(&mut cam, area, w, h);
    // Project the old forward direction with the new camera: it lands on the centre.
    let clip = cam.view_projection(w as f32 / h as f32) * forward.extend(0.0);
    let ndc = clip.truncate() / clip.w;
    let px = (ndc.x + 1.0) / 2.0 * w as f32;
    let py = (1.0 - ndc.y) / 2.0 * h as f32;
    assert!((px - 700.0).abs() < 1.0, "{px}");
    assert!((py - 500.0).abs() < 1.0, "{py}");
}

#[test]
fn mask_is_open_inside() {
    let m = circle_mask(64);
    let at = |x: u32, y: u32| m.pixels[((y * 64 + x) * 4 + 3) as usize];
    assert_eq!(at(32, 32), 0);
    assert_eq!(at(0, 0), 255);
}
