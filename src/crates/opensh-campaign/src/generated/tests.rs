use super::compose::SeatKind;
use super::floor::deep_around;
use super::search::{self, SEAT_CONE_DEG, SEAT_DISTANCE_M};
use super::*;
use crate::layers::{Layer, parse_layer};
use crate::roster::{Roster, RosterClass, SideEntry};
use crate::time::CampaignTime;

const COMPOSITIONS: [Composition; 2] = [Composition::Search, Composition::Preset];

fn no_data() -> Vfs {
    Vfs::new(Vec::<std::path::PathBuf>::new()).unwrap()
}

/// [`generate_core`] with an air cover and a sea floor of the test's.
fn battle_of(
    campaign: &Campaign,
    cover: Option<&AirCover>,
    floor: Option<&dyn SeaFloor>,
    composition: Composition,
    c: &BattleChoices,
    seats: usize,
) -> Result<GeneratedBattle, GeneratedError> {
    let sources = Sources { cover, floor };
    generate_core(
        &no_data(),
        campaign,
        &sources,
        composition,
        c,
        seats,
        "SSTest",
    )
}

fn class(name: &str, origin: &str, t: i64, cat: &str) -> RosterClass {
    RosterClass {
        class_name: name.into(),
        origin: origin.into(),
        category: cat.into(),
        type_code: t,
        appearance: 0,
        disappearance: 99_999_999,
        display_name: name.into(),
        hulls: Vec::new(),
    }
}

/// A roster with a cargo ship, a tanker, a destroyer, a cruiser, a patrol aircraft and the
/// test boat; Britain Allied from `british_from`, Germany Axis throughout.
fn roster(british_from: u32) -> Roster {
    let mut roster = Roster::default();
    roster.add(class("Cargo1", "British", 102, "Sea"));
    roster.add(class("Tank1", "British", 101, "Sea"));
    roster.add(class("Destr1", "British", 4, "Sea"));
    roster.add(class("Cruis1", "British", 7, "Sea"));
    roster.add(class("Plane1", "British", 304, "Air"));
    roster.add(class("SSTest", "German", 200, "Submarine"));
    roster.set_sides(vec![
        SideEntry {
            country: "British".into(),
            side: 1,
            start: british_from,
            end: 99_999_999,
        },
        SideEntry {
            country: "German".into(),
            side: 2,
            start: 0,
            end: 99_999_999,
        },
    ]);
    roster
}

/// `[RndGroup n]`: a British convoy of three cargo ships and two destroyers in service from
/// `entry` to `exit`, starting at `from` and sailing to each of `route` (map metres).
fn convoy(
    n: u32,
    name: &str,
    window: (u32, u32),
    from: (f64, f64),
    route: &[(f64, f64)],
) -> String {
    let mut s = format!(
        "[RndGroup {n}]\nGroupName={name}\nCategory=0\nCommandEntry=0\nLong={}\nLat={}\n\
         Heading=90\nSpeed=8\nColumnsNo=3\nSpacing=500\nDelayMin=60\nDelayMinInterv=1000\n\
         SpawnProbability=100\nRandStartRadius=0\nGameEntryDate={}\nGameEntryTime=0\n\
         GameExitDate={}\nGameExitTime=0\n\n\
         [RndGroup {n}.RndUnit 1]\nType=102\nOrigin=British\nSide=1\nNo=3\nEscort=false\n\
         CrewRating=2\nSpawnProbability=100\n\n\
         [RndGroup {n}.RndUnit 2]\nType=4\nOrigin=British\nSide=1\nNo=2\nEscort=true\n\
         SpawnProbability=100\n\n",
        from.0, from.1, window.0, window.1
    );
    for (k, p) in route.iter().enumerate() {
        s.push_str(&format!(
            "[RndGroup {n}.Waypoint {}]\nSpeed=8\nRadius=0\nLong={}\nLat={}\n\n",
            k + 1,
            p.0,
            p.1
        ));
    }
    s
}

/// A campaign of random groups (the text of [`convoy`] sections) and the [`roster`].
fn campaign_of(groups: &str, british_from: u32) -> Campaign {
    let text = format!("[Mission]\nTitle=\n\n{groups}");
    let layer = parse_layer(text.as_bytes(), Layer::Random).unwrap();
    Campaign::from_layers(vec![(Layer::Random, layer)], roster(british_from))
}

/// One convoy template whose route is exactly 100 km long, in service throughout.
fn tiny() -> Campaign {
    campaign_of(
        &convoy(
            1,
            "Test convoy",
            (19_380_101, 19_451_231),
            (0.0, 0.0),
            &[(100_000.0, 0.0)],
        ),
        0,
    )
}

/// The campaign the preset's output was recorded with: a convoy from September 1939 and a
/// task force of 1940-1943, Britain at war from 3 September 1939.
fn preset_campaign() -> Campaign {
    let roster = roster(19_390_903);
    let layer = parse_layer(
        "[Mission]\nTitle=\n\n[RndGroup 1]\nGroupName=Test convoy\nCategory=0\nCommandEntry=0\nLong=0\nLat=0\n\
         Heading=90\nSpeed=8\nColumnsNo=3\nSpacing=500\nDelayMin=60\nDelayMinInterv=1000\n\
         SpawnProbability=100\nRandStartRadius=0\nGameEntryDate=19390901\nGameEntryTime=0\n\
         GameExitDate=19451231\nGameExitTime=0\n\n\
         [RndGroup 1.RndUnit 1]\nType=102\nOrigin=British\nSide=1\nNo=3\nEscort=false\nCrewRating=2\n\
         SpawnProbability=100\n\n\
         [RndGroup 1.RndUnit 2]\nType=101\nOrigin=British\nSide=1\nNo=1\nEscort=false\n\
         SpawnProbability=100\n\n\
         [RndGroup 1.RndUnit 3]\nType=4\nOrigin=British\nSide=1\nNo=2\nEscort=true\n\
         SpawnProbability=100\n\n\
         [RndGroup 1.Waypoint 1]\nSpeed=8\nRadius=0\nLong=100000\nLat=0\n\n\
         [RndGroup 1.Waypoint 2]\nSpeed=9\nRadius=0\nLong=150000\nLat=80000\n\n\
         [RndGroup 2]\nGroupName=Test force\nCategory=0\nCommandEntry=0\nLong=-50000\nLat=200000\n\
         Heading=0\nSpeed=14\nColumnsNo=2\nSpacing=800\nDelayMin=60\nDelayMinInterv=1000\n\
         SpawnProbability=100\nRandStartRadius=0\nGameEntryDate=19400101\nGameEntryTime=0\n\
         GameExitDate=19431231\nGameExitTime=0\n\n\
         [RndGroup 2.RndUnit 1]\nType=7\nOrigin=British\nSide=1\nNo=2\nEscort=false\n\
         SpawnProbability=100\n\n\
         [RndGroup 2.RndUnit 2]\nType=4\nOrigin=British\nSide=1\nNo=4\nEscort=true\n\
         SpawnProbability=100\n\n\
         [RndGroup 2.Waypoint 1]\nSpeed=14\nRadius=0\nLong=-50000\nLat=260000\n\n\
         [RndGroup 2.Waypoint 2]\nSpeed=14\nRadius=0\nLong=20000\nLat=330000\n"
            .as_bytes(),
        Layer::Random,
    )
    .unwrap();
    Campaign::from_layers(vec![(Layer::Random, layer)], roster)
}

/// A cover with one Allied base (`x`, `y` in mission metres) holding `count` Plane1
/// aircraft of radius `radius_m`.
fn cover_with_base(x: f64, y: f64, count: u32, radius_m: f64) -> AirCover {
    use crate::air::{AirBase, AirGroupList, AirType, Squadron};
    use crate::layers::Window;
    let mut cover = AirCover::default();
    cover.bases.push(AirBase {
        name: "Test field".into(),
        class: "TestAirBase".into(),
        origin: "British".into(),
        file_side: 1,
        position: opensh_core::coords::WorldPos::from_mission(x, y, 0.0),
        rating: 2,
        window: Window {
            entry: CampaignTime(i64::MIN),
            exit: CampaignTime(i64::MAX),
        },
        groups: vec![AirGroupList {
            start: 0,
            end: u32::MAX,
            squadrons: vec![Squadron {
                class: "Plane1".into(),
                count,
            }],
        }],
    });
    cover.types.insert(
        "plane1".into(),
        AirType {
            class: "Plane1".into(),
            unit_type: 304,
            radius_m,
            anti_submarine: true,
            anti_ship_loadout: None,
        },
    );
    cover
}

fn air_choices() -> BattleChoices {
    BattleChoices {
        escort_size: 1,
        air_cover: 1,
        target_size: 3,
        ..BattleChoices::default()
    }
}

/// FNV-1a of `bytes`.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn counts_match_the_menu_lists() {
    let n = option_counts();
    assert_eq!(
        (n.time_of_day, n.sea_state, n.target_type, n.range),
        (4, 3, 3, 3)
    );
    assert_eq!((n.years, n.months, n.escort_size), (6, 12, 5));
}

#[test]
fn out_of_range_choices_are_errors() {
    let e = check("range", 3, 3).unwrap_err();
    assert!(matches!(
        e,
        GeneratedError::OutOfRange { what: "range", .. }
    ));
    assert_eq!(check("range", 2, 3).unwrap(), 2);
}

#[test]
fn the_extra_selects_the_preset() {
    use opensh_sim::fidelity::Profile;
    assert_eq!(Composition::of(&Fidelity::default()), Composition::Search);
    assert_eq!(Composition::default(), Composition::Search);
    let plus = Fidelity::new(Profile::OpenShPlus);
    assert_eq!(Composition::of(&plus), Composition::Preset);
    let mut one = Fidelity::default();
    one.set(Switch::GeneratedMissionPreset, true);
    assert_eq!(Composition::of(&one), Composition::Preset);
}

#[test]
fn synthetic_battle_is_deterministic_and_has_the_pieces() {
    let campaign = tiny();
    let c = BattleChoices {
        escort_size: 1,
        air_cover: 1,
        target_size: 0,
        ..BattleChoices::default()
    };
    for composition in COMPOSITIONS {
        let a = battle_of(&campaign, None, None, composition, &c, 3).unwrap();
        let b = battle_of(&campaign, None, None, composition, &c, 3).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.seats, 3);
        assert_eq!(a.target_units, 4 + 2);
        assert_eq!(a.escort_units, 2);
        assert_eq!(a.air_units, 1);
        let file = opensh_sim::mission::mis::parse(a.mis_text.as_bytes()).unwrap();
        assert_eq!(file.units.iter().filter(|u| u.commander).count(), 3);
        assert_eq!(file.groups.len(), 2);
        assert!((194_206..=194_212).contains(&(a.date / 100)), "{}", a.date);
        let other = BattleChoices { seed: 9, ..c };
        let o = battle_of(&campaign, None, None, composition, &other, 3).unwrap();
        assert_ne!(a.mis_text, o.mis_text);
    }
    // The public entry is the search.
    let vfs = no_data();
    let pub_a = generate_with(&vfs, &campaign, &c, 3, "SSTest").unwrap();
    assert_eq!(
        pub_a,
        battle_of(&campaign, None, None, Composition::Search, &c, 3).unwrap()
    );
}

/// A battle dated before the war is fought with the sides of the war's first month: its units
/// carry no country, so the mission loader leaves them on those sides. In the war they carry
/// theirs.
#[test]
fn a_battle_dated_before_the_war_keeps_its_enemies() {
    let group = convoy(
        1,
        "Test convoy",
        (19_380_101, 19_451_231),
        (0.0, 0.0),
        &[(400_000.0, 0.0)],
    );
    let campaign = campaign_of(&group, 19_400_601);
    let cover = cover_with_base(0.0, 100_000.0, 5, 400_000.0);
    for (year_month, at_war) in [(193_901, false), (194_206, true)] {
        let c = BattleChoices {
            year_month,
            ..air_choices()
        };
        for composition in COMPOSITIONS {
            let b = battle_of(&campaign, Some(&cover), None, composition, &c, 2).unwrap();
            assert_eq!(b.date >= 19_400_601, at_war, "{}", b.date);
            let file = opensh_sim::mission::mis::parse(b.mis_text.as_bytes()).unwrap();
            for u in file.all_units() {
                let (country, side) = if u.commander {
                    ("German", 2)
                } else {
                    ("British", 1)
                };
                assert_eq!(u.side, side, "{}", u.name);
                assert_eq!(u.origin, if at_war { country } else { "" }, "{}", u.name);
            }
        }
    }
}

/// The preset writes what OpenSH's generator wrote before the search came: the FNV-1a of
/// 108 battles (three covers, four seeds, three target types, 1, 3 and 8 seats), but for the
/// countries a battle dated before the war leaves out
/// ([`a_battle_dated_before_the_war_keeps_its_enemies`]).
#[test]
fn the_preset_reproduces_its_battles_byte_for_byte() {
    let campaign = preset_campaign();
    let covers = [
        None,
        Some(cover_with_base(0.0, 100_000.0, 5, 400_000.0)),
        Some(cover_with_base(0.0, 250_000.0, 5, 400_000.0)),
    ];
    let mut out = String::new();
    for (ci, cover) in covers.iter().enumerate() {
        for seed in 0..4u64 {
            for tt in 0..3u8 {
                for seats in [1usize, 3, 8] {
                    let c = BattleChoices {
                        seed,
                        target_type: tt,
                        air_cover: (seed % 2) as u8,
                        time_of_day: (seed % 4) as u8,
                        range: (seed % 3) as u8,
                        target_size: (seed % 4) as u8,
                        escort_size: (seed % 5) as u8,
                        year_month: 193_901 + 100 * (seed as u32 % 6),
                        ..BattleChoices::default()
                    };
                    let line = match battle_of(
                        &campaign,
                        cover.as_ref(),
                        None,
                        Composition::Preset,
                        &c,
                        seats,
                    ) {
                        Ok(b) => {
                            let text = b
                                .mis_text
                                .replace("Origin=\nSide=1", "Origin=British\nSide=1")
                                .replace("Origin=\nSide=2", "Origin=German\nSide=2");
                            format!("{:016x}", fnv(text.as_bytes()))
                        }
                        Err(_) => "err".to_string(),
                    };
                    out.push_str(&format!("{ci} {seed} {tt} {seats} {line}\n"));
                }
            }
        }
    }
    assert_eq!(out.lines().count(), 108);
    assert_eq!(fnv(out.as_bytes()), 0x1fb0_1d11_4670_c5c8, "{out}");
}

/// 1 June 1942 plus `days`, `YYYYMMDD`.
fn june_1942_plus(days: i64) -> u32 {
    CampaignTime::from_codes(19_420_601, 1200)
        .unwrap()
        .plus_minutes((days * 1440) as f64)
        .date_code()
}

#[test]
fn the_search_finds_a_group_in_service_within_186_days() {
    let route = [(300_000.0, 0.0)];
    let day_100 = june_1942_plus(100);
    let day_200 = june_1942_plus(200);
    let early = convoy(1, "Early", (day_100, 19_451_231), (0.0, 0.0), &route);
    let late = convoy(2, "Late", (day_200, 19_451_231), (0.0, 500_000.0), &route);
    let both = campaign_of(&format!("{early}{late}"), 0);
    let cands = search::candidates(&both);
    let days = search::search_days(&both, &cands, Kind::Convoy, 19_420_601);
    assert_eq!(days.len(), 86, "days 100 to 185");
    assert_eq!(days[0].date, day_100);
    assert!(days.iter().all(|d| d.live.len() == 1));
    assert!(days.iter().all(|d| cands[d.live[0]].name() == "Early"));
    // The late group alone is never in service within the search.
    let only_late = campaign_of(&late, 0);
    let cands = search::candidates(&only_late);
    assert!(search::search_days(&only_late, &cands, Kind::Convoy, 19_420_601).is_empty());
    // The battles: the early group on a day of its service inside the six months.
    for seed in 0..12 {
        let c = BattleChoices {
            seed,
            ..BattleChoices::default()
        };
        let b = battle_of(&both, None, None, Composition::Search, &c, 1).unwrap();
        assert!(
            (day_100..june_1942_plus(186)).contains(&b.date),
            "{}",
            b.date
        );
        assert!(b.mis_text.contains("GroupName=Early"));
    }
}

#[test]
fn a_spot_lies_at_least_100_km_before_the_routes_end() {
    // 120 km before the end of a 200 km route: allowed; 80 km before: not.
    assert!(search::spot_allowed(200_000.0, 80_000.0));
    assert!(!search::spot_allowed(200_000.0, 120_000.0));
    assert!(search::spot_allowed(100_000.0, 0.0));
    assert!(!search::spot_allowed(90_000.0, 0.0));
    // A route shorter than the margin holds no battle.
    let short = campaign_of(
        &convoy(
            1,
            "Short",
            (19_380_101, 19_451_231),
            (0.0, 0.0),
            &[(90_000.0, 0.0)],
        ),
        0,
    );
    assert!(search::candidates(&short).is_empty());
    // Every battle's group starts with at least 100 km of route ahead.
    let campaign = campaign_of(
        &convoy(
            1,
            "Long",
            (19_380_101, 19_451_231),
            (0.0, 0.0),
            &[(150_000.0, 0.0), (150_000.0, 150_000.0)],
        ),
        0,
    );
    for seed in 0..16 {
        let c = BattleChoices {
            seed,
            ..BattleChoices::default()
        };
        let b = battle_of(&campaign, None, None, Composition::Search, &c, 1).unwrap();
        let file = opensh_sim::mission::mis::parse(b.mis_text.as_bytes()).unwrap();
        let lead = &file.groups[0].units[0];
        let mut at = (lead.long, lead.lat);
        let mut ahead = 0.0;
        for w in &lead.waypoints {
            ahead += (w.long - at.0).hypot(w.lat - at.1);
            at = (w.long, w.lat);
        }
        assert!(ahead >= 100_000.0 - 1.0, "seed {seed}: {ahead}");
    }
}

/// [`deep_around`] over `floor`.
fn deep(floor: &dyn SeaFloor, spot: (f64, f64)) -> bool {
    deep_around(Some(floor), spot)
}

/// A floor of 300 m of water with a shoal 5 m deep, 700 m across, at `shoal`.
fn shoal_at(shoal: (f64, f64)) -> impl Fn(f64, f64) -> Option<f64> {
    move |e, n| {
        let near = (e - shoal.0).hypot(n - shoal.1) < 700.0;
        Some(if near { -5.0 } else { -300.0 })
    }
}

#[test]
fn the_shallow_check_is_a_20_km_square_centred_on_the_spot() {
    let spot = (1_000_000.0, 2_000_000.0);
    let nw = |km: f64| {
        let d = km * 1000.0 / std::f64::consts::SQRT_2;
        (spot.0 - d, spot.1 + d)
    };
    let se = |km: f64| {
        let d = km * 1000.0 / std::f64::consts::SQRT_2;
        (spot.0 + d, spot.1 - d)
    };
    // A shoal 9 km north-west refuses the spot; 15 km north-west does not.
    assert!(!deep(&shoal_at(nw(9.0)), spot));
    assert!(deep(&shoal_at(nw(15.0)), spot));
    // The square is centred: 9 km south-east refuses as well, and the spot itself.
    assert!(!deep(&shoal_at(se(9.0)), spot));
    assert!(!deep(&shoal_at(spot), spot));
    // Ground just below the limit passes; just above it, not; none known passes.
    assert!(deep(&|_: f64, _: f64| Some(-20.5), spot));
    assert!(!deep(&|_: f64, _: f64| Some(-19.5), spot));
    assert!(deep(&|_: f64, _: f64| None, spot));
    assert!(deep_around(None, spot));
}

#[test]
fn the_search_keeps_the_battle_off_shallow_water() {
    // Shallow (10 m) west of 50 km east, deep beyond; the route runs east from 0 to 300 km.
    let floor = |e: f64, _: f64| Some(if e < 50_000.0 { -10.0 } else { -300.0 });
    let campaign = campaign_of(
        &convoy(
            1,
            "East",
            (19_380_101, 19_451_231),
            (0.0, 0.0),
            &[(300_000.0, 0.0)],
        ),
        0,
    );
    for seed in 0..24 {
        let mut d = Draw::new(seed);
        let found = search::find(
            &campaign,
            Kind::Convoy,
            19_420_601,
            None,
            Some(&floor as &dyn SeaFloor),
            &mut d,
        )
        .unwrap();
        let e = found.place.centre.0;
        assert!((59_000.0..=200_000.0).contains(&e), "seed {seed}: {e}");
    }
    // Shallow everywhere: no spot; the battle goes to the fallback legs.
    let mut d = Draw::new(1);
    let shallow = |_: f64, _: f64| Some(-5.0);
    assert!(
        search::find(
            &campaign,
            Kind::Convoy,
            19_420_601,
            None,
            Some(&shallow as &dyn SeaFloor),
            &mut d,
        )
        .is_none()
    );
    let b = battle_of(
        &campaign,
        None,
        Some(&shallow as &dyn SeaFloor),
        Composition::Search,
        &BattleChoices::default(),
        1,
    )
    .unwrap();
    assert!(b.target_units > 0);
}

#[test]
fn seats_wait_2_to_6_km_ahead_within_45_degrees_of_the_course_clear_of_the_ships() {
    let campaign = tiny();
    let boat = campaign.roster().class("German", "SSTest").unwrap();
    let kind = SeatKind {
        roster: campaign.roster(),
        boat,
        date: 19_420_601,
        sides: 19_420_601,
    };
    let cands = search::candidates(&campaign);
    let place = search::place_on(&cands[0], Kind::Convoy, 0.0);
    assert!((place.course_deg - 90.0).abs() < 1e-9);
    let (near, far) = SEAT_DISTANCE_M;
    for range in 0..3 {
        let third = (far - near) / 3.0;
        let band = near + third * range as f64..=near + third * (range + 1) as f64;
        for seed in 0..20 {
            // A ship of the target group dead ahead in the middle of the band (the course is
            // east): no seat starts within 500 m of it.
            let mid = near + third * (range as f64 + 0.5);
            let ships = [(place.centre.0 + mid, place.centre.1)];
            let seats = search::place_seats(&kind, &place, range, 8, &ships, &mut Draw::new(seed));
            assert_eq!(seats.len(), 8);
            for (i, s) in seats.iter().enumerate() {
                let off = (s.long - place.centre.0, s.lat - place.centre.1);
                let dist = off.0.hypot(off.1);
                assert!(
                    (band.start() - 1e-6..=band.end() + 1e-6).contains(&dist),
                    "range {range}: {dist}"
                );
                let b = compose::bearing(place.centre, (s.long, s.lat));
                let diff = (b - place.course_deg + 180.0).rem_euclid(360.0) - 180.0;
                assert!(diff.abs() <= SEAT_CONE_DEG + 1e-9, "{diff}");
                assert!(s.commander && s.class == "SSTest");
                // Heading for the target, the first waypoint towards it.
                let to = compose::bearing((s.long, s.lat), place.centre);
                assert!((s.heading_deg - to).abs() < 1e-9);
                let w = &s.waypoints[0];
                let left = (w.long - place.centre.0).hypot(w.lat - place.centre.1);
                assert!(left < dist);
                for t in &seats[..i] {
                    let gap = (t.long - s.long).hypot(t.lat - s.lat);
                    assert!(gap >= 500.0, "range {range} seed {seed}: {gap}");
                }
                let clear = (ships[0].0 - s.long).hypot(ships[0].1 - s.lat);
                assert!(clear >= 500.0, "range {range} seed {seed}: ship {clear}");
            }
        }
    }
}

#[test]
fn the_time_of_day_is_a_local_window_at_30_degrees_west() {
    use opensh_core::coords::WorldPos;
    use opensh_sim::mission::clock_zone_hours;
    // A convoy route along 30 degrees west at about 50 degrees north.
    let x = -3_600_000.0;
    let lon = WorldPos::from_mission(x, 6_000_000.0, 0.0).to_geo().lon;
    assert!((lon + 30.0).abs() < 0.5, "{lon}");
    let campaign = campaign_of(
        &convoy(
            1,
            "West",
            (19_380_101, 19_451_231),
            (x - 100_000.0, 6_000_000.0),
            &[(x + 100_000.0, 6_000_000.0)],
        ),
        0,
    );
    for (window, hours) in [(1u8, 9..18), (3u8, 0..24)] {
        for seed in 0..24 {
            let c = BattleChoices {
                time_of_day: window,
                seed,
                ..BattleChoices::default()
            };
            let b = battle_of(&campaign, None, None, Composition::Search, &c, 2).unwrap();
            let file = opensh_sim::mission::mis::parse(b.mis_text.as_bytes()).unwrap();
            let seat = file.units.iter().find(|u| u.commander).unwrap();
            let seat_lon = WorldPos::from_mission(seat.long, seat.lat, 0.0)
                .to_geo()
                .lon;
            let zone = clock_zone_hours(seat_lon);
            assert_eq!(zone, -2);
            let local = b.time.0;
            assert!(hours.contains(&local));
            if window == 3 {
                assert!(!(9..22).contains(&local), "{local}");
            }
            // The file's clock is the seat's local time; UTC is two hours later.
            let utc = (i64::from(local) - i64::from(zone)).rem_euclid(24);
            if window == 1 {
                assert!((11..20).contains(&utc), "{utc}");
            }
            assert_eq!(file.header.hour, local);
        }
    }
}

#[test]
fn the_search_asks_for_air_cover_only_when_chosen() {
    // A convoy within reach of the base and one 3,000 km away.
    let near = convoy(
        1,
        "Near",
        (19_380_101, 19_451_231),
        (0.0, 0.0),
        &[(300_000.0, 0.0)],
    );
    let far = convoy(
        2,
        "Far",
        (19_380_101, 19_451_231),
        (0.0, 3_000_000.0),
        &[(300_000.0, 3_000_000.0)],
    );
    let campaign = campaign_of(&format!("{near}{far}"), 0);
    let cover = cover_with_base(100_000.0, 100_000.0, 5, 600_000.0);
    let mut seen = [false; 2];
    for seed in 0..24 {
        let with = BattleChoices {
            seed,
            ..air_choices()
        };
        let b = battle_of(&campaign, Some(&cover), None, Composition::Search, &with, 1).unwrap();
        assert_eq!(b.air_base.as_deref(), Some("Test field"), "seed {seed}");
        assert!(b.mis_text.contains("GroupName=Near"));
        let without = BattleChoices {
            air_cover: 0,
            ..with
        };
        let b = battle_of(
            &campaign,
            Some(&cover),
            None,
            Composition::Search,
            &without,
            1,
        )
        .unwrap();
        assert_eq!(b.air_units, 0);
        seen[usize::from(b.mis_text.contains("GroupName=Far"))] = true;
    }
    assert_eq!(seen, [true, true], "without air cover both groups serve");
    // With no base in reach of any group the battle keeps a flight without a base.
    let far_only = campaign_of(&far, 0);
    let b = battle_of(
        &far_only,
        Some(&cover),
        None,
        Composition::Search,
        &air_choices(),
        1,
    )
    .unwrap();
    assert_eq!(b.air_base, None);
    assert_eq!(b.air_units, 3);
}

#[test]
fn scripted_groups_of_the_layers_are_searched() {
    let text = "[Mission]\nTitle=\n\n\
[Group 1]\nGroupName=Scripted convoy\nCommandUnitName=C#1\nCategory=0\n\n\
[Group 1.Unit 1]\nName=C#1\nClass=Cargo1\nType=102\nOrigin=British\nSide=1\n\
DockedShip=false\nGameEntryDate=19420101\nGameEntryTime=0\nGameExitDate=19421231\n\
GameExitTime=0\nLong=0\nLat=0\nHeading=90\nSpeed=7\n\n\
[Group 1.Unit 1.Waypoint 1]\nSpeed=7\nRadius=0\nLong=250000\nLat=0\n\n\
[Group 1.Unit 2]\nName=D#1\nClass=Destr1\nType=4\nOrigin=British\nSide=1\n\
DockedShip=false\nGameEntryDate=19420101\nGameEntryTime=0\nGameExitDate=19421231\n\
GameExitTime=0\nLong=0\nLat=500\nHeading=90\nSpeed=7\n\n\
[Unit 1]\nName=Alone\nClass=Cargo1\nType=102\nOrigin=British\nSide=1\n\
DockedShip=false\nLong=0\nLat=0\n\n";
    let layer = parse_layer(text.as_bytes(), Layer::Scripted).unwrap();
    let campaign = Campaign::from_layers(vec![(Layer::Scripted, layer)], roster(0));
    let cands = search::candidates(&campaign);
    assert_eq!(cands.len(), 1, "the stand-alone unit is no group");
    let place = search::place_on(&cands[0], Kind::Convoy, 50_000.0);
    assert_eq!(place.main.len(), 1);
    assert_eq!(place.escorts.len(), 1);
    assert!((place.centre.0 - 50_000.0).abs() < 1e-6);
    let b = battle_of(
        &campaign,
        None,
        None,
        Composition::Search,
        &BattleChoices::default(),
        1,
    )
    .unwrap();
    assert!(b.mis_text.contains("GroupName=Scripted convoy"));
    assert!((19_420_601..19_421_231).contains(&b.date));
}

#[test]
fn air_cover_flies_from_an_air_base_in_reach() {
    let campaign = tiny();
    // The synthetic convoy's route runs along y = 0; a base 100 km off the sea.
    let cover = cover_with_base(0.0, 100_000.0, 5, 400_000.0);
    let c = air_choices();
    for composition in COMPOSITIONS {
        let a = battle_of(&campaign, Some(&cover), None, composition, &c, 2).unwrap();
        let b = battle_of(&campaign, Some(&cover), None, composition, &c, 2).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.air_base.as_deref(), Some("Test field"));
        // Three aircraft wanted by the size, the squadron holds five.
        assert_eq!(a.air_units, 3);
        let file = opensh_sim::mission::mis::parse(a.mis_text.as_bytes()).unwrap();
        let base: Vec<_> = file.units.iter().filter(|u| u.type_code == 406).collect();
        assert_eq!(base.len(), 1);
        assert!(!base[0].commander);
        assert_eq!((base[0].long, base[0].lat), (0.0, 100_000.0));
        assert_eq!(file.units.iter().filter(|u| u.commander).count(), 2);
        // The aircraft start towards the base, 30 km from the target, and fly to it.
        let air = &file.groups[1];
        assert!(air.units.iter().all(|u| (300..=305).contains(&u.type_code)));
        // The aircraft are not removed at their last waypoint: they search, then go home.
        assert!(air.units.iter().all(|u| !u.delete_on_last_waypoint));
        assert!(
            file.groups[0]
                .units
                .iter()
                .all(|u| u.delete_on_last_waypoint)
        );
        let lead = &air.units[0];
        assert_eq!(lead.waypoints.len(), 1);
        let d_start = (lead.long - lead.waypoints[0].long).hypot(lead.lat - lead.waypoints[0].lat);
        assert!((d_start - 30_000.0).abs() < 100.0, "{d_start}");
        let d_base = (lead.long - base[0].long).hypot(lead.lat - base[0].lat);
        assert!(d_base < 100_000.0 + 40_000.0);
    }
}

#[test]
fn a_squadron_smaller_than_the_flight_limits_it() {
    let campaign = tiny();
    let cover = cover_with_base(0.0, 100_000.0, 1, 400_000.0);
    for composition in COMPOSITIONS {
        let b = battle_of(
            &campaign,
            Some(&cover),
            None,
            composition,
            &air_choices(),
            1,
        )
        .unwrap();
        assert_eq!(b.air_units, 1);
    }
}

#[test]
fn a_base_out_of_the_aircrafts_reach_is_not_used() {
    let campaign = tiny();
    for composition in COMPOSITIONS {
        // 150 km away with a 400 km radius is in reach; the same base at 250 km is not.
        let near = cover_with_base(0.0, 150_000.0, 5, 400_000.0);
        let b = battle_of(&campaign, Some(&near), None, composition, &air_choices(), 1).unwrap();
        assert!(b.air_base.is_some());
        let cover_far = cover_with_base(0.0, 250_000.0, 5, 400_000.0);
        let far = battle_of(
            &campaign,
            Some(&cover_far),
            None,
            composition,
            &air_choices(),
            1,
        )
        .unwrap();
        assert_eq!(far.air_base, None);
        let cover = cover_with_base(0.0, 900_000.0, 5, 400_000.0);
        let b = battle_of(
            &campaign,
            Some(&cover),
            None,
            composition,
            &air_choices(),
            1,
        )
        .unwrap();
        assert_eq!(b.air_base, None);
        // The flight is the roster's, with no base unit in the file.
        assert_eq!(b.air_units, 3);
        let file = opensh_sim::mission::mis::parse(b.mis_text.as_bytes()).unwrap();
        assert!(file.all_units().all(|u| u.type_code != 406));
    }
}

#[test]
fn bad_arguments_are_refused() {
    let campaign = tiny();
    let vfs = no_data();
    let c = BattleChoices::default();
    assert!(matches!(
        generate_with(&vfs, &campaign, &c, 0, "SSTest"),
        Err(GeneratedError::Seats(0))
    ));
    assert!(matches!(
        generate_with(&vfs, &campaign, &c, 9, "SSTest"),
        Err(GeneratedError::Seats(9))
    ));
    assert!(matches!(
        generate_with(&vfs, &campaign, &c, 2, "Nope"),
        Err(GeneratedError::UnknownBoat(_))
    ));
    let late = BattleChoices {
        year_month: 195_001,
        ..c
    };
    assert!(matches!(
        generate_with(&vfs, &campaign, &late, 2, "SSTest"),
        Err(GeneratedError::OutOfRange { what: "year", .. })
    ));
}
