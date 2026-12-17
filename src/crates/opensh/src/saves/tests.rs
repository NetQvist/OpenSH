use super::*;

#[test]
fn sources_round_trip() {
    let start = PatrolStart::parse("1941-06-01T12:00", "47.5N,5W", "VIIC", 40.0).unwrap();
    for src in [
        Source::Mission("data/SingleMissions/x.mis".into(), None),
        Source::Mission(
            "data/SingleMissions/x.mis".into(),
            Some(BoatChoice {
                name: "VIIC/41".into(),
                boat: (1, 2),
                year: 1943,
            }),
        ),
        Source::Builtin("escort".into()),
        Source::Campaign(start),
        Source::Career,
    ] {
        let mut s = opensh_save::DocSection::new(PATROL_SECTION);
        src.write(&mut s);
        assert_eq!(Source::read(&s).unwrap(), src);
    }
}

#[test]
fn both_periscope_aims_round_trip() {
    use crate::view::{Aim, View, ViewMode};
    let mut view = View::default();
    view.set_mode(ViewMode::Periscope);
    view.turn_optic(1.0, 0.05);
    view.set_mode(ViewMode::ObsPeriscope);
    view.turn_optic(-0.4, 0.0);
    view.zoom_step(1);
    let mut s = opensh_save::DocSection::new(VIEW_SECTION);
    save_view(opensh_ui::hud::Station::ObsPeriscope, &view, &mut s);
    let mut back = View::default();
    load_view(&mut back, &s).unwrap();
    assert_eq!(back.mode, ViewMode::ObsPeriscope);
    assert_eq!(back.aim(), view.aim());
    assert_eq!(back.scope_aims[0], view.scope_aims[0]);
    back.set_mode(ViewMode::Periscope);
    assert_eq!(
        back.aim(),
        view.scope_aim(opensh_sim::sensors::periscope::Scope::Attack)
    );

    // A save from before: one aim for both scopes.
    let mut old = opensh_save::DocSection::new(VIEW_SECTION);
    for (k, v) in s.entries() {
        if !k.starts_with("view.scope_aims") {
            old.set(k, v);
        }
    }
    let mut back = View::default();
    load_view(&mut back, &old).unwrap();
    let shared = Aim {
        look: view.look,
        look_pitch: view.look_pitch,
        zoomed: view.zoomed,
    };
    assert_eq!(back.scope_aims, [shared; 2]);
}

#[test]
fn ship_camera_round_trips() {
    use crate::view::{View, ViewMode};
    let mut view = View::default();
    view.enter_ship();
    view.ship_on(Some(opensh_sim::UnitId(4)));
    view.ship_loose = true;
    view.ship_zoom = 2;
    view.ship_yaw = 1.25;
    assert_eq!(view.mode, ViewMode::Ship);
    let mut s = opensh_save::DocSection::new(VIEW_SECTION);
    save_view(opensh_ui::hud::Station::Bridge, &view, &mut s);
    let mut back = View::default();
    load_view(&mut back, &s).unwrap();
    assert_eq!(back.ship_focus, Some(opensh_sim::UnitId(4)));
    assert!(back.ship_loose);
    assert_eq!(back.ship_zoom, 2);
    assert_eq!(back.ship_yaw, 1.25);

    // A save from before: the defaults.
    let mut old = opensh_save::DocSection::new(VIEW_SECTION);
    for (k, v) in s.entries() {
        if !["view.ship_focus", "view.ship_loose", "view.ship_zoom"].contains(&k) {
            old.set(k, v);
        }
    }
    let mut back = View::default();
    load_view(&mut back, &old).unwrap();
    assert_eq!(back.ship_focus, None);
    assert!(!back.ship_loose);
    assert_eq!(back.ship_zoom, 0);
}

#[test]
fn map_drawings_round_trip() {
    use crate::map::tools::{Drawing, Fix};
    use glam::DVec2;
    let info = crate::session::MissionInfo {
        start: opensh_core::astro::UtcDateTime::new(1941, 6, 1, 12, 0, 0.0).unwrap(),
        origin_lat_lon: (50.0, -20.0),
        clock_offset_h: 0,
    };
    let new_map =
        || crate::map::MapState::new(&info, None, opensh_gamesound::messages::Messages::default());
    let mut map = new_map();
    let f = |x: f64, t: f64| Fix {
        pos: DVec2::new(x, -x / 3.0),
        time: t,
    };
    map.drawings = vec![
        Drawing::Mark(f(1.0, 2.5)),
        Drawing::Ruler(DVec2::ONE, DVec2::new(0.1, 0.2)),
        Drawing::Circle(DVec2::ZERO, DVec2::X),
        Drawing::Protractor(DVec2::X, DVec2::Y, DVec2::NEG_ONE),
        Drawing::Speed(f(3.0, 1.0), f(7.0, 9.0)),
        Drawing::Bearing {
            from: DVec2::X,
            to: DVec2::new(5.0, 6.0),
            label: 821,
        },
    ];
    map.course.waypoints = vec![DVec2::new(5.0, 6.0)];
    map.course.following = true;
    let mut s = opensh_save::DocSection::new(MAP_SECTION);
    save_map(&map, &mut s);
    let mut back = new_map();
    load_map(&mut back, &s).unwrap();
    assert_eq!(back.drawings, map.drawings);
    assert_eq!(back.course, map.course);
}

#[test]
fn save_names_become_safe_file_names() {
    let d = Path::new("saves");
    assert_eq!(save_path(d, "My patrol"), d.join("My patrol.patrol"));
    assert_eq!(save_path(d, "a/b:c"), d.join("a_b_c.patrol"));
    assert_eq!(save_path(d, "  "), d.join("quicksave.patrol"));
}

/// The notepad and the TDC panel's selection come back from a save; a save from before
/// the selection loads with the panel as it was (the speed clock's round trip:
/// `opensh_hud::tdc_panel` tests).
#[test]
fn notepad_and_selection_round_trip() {
    use crate::controls::FireControl;
    use opensh_hud::tdc_panel::Notepad;
    let mut pad = Notepad::default();
    pad.ship = Some(3);
    pad.range = Some(1800.0);
    let fire = FireControl {
        tube: 2,
        depth: 4.5,
        speed: 1,
    };
    let mut s = opensh_save::DocSection::new(NOTEPAD_SECTION);
    save_notepad(&pad, &fire, &mut s);
    let (mut pad2, mut fire2) = (Notepad::default(), FireControl::default());
    load_notepad(&mut pad2, &mut fire2, &s).unwrap();
    assert_eq!(pad2, pad);
    assert_eq!(fire2, fire);
    // An older save: only the figures.
    let mut old = opensh_save::DocSection::new(NOTEPAD_SECTION);
    opensh_save::Persist::save(&pad, &mut old, "notepad");
    let (mut pad3, mut fire3) = (Notepad::default(), fire);
    load_notepad(&mut pad3, &mut fire3, &old).unwrap();
    assert_eq!(pad3.range, pad.range);
    assert_eq!(fire3, fire);
}

#[test]
fn a_run_ignores_the_title_and_tells_scenarios_and_careers_apart() {
    let save = |seed: u32, title: &str, career: Option<&str>| {
        let mut t =
            format!("[patrol]\nSource=builtin\nScenario=slice\nSeed={seed}\nTitle={title}\n");
        if let Some(f) = career {
            t.push_str(&format!("[game career]\nFile={f}\n"));
        }
        t
    };
    let a = run_of_text(&save(7, "first", None));
    assert!(a.is_some());
    assert_eq!(
        a,
        run_of_text(&save(7, "later", None)),
        "the title is not part of it"
    );
    assert_ne!(
        a,
        run_of_text(&save(8, "first", None)),
        "another seed, another run"
    );
    assert_ne!(
        run_of_text(&save(7, "x", Some("one.career"))),
        run_of_text(&save(7, "x", Some("two.career")))
    );
    assert_eq!(run_of_text("[sim]\nTick=1\n"), None, "no [patrol]");
}
