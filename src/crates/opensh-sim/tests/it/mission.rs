//! Mission loading on synthetic `.mis` text (authored here, not copied from the data).

use opensh_core::coords::WorldPos;
use opensh_sim::data::DataError;
use opensh_sim::mission::mis::{self, MisError, ObjectiveKind};
use opensh_sim::mission::{self, build_scenario, mission_frame_position};
use opensh_sim::physics::{KNOT, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{Side, UnitClass, UnitKind};

const SAMPLE: &str = "\r
[Mission]\r
Title=Test convoy\r
MissionType=0\r
MissionDataType=0\r
Year=1941\r
Month=6\r
Day=1\r
Hour=12\r
Minute=30\r
Fog=1\r
Clouds=2\r
Precip=0\r
WindHeading=90\r
WindSpeed=7.000000\r
SeaType=0\r
Briefing=Line one; with a semicolon|Line two\r
\r
[Group 1]\r
GroupName=Convoy\r
CommandUnitName=Lead#1\r
Category=0\r
\r
[Group 1.Unit 1]\r
Name=Lead#1\r
Class=Freighter\r
Type=102\r
Side=1\r
Commander=0\r
GameEntryDate=19380101\r
GameExitDate=19451231\r
Long=-2400000.000000\r
Lat=6000000.000000\r
Height=0.000000\r
Heading=270.000000\r
Speed=8.000000\r
DelayMin=0\r
\r
[Group 1.Unit 1.Waypoint 1]\r
Speed=8.000000\r
Radius=0.000000\r
Loop=-1\r
LoopProbability=100\r
Long=-2410000.000000\r
Lat=6000000.000000\r
Height=0.000000\r
\r
[Group 1.Unit 1.Waypoint 2]\r
Speed=0.000000\r
Radius=0.000000\r
Loop=0\r
LoopProbability=50\r
Long=-2420000.000000\r
Lat=6000000.000000\r
Height=0.000000\r
\r
[Group 1.Unit 2]\r
Name=Follower#1\r
Class=Freighter\r
Type=102\r
Side=1\r
CargoInt=2\r
CargoExt=-1\r
Long=-2400000.000000\r
Lat=6001000.000000\r
Heading=270.000000\r
Speed=8.000000\r
\r
[Unit 1]\r
Name=Boat\r
Class=SubClass\r
Type=200\r
Side=2\r
Commander=1\r
Long=-2401000.000000\r
Lat=5999000.000000\r
Height=0.000000\r
Heading=0.000000\r
Speed=0.000000\r
\r
[Unit 2]\r
Name=Plane#1\r
Class=Bomber\r
Type=301\r
Side=1\r
Loadout= 2xDepth Charge \r
Long=-2400000.000000\r
Lat=6000000.000000\r
\r
[Unit 3]\r
Name=Ghost#1\r
Class=Unknown\r
Type=4\r
Side=0\r
Long=-2400500.000000\r
Lat=6000500.000000\r
\r
[Unit 4]\r
Name=Late#1\r
Class=Freighter\r
Type=102\r
Side=1\r
GameEntryDate=19430101\r
Long=-2400500.000000\r
Lat=6000500.000000\r
\r
[Unit 5]\r
Name=Escort#1\r
Class=Freighter\r
Type=102\r
Side=0\r
DelayMin=142560\r
Long=-2400500.000000\r
Lat=6000500.000000\r
\r
[RndGroup 1]\r
GroupName=Traffic\r
\r
[RndGroup 1.Waypoint 1]\r
Long=0\r
Lat=0\r
\r
[Objective 1]\r
ObjName=Sink\r
Obj=0\r
ObjType=0\r
RenownAwarded=100\r
ClassName=Freighter\r
No=2\r
\r
[Trigger 1]\r
TrigName=T\r
Type=1\r
Time=5\r
\r
[EditorParams]\r
InitLongOff=0.000000\r
InitLatOff=0.000000\r
ZoomIndex=0\r
";

fn hand_class(name: &str) -> Result<UnitClass, DataError> {
    let mut ship = ShipParams::default();
    ship.propulsion.max_speed = 12.0 * KNOT;
    let params = match name {
        "Freighter" => ClassParams::Ship(ship),
        "SubClass" => ClassParams::Submarine(SubmarineParams {
            ship,
            ..SubmarineParams::default()
        }),
        "Bomber" => ClassParams::Aircraft(opensh_sim::air::AircraftParams::stand_in_patrol()),
        _ => return Err(DataError::NotFound(name.to_string())),
    };
    Ok(UnitClass {
        name: name.to_string(),
        model: format!("data/{name}.dat"),
        params,
    })
}

#[test]
fn parses_header_groups_units_and_objectives() {
    let f = mis::parse(SAMPLE.as_bytes()).unwrap();
    assert_eq!(f.header.title, "Test convoy");
    assert_eq!((f.header.year, f.header.month, f.header.day), (1941, 6, 1));
    assert_eq!((f.header.hour, f.header.minute), (12, 30));
    assert_eq!(f.header.wind_speed, 7.0);
    assert_eq!(f.groups.len(), 1);
    assert_eq!(f.groups[0].units.len(), 2);
    assert_eq!(f.groups[0].command_index(), 0);
    let lead = &f.groups[0].units[0];
    assert_eq!(lead.waypoints.len(), 2);
    assert_eq!(lead.waypoints[1].loop_to, Some(0));
    assert_eq!(lead.waypoints[1].loop_probability, 50);
    assert_eq!(lead.waypoints[0].loop_to, None);
    assert_eq!(f.units.len(), 5);
    assert!(f.units[0].commander);
    assert_eq!(
        f.objectives[0].kind,
        ObjectiveKind::DestroyClass {
            class: "Freighter".into(),
            count: 2
        }
    );
    assert_eq!(f.units[1].loadout.as_deref(), Some("2xDepth Charge"));
    assert_eq!(lead.loadout, None);
    assert_eq!(f.groups[0].units[1].cargo_int, Some(2));
    assert_eq!(f.groups[0].units[1].cargo_ext, None);
    assert_eq!(lead.cargo_int, None);
    assert_eq!(f.ignored.get("RndGroup"), Some(&2));
    assert_eq!(f.ignored.get("Trigger"), None, "triggers are parsed");
    assert_eq!(f.triggers.len(), 1);
}

/// The 99-day `DelayMin` (the data's "until spawned" marker) holds a unit only when a
/// spawn event names it or its group; a real start delay holds it either way. The
/// academy's convoy course holds its convoy so with no event, yet its briefing and
/// objectives need the convoy from the start.
#[test]
fn until_spawned_delay_needs_a_spawn_event() {
    let event = "[Trigger 9]\r\nTrigName=Late\r\nType=1\r\nTime=5\r\n\
                 [Event 9]\r\nEventName=Come\r\nType=2\r\nTriggersNo=1\r\nTrigger1=Late\r\n\
                 Inst=Escort#1\r\nCmd=1\r\n";
    let held = |text: &str| {
        let s = build_scenario(&mis::parse(text.as_bytes()).unwrap(), 1, hand_class, |_| {
            None
        });
        let i = s
            .state
            .units
            .iter()
            .position(|u| u.name == "Escort#1")
            .unwrap();
        (s.state.units[i].removed, s.report.delayed)
    };
    assert_eq!(held(SAMPLE), (false, 0), "no event: in play at the start");
    assert_eq!(
        held(&format!("{SAMPLE}{event}")),
        (true, 1),
        "an event spawns it"
    );
    let timed = SAMPLE.replace("DelayMin=142560", "DelayMin=30");
    assert_eq!(held(&timed), (true, 1), "a real delay holds it");
}

#[test]
fn builds_scenario_with_player_origin_and_skips() {
    let f = mis::parse(SAMPLE.as_bytes()).unwrap();
    let s = build_scenario(&f, 1, hand_class, |_| None);
    let r = &s.report;
    // `Escort#1` carries the 99-day "until spawned" delay but no event spawns it: in play.
    assert_eq!(r.spawned, 5, "{r:?}");
    assert_eq!(r.unsupported, 0);
    assert_eq!(r.missing_classes.get("Unknown"), Some(&1));
    assert_eq!(r.out_of_service, 1);
    assert_eq!(r.delayed, 0, "nothing waits for an event");
    assert_eq!(r.skipped(), 2);
    // The file's 12:30 is the local clock of zone UTC−1 at 20° W (`build_scenario` alone
    // keeps it; `load_mission` converts).
    assert_eq!(s.start_utc, (1941, 6, 1, 12, 30, 0));
    assert_eq!(s.clock_offset_h, 0);
    // Origin = the player's start: -20 E (= 20 W), 49.991667 N.
    assert!((s.origin_lat_lon.1 - (-2_401_000.0 / 120_000.0)).abs() < 1e-9);
    assert!((s.origin_lat_lon.0 - 5_999_000.0 / 120_000.0).abs() < 1e-9);

    let st = &s.state;
    let player = st.player().unwrap();
    assert_eq!(st.units[player.index()].kind, UnitKind::Submarine);
    assert_eq!(st.units[player.index()].side, Side::Axis);
    assert_eq!(st.bodies[player.index()].position, glam::DVec3::ZERO);
    assert!(st.ai.helmsman(player).is_none());
    // Air types (300..305) spawn as aircraft.
    let plane = st.units.iter().position(|u| u.name == "Plane#1").unwrap();
    assert_eq!(st.units[plane].kind, UnitKind::Aircraft);
    assert!(st.ai.helmsman(opensh_sim::UnitId(plane as u32)).is_none());

    // The lead: 1000 m east and 1000 m north of the player.
    let lead = st.units.iter().position(|u| u.name == "Lead#1").unwrap();
    let body = st.bodies[lead];
    assert!((body.position.x - 1000.0).abs() < 1e-6);
    assert!((body.position.z + 1000.0).abs() < 1e-6);
    assert!((body.heading - 270f64.to_radians()).abs() < 1e-12);
    assert!((body.speed - 8.0 * KNOT).abs() < 1e-12);
    let h = st.ai.helmsman(opensh_sim::UnitId(lead as u32)).unwrap();
    assert_eq!(h.route.waypoints.len(), 2);
    assert_eq!(h.route.waypoints[1].speed, None, "speed 0 keeps the speed");
    assert_eq!(
        h.route.waypoints[1].jump.map(|j| (j.to, j.probability)),
        Some((0, 50))
    );

    // The follower copies the lead's path, shifted by its station (1000 m further north).
    let fol = st
        .units
        .iter()
        .position(|u| u.name == "Follower#1")
        .unwrap();
    let hf = st.ai.helmsman(opensh_sim::UnitId(fol as u32)).unwrap();
    let d = hf.route.waypoints[0].position - h.route.waypoints[0].position;
    assert!((d.x).abs() < 1e-6 && (d.z + 1000.0).abs() < 1e-6, "{d}");
}

#[test]
fn frame_conversion_matches_the_map_scale() {
    let origin = WorldPos::from_mission(-2_400_000.0, 6_000_000.0, 0.0);
    let p = mission_frame_position(origin, -2_400_000.0 + 1200.0, 6_000_000.0 + 600.0, -30.0);
    assert!((p.x - 1200.0).abs() < 1e-9);
    assert!((p.z + 600.0).abs() < 1e-9);
    assert_eq!(p.y, -30.0);
    // Across the date line the short way round.
    let east = WorldPos::from_mission(179.99 * 120_000.0, 0.0, 0.0);
    let q = mission_frame_position(east, -179.99 * 120_000.0, 0.0, 0.0);
    assert!((q.x - 2400.0).abs() < 1e-6, "{q}");
}

#[test]
fn missing_mission_section_is_an_error() {
    assert_eq!(
        mis::parse(b"[Unit 1]\r\nClass=X\r\n").unwrap_err(),
        MisError::NoMissionSection
    );
}

#[test]
fn malformed_input_never_panics() {
    let cases: Vec<Vec<u8>> = vec![
        Vec::new(),
        b"[Mission]".to_vec(),
        b"[Mission]\nYear=abc\nMonth=99\nDay=-4\nHour=1e9\n".to_vec(),
        b"[Mission]\n[Unit x]\n[Unit 1.Waypoint 1]\nLong=nan\n[Group 1.Unit 1.Waypoint 1]\n[...]\n[Unit 2]\nClass=A\nLong=inf\nLat=1\n".to_vec(),
        b"[Mission]\n[Unit 1]\nClass=Freighter\nType=102\nLong=1\nLat=2\n[Unit 1.Waypoint 1]\nLoop=999999999999\nLong=3\nLat=4\n[Unit 1.Waypoint 2]\nLoop=-7\nLoopProbability=500\nLong=5\n".to_vec(),
        b"[Mission]\n[Group 9.Unit 3]\nClass=Freighter\nType=102\nLong=0\nLat=0\n[Group 9]\nCommandUnitName=nobody\n".to_vec(),
        vec![0xFF, 0x00, b'[', b']', b'=', 0x92, b'\n', b'['],
        SAMPLE.as_bytes()[..SAMPLE.len() / 2].to_vec(),
    ];
    for (i, bytes) in cases.iter().enumerate() {
        if let Ok(f) = mis::parse(bytes) {
            let s = build_scenario(&f, i as u64, hand_class, |_| None);
            assert!(
                s.state.bodies.iter().all(|b| b.position.is_finite()),
                "case {i}"
            );
        }
    }
    // Every prefix of the sample.
    for end in 0..SAMPLE.len() {
        if let Ok(f) = mis::parse(&SAMPLE.as_bytes()[..end]) {
            let _ = build_scenario(&f, 0, hand_class, |_| None);
        }
    }
}

#[test]
fn load_mission_reports_missing_files() {
    let vfs = opensh_vfs::Vfs::default();
    assert!(matches!(
        mission::load_mission(&vfs, "data/none.mis", 0),
        Err(mission::MissionError::NotFound(_))
    ));
}

#[test]
fn slice_scenario_without_data_uses_stand_ins() {
    let vfs = opensh_vfs::Vfs::default();
    let s = mission::slice_scenario(&vfs, 3).unwrap();
    assert_eq!(s.start_utc, (1941, 6, 1, 12, 0, 0));
    assert_eq!(s.clock_offset_h, 0, "the slice's start is UTC");
    assert!((s.origin_lat_lon.0 - 50.0).abs() < 1e-12);
    assert!((s.origin_lat_lon.1 + 20.0).abs() < 1e-12);
    let st = &s.state;
    assert_eq!(st.units.len(), 2);
    let player = st.player().unwrap();
    assert_eq!(st.class_of(player).name, mission::SLICE_PLAYER_CLASS);
    let merchant = opensh_sim::UnitId(1);
    assert_eq!(st.class_of(merchant).name, mission::SLICE_MERCHANT_CLASS);
    let range = st.bodies[1].position.length();
    assert!((range - 3000.0).abs() < 1e-6);
    assert!(st.ai.helmsman(merchant).is_some());
}

#[test]
fn mission_loadout_chooses_the_aircraft_stores() {
    let f = mis::parse(SAMPLE.as_bytes()).unwrap();
    let class = |name: &str| {
        hand_class(name).map(|mut c| {
            if let ClassParams::Aircraft(p) = &mut c.params {
                p.loadouts.push(opensh_sim::air::Loadout {
                    name: "2xDepth Charge".into(),
                    stores: vec!["AirDepthCharge".into(); 2],
                });
            }
            c
        })
    };
    let mut s = build_scenario(&f, 1, class, |_| None);
    let plane = s
        .state
        .ids()
        .find(|id| s.state.units[id.index()].kind == UnitKind::Aircraft)
        .unwrap();
    assert_eq!(
        s.state.units[plane.index()].loadout.as_deref(),
        Some("2xDepth Charge")
    );
    // Without data the fit uses the stock stores; the mission's loadout picks two.
    let vfs = opensh_vfs::Vfs::new(Vec::<std::path::PathBuf>::new()).unwrap();
    opensh_sim::air::equip(&vfs, &mut s.state, 19410601);
    assert_eq!(s.state.air.view(plane).unwrap().stores, 2);
    // An unknown loadout name falls back to the anti-submarine loadout (six charges).
    s.state.units[plane.index()].loadout = Some("Nothing like it".into());
    opensh_sim::air::equip(&vfs, &mut s.state, 19410601);
    assert_eq!(s.state.air.view(plane).unwrap().stores, 6);
}

#[test]
fn a_night_mission_is_dark_without_setting_the_light() {
    // The sample starts at 12:30 UTC near 50 N 20 W under overcast (`Clouds=2`); the same
    // mission at 01:30 UTC is night. The sensors' daylight follows the mission clock from
    // the first tick, with nothing set by hand.
    let light = |text: &str| {
        let f = mis::parse(text.as_bytes()).unwrap();
        let mut s = build_scenario(&f, 1, hand_class, |_| None);
        assert!(s.state.sensors.sky.is_some());
        opensh_sim::step(&mut s.state, &[], &mut Vec::new());
        s.state.sensors.environment.daylight
    };
    assert_eq!(light(SAMPLE), 1.0, "an overcast noon is day");
    let night = light(&SAMPLE.replace("Hour=12", "Hour=1"));
    assert!(night < 0.1, "overcast night {night}");
    let clear = light(
        &SAMPLE
            .replace("Hour=12", "Hour=1")
            .replace("Clouds=2", "Clouds=0"),
    );
    assert!(clear > night && clear < 0.3, "clear night {clear}");
}

#[test]
fn heavy_fog_limits_sighting_to_the_fog_range() {
    // `Fog=3` (Heavy): the mission's visibility is the shared mapping's 2.1 km (the picture
    // draws the same range, `opensh_render::weather::drawn_fog`), and the
    // player's watch sights a ship only inside it (by day, under the sample's overcast).
    let text = SAMPLE.replace("Fog=1", "Fog=3");
    let f = mis::parse(text.as_bytes()).unwrap();
    let base = build_scenario(&f, 1, hand_class, |_| None).state;
    let v = base.sensors.environment.visibility;
    let want = opensh_core::visibility::mission_visibility_m(3, 0, 7.0, Some(0), Some(6));
    assert_eq!(v, want);
    assert!((v - 2_100.0).abs() < 20.0, "{v}");
    let player = base.player().unwrap();
    let ship = base
        .ids()
        .find(|&u| base.units[u.index()].kind == UnitKind::Ship)
        .unwrap();
    let sighted = |range: f64| {
        let mut s = base.clone();
        for u in s.ids().collect::<Vec<_>>() {
            if u != player && u != ship {
                s.bodies[u.index()].position = glam::DVec3::new(0.0, 0.0, 90_000.0);
            }
        }
        s.bodies[ship.index()].position = glam::DVec3::new(0.0, 0.0, -range);
        s.bodies[ship.index()].speed = 0.0;
        for _ in 0..20 * 60 {
            opensh_sim::step(&mut s, &[], &mut Vec::new());
        }
        s.sensors.holds(player, ship)
    };
    // Inside the fog, clear of the sea's own loss (waves and crest masking at the sample's
    // 7 m/s wind shorten the range, `documentation/simulation/sensors.md`, "Range").
    assert!(sighted(1_000.0), "inside the fog");
    assert!(!sighted(3_000.0), "beyond the fog");
    // The sample's light fog: 12 km.
    let f = mis::parse(SAMPLE.as_bytes()).unwrap();
    let light = build_scenario(&f, 1, hand_class, |_| None).state;
    assert!((light.sensors.environment.visibility - 12_000.0).abs() < 120.0);
}

#[test]
fn mission_clock_is_the_nautical_zone_time() {
    assert_eq!(mission::clock_zone_hours(-20.0), -1);
    assert_eq!(mission::clock_zone_hours(-7.4), 0);
    assert_eq!(mission::clock_zone_hours(8.0), 1);
    assert_eq!(mission::clock_zone_hours(-179.0), -12);
    // 00:30 local at UTC+1 is 23:30 UTC the day before, across a year end too.
    assert_eq!(
        mission::shift_hours((1942, 1, 1, 0, 30, 0), -1),
        (1941, 12, 31, 23, 30, 0)
    );
    assert_eq!(
        mission::shift_hours((1941, 7, 1, 23, 0, 0), 2),
        (1941, 7, 2, 1, 0, 0)
    );
}
