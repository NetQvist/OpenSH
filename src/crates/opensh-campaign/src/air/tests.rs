use super::*;

/// Saves `a` and loads the save into `b` (through the text).
fn reload(a: &AirPatrols, b: &mut AirPatrols) {
    let text = opensh_save::json::to_text(&opensh_save::to_value(a));
    opensh_save::load_into(b, &opensh_save::parse_value(&text).unwrap()).unwrap();
}

#[test]
fn pending_launches_round_trip() {
    let mut a = AirPatrols::new(7);
    let mut l = AirLaunch {
        key: (12, 3),
        target: 41,
        at: CampaignTime(1_000_000),
        side: 1,
        class: "Hudson".into(),
        unit_type: 301,
        search_at: WorldPos(glam::DVec3::new(5.0, 0.0, -9.5)),
        target_at: Some(WorldPos(glam::DVec3::new(4.0, 0.0, -9.0))),
        chance: 0.25,
        carrier: Some(40),
        loadout: Some("4x500Kg Bombs".into()),
        ..AirLaunch::default()
    };
    l.base.name = "Base".into();
    l.base.position = WorldPos(glam::DVec3::new(-1.0, 0.0, 2.0));
    l.base.rating = 2;
    a.pending.push(l);
    let mut b = AirPatrols::new(0);
    reload(&a, &mut b);
    assert_eq!(b.pending, a.pending);
    assert_eq!(b.seed, 7);
}

#[test]
fn friendly_target_round_trips_and_missing_loads_none() {
    let mut a = AirPatrols::new(3);
    a.friendly_target = Some(WorldPos(glam::DVec3::new(1250.5, 0.0, -48_000.25)));
    let mut b = AirPatrols::new(0);
    reload(&a, &mut b);
    assert_eq!(b.friendly_target, a.friendly_target);
    // None round-trips as none.
    reload(&AirPatrols::new(3), &mut b);
    assert_eq!(b.friendly_target, None);
    // A save without the key loads with none.
    let mut saved = opensh_save::to_value(&a);
    assert!(
        saved
            .as_object_mut()
            .unwrap()
            .remove("friendly_target")
            .is_some()
    );
    let mut c = AirPatrols::new(0);
    c.friendly_target = Some(WorldPos::ORIGIN);
    opensh_save::load_into(&mut c, &saved).unwrap();
    assert_eq!(c.friendly_target, None);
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
    // 20 logic steps of 91 s.
    assert_eq!(s.session_seconds, 1820.0);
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

#[test]
fn parses_loadouts_with_their_kinds() {
    let l = parse_loadouts(
        b"[Unit]\r\nClassName=Patrol\r\n[Loadout 1]\r\nName=8xDepth Charge\r\nType=5\r\n\
          [Loadout 2]\r\nName=8x250Kg Bombs ;light\r\nType=2\r\n[Loadout 3]\r\nType=3\r\n",
    );
    assert_eq!(
        l,
        vec![
            LoadoutEntry {
                name: "8xDepth Charge".into(),
                kind: 5
            },
            LoadoutEntry {
                name: "8x250Kg Bombs".into(),
                kind: 2
            },
        ]
    );
}

/// Mission metres: an Allied (British) base at the origin.
fn at(east_km: f64, north_km: f64) -> WorldPos {
    WorldPos::from_mission(east_km * 1000.0, north_km * 1000.0, 0.0)
}

fn air_type(class: &str, unit_type: i32, radius_km: f64) -> AirType {
    AirType {
        class: class.into(),
        unit_type,
        radius_m: radius_km * 1000.0,
        anti_submarine: true,
        anti_ship_loadout: Some("8x250Kg Bombs".into()),
    }
}

fn base(name: &str, origin: &str, side: i64, position: WorldPos, rating: i64) -> AirBase {
    AirBase {
        name: name.into(),
        class: "Base".into(),
        origin: origin.into(),
        file_side: side,
        position,
        rating,
        window: Window {
            entry: CampaignTime(0),
            exit: CampaignTime(i64::MAX / 2),
        },
        groups: vec![AirGroupList {
            start: 0,
            end: u32::MAX,
            squadrons: vec![Squadron {
                class: "Patrol".into(),
                count: 8,
            }],
        }],
    }
}

/// One competent British base at the origin with 8 patrol aircraft of 2000 km radius, the
/// stock settings (10 %, night × 0.5, maximum range 2500 km).
fn cover() -> AirCover {
    let mut types = BTreeMap::new();
    types.insert("patrol".into(), air_type("Patrol", 304, 2000.0));
    types.insert("bomber".into(), air_type("Bomber", 301, 2000.0));
    types.insert("fighter".into(), air_type("Fighter", 300, 500.0));
    let mut loadouts = BTreeMap::new();
    loadouts.insert(
        "patrol".into(),
        vec![
            LoadoutEntry {
                name: "8xDepth Charge".into(),
                kind: LOADOUT_ANTI_SUBMARINE,
            },
            LoadoutEntry {
                name: "8x250Kg Bombs".into(),
                kind: LOADOUT_GENERAL,
            },
            LoadoutEntry {
                name: "4x500Kg Bombs".into(),
                kind: LOADOUT_HEAVY,
            },
        ],
    );
    loadouts.insert(
        "bomber".into(),
        vec![
            LoadoutEntry {
                name: "16x250Kg Bombs".into(),
                kind: LOADOUT_GENERAL,
            },
            LoadoutEntry {
                name: "8x500Kg Bombs".into(),
                kind: LOADOUT_HEAVY,
            },
        ],
    );
    AirCover {
        bases: vec![base("Base", "British", 1, at(0.0, 0.0), 2)],
        carriers: BTreeMap::new(),
        types,
        settings: AirStrikeSettings::default(),
        naval_bases: Vec::new(),
        cruise: BTreeMap::new(),
        loadouts,
        sides: None,
    }
}

const DATE: u32 = 19430601;

fn when() -> CampaignTime {
    CampaignTime::from_ymd_hm(1943, 6, 1, 12, 0).unwrap()
}

fn session_bases(c: &AirCover) -> Vec<SessionBase<'_>> {
    c.bases
        .iter()
        .enumerate()
        .map(|(i, b)| SessionBase {
            key: i as u32,
            base: b,
            carrier: None,
        })
        .collect()
}

/// A session at noon with the boat (Axis) at `boat`, the default probability on both sides.
fn input<'a>(
    bases: &'a [SessionBase<'a>],
    targets: &'a [AirTarget],
    boat: WorldPos,
    light: f64,
) -> SessionInput<'a> {
    SessionInput {
        t: when(),
        date: DATE,
        player_at: boat,
        player_side: 2,
        percent: [10.0; 3],
        default_percent: 10.0,
        light,
        scale: 1.0,
        bases,
        targets,
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * b.abs().max(1.0)
}

#[test]
fn a_pair_scores_by_squadron_sizes_ranges_and_the_side_share_by_day_and_night() {
    let c = cover();
    let bases = session_bases(&c);
    let boat = at(0.0, 1000.0);
    let targets = [AirTarget::boat(boat, 2)];
    let day = input(&bases, &targets, boat, 1.0);
    // 8 aircraft × 0.5 × (10 km / 2000 km)² = 1e-4; 1 + (2000 − 1000) / 2000 = 1.5;
    // × 10 × share 1 = 1.5e-3.
    let s = c.pair_score(&c.bases[0], &targets[0], &day, 1.0);
    assert!(close(s.distance_m, 1_000_000.0), "{}", s.distance_m);
    assert!(close(s.sum_a, 1e-4), "{}", s.sum_a);
    assert!(close(s.sum_b, 1.5), "{}", s.sum_b);
    assert!(close(s.chance, 1.5e-3), "{}", s.chance);
    // Night (light under 0.21): × Night Modifier 0.5.
    let night = input(&bases, &targets, boat, 0.2);
    assert!(close(
        c.pair_score(&c.bases[0], &targets[0], &night, 1.0).chance,
        0.75e-3
    ));
    assert!(!input(&bases, &targets, boat, NIGHT_LIGHT).night());

    // A second squadron of 4 bombers (2000 km) and fighters that do not reach: A = 12 ×
    // 0.5 × 2.5e-5 = 1.5e-4, B = 3, chance 4.5e-3.
    let mut two = cover();
    two.bases[0].groups[0].squadrons.extend([
        Squadron {
            class: "Bomber".into(),
            count: 4,
        },
        Squadron {
            class: "Fighter".into(),
            count: 12,
        },
    ]);
    let s = two.pair_score(&two.bases[0], &targets[0], &day, 1.0);
    assert_eq!(s.squadrons.len(), 2);
    assert!(close(s.sum_a, 1.5e-4) && close(s.sum_b, 3.0));
    assert!(close(s.chance, 4.5e-3), "{}", s.chance);
}

#[test]
fn each_side_shares_the_bases_in_range_of_the_boat() {
    let mut c = cover();
    let boat = at(0.0, 1000.0);
    // A German base 100 km from the boat, and a British one 2600 km away (beyond the
    // maximum range: no candidate).
    c.bases.push(base("Field", "German", 2, at(0.0, 1100.0), 2));
    c.bases.push(base("Far", "British", 1, at(0.0, 3600.0), 2));
    let bases = session_bases(&c);
    let targets = [AirTarget::boat(boat, 2)];
    let day = input(&bases, &targets, boat, 1.0);
    assert_eq!(c.side_shares(&day), [0.0, 0.5, 0.5]);
    // The British base's chance against the boat halves with the share.
    let draws = |_: u32, _: u32, _: u64| 0.0;
    let strikes = c.air_session(&day, draws);
    assert_eq!(
        strikes.len(),
        1,
        "only the British base in range strikes the boat"
    );
    assert_eq!(strikes[0].base, 0);
    assert!(close(strikes[0].chance, 0.75e-3), "{}", strikes[0].chance);
}

#[test]
fn both_sides_strike_the_units_near_the_boat_with_their_own_probability() {
    let mut c = cover();
    c.bases.push(base("Field", "German", 2, at(0.0, 1100.0), 2));
    let boat = at(0.0, 1000.0);
    let merchant = AirTarget {
        key: 7,
        at: at(5.0, 1000.0),
        side: 1,
        kind: TargetKind::Ship(102),
        group: 1,
    };
    let neutral = AirTarget {
        key: 8,
        side: 0,
        ..merchant
    };
    let targets = [AirTarget::boat(boat, 2), merchant, neutral];
    let bases = session_bases(&c);
    // The enemy raised by detection (10 + 50), the player's side by a report (10 + 10).
    let mut s = input(&bases, &targets, boat, 1.0);
    s.percent = [10.0, 60.0, 20.0];
    assert_eq!(s.percent_against(2), 60.0);
    assert_eq!(s.percent_against(1), 20.0);
    assert_eq!(s.percent_against(0), 10.0);
    let british = c.pair_score(&c.bases[0], &targets[0], &s, 0.5);
    assert!(close(british.chance, 1e-4 * 1.5 * 60.0 * 0.5));
    // The German base, 100 km from the merchant: 8 × 0.5 × 2.5e-5, 1 + 0.95, × 20 × 0.5.
    let german = c.pair_score(&c.bases[1], &targets[1], &s, 0.5);
    let d = german.distance_m;
    assert!(
        close(
            german.chance,
            1e-4 * (1.0 + (2.0e6 - d) / 2.0e6) * 20.0 * 0.5
        ),
        "{}",
        german.chance
    );
    // Nobody strikes his own side or a neutral.
    for (b, t) in [(0, 1), (1, 0), (0, 2), (1, 2)] {
        assert_eq!(c.pair_score(&c.bases[b], &targets[t], &s, 0.5).chance, 0.0);
    }
    // With sure draws each base strikes its enemy only.
    let strikes = c.air_session(&s, |_, _, _| 0.0);
    let pairs: Vec<(usize, usize, i64)> =
        strikes.iter().map(|x| (x.base, x.target, x.side)).collect();
    assert_eq!(pairs, vec![(0, 0, 1), (1, 1, 2)]);
}

#[test]
fn at_night_only_classes_in_service_by_the_year_fly() {
    let mut c = cover();
    c.bases[0].groups[0].squadrons.push(Squadron {
        class: "Bomber".into(),
        count: 4,
    });
    let mut roster = crate::roster::Roster::default();
    for (class, appearance) in [("Patrol", 19410101), ("Bomber", 19440301)] {
        roster.add(crate::roster::RosterClass {
            class_name: class.into(),
            origin: "British".into(),
            category: "Air".into(),
            type_code: 304,
            appearance,
            disappearance: 19480101,
            display_name: String::new(),
            hulls: Vec::new(),
        });
    }
    c.sides = Some(roster);
    let bases = session_bases(&c);
    let boat = at(0.0, 1000.0);
    let targets = [AirTarget::boat(boat, 2)];
    let day = c.pair_score(
        &c.bases[0],
        &targets[0],
        &input(&bases, &targets, boat, 1.0),
        1.0,
    );
    assert_eq!(day.squadrons.len(), 2);
    let night = c.pair_score(
        &c.bases[0],
        &targets[0],
        &input(&bases, &targets, boat, 0.0),
        1.0,
    );
    assert_eq!(night.squadrons.len(), 1);
    assert_eq!(night.squadrons[0].0.class, "Patrol");
    // Only the patrol aircraft's terms, × 0.5.
    assert!(close(night.chance, 1.5e-3 * 0.5), "{}", night.chance);
}

#[test]
fn a_strike_draws_its_squadron_size_loadout_and_search_point() {
    let mut c = cover();
    c.bases[0].groups[0].squadrons.push(Squadron {
        class: "Bomber".into(),
        count: 4,
    });
    let bases = session_bases(&c);
    let boat = at(0.0, 1000.0);
    let cruiser = AirTarget {
        key: 3,
        at: at(4.0, 1003.0),
        side: 2,
        kind: TargetKind::Ship(7),
        group: 30,
    };
    let targets = [AirTarget::boat(boat, 2), cruiser];
    let mut s = input(&bases, &targets, boat, 1.0);
    s.percent = [1.0e6; 3];
    // Draws: launch 0, the first squadron (patrol), the top of the size, no scatter.
    let first = c.air_session(&s, |_, _, n| [0.0, 0.0, 0.999, 0.0, 0.0][n as usize]);
    assert_eq!(first.len(), 2);
    // The boat: n = 4, reach ceil(3 × 0.5 + 1) = 3, × 0.5: most 6 → 5 aircraft; depth
    // charges; heading for the boat.
    assert_eq!(first[0].class, "Patrol");
    assert_eq!(first[0].count, 5);
    assert_eq!(first[0].loadout.as_deref(), Some("8xDepth Charge"));
    assert!(first[0].search_at.distance(boat) < 1e-6);
    // The heavy cruiser in a group of 30: n = 12; floor(0.999 × 12 × 3 × 0.5) = 17, at most
    // the squadron's 8; 500 kg bombs.
    assert_eq!(first[1].count, 8);
    assert_eq!(first[1].loadout.as_deref(), Some("4x500Kg Bombs"));
    // The second squadron (bombers), the least size, the search point within 10 km.
    let second = c.air_session(&s, |_, _, n| [0.0, 0.75, 0.0, 0.999, 0.3][n as usize]);
    assert_eq!(second[0].class, "Bomber");
    assert_eq!(second[0].count, 1);
    // A bomber has no anti-submarine loadout: its first general one.
    assert_eq!(second[0].loadout.as_deref(), Some("16x250Kg Bombs"));
    let off = second[0].search_at.distance(boat);
    assert!(off > 9000.0 && off <= DETECTION_RADIUS, "{off}");
    // At the default 10 % the boat's chance is 1.5e-4 × 3 × 10 = 4.5e-3: a draw at the
    // chance or above launches nothing.
    let mut low = input(&bases, &targets, boat, 1.0);
    low.targets = &targets[..1];
    assert!(c.air_session(&low, |_, _, _| 4.51e-3).is_empty());
    assert_eq!(c.air_session(&low, |_, _, _| 4.49e-3).len(), 1);
}

#[test]
fn near_a_naval_base_of_the_target_side_raids_are_8_to_12_of_one_type() {
    let mut c = cover();
    let boat = at(0.0, 1000.0);
    // A German naval base 40 km from the boat; the target (the boat) is German.
    c.naval_bases.push(AirBase {
        groups: Vec::new(),
        ..base("Port", "German", 2, at(0.0, 1040.0), 2)
    });
    assert!(c.naval_base_near(boat, 2, DATE, when()));
    assert!(!c.naval_base_near(boat, 1, DATE, when()));
    assert!(!c.naval_base_near(at(0.0, 900.0), 2, DATE, when()));
    let bases = session_bases(&c);
    let targets = [AirTarget::boat(boat, 2)];
    let mut s = input(&bases, &targets, boat, 1.0);
    s.percent = [1.0e6; 3];
    let low = c.air_session(&s, |_, _, _| 0.0);
    let high = c.air_session(&s, |_, _, n| if n == 2 { 0.999 } else { 0.0 });
    // 8–12 although the squadron holds 8: the squadron's size is no bound.
    assert_eq!((low[0].count, high[0].count), (8, 12));
    // At night × 0.5: 12 → 6.
    s.light = 0.0;
    let night = c.air_session(&s, |_, _, n| if n == 2 { 0.999 } else { 0.0 });
    assert_eq!(night[0].count, 6);
}

#[test]
fn no_targets_or_no_bases_in_range_launch_nothing() {
    let c = cover();
    let bases = session_bases(&c);
    let boat = at(0.0, 1000.0);
    let none: [AirTarget; 0] = [];
    let mut s = input(&bases, &none, boat, 1.0);
    s.percent = [1.0e6; 3];
    assert!(c.air_session(&s, |_, _, _| 0.0).is_empty());
    // The boat beyond the squadron's radius (2100 km): no squadron qualifies.
    let far = at(0.0, 2100.0);
    let targets = [AirTarget::boat(far, 2)];
    let mut s = input(&bases, &targets, far, 1.0);
    s.percent = [1.0e6; 3];
    assert!(c.air_session(&s, |_, _, _| 0.0).is_empty());
}

#[test]
fn loadouts_follow_the_target_kind() {
    let c = cover();
    assert_eq!(
        c.loadout_for("PATROL", TargetKind::Submarine).as_deref(),
        Some("8xDepth Charge")
    );
    for t in [6, 11] {
        assert_eq!(
            c.loadout_for("Patrol", TargetKind::Ship(t)).as_deref(),
            Some("4x500Kg Bombs")
        );
    }
    for t in [4, 12, 102, -1] {
        assert_eq!(
            c.loadout_for("Patrol", TargetKind::Ship(t)).as_deref(),
            Some("8x250Kg Bombs")
        );
    }
    assert_eq!(c.loadout_for("Fighter", TargetKind::Submarine), None);
}

/// The fixture's base 360 km from a boat at 47 N 7 W, sure chance.
fn sure() -> (AirCover, WorldPos) {
    let mut c = cover();
    c.bases[0].position = WorldPos::from_geo(GeoPos::new(-5.0, 50.0, 0.0));
    c.settings.default_percent = 1.0e6;
    (c, WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0)))
}

fn day() -> CampaignTime {
    CampaignTime::from_ymd_hm(1943, 6, 1, 10, 0).unwrap()
}

/// Sessions of the running clock in the `minutes` after [`day`] (no stop for weather).
fn sessions_after_day(c: &AirCover, minutes: f64) -> usize {
    let every = c.settings.session_seconds / 60.0;
    let k = |t: f64| (t / every).floor();
    let t0 = day().0 as f64;
    (k(t0 + minutes) - k(t0)) as usize
}

#[test]
fn sessions_launch_at_once_deterministically_with_a_seed() {
    let (c, boat) = sure();
    let run = |seed: u64| {
        let mut p = AirPatrols::new(seed);
        p.update(&c, day(), boat, 2);
        (1..=8)
            .flat_map(|h| p.update(&c, day().plus_minutes(60.0 * f64::from(h)), boat, 2))
            .collect::<Vec<_>>()
    };
    let a = run(3);
    assert_eq!(a, run(3));
    assert_ne!(a, run(4));
    // Every 15 min 10 s (10 logic steps of 91 s): 31 or 32 sessions in 8 h, each a strike
    // at the boat, at the session's own time.
    assert_eq!(a.len(), sessions_after_day(&c, 480.0));
    assert!((31..=32).contains(&a.len()));
    let every = c.settings.session_seconds / 60.0;
    for l in &a {
        assert_eq!(l.at, CampaignTime((l.key.0 as f64 * every).round() as i64));
        assert_eq!(l.target, PLAYER_TARGET);
        assert_eq!(l.target_at, Some(boat));
        assert_eq!(l.loadout.as_deref(), Some("8xDepth Charge"));
        assert!(l.search_at.horizontal_distance(boat) <= DETECTION_RADIUS + 1.0);
    }
    let g = a[0].to_mis_group();
    assert_eq!(g.units.len(), a[0].count as usize + 1);
    assert_eq!(g.units[0].type_code, 304);
    assert_eq!(g.units[0].loadout.as_deref(), Some("8xDepth Charge"));
    assert_eq!(g.units.last().unwrap().type_code, AIR_BASE_TYPE);
}

#[test]
fn the_take_off_delay_is_an_option() {
    let (c, boat) = sure();
    let mut p = AirPatrols::new(3);
    p.options.takeoff_delay = true;
    p.update(&c, day(), boat, 2);
    let mut all = Vec::new();
    for m in (15..=12 * 60).step_by(15) {
        let t = day().plus_minutes(f64::from(m));
        let got = p.update(&c, t, boat, 2);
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
fn the_units_near_the_boat_are_targets_too() {
    let (mut c, boat) = sure();
    // A German base 300 km from the boat: it strikes an Allied merchant near her, without
    // any contact report.
    c.bases[0].origin = "German".into();
    c.bases[0].file_side = 2;
    let mut p = AirPatrols::new(5);
    p.nearby = vec![AirTarget {
        key: 17,
        at: boat.offset(glam::DVec3::new(3000.0, 0.0, 0.0)),
        side: 1,
        kind: TargetKind::Ship(102),
        group: 12,
    }];
    p.update(&c, day(), boat, 2);
    let got = p.update(&c, day().plus_minutes(60.0), boat, 2);
    assert_eq!(got.len(), sessions_after_day(&c, 60.0));
    assert!(!got.is_empty());
    for l in &got {
        assert_eq!((l.target, l.side), (17, 2));
        assert_eq!(l.loadout.as_deref(), Some("8x250Kg Bombs"));
    }
    assert!(got[0].to_mis_group().name.ends_with(".17"));
}

#[test]
fn a_carrier_at_sea_launches_and_is_the_aircraft_home() {
    let (mut c, boat) = sure();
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
    let carrier = CarrierAtSea {
        unit: 12,
        name: "Bogue".into(),
        class: "CVEBogue".into(),
        origin: "US".into(),
        side: 1,
        position: WorldPos::from_geo(GeoPos::new(-7.2, 47.1, 0.0)),
        rating: 3,
    };
    assert!(c.is_carrier("CVEBogue") && !c.is_carrier("Base"));
    let run = |side: i64| {
        let mut p = AirPatrols::new(5);
        p.update_with_carriers(&c, day(), boat, side, std::slice::from_ref(&carrier));
        let t = day().plus_minutes(60.0);
        p.update_with_carriers(&c, t, boat, side, std::slice::from_ref(&carrier))
    };
    let all = run(2);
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
    // A friendly carrier never strikes the player; without carriers nothing.
    assert!(run(1).is_empty());
    let mut q = AirPatrols::new(5);
    q.update(&c, day(), boat, 2);
    assert!(q.update(&c, day().plus_minutes(60.0), boat, 2).is_empty());
}

#[test]
fn bad_weather_stops_the_session_clock_in_every_set() {
    let (c, boat) = sure();
    let run = |fog: i64, grounding: Option<i64>| {
        let mut p = AirPatrols::new(5);
        p.fog_level = fog;
        p.grounding_fog_level = grounding;
        p.update(&c, day(), boat, 2);
        (1..=4)
            .flat_map(|h| p.update(&c, day().plus_minutes(60.0 * f64::from(h)), boat, 2))
            .count()
    };
    // Up to light fog the clock runs; from the gate's level on it stands, with or without a
    // profile level.
    assert_eq!(run(1, None), run(0, None));
    assert!(run(1, None) > 0);
    assert_eq!(run(AIR_WEATHER_GATE, None), 0);
    assert_eq!(run(3, None), 0);
    assert_eq!(run(2, Some(2)), 0);
    // A profile level under the gate grounds the bases from there.
    assert_eq!(run(1, Some(1)), 0);
}

#[test]
fn the_clock_resumes_where_it_stopped_after_bad_weather() {
    let (c, boat) = sure();
    let every = c.settings.session_seconds / 60.0;
    let mut p = AirPatrols::new(5);
    p.update(&c, day(), boat, 2);
    // Two hours of bad weather: no session, the clock stands still.
    p.fog_level = 2;
    assert!(p.update(&c, day().plus_minutes(60.0), boat, 2).is_empty());
    assert!(p.update(&c, day().plus_minutes(120.0), boat, 2).is_empty());
    // Cleared: the countdown goes on from where it stood, so the sessions come two hours
    // later than without the stop.
    p.fog_level = 0;
    let mut q = AirPatrols::new(0);
    reload(&p, &mut q);
    let got = q.update(&c, day().plus_minutes(180.0), boat, 2);
    assert_eq!(got.len(), sessions_after_day(&c, 60.0));
    for l in &got {
        let want = CampaignTime((l.key.0 as f64 * every).round() as i64 + 120);
        assert_eq!(l.at, want);
        assert!(l.at > day().plus_minutes(120.0) && l.at <= day().plus_minutes(180.0));
    }
}

#[test]
fn a_save_from_a_shorter_session_interval_does_not_stall_the_sessions() {
    let (c, boat) = sure();
    // Saved under 90 s steps: its last session number runs ahead of the 91 s clock.
    let mut short = c.clone();
    short.settings.session_seconds = 10.0 * 90.0;
    let mut p = AirPatrols::new(5);
    p.update(&short, day(), boat, 2);
    let mut q = AirPatrols::new(0);
    reload(&p, &mut q);
    // The first update restarts the count; the sessions go on from there.
    assert!(q.update(&c, day().plus_minutes(60.0), boat, 2).is_empty());
    let got = q.update(&c, day().plus_minutes(120.0), boat, 2);
    let want = sessions_after_day(&c, 120.0) - sessions_after_day(&c, 60.0);
    assert!(want > 0);
    assert_eq!(got.len(), want);
}

#[test]
fn the_weather_term_is_an_option() {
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
    // A gale keeps every aircraft down with the option, none without it.
    let (c, boat) = sure();
    let run = |weather: bool| {
        let mut p = AirPatrols::new(5);
        p.weather = gale;
        p.options.weather = weather;
        p.update(&c, day(), boat, 2);
        p.update(&c, day().plus_minutes(60.0), boat, 2).len()
    };
    assert_eq!(run(false), sessions_after_day(&c, 60.0));
    assert!(run(false) > 0);
    assert_eq!(run(true), 0);
}

#[test]
fn direction_finding_is_an_option() {
    let (c, _) = sure();
    let sent_from = WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0));
    let boat = WorldPos::from_geo(GeoPos::new(-7.0, 48.0, 0.0));
    let every = c.settings.session_seconds / 60.0;
    let run = |option: bool, detect_after: Option<u32>| {
        let mut p = AirPatrols::new(11);
        p.options.direction_finding = option;
        p.update(&c, day(), boat, 2);
        p.radio_message_sent_at(&c, 2, sent_from);
        // Stock's 30 over 10: three sessions.
        assert_eq!(p.radio_fix_sessions, 3);
        let mut all = Vec::new();
        for q in 1..=8u32 {
            if detect_after == Some(q) {
                p.player_detected(&c, 2);
            }
            all.extend(p.update(&c, day().plus_minutes(every * f64::from(q)), boat, 2));
        }
        assert_eq!(p.radio_fix, None, "the fix gives way");
        let first = all.iter().map(|l| l.key.0).min().unwrap();
        all.into_iter()
            .map(|l| {
                let at_fix = l.search_at.horizontal_distance(sent_from) <= DETECTION_RADIUS + 1.0;
                (l.key.0 - first, at_fix)
            })
            .collect::<Vec<_>>()
    };
    // Off: always at the boat.
    assert!(run(false, None).iter().all(|&(_, at_fix)| !at_fix));
    // On: the three sessions after the message search where it was sent.
    let a = run(true, None);
    assert_eq!(a, run(true, None), "deterministic");
    for &(s, at_fix) in &a {
        assert_eq!(at_fix, s < 3, "session {s}");
    }
    // Detected after the first session: at the boat again.
    for (s, at_fix) in run(true, Some(2)) {
        assert_eq!(at_fix, s < 1, "session {s}");
    }
    // The fix comes back from a save.
    let mut p = AirPatrols::new(1);
    p.radio_message_sent_at(&c, 2, sent_from);
    let mut q = AirPatrols::new(0);
    reload(&p, &mut q);
    assert_eq!((q.radio_fix, q.radio_fix_sessions), (Some(sent_from), 3));
}

#[test]
fn strikes_at_reported_ships_far_from_the_boat_are_an_option() {
    let (mut c, _) = sure();
    c.bases[0].origin = "German".into();
    c.bases[0].file_side = 2;
    let ships = WorldPos::from_geo(GeoPos::new(-5.0, 47.3, 0.0));
    let boat = WorldPos::from_geo(GeoPos::new(-5.0, 46.0, 0.0));
    let run = |option: bool| {
        let mut p = AirPatrols::new(7);
        p.options.report_strikes = option;
        p.update(&c, day(), boat, 2);
        p.contact_report_sent(&c, 2, ships, 20);
        let every = c.settings.session_seconds / 60.0;
        p.update(&c, day().plus_minutes(every), boat, 2)
    };
    assert!(run(false).is_empty(), "nothing near the boat to strike");
    let sent = run(true);
    assert_eq!(sent.len(), 1);
    let l = &sent[0];
    assert_eq!((l.side, l.target), (2, REPORTED_TARGET));
    assert!(l.search_at.horizontal_distance(ships) <= DETECTION_RADIUS + 1.0);
    // The class's anti-ship loadout, handed to the mission group.
    assert_eq!(l.loadout.as_deref(), Some("8x250Kg Bombs"));
    assert_eq!(
        l.to_mis_group().units[0].loadout.as_deref(),
        Some("8x250Kg Bombs")
    );
}

#[test]
fn raids_appear_41_km_out_towards_their_base_and_fly_in_at_80_percent_and_100_m() {
    // *reference*: 41 km from the target, 80 % of the cruise speed, 100 m.
    let target = WorldPos::from_geo(GeoPos::new(-7.0, 47.0, 0.0));
    let launch = AirLaunch {
        search_at: target.offset(glam::DVec3::new(6000.0, 0.0, 0.0)),
        target_at: Some(target),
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
    let d = start.horizontal_distance(target);
    assert!((d - ARRIVAL_DISTANCE_M).abs() < 500.0, "{d}");
    assert!(
        start.horizontal_distance(launch.base.position)
            < launch.base.position.horizontal_distance(target)
    );
    let want = 100.0 * ARRIVAL_SPEED_SHARE / opensh_core::units::KNOT;
    assert!((g.units[0].waypoints[0].speed_kn - want).abs() < 1e-9);
    assert_eq!(g.units[0].height, ARRIVAL_HEIGHT_M);
    assert_eq!(g.units[0].waypoints[0].height, ARRIVAL_HEIGHT_M);
    // It heads for its search point.
    let [slong, slat, _] = launch.search_at.to_mission();
    assert_eq!(
        (g.units[0].waypoints[0].long, g.units[0].waypoints[0].lat),
        (slong, slat)
    );
    // A launch saved without the target's place appears 41 km from the search point.
    let old = AirLaunch {
        target_at: None,
        ..launch
    };
    let g = old.to_mis_group();
    let start = WorldPos::from_mission(g.units[0].long, g.units[0].lat, 0.0);
    let d = start.horizontal_distance(old.search_at);
    assert!((d - ARRIVAL_DISTANCE_M).abs() < 500.0, "{d}");
    // The base (the aircraft's home) is where it appeared.
    assert_eq!(g.units[1].long, g.units[0].long);
}

/// The reactive air cover's rise: the full factor at the sighting, linearly back to 1 over
/// the decay, and 1 before the sighting.
#[test]
fn a_sighting_boost_decays_over_its_days() {
    let b = SightingBoost {
        factor: 1.5,
        decay_days: 3.0,
    };
    assert_eq!(b.at(0.0), 1.5);
    assert!((b.at(1.5 * 1440.0) - 1.25).abs() < 1e-12);
    assert_eq!(b.at(3.0 * 1440.0), 1.0);
    assert_eq!(b.at(10.0 * 1440.0), 1.0);
    assert_eq!(b.at(-1.0), 1.0, "not yet sighted");
    let none = SightingBoost {
        decay_days: 0.0,
        ..b
    };
    assert_eq!(none.at(0.0), 1.0);
}

/// A sighting counts for its two-digit grid square only, and only with the extra.
#[test]
fn a_sighting_raises_the_chance_in_its_area_only_with_the_extra() {
    let (_, boat) = sure();
    let mut p = AirPatrols::new(1);
    assert!(!p.sighted(boat, day()), "off: nothing kept");
    assert!(p.sightings.is_empty());
    assert_eq!(p.sighting_factor(boat, day()), 1.0);
    p.reactive = Some(SightingBoost {
        factor: 1.5,
        decay_days: 3.0,
    });
    assert!(p.sighted(boat, day()));
    let area = crate::grid::GridSquare::name_at(boat.to_geo(), SIGHTING_AREA_DIGITS).unwrap();
    assert_eq!(area.len(), 4, "{area}");
    assert_eq!(p.sightings.get(&area), Some(&day()));
    assert_eq!(p.sighting_factor(boat, day()), 1.5);
    let day_on = day().plus_minutes(1440.0);
    assert!((p.sighting_factor(boat, day_on) - (1.0 + 0.5 * 2.0 / 3.0)).abs() < 1e-12);
    // Two degrees away is another area.
    let away = WorldPos::from_geo(GeoPos::new(-9.0, 47.0, 0.0));
    assert_eq!(p.sighting_factor(away, day()), 1.0);
    // A later sighting there starts the rise again; it never adds up.
    assert!(p.sighted(boat, day_on));
    assert_eq!(p.sighting_factor(boat, day_on), 1.5);
}

/// With the extra, the sessions after a sighting launch more often in its area (the same
/// draws against a larger chance); without a sighting, as without the extra. The rise runs
/// out after its days, and the sightings are saved.
#[test]
fn the_sessions_after_a_sighting_launch_more_and_the_rise_runs_out() {
    let (mut c, boat) = sure();
    c.settings.default_percent = 600.0;
    let boost = SightingBoost {
        factor: 1.5,
        decay_days: 3.0,
    };
    let run = |reactive: Option<SightingBoost>, sight: bool| {
        let mut p = AirPatrols::new(9);
        p.reactive = reactive;
        p.update(&c, day(), boat, 2);
        if sight {
            p.sighted(boat, day());
        }
        let launches: Vec<AirLaunch> = (1..=24)
            .flat_map(|h| p.update(&c, day().plus_minutes(60.0 * f64::from(h)), boat, 2))
            .collect();
        (launches, p)
    };
    let (plain, off) = run(None, true);
    let (quiet, _) = run(Some(boost), false);
    assert_eq!(quiet, plain, "no sighting: as without the extra");
    assert!(off.sightings.is_empty());
    let (raised, p) = run(Some(boost), true);
    assert!(
        !plain.is_empty() && raised.len() > plain.len(),
        "{} {}",
        plain.len(),
        raised.len()
    );
    let keys = |v: &[AirLaunch]| v.iter().map(|l| l.key).collect::<Vec<_>>();
    assert!(keys(&plain).iter().all(|k| keys(&raised).contains(k)));
    // Saved and loaded: the sighting stands; a save without any has no such key.
    let mut back = AirPatrols::new(0);
    reload(&p, &mut back);
    assert_eq!(back.sightings, p.sightings);
    assert!(
        opensh_save::to_value(&off)
            .as_object()
            .unwrap()
            .get("sightings")
            .is_none()
    );
    // Three days on the rise has run out and the sighting goes.
    let mut p = p;
    p.update(&c, day().plus_minutes(3.0 * 1440.0 + 1.0), boat, 2);
    assert!(p.sightings.is_empty());
}
