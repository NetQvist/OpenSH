//! Campaign patrol on the stock data (`#[ignore]`, `OPENSH_DATA`; relative roots are
//! resolved against `src/`).

use opensh::campaign::{PatrolStart, STREAM_INTERVAL, patrol_scenario};
use opensh::session::{Session, open_vfs};
use opensh_sim::Snapshot;
use opensh_testkit::stock_root;

/// Ten minutes of patrol off Brest at full speed: traffic is placed at the start and
/// streamed every game minute; the same seed gives the same run.
fn patrol(root: &std::path::Path, seed: u64) -> (String, opensh::campaign::StreamStats, usize) {
    let vfs = open_vfs(&[root.to_path_buf()]).unwrap();
    let start = PatrolStart::parse("1941-06-01T12:00", "47.5N,5W", "SSTypeVIIC", 200.0).unwrap();
    let t = std::time::Instant::now();
    let (scenario, streamer) = patrol_scenario(&vfs, &start, seed, Default::default()).unwrap();
    println!("patrol built in {:.2?}", t.elapsed());
    let mut session = Session::new(scenario).unwrap();
    session.patrol = Some(streamer);
    let script = opensh::script::parse("t=0:telegraph full").unwrap();
    let t = std::time::Instant::now();
    session.run(&script, 600 * 20, |_| 0.0);
    println!("600 s simulated in {:.2?}", t.elapsed());
    let snap = Snapshot::capture(&session.state);
    let present = snap.units.len();
    let patrol = session.patrol.as_ref().unwrap();
    for (name, ids) in patrol.active_groups() {
        println!("  active: {name} {ids:?}");
    }
    (session.dump(), patrol.stats(), present)
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_campaign_patrol_streams_traffic() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let (dump, stats, present) = patrol(&root, 1);
    println!("{stats:?}, {present} units present");
    // One update at the start and one per game minute (the last at 600 s).
    assert_eq!(stats.updates, 1 + (600.0 / STREAM_INTERVAL) as usize);
    assert!(stats.groups_entered >= 1, "{stats:?}");
    assert_eq!(
        present,
        1 + stats.units_spawned - stats.units_removed,
        "{stats:?}"
    );
    assert!(dump.contains("\"Player\" (SSTypeVIIC)"));
    let (again, _, _) = patrol(&root, 1);
    assert_eq!(dump, again, "same seed, different patrol");
}

/// The traffic in play follows the calendar: two minutes before the United States enter the
/// war their ships off New York are neutral, two minutes after midnight every one of them is
/// Allied; the patrol's boat stays Axis.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_campaign_ships_in_play_enter_the_war_at_midnight() {
    use opensh_sim::Side;
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let start = PatrolStart::parse("1941-12-08T23:58", "40.3N,73W", "SSTypeIXB", 200.0).unwrap();
    let (scenario, streamer) = patrol_scenario(&vfs, &start, 1, Default::default()).unwrap();
    let mut session = Session::new(scenario).unwrap();
    session.patrol = Some(streamer);
    let american = |s: &Session| -> Vec<Side> {
        s.state
            .units
            .iter()
            .filter(|u| u.alive && !u.removed && u.country.as_deref() == Some("American"))
            .map(|u| u.side)
            .collect()
    };
    session.run(&[], 20, |_| 0.0);
    let before = american(&session);
    println!("{} American units in play", before.len());
    assert!(!before.is_empty());
    assert!(before.iter().all(|s| *s == Side::Neutral), "{before:?}");
    session.run(&[], 240 * 20, |_| 0.0);
    let after = american(&session);
    assert!(after.iter().all(|s| *s == Side::Allies), "{after:?}");
    let boat = session.state.player().unwrap();
    assert_eq!(session.state.units[boat.index()].side, Side::Axis);
}

/// A small radius next to a fast patrol boat: it enters at the start and is taken out of
/// the running scenario once it is beyond 1.2× the radius. The start point is placed about
/// 15 km astern of a scripted 25 kn patrol boat that has been on its looping route since
/// over a year before the start (*our fit*: 15.0 km at the start, 26.6 km at +15 min,
/// 26.9 km at +30 min; a start right on the boat fails, as it turns about 12 km on and
/// stays inside 24 km). Its position depends on how long routes are dead-reckoned, so a
/// change to route speeds moves it and the point is refitted.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_campaign_groups_leave() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let start = PatrolStart::parse("1941-06-01T12:00", "49.04N,5.46W", "SSTypeVIIC", 20.0).unwrap();
    let (scenario, streamer) = patrol_scenario(&vfs, &start, 1, Default::default()).unwrap();
    let mut session = Session::new(scenario).unwrap();
    session.patrol = Some(streamer);
    session.run(&[], 1800 * 20, |_| 0.0);
    let stats = session.patrol.as_ref().unwrap().stats();
    println!("{stats:?}");
    assert!(
        stats.groups_entered >= 1 && stats.groups_left >= 1,
        "{stats:?}"
    );
    let snap = Snapshot::capture(&session.state);
    // Units removed for good leave the snapshot.
    let present = snap.units.len();
    assert_eq!(present, 1 + stats.units_spawned - stats.units_removed);
    assert!(present < session.state.units.len());
}

/// Hours of patrol among the traffic read no data on the ticking thread: the classes the
/// campaign streams in, the aircraft, the other boats, the coast batteries' land sites were
/// read before the ticks or on a worker (`documentation/game/threads.md`, "Data on the
/// simulation thread"). Every configured set: off the Western Approaches (convoys, escorts,
/// aircraft) and along the Brittany coast (batteries and flak). Stock has no land group on
/// the Brittany coast, so its coast run is the Strait of Dover, off the Allied batteries of
/// the Kent coast (the packs' Dover run adds their sites there too).
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_campaign_slow_ticks_read_no_files() {
    // Position, seed, hours, busy (traffic) or coast (land sites).
    let runs = [
        ("49.0N,8.0W", 3, 6, true),
        ("48.3N,4.8W", 5, 6, false),
        ("51.0N,1.8E", 7, 2, false),
    ];
    let results = opensh_testkit::par_sets(|label, vfs| {
        // Each run on a thread of its own (the watch counts per thread), all three at once.
        std::thread::scope(|s| {
            let handles: Vec<_> = runs
                .into_iter()
                .map(|(pos, seed, hours, busy)| {
                    let run = s.spawn(move || {
                        let start =
                            PatrolStart::parse("1941-06-01T12:00", pos, "SSTypeVIIC", 200.0)
                                .unwrap();
                        let (scenario, streamer) =
                            patrol_scenario(vfs, &start, seed, Default::default()).unwrap();
                        let mut session = Session::new(scenario).unwrap();
                        session.patrol = Some(streamer);
                        let script = opensh::script::parse("t=0:telegraph full").unwrap();
                        let t = std::time::Instant::now();
                        session.run(&script, hours * 3600 * 20, |_| 0.0);
                        let patrol = session.patrol.as_ref().unwrap();
                        let stats = patrol.stats();
                        let (reads, files) = opensh_vfs::stats::thread_watched_reads();
                        let (classes, bytes) = patrol.read_ahead_held();
                        let sites = session.state.land.sites.len();
                        println!(
                            "{label} {pos}: {hours} h in {:.2?}: {stats:?}; {sites} land sites; {reads} \
                             reads on the ticking thread; {classes} classes read ahead ({:.1} MB)",
                            t.elapsed(),
                            bytes as f64 / 1e6
                        );
                        for f in &files {
                            println!("  {label} read: {f}");
                        }
                        (stats, reads, files, sites)
                    });
                    (pos, busy, run)
                })
                .collect();
            handles
                .into_iter()
                .map(|(pos, busy, h)| (label, pos, busy, h.join().unwrap()))
                .collect::<Vec<_>>()
        })
    });
    let mut coast_sites = 0;
    for set in results {
        for (label, pos, busy, (stats, reads, files, sites)) in set {
            if busy {
                assert!(stats.groups_entered >= 3, "{pos}: {stats:?}");
            } else {
                coast_sites += sites;
            }
            if label == "stock" && pos.ends_with('E') {
                assert!(sites > 0, "stock {pos}: no land sites met off Dover");
            }
            assert_eq!(
                reads, 0,
                "{pos}: files read on the ticking thread: {files:?}"
            );
        }
    }
    assert!(coast_sites > 0, "no land sites met along the coast");
}

/// An AI boat of the player's side fires at a merchant in play; the game is saved while
/// the torpedo runs and loaded: after the load the hit is recorded against the AI boat,
/// and the merchant's sinking is the AI boat's kill, never the player's. The boat is
/// placed 800 m abeam of the merchant nearest the start (*ours*: well inside the 3 km the
/// AI boats fire at), at 12 m (her deck gun unmanned, so only her torpedo strikes), the
/// tick before a streaming update (her shot is ordered at once). Should she still float 20 minutes after the hit, her hull is broken
/// by script (the sinking itself is the damage model's; the kill's credit is tested here).
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_campaign_ai_torpedo_credit_survives_a_load() {
    use opensh::saves::{self, Source};
    use opensh_core::coords::WorldPos;
    use opensh_sim::mission::mis::{MisGroup, MisUnit};
    use opensh_sim::state::{ShipCategory, Side, UnitKind};
    use opensh_sim::{SimState, UnitId};

    fn run_until(
        state: &mut SimState,
        patrol: &mut opensh::campaign::PatrolStreamer,
        seconds: u64,
        credit: &mut opensh_sim::credit::PlayerCredit,
        mut done: impl FnMut(
            &SimState,
            &opensh::campaign::PatrolStreamer,
            &[opensh_sim::SimEvent],
        ) -> bool,
    ) -> bool {
        let end = state.tick.0 + seconds * u64::from(opensh_sim::TICKS_PER_SECOND);
        let mut events = Vec::new();
        while state.tick.0 < end {
            events.clear();
            opensh_sim::step(state, &[], &mut events);
            patrol.after_tick(state, &events, &[]);
            if let Some(player) = state.player() {
                credit.note(state, player, &events);
            }
            if done(state, patrol, &events) {
                return true;
            }
        }
        false
    }

    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = open_vfs(&[root]).unwrap();
    let rules = opensh::profile::SetRules::detect(&vfs);
    let start = PatrolStart::parse("1941-06-01T12:00", "49.0N,8.0W", "SSTypeVIIC", 200.0).unwrap();
    let (scenario, patrol) = patrol_scenario(&vfs, &start, 3, rules.world.clone()).unwrap();
    let (mut state, mut patrol) = (scenario.state, patrol);
    let mut credit = opensh_sim::credit::PlayerCredit::default();
    // A merchant of a group in play.
    let merchant = |state: &SimState, patrol: &opensh::campaign::PatrolStreamer| {
        let player = state.bodies[state.player()?.index()].position;
        patrol
            .active_groups()
            .flat_map(|(_, ids)| ids.iter().copied())
            .filter(|id| {
                let u = &state.units[id.index()];
                u.alive
                    && !u.removed
                    && u.kind == UnitKind::Ship
                    && u.side == Side::Allies
                    && state.class_of(*id).category() == ShipCategory::Merchant
            })
            .min_by(|a, b| {
                let d = |id: &UnitId| (state.bodies[id.index()].position - player).length();
                d(a).total_cmp(&d(b))
            })
    };
    assert!(
        merchant(&state, &patrol).is_some()
            || run_until(&mut state, &mut patrol, 3600, &mut credit, |s, p, _| {
                merchant(s, p).is_some()
            }),
        "no merchant came into play"
    );
    // To the tick before the next streaming update.
    let dt = 1.0 / f64::from(opensh_sim::TICKS_PER_SECOND);
    let due = |s: &SimState, p: &opensh::campaign::PatrolStreamer| {
        s.tick.seconds() + dt >= p.last_update() + STREAM_INTERVAL - 1e-9
    };
    if !due(&state, &patrol) {
        assert!(run_until(
            &mut state,
            &mut patrol,
            STREAM_INTERVAL as u64 + 1,
            &mut credit,
            |s, p, _| due(s, p)
        ));
    }
    let target = merchant(&state, &patrol).expect("the merchant is still in play");
    // The AI boat 800 m on the merchant's starboard beam, bows on her.
    let tb = state.bodies[target.index()];
    let beam = opensh_core::angle::heading_vector(tb.heading + std::f64::consts::FRAC_PI_2);
    let origin = state.mission_origin.unwrap_or(WorldPos::ORIGIN);
    let at = origin.offset(tb.position + beam * 800.0);
    let [long, lat, _] = at.to_mission();
    let group = MisGroup {
        name: "Test boat".into(),
        command_unit_name: "U-Test".into(),
        units: vec![MisUnit {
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
            // Submerged: her deck gun is not manned.
            height: -12.0,
            crew_rating: opensh_sim::mission::mis::DEFAULT_CREW_RATING,
            ..Default::default()
        }],
        start_radius_km: 0.0,
        category: 0,
    };
    let catalog = opensh_sim::data::UnitCatalog::build(&vfs);
    let date = start.time.date_code();
    let (ids, _) = opensh_sim::mission::spawn_group(&mut state, &vfs, &catalog, &group, date);
    let boat = *ids.first().expect("the AI boat spawned");
    // She fires at the streaming update of the next tick; the torpedo leaves once the
    // tube's door is open.
    assert!(
        run_until(&mut state, &mut patrol, 180, &mut credit, |_, p, _| {
            p.world().ai_torpedoes().any(|(_, b)| b == boat)
        }),
        "the AI boat did not fire"
    );
    let (torpedo, _) = patrol
        .world()
        .ai_torpedoes()
        .find(|&(_, b)| b == boat)
        .unwrap();
    // Saved while it runs, loaded.
    let profile = opensh_save::SaveProfile::new("test");
    let body = saves::capture(&state, Some(&patrol)).unwrap();
    let text = saves::compose(&Source::Campaign(start), "", &body, &profile);
    let file = saves::parse(&text, &profile).unwrap();
    let loaded = saves::rebuild(&vfs, &rules, None, &file).unwrap();
    let mut state = loaded.scenario.state;
    let mut patrol = loaded.patrol.expect("the patrol");
    assert!(
        patrol.world().ai_torpedoes().any(|t| t == (torpedo, boat)),
        "the running torpedo was not restored"
    );
    // The hit after the load.
    let mut hit = None;
    run_until(&mut state, &mut patrol, 300, &mut credit, |_, p, events| {
        for e in events {
            if let opensh_sim::SimEventKind::TorpedoHit {
                torpedo: t, target, ..
            } = e.kind
                && t == torpedo
            {
                hit = Some(target);
            }
        }
        !p.world().ai_torpedoes().any(|(t, _)| t == torpedo)
    });
    let struck = hit.expect("the AI torpedo missed; move the boat");
    assert_eq!(patrol.world().struck_by(struck), Some(boat));
    // The sinking.
    let name = state.units[struck.index()].name.clone();
    let sunk_by = |p: &opensh::campaign::PatrolStreamer| {
        p.world()
            .attacks
            .kills
            .iter()
            .find(|k| k.name == name)
            .map(|k| k.boat.clone())
    };
    if !run_until(&mut state, &mut patrol, 1200, &mut credit, |_, p, _| {
        sunk_by(p).is_some()
    }) {
        assert!(state.damage.script_damage(struck, 1.0));
        run_until(&mut state, &mut patrol, 3600, &mut credit, |_, p, _| {
            sunk_by(p).is_some()
        });
    }
    assert_eq!(sunk_by(&patrol).as_deref(), Some("U-Test"));
    assert!(
        !credit.hit.get(struck.index()).copied().unwrap_or(false),
        "the player is credited with the AI boat's kill"
    );
}
