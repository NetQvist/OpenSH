//! Patrol saves of the game over real data, one test per load fault OpenSH guards against
//! (`documentation/game/fixes-saves-multiplayer.md`, "Saves and robustness"; `documentation/saves.md`): shore
//! batteries and searchlights in action, the player's credit for a ship hit before the
//! save, the other boats' torpedoes running with crew reports waiting, a contact prompt
//! answered after its unit left, and the next patrol's orders after a patrol ended at a
//! foreign port or with a U-tanker's supplies. Ignored by default; run from `src/` with
//! `cargo test -p opensh --profile realtest --test it -- --ignored real_save_faults`
//! (`OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`; a set without data is skipped).

use std::path::{Path, PathBuf};

use opensh::campaign::{PatrolStart, PatrolStreamer, STREAM_INTERVAL, patrol_scenario};
use opensh::menu::{FrontEnd, Launch, START_CAREER, parse_script, realism_model, run_script};
use opensh::profile::SetRules;
use opensh::saves::{self, Source};
use opensh::session::open_vfs;
use opensh_campaign::world::{DockKind, site_specs, supply_points};
use opensh_campaign::{Area, Campaign, CampaignTime, GroupCategory};
use opensh_core::coords::{GeoPos, WorldPos};
use opensh_save::{SaveDoc, SaveProfile};
use opensh_sim::data::UnitCatalog;
use opensh_sim::land::{LandCatalog, SiteKind, add_sites};
use opensh_sim::mission::{self, mis};
use opensh_sim::save::RestoreData;
use opensh_sim::{Order, SimEvent, SimEventKind, SimState, Snapshot, UnitId, UnitKind, step};
use opensh_testkit::{par_sets, stock_root};
use opensh_vfs::Vfs;

const TPS: u64 = opensh_sim::TICKS_PER_SECOND as u64;

/// The whole simulation as save text.
fn sim_text(state: &SimState) -> String {
    let mut doc = SaveDoc::new();
    opensh_sim::save::save(state, &mut doc);
    doc.to_text()
}

/// Saves `a` to text and restores it into `rebuild()`: the restored state equals `a` (past
/// the load's resets) and a save of it is the same text. Returns the loaded state.
fn reload(
    label: &str,
    a: &mut SimState,
    rebuild: impl FnOnce() -> SimState,
    data: &RestoreData,
) -> SimState {
    let text = sim_text(a);
    let mut b = rebuild();
    let doc = SaveDoc::parse(&text).unwrap();
    opensh_sim::save::restore(&mut b, &doc, Some(data)).unwrap_or_else(|e| panic!("{label}: {e}"));
    a.apply_load_resets();
    let diff = opensh_sim::save::differences(a, &b);
    assert!(
        diff.is_empty(),
        "{label}: restored state differs:\n{}",
        diff.join("\n")
    );
    assert!(
        sim_text(&b) == sim_text(a),
        "{label}: re-saved text differs"
    );
    b
}

/// `a` (uninterrupted) and `b` (loaded) one tick each with no orders; their events.
fn tick_both(a: &mut SimState, b: &mut SimState) -> (Vec<SimEvent>, Vec<SimEvent>) {
    let (mut ea, mut eb) = (Vec::new(), Vec::new());
    step(a, &[], &mut ea);
    step(b, &[], &mut eb);
    (ea, eb)
}

/// Both runs are one state: every table, the snapshot and the save text.
fn assert_same(label: &str, a: &SimState, b: &SimState) {
    let diff = opensh_sim::save::differences(a, b);
    assert!(
        diff.is_empty(),
        "{label}: the runs part:\n{}",
        diff.join("\n")
    );
    assert_eq!(
        format!("{:?}", Snapshot::capture(a)),
        format!("{:?}", Snapshot::capture(b)),
        "{label}"
    );
    assert!(sim_text(a) == sim_text(b), "{label}: save texts differ");
}

/// A scenario with the player's Type VIIC alone at `at` on `t`, surfaced and stopped, the
/// light and the visibility set (`daylight` 1 by day, 0 at night; the sky's own clock off).
fn boat_at(
    vfs: &Vfs,
    catalog: &UnitCatalog,
    at: GeoPos,
    t: CampaignTime,
    daylight: f64,
) -> SimState {
    let (year, month, day, hour, minute) = t.ymd_hm();
    let [long, lat, _] = WorldPos::from_geo(at).to_mission();
    let file = mis::MisFile {
        header: mis::MisHeader {
            year,
            month,
            day,
            hour,
            minute,
            ..mis::MisHeader::default()
        },
        units: vec![mis::MisUnit {
            section: "player".into(),
            name: "Player".into(),
            class: mission::SLICE_PLAYER_CLASS.into(),
            type_code: 200,
            side: 2,
            commander: true,
            long,
            lat,
            crew_rating: mis::DEFAULT_CREW_RATING,
            ..mis::MisUnit::default()
        }],
        ..mis::MisFile::default()
    };
    let mut scenario = mission::build_scenario(
        &file,
        1,
        |n| catalog.load(vfs, n),
        |n| mission::submarine_fit(vfs, n, year),
    );
    mission::finish_scenario(
        vfs,
        &mut scenario.state,
        t.date_code(),
        mis::DEFAULT_CREW_RATING,
    );
    let mut state = scenario.state;
    state.sensors.environment.visibility = 20_000.0;
    state.sensors.environment.daylight = daylight;
    state.sensors.sky = None;
    state
}

/// A battery in action and a lit searchlight work again after a load. The first Allied
/// battery of 1941-06-01 with a sea gun reaching past 8 km fires on the boat surfaced 4 km
/// off it by day; saved on its first round, loaded, it fires on as in the uninterrupted run,
/// round for round over two minutes. At night 1.5 km off the nearest Allied searchlight its
/// beam burns on the boat; saved, loaded, the beam burns on as before for a minute. Both
/// runs end as one state.
#[test]
#[ignore]
fn real_save_faults_a_firing_battery_and_a_lit_searchlight_work_again_after_a_load() {
    let t = CampaignTime::parse("1941-06-01T12:00").unwrap();
    par_sets(|set, vfs| {
        let campaign = Campaign::load(vfs).expect("campaign loads");
        let groups: Vec<_> = campaign
            .spawns_in(t, &Area::World, 1)
            .into_iter()
            .filter(|g| g.category == GroupCategory::Land)
            .collect();
        let catalog = UnitCatalog::build(vfs);
        let land = LandCatalog::build(vfs);
        // Every land site of the day, placed about the map's origin, to find the two.
        let mut all = SimState::new(1);
        for g in &groups {
            add_sites(
                &mut all,
                vfs,
                &land,
                t.date_code(),
                &site_specs(g, WorldPos::ORIGIN),
            );
        }
        let allied = |k: SiteKind| {
            all.land
                .sites
                .iter()
                .filter(move |s| s.kind == k && s.side == opensh_sim::state::Side::Allies)
        };
        let Some(battery) = allied(SiteKind::Battery).find(|s| {
            s.guns
                .iter()
                .any(|g| !g.anti_aircraft && g.max_range > 8000.0)
        }) else {
            panic!("{set}: no Allied battery");
        };
        // The group whose sites stand where `site` stands.
        let group_at = |at: glam::DVec3| {
            groups
                .iter()
                .find(|g| {
                    site_specs(g, WorldPos::ORIGIN)
                        .iter()
                        .any(|s| (s.position.x - at.x).hypot(s.position.z - at.z) < 50.0)
                })
                .expect("the site's group")
        };
        let data = RestoreData {
            vfs,
            catalog: &catalog,
            date: t.date_code(),
        };

        // By day, 4 km out along the battery's heading (inside its guns' traverse).
        let site_geo = WorldPos::ORIGIN.offset(battery.position).to_geo();
        let boat = WorldPos::from_geo(site_geo)
            .travel(battery.heading.to_degrees(), 4000.0)
            .to_geo();
        let day = || boat_at(vfs, &catalog, boat, t, 1.0);
        let mut a = day();
        let origin = a.mission_origin.unwrap_or(WorldPos::ORIGIN);
        let added = add_sites(
            &mut a,
            vfs,
            &land,
            t.date_code(),
            &site_specs(group_at(battery.position), origin),
        );
        assert!(!added.is_empty(), "{set}: the battery's group");
        let fired = |ev: &[SimEvent]| {
            ev.iter()
                .filter(|e| matches!(e.kind, SimEventKind::LandGunFired { .. }))
                .count()
        };
        let mut first = false;
        for _ in 0..180 * TPS {
            let mut ev = Vec::new();
            step(&mut a, &[], &mut ev);
            if fired(&ev) > 0 {
                first = true;
                break;
            }
        }
        assert!(first, "{set}: the battery {} did not fire", battery.name);
        let label = format!("{set} battery {}", battery.name);
        let mut b = reload(&label, &mut a, day, &data);
        let (mut rounds_a, mut rounds_b) = (0, 0);
        for _ in 0..120 * TPS {
            let (ea, eb) = tick_both(&mut a, &mut b);
            rounds_a += fired(&ea);
            rounds_b += fired(&eb);
        }
        eprintln!("{label}: {rounds_b} rounds in the two minutes after the load");
        assert!(rounds_b > 0, "{label}: silent after the load");
        assert_eq!(rounds_a, rounds_b, "{label}: rounds after the load");
        assert_same(&label, &a, &b);

        // At night, 1.5 km off the searchlight nearest the battery, on the sea side.
        let light = allied(SiteKind::Searchlight)
            .min_by(|p, q| {
                p.position
                    .distance(battery.position)
                    .total_cmp(&q.position.distance(battery.position))
            })
            .expect("an Allied searchlight");
        let light_geo = WorldPos::ORIGIN.offset(light.position).to_geo();
        let group = group_at(light.position);
        let mut lit = None;
        for bearing in (0..360).step_by(30) {
            let at = WorldPos::from_geo(light_geo)
                .travel(f64::from(bearing), 1500.0)
                .to_geo();
            let night = || boat_at(vfs, &catalog, at, t, 0.0);
            let mut a = night();
            let p = a.player().unwrap();
            let pos = a.bodies[p.index()].position;
            if a.seabed.depth_at(pos.x, pos.z).is_some_and(|d| d < 10.0) {
                continue;
            }
            let origin = a.mission_origin.unwrap_or(WorldPos::ORIGIN);
            add_sites(
                &mut a,
                vfs,
                &land,
                t.date_code(),
                &site_specs(group, origin),
            );
            for _ in 0..10 * TPS {
                step(&mut a, &[], &mut Vec::new());
            }
            let beams = |s: &SimState| format!("{:?}", opensh_sim::searchlight::beams(s));
            let burning = !opensh_sim::searchlight::beams(&a).is_empty();
            lit = Some(burning);
            if !burning {
                break;
            }
            let label = format!("{set} searchlight {}", light.name);
            let mut b = reload(&label, &mut a, night, &data);
            assert_eq!(beams(&a), beams(&b), "{label}: at the load");
            for _ in 0..60 * TPS {
                tick_both(&mut a, &mut b);
                assert_eq!(beams(&a), beams(&b), "{label}");
            }
            assert!(
                !opensh_sim::searchlight::beams(&b).is_empty(),
                "{label}: dark after the load"
            );
            assert_same(&label, &a, &b);
            break;
        }
        assert_eq!(lit, Some(true), "{set}: the searchlight stayed dark");
    });
}

fn careers_folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("opensh-{name}-{}", std::process::id()))
}

fn front(root: &Path, careers: &Path) -> FrontEnd {
    let vfs = open_vfs(&[root.to_path_buf()]).unwrap();
    let model = realism_model(&vfs);
    let mut fe = FrontEnd::open(
        &[root.to_path_buf()],
        opensh::config::defaults(&model),
        model,
        false,
        SetRules::detect(&vfs).profile,
    )
    .unwrap();
    fe.stack.data.careers_dir = Some(careers.to_path_buf());
    fe
}

/// Runs the patrol `seconds` (no orders), the streaming after every tick, until `done`.
fn run_patrol(
    state: &mut SimState,
    patrol: &mut PatrolStreamer,
    seconds: u64,
    mut done: impl FnMut(&SimState, &PatrolStreamer, &[SimEvent]) -> bool,
) -> bool {
    let end = state.tick.0 + seconds * TPS;
    let mut events = Vec::new();
    while state.tick.0 < end {
        events.clear();
        step(state, &[], &mut events);
        patrol.after_tick(state, &events, &[]);
        if done(state, patrol, &events) {
            return true;
        }
    }
    false
}

/// A merchant (the slice's class, Allied) `east` metres east of the player's boat, spawned
/// as a group of her own; her unit.
fn merchant_beside(vfs: &Vfs, state: &mut SimState, east: f64, date: u32) -> UnitId {
    let p = state.player().expect("the player's boat");
    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
    let at = origin.offset(state.bodies[p.index()].position + glam::DVec3::new(east, 0.0, 0.0));
    let [long, lat, _] = at.to_mission();
    let group = mis::MisGroup {
        name: "Test merchant".into(),
        command_unit_name: "Test merchant".into(),
        units: vec![mis::MisUnit {
            section: "Test merchant".into(),
            name: "Test merchant".into(),
            class: mission::SLICE_MERCHANT_CLASS.into(),
            type_code: 102,
            origin: "British".into(),
            side: 1,
            long,
            lat,
            crew_rating: mis::DEFAULT_CREW_RATING,
            ..Default::default()
        }],
        start_radius_km: 0.0,
        category: 0,
    };
    let catalog = UnitCatalog::build(vfs);
    let (ids, _) = mission::spawn_group(state, vfs, &catalog, &group, date);
    *ids.first().expect("the merchant spawned")
}

/// A ship the player hit before the save and that sinks after the load is the player's
/// kill. A new career's first patrol (stock, through the menus), the boat moved out to her
/// patrol grid; a merchant beside her takes a hit of the boat's deck gun; the patrol is
/// saved and loaded; then the merchant's hull breaks and she sinks: the career books her as
/// sunk by the player.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_save_faults_the_players_credit_survives_a_load() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let _careers = crate::CAREERS_FOLDER
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = careers_folder("save-faults-credit");
    let vfs = open_vfs(std::slice::from_ref(&root)).unwrap();
    let rules = SetRules::detect(&vfs);
    let mut fe = front(&root, &dir);
    let out = run_script(
        &mut fe,
        &parse_script(START_CAREER).unwrap(),
        (1600, 900),
        |_, _| Ok(()),
    )
    .unwrap();
    let Some(launch @ Launch::Career(_)) = out.launch else {
        panic!("no career launch: {:?}", out.actions);
    };
    let loaded = launch.load(&vfs, &rules, Some(&dir), 1).unwrap();
    let mut state = loaded.scenario.state;
    let mut patrol = loaded.patrol.expect("patrol");
    let goal = patrol
        .board()
        .and_then(|b| b.lock().unwrap().goal.clone())
        .expect("the patrol grid");
    let date = patrol.career().unwrap().tracker.orders.start.date_code();
    // Out at sea: the boat moved to the patrol grid's centre.
    let p = state.player().unwrap();
    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
    let d = origin.delta_to(WorldPos::from_geo(goal.centre()));
    state.bodies[p.index()].position.x = d.x;
    state.bodies[p.index()].position.z = d.z;
    run_patrol(&mut state, &mut patrol, 5, |_, _, _| false);
    let merchant = merchant_beside(&vfs, &mut state, 1500.0, date);
    let name = state.units[merchant.index()].name.clone();
    // The deck gun's round strikes her (the event the guns give).
    let hit = SimEvent {
        tick: state.tick,
        kind: SimEventKind::ShellHit {
            shooter: p,
            mount: 0,
            target: merchant,
            position: state.bodies[merchant.index()].position,
        },
    };
    let mut events = Vec::new();
    step(&mut state, &[], &mut events);
    events.push(hit);
    patrol.after_tick(&mut state, &events, &[]);
    // Saved and loaded.
    let profile = opensh::campaign::career::save_profile(&vfs, rules.profile);
    let body = saves::capture(&state, Some(&patrol)).unwrap();
    let text = saves::compose(&Source::Career, "", &body, &profile);
    let file = saves::parse(&text, &profile).unwrap();
    let loaded = saves::rebuild(&vfs, &rules, Some(&dir), &file).unwrap();
    let mut state = loaded.scenario.state;
    let mut patrol = loaded.patrol.expect("the patrol");
    assert!(patrol.career().is_some(), "the career run");
    assert_eq!(state.units[merchant.index()].name, name);
    // Her hull breaks after the load.
    assert!(state.damage.script_damage(merchant, 1.0));
    let booked = |p: &PatrolStreamer| {
        p.career()
            .is_some_and(|r| r.tracker.kills.iter().any(|k| k.name == name))
    };
    assert!(
        run_patrol(&mut state, &mut patrol, 3600, |_, p, _| booked(p)),
        "{name} was not booked as the player's kill"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A round trip with another boat's torpedo running and crew reports waiting: a stock
/// patrol west of Brest, an AI boat set 800 m on a merchant's beam fires; saved while the
/// torpedo runs, with three crew reports waiting to be said. After the load the torpedo runs
/// for its boat, the waiting reports come back in their order, the loaded state equals the
/// uninterrupted one, a save of it is the same text, and after ten minutes of both the state
/// hashes and the saves are still equal.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_save_faults_ai_torpedoes_and_waiting_reports_round_trip() {
    use opensh_audio::speaker::{Channel, QueueSettings, SpeechQueue, SpeechRequest};
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let rules = SetRules::detect(&vfs);
    let start = PatrolStart::parse("1941-06-01T12:00", "49.0N,8.0W", "SSTypeVIIC", 200.0).unwrap();
    let (scenario, patrol) = patrol_scenario(&vfs, &start, 3, rules.world.clone()).unwrap();
    let (mut state, mut patrol) = (scenario.state, patrol);
    let merchant = |state: &SimState, patrol: &PatrolStreamer| {
        let player = state.bodies[state.player()?.index()].position;
        patrol
            .active_groups()
            .flat_map(|(_, ids)| ids.iter().copied())
            .filter(|id| {
                let u = &state.units[id.index()];
                u.alive
                    && !u.removed
                    && u.kind == UnitKind::Ship
                    && u.side == opensh_sim::Side::Allies
                    && state.class_of(*id).category() == opensh_sim::state::ShipCategory::Merchant
            })
            .min_by(|a, b| {
                let d = |id: &UnitId| (state.bodies[id.index()].position - player).length();
                d(a).total_cmp(&d(b))
            })
    };
    assert!(
        merchant(&state, &patrol).is_some()
            || run_patrol(&mut state, &mut patrol, 3600, |s, p, _| merchant(s, p)
                .is_some()),
        "no merchant came into play"
    );
    // To the tick before the next streaming update (the AI boat's shot is ordered there).
    let dt = 1.0 / f64::from(opensh_sim::TICKS_PER_SECOND);
    let due = |s: &SimState, p: &PatrolStreamer| {
        s.tick.seconds() + dt >= p.last_update() + STREAM_INTERVAL - 1e-9
    };
    if !due(&state, &patrol) {
        assert!(run_patrol(
            &mut state,
            &mut patrol,
            STREAM_INTERVAL as u64 + 1,
            |s, p, _| due(s, p)
        ));
    }
    let target = merchant(&state, &patrol).expect("the merchant is still in play");
    let tb = state.bodies[target.index()];
    let beam = opensh_core::angle::heading_vector(tb.heading + std::f64::consts::FRAC_PI_2);
    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
    let at = origin.offset(tb.position + beam * 800.0);
    let [long, lat, _] = at.to_mission();
    let group = mis::MisGroup {
        name: "Test boat".into(),
        command_unit_name: "U-Test".into(),
        units: vec![mis::MisUnit {
            section: "Test boat".into(),
            name: "U-Test".into(),
            class: "SSTypeVIIC".into(),
            type_code: 200,
            origin: "German".into(),
            side: 2,
            long,
            lat,
            heading_deg: at.bearing_to(origin.offset(tb.position)),
            speed_kn: 0.0,
            height: -12.0,
            crew_rating: mis::DEFAULT_CREW_RATING,
            ..Default::default()
        }],
        start_radius_km: 0.0,
        category: 0,
    };
    let catalog = UnitCatalog::build(&vfs);
    let (ids, _) = mission::spawn_group(&mut state, &vfs, &catalog, &group, start.time.date_code());
    let boat = *ids.first().expect("the AI boat spawned");
    assert!(
        run_patrol(&mut state, &mut patrol, 180, |_, p, _| {
            p.world().ai_torpedoes().any(|(_, b)| b == boat)
        }),
        "the AI boat did not fire"
    );
    let running: Vec<(UnitId, UnitId)> = patrol.world().ai_torpedoes().collect();

    // Three crew reports waiting, one of them being said.
    let report = |speaker, priority, files: &[&str]| SpeechRequest {
        speaker,
        priority,
        timeout: 20.0 * 60.0,
        channel: Channel::Direct,
        files: files.iter().map(|f| f.to_string()).collect(),
    };
    let mut queue = SpeechQueue::new(QueueSettings {
        max_speakers: 1,
        ..QueueSettings::default()
    });
    queue.set_game_time(state.tick.seconds() - 30.0);
    queue.push(report(3, 5, &["contact", "bearing", "045"]));
    queue.push(SpeechRequest {
        channel: Channel::Intercom,
        ..report(5, 4, &["depth", "12"])
    });
    queue.push(report(3, 5, &["range", "800"]));
    queue.poll(0.0);
    queue.set_game_time(state.tick.seconds());
    let speech = queue.snapshot();

    let profile = SaveProfile::new("test");
    let mut body = saves::capture(&state, Some(&patrol)).unwrap();
    body.put_value(saves::SPEECH_SECTION, saves::save_speech(&speech));
    let text = saves::compose(&Source::Campaign(start), "", &body, &profile);
    let file = saves::parse(&text, &profile).unwrap();
    let mut loaded = saves::rebuild(&vfs, &rules, None, &file).unwrap();
    let back = saves::load_speech(file.doc.get(saves::SPEECH_SECTION).expect("speech"))
        .expect("the waiting reports");
    assert_eq!(back, speech, "the waiting reports");
    assert_eq!(
        saves::save_speech(&back),
        saves::save_speech(&speech),
        "re-saved reports"
    );
    let b = &mut loaded.scenario.state;
    let mut q = loaded.patrol.expect("the patrol");
    for t in &running {
        assert!(
            q.world().ai_torpedoes().any(|r| r == *t),
            "the running torpedo {t:?} was not restored"
        );
    }
    state.apply_load_resets();
    let diff = opensh_sim::save::differences(&state, b);
    assert!(
        diff.is_empty(),
        "restored state differs:\n{}",
        diff.join("\n")
    );
    let resaved = |s: &SimState, p: &PatrolStreamer| saves::capture(s, Some(p)).unwrap().to_text();
    assert!(
        resaved(b, &q) == resaved(&state, &patrol),
        "a save of the loaded game is not the same text"
    );
    assert_eq!(
        opensh::replay::full_hash(b, Some(&q)),
        opensh::replay::full_hash(&state, Some(&patrol))
    );
    // Ten minutes of both: the torpedo's end and its credit included.
    run_patrol(&mut state, &mut patrol, 600, |_, _, _| false);
    run_patrol(b, &mut q, 600, |_, _, _| false);
    assert_eq!(
        opensh::replay::state_hash(b),
        opensh::replay::state_hash(&state),
        "state hashes after ten minutes"
    );
    assert_eq!(
        opensh::replay::full_hash(b, Some(&q)),
        opensh::replay::full_hash(&state, Some(&patrol)),
        "whole states after ten minutes"
    );
    assert!(resaved(b, &q) == resaved(&state, &patrol));
}

/// A contact prompt answered after its unit left play does nothing: the escort scenario's
/// boat sights the merchant (the prompt asks), the merchant is taken out of play (a group
/// streamed out), and the player answers "Engage" before the next picture: the guns get the
/// order and never lay on her or fire at her, and nothing breaks. Answered after the next
/// picture, the prompt is already closed and the answer is about nobody.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_save_faults_a_contact_prompt_answered_after_its_unit_left_does_nothing() {
    use opensh::spotting::{GunGate, Reaction, Spotting, engage_commands};
    use opensh_ui::hud::{SpottingAnswer, SpottingChoice};
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let mut state = opensh_sim::asw::slice_escort_scenario(&vfs, 2)
        .unwrap()
        .state;
    let boat = state.player().unwrap();
    let ships: Vec<UnitId> = state
        .ids()
        .filter(|&id| {
            let u = &state.units[id.index()];
            !u.player && u.alive && u.kind == UnitKind::Ship
        })
        .collect();
    assert!(ships.len() >= 2, "the merchant and her escort");
    let gate = GunGate {
        deck: true,
        flak: true,
    };
    let sighted = |state: &SimState, target: UnitId| SimEvent {
        tick: state.tick,
        kind: SimEventKind::ContactGained {
            observer: boat,
            target,
        },
    };
    let mut spotting = Spotting::new(Default::default());

    // Answered at once, before the next picture.
    let merchant = ships[0];
    let ask = spotting.on_events(
        &[sighted(&state, merchant)],
        &Snapshot::capture(&state),
        gate,
    );
    let Some(Reaction::Ask { unit, kind, .. }) = ask.first().copied() else {
        panic!("no prompt: {ask:?}");
    };
    assert_eq!(unit, merchant);
    mission::remove_units(&mut state, &[merchant]);
    let answer = SpottingAnswer {
        kind,
        choice: SpottingChoice::Engage,
        set_default: false,
    };
    let about = spotting.answer(&answer).expect("the prompt was open");
    let orders: Vec<Order> = engage_commands(kind, about)
        .into_iter()
        .map(|g| Order {
            unit: boat,
            command: opensh_sim::Command::Guns(g),
        })
        .collect();
    let mut events = Vec::new();
    step(&mut state, &orders, &mut events);
    for _ in 0..60 * TPS {
        step(&mut state, &[], &mut events);
        assert!(
            state
                .guns
                .mounts(boat)
                .iter()
                .all(|m| m.target() != Some(merchant)),
            "a gun laid on a unit out of play"
        );
    }
    assert!(
        !events.iter().any(|e| matches!(e.kind,
            SimEventKind::GunFired { unit, target, .. } if unit == boat && target == Some(merchant))),
        "fired at a unit out of play"
    );

    // Answered after the next picture: the prompt closed when its unit left.
    let escort = ships[1];
    let ask = spotting.on_events(&[sighted(&state, escort)], &Snapshot::capture(&state), gate);
    assert!(
        ask.iter()
            .any(|r| matches!(r, Reaction::Ask { unit, .. } if *unit == escort)),
        "{ask:?}"
    );
    mission::remove_units(&mut state, &[escort]);
    let closed = spotting.on_events(&[], &Snapshot::capture(&state), gate);
    assert!(closed.contains(&Reaction::Close), "{closed:?}");
    assert_eq!(spotting.answer(&answer), None, "an answer about nobody");
}

/// The next patrol's orders do not depend on where the patrol ended or how the boat was
/// supplied: in every set, every starting flotilla's first career ends its first patrol at
/// its base, at a foreign port (as "End patrol" there books it: the port becomes the
/// patrol's base) and at its base after a U-tanker's supplies; all three give the same next
/// orders, a grid square of the flotilla's.
#[test]
#[ignore]
fn real_save_faults_the_next_patrol_grid_after_a_tanker_or_a_foreign_port_is_the_flotillas() {
    use opensh_campaign::career::{Career, CareerData, PatrolTracker};
    use opensh_campaign::grid::GridSquare;
    use opensh_campaign::radio::RadioSchedule;
    const DAY: f64 = 1440.0;
    par_sets(|set, vfs| {
        let data = CareerData::load(vfs);
        let t = CampaignTime::parse("1941-06-01T12:00").unwrap();
        let campaign = Campaign::load(vfs).expect("campaign loads");
        let points = supply_points(&campaign.spawns_in(t, &Area::World, 1), 2, "German");
        let foreign = points
            .iter()
            .find(|p| p.kind == DockKind::ForeignPort)
            .or_else(|| points.iter().find(|p| p.kind != DockKind::Base))
            .map(|p| p.name.clone());
        eprintln!("{set}: foreign port {foreign:?}");
        let mut careers = 0;
        for f in data
            .flotillas
            .flotillas
            .iter()
            .take(data.flotillas.starting)
        {
            let Some((i, _)) = f.entries.iter().enumerate().find(|(_, e)| e.starting) else {
                continue;
            };
            let Some(career) = data.new_career("Test", f.index, i, Vec::new(), 1) else {
                continue;
            };
            careers += 1;
            let o = career.orders.clone().expect("orders");
            let mut tracker = PatrolTracker::new(o.clone(), RadioSchedule::default());
            tracker.reached = Some(o.start.plus_minutes(5.0 * DAY));
            tracker.station_done = Some(o.start.plus_minutes(6.0 * DAY));
            let end = o.start.plus_minutes(20.0 * DAY);
            let next = |mut c: Career, tracker: &PatrolTracker| {
                data.finish_patrol_as(&mut c, tracker, end, 1.0, false, true);
                c.orders
            };
            let home = next(career.clone(), &tracker);
            let label = format!("{set} flotilla {}", f.index);
            let Some(h) = &home else {
                panic!("{label}: no next orders after a patrol at home");
            };
            assert!(!h.grid.is_empty(), "{label}: an empty grid");
            eprintln!(
                "{label}: next patrol {} from {} to {} ({:?})",
                h.number,
                h.base_name,
                h.grid,
                GridSquare::parse(&h.grid).map(|g| g.centre())
            );
            if let Some(port) = &foreign {
                let mut t2 = tracker.clone();
                t2.orders.base_name = port.clone();
                assert_eq!(
                    next(career.clone(), &t2),
                    home,
                    "{label}: after ending at {port}"
                );
            }
            let mut supplied = career.clone();
            supplied.last_tanker = Some(o.start.plus_minutes(10.0 * DAY));
            assert_eq!(
                next(supplied, &tracker),
                home,
                "{label}: after a U-tanker's supplies"
            );
        }
        assert!(careers > 0, "{set}: no starting career");
    });
}
