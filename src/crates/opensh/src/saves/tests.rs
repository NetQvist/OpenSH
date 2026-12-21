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
        let saved = opensh_save::to_value(&src.saved());
        let back: SavedSource = opensh_save::from_value(&saved).unwrap();
        assert_eq!(Source::of_saved(back), src);
    }
}

#[test]
fn both_periscope_aims_round_trip() {
    use crate::view::{View, ViewMode};
    let mut view = View::default();
    view.set_mode(ViewMode::Periscope);
    view.turn_optic(1.0, 0.05);
    view.set_mode(ViewMode::ObsPeriscope);
    view.turn_optic(-0.4, 0.0);
    view.zoom_step(1);
    let s = save_view(opensh_ui::hud::Station::ObsPeriscope, &view);
    assert_eq!(
        saved_station(&s),
        Some(opensh_ui::hud::Station::ObsPeriscope)
    );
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
    let mut s = save_view(opensh_ui::hud::Station::Bridge, &view);
    let mut back = View::default();
    load_view(&mut back, &s).unwrap();
    assert_eq!(back.ship_focus, Some(opensh_sim::UnitId(4)));
    assert!(back.ship_loose);
    assert_eq!(back.ship_zoom, 2);
    assert_eq!(back.ship_yaw, 1.25);

    // A save without them: the defaults.
    let camera = s["view"].as_object_mut().unwrap();
    for k in ["ship_focus", "ship_loose", "ship_zoom"] {
        assert!(camera.remove(k).is_some(), "{k}");
    }
    let mut back = View::default();
    load_view(&mut back, &s).unwrap();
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
    let text = opensh_save::json::to_text(&save_map(&map));
    let mut back = new_map();
    load_map(&mut back, &opensh_save::parse_value(&text).unwrap()).unwrap();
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

/// The notepad and the TDC panel's selection come back from a save; a save without the
/// selection loads with the panel as it was (the speed clock's round trip:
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
    let mut s = save_notepad(&pad, &fire);
    let (mut pad2, mut fire2) = (Notepad::default(), FireControl::default());
    load_notepad(&mut pad2, &mut fire2, &s).unwrap();
    assert_eq!(pad2, pad);
    assert_eq!(fire2, fire);
    // A save without the selection: only the figures.
    assert!(s.as_object_mut().unwrap().remove("fire").is_some());
    let (mut pad3, mut fire3) = (Notepad::default(), fire);
    load_notepad(&mut pad3, &mut fire3, &s).unwrap();
    assert_eq!(pad3.range, pad.range);
    assert_eq!(fire3, fire);
}

#[test]
fn a_run_ignores_the_title_and_tells_scenarios_and_careers_apart() {
    let save = |seed: u32, title: &str, career: Option<&str>| {
        let mut doc = opensh_save::json!({
            "patrol": { "source": { "builtin": { "scenario": "slice" } }, "seed": seed,
                "title": title }
        });
        if let Some(f) = career {
            doc["career"] = opensh_save::json!({ "file": f });
        }
        doc.to_string()
    };
    let run = |text: &str| run_of_text(text).map(|m| m.run);
    let a = run(&save(7, "first", None));
    assert!(a.is_some());
    assert_eq!(
        a,
        run(&save(7, "later", None)),
        "the title is not part of it"
    );
    assert_ne!(a, run(&save(8, "first", None)), "another seed, another run");
    assert_ne!(
        run(&save(7, "x", Some("one.career"))),
        run(&save(7, "x", Some("two.career")))
    );
    assert_eq!(
        run_of_text("{ \"sim\": { \"tick\": 1 } }"),
        None,
        "no patrol"
    );
}

/// The body of a save of an empty simulation (no data needed).
fn empty_body() -> SaveDoc {
    capture(&SimState::new(1), None).unwrap()
}

/// A temporary folder of its own for one test.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("opensh_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_save_names_its_run_and_when_it_was_written() {
    let profile = SaveProfile::new("stock");
    let text = compose(
        &Source::Builtin("slice".into()),
        "",
        &empty_body(),
        &profile,
    );
    let mark = run_of_text(&text).unwrap();
    let written = SaveDoc::parse(&text).unwrap();
    let written = written.get("written").and_then(Value::as_str).unwrap();
    assert_eq!(mark.saved_at, written_seconds(written));
    assert!(
        mark.saved_at.is_some_and(|t| t > 1_700_000_000),
        "{written}"
    );
    assert_eq!(written_seconds("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(written_seconds("2000-03-01T12:30:15Z"), Some(951_913_815));
    for bad in [
        "",
        "2000-13-01T00:00:00Z",
        "2001-02-29T00:00:00Z",
        "2000-03-01 12:30:15",
        "x",
    ] {
        assert_eq!(written_seconds(bad), None, "{bad:?}");
    }
}

#[test]
fn the_check_value_guards_a_save_and_one_without_loads_unchecked() {
    let profile = SaveProfile::new("stock");
    let text = compose(
        &Source::Builtin("slice".into()),
        "t",
        &empty_body(),
        &profile,
    );
    let file = parse(&text, &profile).unwrap();
    assert!(file.doc.get(CHECK_MEMBER).is_none(), "taken off on load");
    assert_eq!(file.title, "t");
    // The layout does not count: the same values written compactly load.
    let compact = opensh_save::parse_value(&text).unwrap().to_string();
    assert!(parse(&compact, &profile).is_ok());
    // A value changed by hand is refused.
    let edited = text.replacen("\"title\": \"t\"", "\"title\": \"u\"", 1);
    assert_ne!(edited, text);
    let e = parse(&edited, &profile).unwrap_err().to_string();
    assert!(e.contains("check value"), "{e}");
    // A save written before saves had the check loads unchecked.
    let mut top = opensh_save::parse_value(&text).unwrap();
    top.as_object_mut().unwrap().remove(CHECK_MEMBER);
    top[PATROL_SECTION]["title"] = Value::from("u");
    let old = parse(&opensh_save::json::to_text(&top), &profile).unwrap();
    assert_eq!(old.title, "u");
}

/// A load refused after the load question's yes (a newer format,
/// other data, a failed rebuild) leaves the later saves on disk; only a load that runs
/// discards them, into the discarded folder out of the list.
#[test]
fn a_refused_load_after_the_discard_question_leaves_the_later_saves() {
    use opensh_ui::screens::saves::{later_in_run, list_saves};
    let dir = temp_dir("refused_load");
    let running = SaveProfile::new("stock");
    let source = Source::Builtin("slice".into());
    let body = empty_body();
    for name in ["a", "b", "c"] {
        let text = compose(&source, "", &body, &running);
        write(&save_path(&dir, name), &text).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    let listed = list_saves(&dir);
    let names: Vec<&str> = listed.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["c", "b", "a"]);
    // The question for b: c is later in its run.
    let discard = later_in_run(&listed, 1, &run_of);
    assert_eq!(discard, vec![save_path(&dir, "c")]);
    let b = save_path(&dir, "b");
    let good = std::fs::read_to_string(&b).unwrap();
    // A newer format, then other data: refused at the read, with the reason; no load
    // starts, nothing is discarded.
    let newer = good.replacen("\"format\": 1", "\"format\": 9", 1);
    let other = compose(&source, "", &body, &SaveProfile::new("gwx"));
    for (text, why) in [(&newer, "newer"), (&other, "made with")] {
        write(&b, text).unwrap();
        let e = format!("{:#}", read(&b, &running).unwrap_err());
        assert!(e.contains(why), "{e}");
        assert_eq!(list_saves(&dir).len(), 3, "{why}: every save stays");
    }
    // A load refused later (the rebuild failed): the pending load keeps every save.
    write(&b, &good).unwrap();
    assert!(read(&b, &running).is_ok());
    let pending = PendingLoad { path: b, discard };
    pending.clone().refused("the mission file is missing");
    assert_eq!(list_saves(&dir).len(), 3);
    // The load that runs discards c.
    let moved = pending.succeeded();
    assert_eq!(moved, vec![dir.join(DISCARDED_FOLDER).join("c.patrol")]);
    assert!(moved[0].exists());
    let names: Vec<String> = list_saves(&dir).into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["b", "a"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn discarded_saves_take_free_names_and_the_oldest_go_past_the_limit() {
    let dir = temp_dir("discard_bin");
    let bin = dir.join(DISCARDED_FOLDER);
    let one = || {
        let p = save_path(&dir, "x");
        std::fs::write(&p, "x").unwrap();
        p
    };
    let first = discard_saves(&[one()]);
    let second = discard_saves(&[one()]);
    assert_eq!(first, vec![bin.join("x.patrol")]);
    assert_eq!(second, vec![bin.join("x (2).patrol")]);
    // A file that is not there stays a warning.
    assert!(discard_saves(&[dir.join("gone.patrol")]).is_empty());
    for i in 0..DISCARDED_KEPT {
        std::fs::write(dir.join(format!("n{i}.patrol")), "n").unwrap();
    }
    std::thread::sleep(std::time::Duration::from_millis(30));
    let paths: Vec<PathBuf> = (0..DISCARDED_KEPT)
        .map(|i| dir.join(format!("n{i}.patrol")))
        .collect();
    discard_saves(&paths);
    let kept = std::fs::read_dir(&bin).unwrap().count();
    assert_eq!(kept, DISCARDED_KEPT);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Truncated and bit-flipped patrol saves are refused with a reason,
/// quickly. A flip that leaves every value as it was (the same number written another
/// way, the check member's own name) may load, as the same save.
#[test]
fn truncated_and_bit_flipped_saves_are_refused_with_a_reason() {
    let profile = SaveProfile::new("stock");
    let text = compose(
        &Source::Builtin("slice".into()),
        "t",
        &empty_body(),
        &profile,
    );
    let intact = parse(&text, &profile).unwrap();
    let check = opensh_save::parse_value(&text).unwrap()[CHECK_MEMBER].clone();
    let started = std::time::Instant::now();
    let bytes = text.as_bytes();
    let trimmed = text.trim_end().len();
    for len in 0..trimmed {
        let e = parse(&text[..text.floor_char_boundary(len)], &profile)
            .expect_err("a cut-off save is refused");
        assert!(!e.to_string().is_empty());
    }
    // Every bit of up to 6000 bytes spread over the file.
    let step = bytes.len().div_ceil(6000).max(1);
    let (mut refused, mut same) = (0, 0);
    for at in (0..bytes.len()).step_by(step) {
        for bit in 0..8 {
            let mut flipped = bytes.to_vec();
            flipped[at] ^= 1 << bit;
            // As a file is read: invalid UTF-8 is replaced, never a failure to read.
            let flipped = String::from_utf8_lossy(&flipped);
            match parse(&flipped, &profile) {
                Err(e) => {
                    assert!(!e.to_string().is_empty());
                    refused += 1;
                }
                Ok(f) => {
                    let what = format!("byte {at} bit {bit}");
                    for (name, v) in intact.doc.sections() {
                        assert_eq!(f.doc.get(name), Some(v), "{what}: {name}");
                    }
                    // Beside them only the check under another name (loaded unchecked).
                    for (name, v) in f.doc.sections() {
                        let known = intact.doc.get(name).is_some();
                        assert!(known || *v == check, "{what}: {name}");
                    }
                    assert_eq!((f.seed, &f.title), (intact.seed, &intact.title), "{what}");
                    same += 1;
                }
            }
        }
    }
    assert!(
        refused > 0 && same * 100 <= refused,
        "{refused} refused, {same} same"
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(60),
        "no hang: {:?}",
        started.elapsed()
    );
    // The same through a file: the reason names it.
    let dir = temp_dir("damaged_save");
    let path = save_path(&dir, "cut");
    std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
    let e = format!("{:#}", read(&path, &profile).unwrap_err());
    assert!(e.contains("cut.patrol") && e.contains("cut off"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn radio_lines_keep_their_list_and_an_older_save_loads_them_received() {
    use opensh_ui::hud::LogLine;
    use opensh_ui::hud::model::RadioCategory;
    let new_log = || {
        opensh_gamesound::events::EventLog::new(
            opensh_gamesound::messages::Messages::from_table(
                opensh_formats::menu::StringTable::default(),
            ),
            opensh_gamesound::events::ReportRules::default(),
        )
    };
    let radio = [
        LogLine {
            time: (8, 15),
            role: "Radio Message".into(),
            text: "Proceed to your grid.".into(),
            category: RadioCategory::Received,
        },
        LogLine {
            time: (9, 2),
            role: String::new(),
            text: "Report sent.".into(),
            category: RadioCategory::Sent,
        },
    ];
    let saved = save_log(&new_log(), &radio, &[]);
    let (mut log, mut back, mut captains) = (
        new_log(),
        opensh_ui::hud::SharedList::default(),
        opensh_ui::hud::SharedList::default(),
    );
    load_log(&mut log, &mut back, &mut captains, &saved).unwrap();
    assert_eq!(&back[..], &radio[..]);
    // A save written with (time, sender, text) lines: every line received.
    let old = opensh_save::json!({
        "lines": [],
        "radio": [[[9, 2], "", "Report sent."]],
        "captains_log": [],
    });
    load_log(&mut log, &mut back, &mut captains, &old).unwrap();
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].category, RadioCategory::Received);
    assert_eq!(back[0].text, "Report sent.");
}

/// The crew's reports still waiting (one being said, two waiting, two speakers, one over
/// the intercom) come back from a patrol save with their order, ages and game clock; a
/// save without them loads with none.
#[test]
fn waiting_crew_reports_round_trip_through_a_patrol_save() {
    use opensh_audio::speaker::{Channel, QueueSettings, SpeechQueue, SpeechRequest};
    let report = |speaker, priority, files: &[&str]| SpeechRequest {
        speaker,
        priority,
        timeout: 20.0 * 60.0,
        channel: Channel::Direct,
        files: files.iter().map(|f| f.to_string()).collect(),
    };
    let mut q = SpeechQueue::new(QueueSettings {
        max_speakers: 1,
        ..QueueSettings::default()
    });
    q.set_game_time(100.25);
    q.push(report(3, 5, &["contact", "bearing", "045"]));
    q.set_game_time(130.5);
    q.push(SpeechRequest {
        channel: Channel::Intercom,
        ..report(5, 4, &["depth", "60"])
    });
    q.set_game_time(171.125);
    q.push(report(3, 5, &["range", "2400"]));
    // The most urgent starts: the depth report is being said at the save.
    q.poll(0.0);
    assert_eq!(q.active().len(), 1);
    q.set_game_time(1234.567);
    let snapshot = q.snapshot();
    assert_eq!(snapshot.waiting.len(), 3);

    let profile = SaveProfile::new("stock");
    let mut body = empty_body();
    body.put_value(SPEECH_SECTION, save_speech(&snapshot));
    let text = compose(&Source::Builtin("slice".into()), "", &body, &profile);
    let file = parse(&text, &profile).unwrap();
    assert!(WINDOW_SECTIONS.contains(&SPEECH_SECTION));
    let back = load_speech(file.doc.get(SPEECH_SECTION).unwrap()).unwrap();
    assert_eq!(back, snapshot);
    let mut restored = SpeechQueue::new(*q.settings());
    restored.restore(&back);
    assert_eq!(restored.snapshot(), snapshot);
    assert_eq!(restored.game_time(), 1234.567);
    assert_eq!(restored.waiting(5)[0].channel, Channel::Intercom);
    assert_eq!(restored.waiting(3).len(), 2);

    // A save written without the member.
    let old = compose(
        &Source::Builtin("slice".into()),
        "",
        &empty_body(),
        &profile,
    );
    assert!(
        parse(&old, &profile)
            .unwrap()
            .doc
            .get(SPEECH_SECTION)
            .is_none()
    );
}

/// A save carries each data root's fingerprint; read with the same layer names but other
/// fingerprints it names the changed roots, its check value covers them, and a save without
/// them names none.
#[test]
fn a_save_names_the_data_roots_changed_since_it_was_made() {
    let made = SaveProfile {
        layers: vec!["mod".into(), "extra".into()],
        prints: vec![
            "0000000000000001".into(),
            "0000000000000002".into(),
            "0000000000000003".into(),
        ],
        ..SaveProfile::new("stock")
    };
    let source = Source::Builtin("slice".into());
    let text = compose(&source, "", &empty_body(), &made);
    assert!(text.contains("\"prints\": ["), "{text}");
    let (_, changed) = parse_with_changes(&text, &made).unwrap();
    assert!(changed.is_empty(), "{changed:?}");
    // `mod` changed under its name: loaded, the layer named.
    let running = SaveProfile {
        prints: vec![
            "0000000000000001".into(),
            "00000000000000ff".into(),
            "0000000000000003".into(),
        ],
        ..made.clone()
    };
    let (file, changed) = parse_with_changes(&text, &running).unwrap();
    assert_eq!(file.source, source);
    assert_eq!(changed, ["layer `mod`"]);
    assert_eq!(
        and_list(&[
            "the base data".into(),
            "layer `mod`".into(),
            "layer `b`".into()
        ]),
        "the base data, layer `mod` and layer `b`"
    );
    // The fingerprints are covered by the check value: an edited one is refused.
    let edited = text.replacen("0000000000000002", "0000000000000009", 1);
    let e = parse(&edited, &made).unwrap_err().to_string();
    assert!(e.contains("check value"), "{e}");
    // A save without fingerprints (written before saves had them) names no change.
    let old = compose(
        &source,
        "",
        &empty_body(),
        &SaveProfile {
            prints: Vec::new(),
            ..made
        },
    );
    assert!(!old.contains("prints"));
    let (_, changed) = parse_with_changes(&old, &running).unwrap();
    assert!(changed.is_empty());
    // Other layer names are refused as before, whatever the fingerprints.
    let renamed = SaveProfile {
        layers: vec!["other".into(), "extra".into()],
        ..running
    };
    let e = parse(&text, &renamed).unwrap_err().to_string();
    assert!(e.contains("made with"), "{e}");
}

/// A save written at `written` (`YYYY-MM-DDTHH:MM:SSZ`) as `name` in `dir`: a career
/// patrol's of `career` (ironman or not, `patrols` finished in the saved career) or, with
/// `career` `None`, a built-in scenario's with `seed`.
fn written_save(
    dir: &Path,
    name: &str,
    written: &str,
    career: Option<(&str, bool, usize)>,
    seed: u64,
) -> PathBuf {
    let source = match career {
        Some(_) => Source::Career,
        None => Source::Builtin("slice".into()),
    };
    let mut doc = SaveDoc::new();
    doc.put(
        PATROL_SECTION,
        &SavedHead {
            source: source.saved(),
            seed,
            title: String::new(),
        },
    );
    if let Some((file, ironman, patrols)) = career {
        let career = opensh_save::json!({
            "ironman": ironman,
            "patrols": vec![opensh_save::json!({}); patrols],
        });
        doc.put_value(
            CAREER_SECTION,
            opensh_save::json!({ "file": file, "career": career }),
        );
    }
    let header = opensh_save::Header {
        format: SCHEMA.current,
        kind: SCHEMA.kind,
        profile: SaveProfile::new("stock"),
        build: opensh_save::BUILD.to_string(),
        written: written.to_string(),
    };
    let path = save_path(dir, name);
    write(&path, &opensh_save::compose_with(&header, &doc)).unwrap();
    path
}

/// Five autosaves of one game in three slots: the three newest stay, by the stored time,
/// under `Autosave 1..3`; another game's autosave keeps its number and is never written
/// over.
#[test]
fn autosaves_rotate_and_keep_the_newest() {
    let dir = temp_dir("autosave_rotation");
    written_save(&dir, "Autosave 1", "2026-01-01T00:00:00Z", None, 99);
    let owner = SaveOwner::of(&Source::Builtin("slice".into()), &empty_body());
    let mut written = Vec::new();
    for (i, t) in ["10", "11", "12", "13", "14"].iter().enumerate() {
        let placed = SaveTarget::Auto { slots: 3 }.place(&dir, &owner).unwrap();
        assert!(!placed.ironman);
        let name = placed
            .path
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        written.push(name.clone());
        // The empty simulation's seed is 1.
        let at = format!("2026-01-01T{t}:00:00Z");
        written_save(&dir, &name, &at, None, 1);
        assert!(i < 3 || written[i] == written[i - 3], "the oldest replaced");
    }
    assert_eq!(written[..3], ["Autosave 2", "Autosave 3", "Autosave 4"]);
    let mine: Vec<(u32, Option<i64>)> = autosave_files(&dir)
        .into_iter()
        .filter(|f| f.key.as_deref() == Some(owner.key.as_str()))
        .map(|f| (f.number, f.saved_at))
        .collect();
    let hours: std::collections::BTreeSet<i64> = mine
        .iter()
        .map(|(_, t)| t.unwrap() % 86_400 / 3600)
        .collect();
    assert_eq!(mine.len(), 3);
    assert_eq!(hours.into_iter().collect::<Vec<_>>(), [12, 13, 14]);
    // The other game's autosave is untouched.
    let other = run_of(&save_path(&dir, "Autosave 1")).unwrap();
    assert_eq!(other.saved_at.map(|t| t % 86_400), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn autosave_names_and_slots() {
    assert_eq!(autosave_number("Autosave 3"), Some(3));
    assert_eq!(autosave_number("autosave 12"), Some(12));
    assert_eq!(autosave_number("Autosave 0"), None);
    assert_eq!(autosave_number("Patrol 1"), None);
    let f = |number, key: &str, saved_at| AutosaveFile {
        number,
        key: Some(key.into()),
        saved_at,
    };
    let files = [f(1, "a", Some(5)), f(2, "b", Some(1)), f(3, "a", None)];
    // Room left: the lowest free number.
    assert_eq!(autosave_name(&files, "a", 3), "Autosave 4");
    assert_eq!(autosave_name(&files, "c", 1), "Autosave 4");
    // Full: the oldest of its own (one that does not say counts as the oldest).
    assert_eq!(autosave_name(&files, "a", 2), "Autosave 3");
    assert_eq!(autosave_name(&files, "b", 1), "Autosave 2");
    // Fewer slots than autosaves kept: still the oldest of its own, none removed.
    assert_eq!(autosave_name(&files, "a", 1), "Autosave 3");
}

/// The key a save body rotates under is the one its written save reads back with, for a
/// game and for a career patrol.
#[test]
fn a_saves_owner_matches_its_written_mark() {
    let profile = SaveProfile::new("stock");
    let start = PatrolStart::parse("1941-06-01T12:00", "47.5N,5W", "VIIC", 40.0).unwrap();
    for source in [Source::Builtin("slice".into()), Source::Campaign(start)] {
        let body = empty_body();
        let owner = SaveOwner::of(&source, &body);
        let mark = run_of_text(&compose(&source, "Title", &body, &profile)).unwrap();
        assert_eq!(owner.key, owner_key(&mark), "{source:?}");
        assert_eq!(owner.ironman, None);
    }
    let mut body = empty_body();
    body.put_value(
        CAREER_SECTION,
        opensh_save::json!({ "file": "Otto_1939.career", "career": { "ironman": true } }),
    );
    let owner = SaveOwner::of(&Source::Career, &body);
    let mark = run_of_text(&compose(&Source::Career, "", &body, &profile)).unwrap();
    assert_eq!(owner.key, owner_key(&mark));
    assert_eq!(owner.key, "career=Otto_1939.career");
    assert_eq!(owner.ironman.as_deref(), Some("Ironman Otto_1939"));
    assert!(mark.ironman && mark.career.as_deref() == Some("Otto_1939.career"));
}

/// An ironman career's saves all go to its one save, whatever was asked for; another
/// game's only where asked.
#[test]
fn an_ironman_career_saves_only_to_its_one_save() {
    let dir = Path::new("saves");
    let iron = SaveOwner {
        key: "career=a.career".into(),
        ironman: Some(ironman_name("a.career")),
    };
    for target in [
        SaveTarget::Named("Patrol 4".into()),
        SaveTarget::Quick,
        SaveTarget::Auto { slots: 3 },
        SaveTarget::IronmanOnly,
    ] {
        let placed = target.place(dir, &iron).unwrap();
        assert_eq!(placed.path, dir.join("Ironman a.patrol"), "{target:?}");
        assert!(placed.ironman);
    }
    let free = SaveOwner {
        key: "run".into(),
        ironman: None,
    };
    assert_eq!(SaveTarget::IronmanOnly.place(dir, &free), None);
    assert_eq!(
        SaveTarget::Quick.place(dir, &free).unwrap().path,
        dir.join("quicksave.patrol")
    );
    assert_eq!(
        SaveTarget::Named("Patrol 4".into())
            .place(dir, &free)
            .unwrap()
            .path,
        dir.join("Patrol 4.patrol")
    );
}

/// An older save of an ironman career is refused (a newer one of the career is in the
/// folder, or the career file has gone on past it); the newest loads, as does any save of
/// a career that is not an ironman one.
#[test]
fn ironman_refuses_an_older_save() {
    let root = temp_dir("ironman_older");
    let dir = root.join(SAVES_FOLDER);
    std::fs::create_dir_all(&dir).unwrap();
    let old = written_save(
        &dir,
        "Ironman a",
        "2026-01-01T10:00:00Z",
        Some(("a.career", true, 0)),
        1,
    );
    let copy = written_save(
        &dir,
        "Ironman a copy",
        "2026-01-01T09:00:00Z",
        Some(("a.career", true, 0)),
        1,
    );
    let free = written_save(
        &dir,
        "Patrol 1",
        "2026-01-01T08:00:00Z",
        Some(("b.career", false, 0)),
        1,
    );
    let free_new = written_save(
        &dir,
        "Patrol 2",
        "2026-01-01T11:00:00Z",
        Some(("b.career", false, 0)),
        1,
    );
    assert!(
        ironman_superseded(&copy),
        "a newer save of the career exists"
    );
    assert!(!ironman_superseded(&old), "the newest");
    assert!(!ironman_superseded(&free) && !ironman_superseded(&free_new));
    // The career file beside the saves folder has a patrol more: its save is stale.
    let careers = root.join(crate::campaign::career::CAREERS_FOLDER);
    std::fs::create_dir_all(&careers).unwrap();
    let mut career = SaveDoc::new();
    career.put_value(
        opensh_campaign::save::CAREER_SECTION,
        opensh_save::json!({ "ironman": true, "patrols": [{}] }),
    );
    let header = opensh_save::Header {
        format: 1,
        kind: opensh_save::Kind::Career,
        profile: SaveProfile::new("stock"),
        build: opensh_save::BUILD.to_string(),
        written: "2026-01-01T12:00:00Z".into(),
    };
    write(
        &careers.join("a.career"),
        &opensh_save::compose_with(&header, &career),
    )
    .unwrap();
    assert!(run_of(&old).unwrap().stale);
    assert!(ironman_superseded(&old), "the career went on");
    // The save list hides both; the free career's saves stay.
    let shown: Vec<String> = opensh_ui::screens::saves::shown_saves(
        opensh_ui::screens::saves::list_saves(&dir),
        &run_of,
    )
    .into_iter()
    .map(|s| s.name)
    .collect();
    assert_eq!(shown.len(), 2);
    assert!(shown.iter().all(|n| n.starts_with("Patrol")));
    let _ = std::fs::remove_dir_all(&root);
}
