use super::*;

#[test]
fn pending_launches_round_trip() {
    use opensh_save::Persist;
    let mut a = AirPatrols::new(7);
    let mut l = AirLaunch {
        key: (12, 3),
        at: CampaignTime(1_000_000),
        side: 1,
        class: "Hudson".into(),
        unit_type: 301,
        search_at: WorldPos(glam::DVec3::new(5.0, 0.0, -9.5)),
        chance: 0.25,
        carrier: Some(40),
        loadout: Some("4x500Kg Bombs".into()),
        ..AirLaunch::default()
    };
    l.base.name = "Base".into();
    l.base.position = WorldPos(glam::DVec3::new(-1.0, 0.0, 2.0));
    l.base.rating = 2;
    a.pending.push(l);
    let mut doc = opensh_save::SaveDoc::default();
    a.save(doc.section_mut("w"), "air");
    let mut b = AirPatrols::new(0);
    b.load(doc.section("w").unwrap(), "air").unwrap();
    assert_eq!(b.pending, a.pending);
    assert_eq!(b.seed, 7);
}

#[test]
fn friendly_target_round_trips_and_old_saves_load() {
    use opensh_save::Persist;
    let mut a = AirPatrols::new(3);
    a.friendly_target = Some(WorldPos(glam::DVec3::new(1250.5, 0.0, -48_000.25)));
    let mut doc = opensh_save::SaveDoc::default();
    a.save(doc.section_mut("w"), "air");
    let mut b = AirPatrols::new(0);
    b.load(doc.section("w").unwrap(), "air").unwrap();
    assert_eq!(b.friendly_target, a.friendly_target);
    // None round-trips as none.
    let mut doc = opensh_save::SaveDoc::default();
    AirPatrols::new(3).save(doc.section_mut("w"), "air");
    b.load(doc.section("w").unwrap(), "air").unwrap();
    assert_eq!(b.friendly_target, None);
    // A save made before the target was saved loads with none.
    let mut old = opensh_save::SaveDoc::default();
    let s = old.section_mut("w");
    for (k, v) in doc.section("w").unwrap().entries() {
        if k != "air.friendly_target" {
            s.set(k, v);
        }
    }
    let mut c = AirPatrols::new(0);
    c.friendly_target = Some(WorldPos::ORIGIN);
    c.load(old.section("w").unwrap(), "air").unwrap();
    assert_eq!(
        c.friendly_target,
        Some(WorldPos::ORIGIN),
        "kept when not saved"
    );
}

const CFG: &str = "[AirStrikeSettings]\r\n; comment\r\nMaximum Aircraft Range=1500\t;[>0] km\r\n\
    Poor Airbase Modifier=0.1\r\nElite Airbase Modifier=3\r\nNight Modifier=0.3\r\n\
    Default Air Strike Probability=30\r\nLogic Steps Between Air Sessions=20 ; steps\r\n";

#[test]
fn parses_settings() {
    let s = AirStrikeSettings::parse(CFG.as_bytes());
    assert_eq!(s.max_range_m, 1_500_000.0);
    assert_eq!(s.rating_modifiers, [0.1, 0.35, 0.5, 0.7, 3.0]);
    assert_eq!(s.night, 0.3);
    assert_eq!(s.default_percent, 30.0);
    assert_eq!(s.session_seconds, 1800.0);
    assert_eq!(
        AirStrikeSettings::parse(b"\xff\x00"),
        AirStrikeSettings::default()
    );
}

#[test]
fn parses_air_groups() {
    let g = parse_air_groups(
        b"[Unit]\r\nClassName=Base\r\n[AirGroup 1]\r\nStartDate=19380101\r\nEndDate=19401225\r\n\
          Squadron1Class=Fighter\r\nSquadron1No=12\r\nSquadron2Class=Patrol\r\nSquadron2No=6\r\n\
          [AirGroup 2]\r\nStartDate=19401226\r\nEndDate=19451231\r\nSquadron1Class=Patrol\r\nSquadron1No=0\r\n",
    );
    assert_eq!(g.len(), 2);
    assert_eq!(g[0].squadrons.len(), 2);
    assert_eq!(g[0].squadrons[1].class, "Patrol");
    assert!(g[1].squadrons.is_empty());
}

fn cover() -> AirCover {
    let base = AirBase {
        name: "Base".into(),
        class: "Base".into(),
        origin: "GB".into(),
        file_side: 1,
        position: WorldPos::from_geo(GeoPos::new(-5.0, 50.0, 0.0)),
        rating: 4,
        window: Window {
            entry: CampaignTime(0),
            exit: CampaignTime(i64::MAX / 2),
        },
        groups: vec![AirGroupList {
            start: 0,
            end: u32::MAX,
            squadrons: vec![Squadron {
                class: "Patrol".into(),
                count: 10,
            }],
        }],
    };
    let mut types = BTreeMap::new();
    types.insert(
        "patrol".into(),
        AirType {
            class: "Patrol".into(),
            unit_type: 304,
            radius_m: 1_700_000.0,
            anti_submarine: true,
            anti_ship_loadout: Some("8x250Kg Bombs".into()),
        },
    );
    AirCover {
        bases: vec![base],
        carriers: BTreeMap::new(),
        types,
        settings: AirStrikeSettings::default(),
        contact_sizes: ContactSizes::default(),
        naval_bases: Vec::new(),
        cruise: BTreeMap::new(),
        sides: None,
    }
}

#[test]
fn chance_falls_with_distance_night_and_rating() {
    let c = cover();
    let b = &c.bases[0];
    let near = c.launch_chance(b, 19430601, 100_000.0, 10.0, false);
    let far = c.launch_chance(b, 19430601, 1_000_000.0, 10.0, false);
    let night = c.launch_chance(b, 19430601, 100_000.0, 10.0, true);
    assert!(near > far && far > 0.0);
    assert!((night - 0.5 * near).abs() < 1e-12);
    assert_eq!(c.launch_chance(b, 19430601, 1_800_000.0, 10.0, false), 0.0);
    // Elite base, 100 km: 0.94² × 0.1 × 1 × 0.96 ≈ 0.085 per session.
    assert!((near - 0.0848).abs() < 0.001, "{near}");
}

#[test]
fn sessions_launch_deterministically_and_raise_on_detection() {
    let c = cover();
    let target = WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0));
    let run = |detect: bool| {
        let mut p = AirPatrols::new(3);
        let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 0, 0).unwrap();
        p.update(&c, t0, target, 2);
        if detect {
            p.player_detected(&c, 2);
        }
        let mut all = Vec::new();
        for h in 1..=24 {
            all.extend(p.update(&c, t0.plus_minutes(60.0 * f64::from(h)), target, 2));
        }
        all
    };
    let a = run(false);
    assert_eq!(a, run(false));
    assert!(!a.is_empty() && a.len() < 96, "{}", a.len());
    assert!(run(true).len() >= a.len());
    let g = a[0].to_mis_group();
    assert_eq!(g.units.len(), a[0].count as usize + 1);
    assert_eq!(g.units[0].type_code, 304);
    assert_eq!(g.units.last().unwrap().type_code, AIR_BASE_TYPE);
    let search = a[0].search_at;
    assert!(search.horizontal_distance(target) <= DETECTION_RADIUS + 1.0);
}

#[test]
fn a_carrier_at_sea_launches_and_is_the_aircraft_home() {
    let mut c = cover();
    c.bases.clear();
    c.carriers.insert(
        "cvebogue".into(),
        vec![AirGroupList {
            start: 0,
            end: u32::MAX,
            squadrons: vec![Squadron {
                class: "Patrol".into(),
                count: 18,
            }],
        }],
    );
    let target = WorldPos::from_geo(GeoPos::new(-30.0, 50.0, 0.0));
    let carrier = CarrierAtSea {
        unit: 12,
        name: "Bogue".into(),
        class: "CVEBogue".into(),
        origin: "US".into(),
        side: 1,
        position: WorldPos::from_geo(GeoPos::new(-30.2, 50.1, 0.0)),
        rating: 3,
    };
    assert!(c.is_carrier("CVEBogue") && !c.is_carrier("Base"));
    let mut p = AirPatrols::new(5);
    let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 0, 0).unwrap();
    p.update_with_carriers(&c, t0, target, 2, std::slice::from_ref(&carrier));
    let mut all = Vec::new();
    for h in 1..=24 {
        let t = t0.plus_minutes(60.0 * f64::from(h));
        all.extend(p.update_with_carriers(&c, t, target, 2, std::slice::from_ref(&carrier)));
    }
    assert!(!all.is_empty());
    assert!(
        all.iter()
            .all(|l| l.carrier == Some(12) && l.key.1 == CARRIER_KEY + 12)
    );
    let g = all[0].to_mis_group();
    assert_eq!(
        g.units.len(),
        all[0].count as usize,
        "no land base for a carrier's aircraft"
    );
    assert!(g.units.iter().all(|u| u.type_code != AIR_BASE_TYPE));
    // A friendly carrier never launches at the player; without carriers nothing.
    let mut q = AirPatrols::new(5);
    q.update_with_carriers(&c, t0, target, 1, std::slice::from_ref(&carrier));
    let t = t0.plus_minutes(60.0 * 24.0);
    assert!(
        q.update_with_carriers(&c, t, target, 1, std::slice::from_ref(&carrier))
            .is_empty()
    );
    assert!(AirPatrols::new(5).update(&c, t, target, 2).is_empty());
}

#[test]
fn fog_grounds_the_bases_only_where_the_profile_says() {
    let c = cover();
    let target = WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0));
    let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 0, 0).unwrap();
    let run = |fog: i64, grounding: Option<i64>| {
        let mut p = AirPatrols::new(5);
        p.fog_level = fog;
        p.grounding_fog_level = grounding;
        p.update(&c, t0, target, 2);
        (1..=48)
            .flat_map(|h| p.update(&c, t0.plus_minutes(60.0 * f64::from(h)), target, 2))
            .count()
    };
    // Stock and OAE: no fog term.
    assert_eq!(run(3, None), run(0, None));
    // GWX: from medium fog nothing.
    assert!(run(1, Some(2)) > 0);
    assert_eq!(run(2, Some(2)), 0);
}

#[test]
fn wind_rain_and_a_low_deck_keep_aircraft_down() {
    let calm = AirWeather::default();
    assert_eq!(calm.factor(), 1.0);
    let breeze = AirWeather { wind: 9.0, ..calm };
    assert_eq!(breeze.factor(), 1.0);
    let storm = AirWeather {
        wind: 15.0,
        precip: 1.0,
        deck: 2.0,
    };
    assert!(
        storm.factor() < 0.1 && storm.factor() > 0.0,
        "{}",
        storm.factor()
    );
    let gale = AirWeather { wind: 20.0, ..calm };
    assert_eq!(gale.factor(), 0.0);
    let overcast = AirWeather { deck: 1.0, ..calm };
    assert!((overcast.factor() - AIR_DECK[1]).abs() < 1e-12);
    // Fewer launches over two days in a storm at the boat, none in a gale.
    let c = cover();
    let target = WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0));
    let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 0, 0).unwrap();
    let run = |w: AirWeather| {
        let mut p = AirPatrols::new(5);
        p.weather = w;
        p.update(&c, t0, target, 2);
        (1..=48)
            .flat_map(|h| p.update(&c, t0.plus_minutes(60.0 * f64::from(h)), target, 2))
            .count()
    };
    let (fair, stormy) = (run(calm), run(storm));
    assert!(fair > 0 && stormy < fair, "{fair} {stormy}");
    assert_eq!(run(gale), 0);
}

#[test]
fn aircraft_take_off_a_while_after_the_session() {
    let c = cover();
    let target = WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0));
    let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 0, 0).unwrap();
    let mut p = AirPatrols::new(3);
    p.update(&c, t0, target, 2);
    let mut all = Vec::new();
    for m in (15..=48 * 60).step_by(15) {
        let t = t0.plus_minutes(f64::from(m));
        let got = p.update(&c, t, target, 2);
        assert!(got.iter().all(|l| l.at <= t));
        all.extend(got);
    }
    assert!(!all.is_empty());
    let every = c.settings.session_seconds / 60.0;
    for l in &all {
        let session = CampaignTime((l.key.0 as f64 * every).round() as i64);
        let wait = l.at.minutes_since(session) as f64;
        assert!(
            (TAKEOFF_DELAY_MIN.0 - 1.0..=TAKEOFF_DELAY_MIN.1).contains(&wait),
            "{wait}"
        );
    }
}

#[test]
fn a_radio_message_sends_the_enemys_aircraft_to_where_it_was_sent() {
    let mut c = cover();
    // Every session launches (a sure chance), so each session's search point shows.
    c.settings.default_percent = 2000.0;
    let sent_from = WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0));
    let boat = WorldPos::from_geo(GeoPos::new(-7.0, 48.0, 0.0));
    let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 10, 0).unwrap();
    let every = c.settings.session_seconds / 60.0;
    let run = |detect_after: Option<u32>| {
        let mut p = AirPatrols::new(11);
        p.update(&c, t0, boat, 2);
        p.radio_message_sent_at(&c, 2, sent_from);
        // Stock's 30 over 10: three sessions.
        assert_eq!(p.radio_fix_sessions, 3);
        let mut all = Vec::new();
        for q in 1..=12u32 {
            if detect_after == Some(q) {
                p.player_detected(&c, 2);
            }
            all.extend(p.update(&c, t0.plus_minutes(every * f64::from(q)), boat, 2));
        }
        let first = all.iter().map(|l| l.key.0).min().unwrap();
        assert_eq!(p.radio_fix, None, "the fix gives way");
        all.into_iter()
            .map(|l| {
                let at_fix = l.search_at.horizontal_distance(sent_from) <= DETECTION_RADIUS + 1.0;
                let at_boat = l.search_at.horizontal_distance(boat) <= DETECTION_RADIUS + 1.0;
                assert!(at_fix != at_boat);
                (l.key.0 - first, at_fix)
            })
            .collect::<Vec<_>>()
    };
    let a = run(None);
    assert_eq!(a, run(None), "deterministic");
    assert!(a.iter().any(|&(s, _)| s >= 3));
    // The three sessions after the message search where it was sent, the rest at the boat.
    for &(s, at_fix) in &a {
        assert_eq!(at_fix, s < 3, "session {s}");
    }
    // Detected after the first session: the enemy searches at the boat again.
    for (s, at_fix) in run(Some(2)) {
        assert_eq!(at_fix, s < 1, "session {s}");
    }
    // The fix comes back from a save.
    use opensh_save::Persist;
    let mut p = AirPatrols::new(1);
    p.radio_message_sent_at(&c, 2, sent_from);
    let mut doc = opensh_save::SaveDoc::default();
    p.save(doc.section_mut("w"), "air");
    let mut q = AirPatrols::new(0);
    q.load(doc.section("w").unwrap(), "air").unwrap();
    assert_eq!((q.radio_fix, q.radio_fix_sessions), (Some(sent_from), 3));
}

#[test]
fn a_contact_report_brings_friendly_aircraft_to_the_contact() {
    let mut c = cover();
    // A German base 300 km from the reported ships.
    c.bases[0].origin = "German".into();
    c.bases[0].file_side = 2;
    let ships = WorldPos::from_geo(GeoPos::new(-5.0, 47.3, 0.0));
    let boat = WorldPos::from_geo(GeoPos::new(-5.0, 47.2, 0.0));
    let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 10, 0).unwrap();
    let run = |report: bool| {
        let mut p = AirPatrols::new(7);
        p.update(&c, t0, boat, 2);
        if report {
            p.contact_report_sent(&c, 2, ships, 1);
        }
        (1..=48)
            .flat_map(|q| p.update(&c, t0.plus_minutes(15.0 * f64::from(q)), boat, 2))
            .collect::<Vec<_>>()
    };
    assert!(run(false).is_empty(), "no friendly aircraft unasked");
    let sent = run(true);
    assert!(!sent.is_empty());
    assert!(
        sent.iter().all(
            |l| l.side == 2 && l.search_at.horizontal_distance(ships) <= DETECTION_RADIUS + 1.0
        )
    );
    // Sent at ships: bombs, which the mission group hands to the simulation.
    assert!(
        sent.iter()
            .all(|l| l.loadout.as_deref() == Some("8x250Kg Bombs"))
    );
    let group = sent[0].to_mis_group();
    assert_eq!(group.units[0].loadout.as_deref(), Some("8x250Kg Bombs"));
}

#[test]
fn a_large_reported_convoy_draws_flights_of_several_aircraft() {
    let mut c = cover();
    c.bases[0].origin = "German".into();
    c.bases[0].file_side = 2;
    let ships = WorldPos::from_geo(GeoPos::new(-5.0, 47.3, 0.0));
    let boat = WorldPos::from_geo(GeoPos::new(-5.0, 47.2, 0.0));
    let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 10, 0).unwrap();
    let run = |count: usize| {
        (1..=40)
            .flat_map(|seed| {
                let mut p = AirPatrols::new(seed);
                p.update(&c, t0, boat, 2);
                p.contact_report_sent(&c, 2, ships, count);
                (1..=48)
                    .flat_map(|q| p.update(&c, t0.plus_minutes(15.0 * f64::from(q)), boat, 2))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let single = run(1);
    assert!(single.iter().all(|l| (1..=10).contains(&l.count)));
    let large = run(c.contact_sizes.large + 10);
    assert!(large.iter().all(|l| (1..=10).contains(&l.count)));
    let mean =
        |v: &[AirLaunch]| v.iter().map(|l| f64::from(l.count)).sum::<f64>() / v.len().max(1) as f64;
    assert!(
        mean(&large) > mean(&single),
        "a larger target draws more aircraft: {} {} ({} {})",
        mean(&large),
        mean(&single),
        large.len(),
        single.len()
    );
    let flight = large.iter().find(|l| l.count > 1).expect("a flight");
    let group = flight.to_mis_group();
    // The flight's aircraft, then the base.
    assert_eq!(group.units.len(), flight.count as usize + 1);
    assert!(
        group.units[1].waypoints.is_empty(),
        "wingmen fly the leader's route"
    );
}

#[test]
fn aircraft_sent_at_the_boat_carry_the_anti_submarine_loadout() {
    let c = cover();
    let target = WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0));
    let t0 = CampaignTime::from_ymd_hm(1943, 6, 1, 0, 0).unwrap();
    let mut p = AirPatrols::new(3);
    p.update(&c, t0, target, 2);
    let all: Vec<AirLaunch> = (1..=192)
        .flat_map(|q| p.update(&c, t0.plus_minutes(15.0 * f64::from(q)), target, 2))
        .collect();
    assert!(!all.is_empty());
    assert!(all.iter().all(|l| l.loadout.is_none()));
}

#[test]
fn raids_appear_41_km_out_towards_their_base_and_fly_in_at_80_percent() {
    // twoteam/behaviour_spec_two_team.md 4.7 (A).
    let launch = AirLaunch {
        search_at: WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0)),
        base: AirBase {
            position: WorldPos::from_geo(GeoPos::new(-5.0, 50.0, 0.0)),
            ..AirLaunch::default().base
        },
        class: "Patrol".into(),
        unit_type: 304,
        cruise_ms: 100.0,
        ..AirLaunch::default()
    };
    let g = launch.to_mis_group();
    let start = WorldPos::from_mission(g.units[0].long, g.units[0].lat, 0.0);
    let d = start.horizontal_distance(launch.search_at);
    assert!((d - ARRIVAL_DISTANCE_M).abs() < 500.0, "{d}");
    assert!(
        start.horizontal_distance(launch.base.position)
            < launch.base.position.horizontal_distance(launch.search_at)
    );
    let want = 100.0 * ARRIVAL_SPEED_SHARE / opensh_core::units::KNOT;
    assert!((g.units[0].waypoints[0].speed_kn - want).abs() < 1e-9);
    // The base (the aircraft's home) is where it appeared.
    assert_eq!(g.units[1].long, g.units[0].long);
}
