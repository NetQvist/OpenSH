use super::lessons::{
    COMPLETE, FIRST_ID, FIRST_PATROL, KEYS, LAST_ID, MAP_TOOLS, NO_KEY, PROGRESS, STATION_NOTES,
    TITLE, TOGGLE, TOOL_NOTES, all_sets,
};
use super::panel::panel_text;
use super::*;
use opensh_sim::snapshot::{PlayerView, UnitView};
use opensh_sim::{EngineOrder, Snapshot, UnitKind};

/// The torpedo course (menu order: Navigation, Naval Artillery, Flak Artillery, Torpedoes).
const TORPEDOES: LessonSet = LessonSet::Course(3);

fn at(station: Station) -> Observed {
    Observed {
        station: Some(station),
        surfaced: true,
        tdc: Some(TdcDials::default()),
        ..Observed::default()
    }
}

#[test]
fn manual_targeting_steps_advance_on_what_the_player_does() {
    let mut t = Teacher::new(TORPEDOES).unwrap();
    let mut look = at(Station::CommandRoom);
    assert!(!t.observe(look.clone()));
    assert_eq!(t.step_index(), 0);
    look.station = Some(Station::AttackPeriscope);
    assert!(t.observe(look.clone()));
    assert_eq!(t.step().done, Condition::PeriscopeRaised);
    look.periscope_raised = true;
    t.observe(look.clone());
    assert_eq!(t.step().done, Condition::TargetIdentified);
    look.identified = true;
    t.observe(look.clone());
    assert_eq!(t.step().done, Condition::StadimeterRange);
    // The same frame again does nothing: a range must be taken.
    assert!(!t.observe(look.clone()));
    look.notepad_range = Some(1200.0);
    t.observe(look.clone());
    assert_eq!(t.step().done, Condition::TdcAngleOnBow);
    // A speed entered first does not count for the angle on the bow...
    look.tdc = Some(TdcDials {
        target_speed: 4.0,
        ..TdcDials::default()
    });
    assert!(!t.observe(look.clone()));
    look.tdc = Some(TdcDials {
        target_course: 1.0,
        target_speed: 4.0,
        locked: false,
    });
    t.observe(look.clone());
    // ...nor for the speed step, which waits for a change after it began.
    assert_eq!(t.step().done, Condition::TdcSpeed);
    assert!(!t.observe(look.clone()));
    look.tdc = Some(TdcDials {
        target_course: 1.0,
        target_speed: 5.0,
        locked: false,
    });
    t.observe(look.clone());
    assert_eq!(t.step().done, Condition::TorpedoFired);
    look.own_torpedoes = vec![UnitId(40)];
    assert!(t.observe(look.clone()));
    assert!(t.complete());
    assert_eq!(t.step().text, COMPLETE);
    // The closing step stays until the player closes it.
    assert!(!t.observe(look));
    assert!(!t.dismissed());
    t.dismiss();
    assert!(t.dismissed());
}

#[test]
fn torpedoes_in_the_water_at_the_start_are_not_fired_in_the_lesson() {
    let mut t = Teacher::new(LessonSet::Course(4)).unwrap();
    let mut look = at(Station::CommandRoom);
    look.own_torpedoes = vec![UnitId(7)];
    t.observe(look.clone());
    // Through the convoy lesson to its firing step.
    look.station = Some(Station::NavigationMap);
    t.observe(look.clone());
    look.waypoints = 2;
    t.observe(look.clone());
    look.surfaced = false;
    t.observe(look.clone());
    look.tdc = Some(TdcDials {
        locked: true,
        ..TdcDials::default()
    });
    t.observe(look.clone());
    assert_eq!(t.step().done, Condition::TorpedoFired);
    // The old torpedo is gone from the snapshot and back: still not a new shot.
    look.own_torpedoes.clear();
    t.observe(look.clone());
    look.own_torpedoes = vec![UnitId(7)];
    assert!(!t.observe(look.clone()));
    look.own_torpedoes.push(UnitId(9));
    assert!(t.observe(look.clone()));
    assert_eq!(t.step().done, Condition::SilentRunning);
}

#[test]
fn the_first_patrol_leaves_port_plots_dives_and_surfaces() {
    let mut t = Teacher::new(LessonSet::FirstPatrol).unwrap();
    assert_eq!(t.lesson().title, Title::Own(FIRST_PATROL));
    assert_eq!(t.working_steps(), 4);
    let mut look = at(Station::Bridge);
    t.observe(look.clone());
    assert_eq!(t.step_index(), 0);
    look.under_way = true;
    t.observe(look.clone());
    look.waypoints = 1;
    t.observe(look.clone());
    assert_eq!(t.step().done, Condition::Submerged);
    look.surfaced = false;
    t.observe(look.clone());
    assert_eq!(t.step().done, Condition::Surfaced);
    look.surfaced = true;
    t.observe(look);
    assert!(t.complete());
}

#[test]
fn map_and_gun_conditions_count_from_the_step_start() {
    let start = Observed {
        marks: 2,
        measures: 1,
        waypoints: 3,
        gun_rounds: 50,
        ..Observed::default()
    };
    let same = start.clone();
    for c in [
        Condition::MapMark,
        Condition::MapMeasured,
        Condition::CoursePlotted,
        Condition::GunFired,
        Condition::TorpedoFired,
        Condition::StadimeterRange,
        Condition::TdcSpeed,
        Condition::Read,
    ] {
        assert!(!c.met(&same, &start), "{c:?} holds without a change");
    }
    let more = Observed {
        marks: 3,
        measures: 2,
        waypoints: 4,
        gun_rounds: 49,
        ..start.clone()
    };
    for c in [
        Condition::MapMark,
        Condition::MapMeasured,
        Condition::CoursePlotted,
        Condition::GunFired,
    ] {
        assert!(c.met(&more, &start), "{c:?}");
    }
    // A gun firing counts at once; a TDC that appears is not a speed entered.
    let firing = Observed {
        gun_firing: true,
        ..start.clone()
    };
    assert!(Condition::GunFired.met(&firing, &start));
    let tdc = Observed {
        tdc: Some(TdcDials {
            target_speed: 3.0,
            ..TdcDials::default()
        }),
        ..start.clone()
    };
    assert!(!Condition::TdcSpeed.met(&tdc, &start));
}

#[test]
fn the_snapshot_gives_the_boat_s_part_of_the_look() {
    let boat = UnitId(1);
    let unit = |id: u32, kind, launcher| UnitView {
        id: UnitId(id),
        kind,
        launcher,
        ..UnitView::default()
    };
    let snap = Snapshot {
        units: vec![
            unit(1, UnitKind::Submarine, None),
            unit(2, UnitKind::Torpedo, Some(boat)),
            unit(3, UnitKind::Torpedo, Some(UnitId(8))),
        ],
        player: Some(PlayerView {
            id: boat,
            telegraph: EngineOrder::Standard,
            surfaced: false,
            silent_running: true,
            ..PlayerView::default()
        }),
        ..Snapshot::default()
    };
    let o = Observed::of_snapshot(&snap, &[]);
    assert!(o.under_way && !o.surfaced && o.silent_running);
    assert_eq!(o.own_torpedoes, vec![UnitId(2)], "the boat's own only");
    assert_eq!(o.station, None, "the interface's part stays empty");
    let astern = Snapshot {
        player: Some(PlayerView {
            telegraph: EngineOrder::HalfAstern,
            ..PlayerView::default()
        }),
        ..Snapshot::default()
    };
    assert!(!Observed::of_snapshot(&astern, &[]).under_way);
    let mut o = Observed::default();
    let fix = opensh_map::tools::Fix {
        pos: glam::DVec2::ZERO,
        time: 0.0,
    };
    let p = glam::DVec2::ZERO;
    o.count_drawings(&[
        opensh_map::tools::Drawing::Mark(fix),
        opensh_map::tools::Drawing::Ruler(p, p),
        opensh_map::tools::Drawing::Protractor(p, p, p),
        opensh_map::tools::Drawing::Speed(fix, fix),
    ]);
    assert_eq!((o.marks, o.measures), (1, 2));
}

/// Every lesson's text and every "what is this" line is a line of OpenSH's own table in
/// English and German, inside the overlays' block; every key command is one the key table
/// implements; every lesson ends with its closing step.
#[test]
fn lessons_use_only_existing_lines_and_key_commands() {
    let en = opensh_formats::lines::built_in_for("en").unwrap();
    let de = opensh_formats::lines::built_in_for("de").unwrap();
    let mut ids = vec![
        TITLE,
        PROGRESS,
        KEYS,
        NO_KEY,
        FIRST_PATROL,
        COMPLETE,
        TOGGLE,
    ];
    for set in all_sets() {
        let lesson = lesson(set).unwrap_or_else(|| panic!("{set:?}: no lesson"));
        let steps = lesson.steps;
        assert_eq!(
            steps.last().map(|s| s.done),
            Some(Condition::Read),
            "{set:?}"
        );
        assert!(
            steps[..steps.len() - 1]
                .iter()
                .all(|s| s.done != Condition::Read),
            "{set:?}: only the last step closes"
        );
        for s in steps {
            ids.push(s.text);
            for k in s.keys {
                assert!(
                    opensh_present::keymap::implemented(&k.to_ascii_lowercase()),
                    "{set:?}: key command {k} not in the key table"
                );
            }
        }
    }
    ids.extend((0..Station::ALL.len() as u32).map(|i| STATION_NOTES + i));
    ids.extend((0..MAP_TOOLS.len() as u32).map(|i| TOOL_NOTES + i));
    for id in ids {
        assert!((FIRST_ID..=LAST_ID).contains(&id), "{id} outside the block");
        assert!(
            en.get(id).is_some_and(|s| !s.is_empty()),
            "{id}: no English line"
        );
        assert!(
            de.get(id).is_some_and(|s| !s.is_empty()),
            "{id}: no German line"
        );
    }
    assert!(Teacher::new(LessonSet::Course(99)).is_none());
}

#[test]
fn what_is_this_names_station_buttons_and_map_tools_only() {
    let col = ControlPlace::StationsColumn;
    assert_eq!(
        what_is_this("&Navigation map", Some(2711), col),
        Some(STATION_NOTES + 6)
    );
    assert_eq!(what_is_this("&TDC", None, col), Some(STATION_NOTES + 7));
    // GWX's periscope names.
    assert_eq!(what_is_this("AtkScope", None, col), Some(STATION_NOTES + 1));
    assert_eq!(what_is_this("Bkgr", None, col), None);
    let map = ControlPlace::MapPage;
    assert_eq!(what_is_this("Ruler", None, map), Some(TOOL_NOTES + 5));
    // The attack map's bearing tool is named `Help` and told apart by its tooltip
    // (*data*: string 2244, "Bearing tool").
    assert_eq!(what_is_this("Help", Some(2244), map), Some(TOOL_NOTES + 13));
    // A station name off the column, a tool name off a map: nothing.
    assert_eq!(what_is_this("Ruler", None, col), None);
    assert_eq!(what_is_this("Bridge", None, map), None);
    assert_eq!(
        what_is_this("Long range", None, ControlPlace::Elsewhere),
        None
    );
}

#[test]
fn the_panel_says_the_lesson_step_and_keys() {
    let line = |id: u32| match id {
        TITLE => "Lesson: %s".to_string(),
        PROGRESS => "Step %d of %d".to_string(),
        KEYS => "Keys: %s".to_string(),
        NO_KEY => "none".to_string(),
        COMPLETE => "Done.".to_string(),
        1350..=1354 => format!("Course {}", id - 1350),
        other => format!("#{other}"),
    };
    let keys = |c: &str| match c {
        "Periscope_camera" => vec!["F3".to_string(), "Shift+F3".to_string()],
        _ => Vec::new(),
    };
    let mut t = Teacher::new(TORPEDOES).unwrap();
    let p = panel_text(&t, &line, &keys);
    assert_eq!(p.title, "Lesson: Course 3");
    assert_eq!(p.progress.as_deref(), Some("Step 1 of 7"));
    assert_eq!(p.body, "#91830");
    assert_eq!(p.keys.as_deref(), Some("Keys: F3 / Shift+F3"));
    // A command without a key says so; a step without commands shows no key line.
    let mut look = at(Station::AttackPeriscope);
    t.observe(look.clone());
    assert_eq!(
        panel_text(&t, &line, &keys).keys.as_deref(),
        Some("Keys: none")
    );
    look.periscope_raised = true;
    look.identified = true;
    t.observe(look);
    assert_eq!(t.step().done, Condition::StadimeterRange);
    assert_eq!(panel_text(&t, &line, &keys).keys, None);
}
