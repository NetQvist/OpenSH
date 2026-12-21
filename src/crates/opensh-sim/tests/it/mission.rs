//! Mission loading on synthetic `.mis` text (authored here, not copied from the data).

use std::sync::Arc;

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
    // A waypoint speed of 0 stops the ship.
    assert_eq!(h.route.waypoints[1].speed, Some(0.0), "speed 0 stops");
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
    // Every 16th prefix of the sample (all of them: `stress_mission_every_prefix_never_panics`).
    for end in (0..SAMPLE.len()).step_by(16) {
        if let Ok(f) = mis::parse(&SAMPLE.as_bytes()[..end]) {
            let _ = build_scenario(&f, 0, hand_class, |_| None);
        }
    }
}

/// Every prefix of the sample parses without a panic and builds without one.
#[test]
#[ignore = "slow: builds a scenario from every prefix of the sample"]
fn stress_mission_every_prefix_never_panics() {
    let ends: Vec<usize> = (0..SAMPLE.len()).collect();
    opensh_testkit::par_map(&ends, |&end| {
        if let Ok(f) = mis::parse(&SAMPLE.as_bytes()[..end]) {
            let _ = build_scenario(&f, 0, hand_class, |_| None);
        }
    });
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
                    torpedoes: Vec::new(),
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

/// A mission with dated AI units and an air group: `CfgDate` and `EvolveFromEntryDate`,
/// a group `Category` of aircraft.
const DATED: &str = "\
[Mission]\r\nTitle=Dated\r\nMissionType=0\r\nMissionDataType=0\r\nYear=1943\r\nMonth=5\r\n\
Day=1\r\nHour=12\r\nMinute=0\r\n\
[Group 1]\r\nGroupName=Wing\r\nCommandUnitName=Lead#1\r\nCategory=1\r\n\
EvolveFromEntryDate=false\r\n\
[Group 1.Unit 1]\r\nName=Lead#1\r\nClass=Bomber\r\nType=304\r\nSide=1\r\n\
CfgDate=19410301\r\nEvolveFromEntryDate=false\r\nLong=0\r\nLat=6000000\r\nHeight=300\r\n\
Heading=0\r\nSpeed=150\r\n\
[Group 1.Unit 1.Waypoint 1]\r\nSpeed=0\r\nRadius=0\r\nLoop=-1\r\nLoopProbability=100\r\n\
Long=0\r\nLat=6020000\r\nHeight=300\r\n\
[Group 1.Unit 1.Waypoint 2]\r\nSpeed=0\r\nRadius=0\r\nLoop=-1\r\nLoopProbability=100\r\n\
Long=20000\r\nLat=6020000\r\nHeight=300\r\n\
[Group 1.Unit 2]\r\nName=Wing#2\r\nClass=Bomber\r\nType=304\r\nSide=1\r\n\
CfgDate=19410301\r\nLong=500\r\nLat=5999800\r\nHeight=300\r\nHeading=0\r\nSpeed=150\r\n\
[Group 2]\r\nGroupName=Pair\r\nCommandUnitName=Lead#2\r\nCategory=0\r\n\
[Group 2.Unit 1]\r\nName=Lead#2\r\nClass=Bomber\r\nType=304\r\nSide=1\r\n\
Long=0\r\nLat=6100000\r\nHeight=300\r\n\
[Group 2.Unit 1.Waypoint 1]\r\nSpeed=0\r\nRadius=0\r\nLoop=-1\r\nLoopProbability=100\r\n\
Long=0\r\nLat=6120000\r\nHeight=300\r\n\
[Group 2.Unit 2]\r\nName=Other#2\r\nClass=Bomber\r\nType=304\r\nSide=1\r\n\
Long=500\r\nLat=6100000\r\nHeight=300\r\n\
[Unit 1]\r\nName=Boat\r\nClass=SubClass\r\nType=200\r\nSide=2\r\nCommander=1\r\n\
CfgDate=19400101\r\nLong=0\r\nLat=5990000\r\n\
[Unit 2]\r\nName=Old#1\r\nClass=Freighter\r\nType=102\r\nSide=1\r\nCfgDate=19390415\r\n\
EvolveFromEntryDate=false\r\nLong=0\r\nLat=5995000\r\n\
[Unit 3]\r\nName=Evolving#1\r\nClass=Freighter\r\nType=102\r\nSide=1\r\nCfgDate=19390415\r\n\
EvolveFromEntryDate=true\r\nLong=1000\r\nLat=5995000\r\n\
[Unit 4]\r\nName=Typo#1\r\nClass=Freighter\r\nType=102\r\nSide=1\r\nCfgDate=1941101\r\n\
Long=2000\r\nLat=5995000\r\n";

#[test]
fn cfg_date_dates_the_ai_fits_and_air_groups_fly_together() {
    let f = mis::parse(DATED.as_bytes()).unwrap();
    // Only the group's copy of its units' `EvolveFromEntryDate` is left (explained).
    assert_eq!(
        f.unread_keys.keys().collect::<Vec<_>>(),
        ["Group.EvolveFromEntryDate"]
    );
    assert!(mis::unapplied_reason("Group.EvolveFromEntryDate").is_some());
    assert_eq!(f.groups[0].category, mis::AIR_CATEGORY);
    assert_eq!(f.groups[1].category, 0);
    let s = build_scenario(&f, 3, hand_class, |_| None);
    let st = &s.state;
    let by = |name: &str| {
        st.ids()
            .find(|id| st.units[id.index()].name == name)
            .unwrap()
    };
    // The AI units carry their `CfgDate`'s fit, under way since their entry or not; the
    // player's boat the mission's; a malformed date is none.
    assert_eq!(st.units[by("Old#1").index()].fit_date, Some(19390415));
    assert_eq!(st.fit_date(by("Old#1"), 19430501), 19390415);
    assert_eq!(st.units[by("Evolving#1").index()].fit_date, Some(19390415));
    assert_eq!(st.units[by("Typo#1").index()].fit_date, None);
    assert_eq!(st.units[by("Boat").index()].fit_date, None);
    assert_eq!(st.units[by("Wing#2").index()].fit_date, Some(19410301));
    // The air group's wingman flies the leader's route at its start offset; a wingman of
    // a sea group keeps none of its own (it searches where it starts).
    let lead = st.air.route(by("Lead#1")).unwrap().clone();
    let wing = st.air.route(by("Wing#2")).unwrap().clone();
    assert_eq!(lead.waypoints.len(), 2);
    assert_eq!(wing.waypoints.len(), 2);
    let offset =
        st.bodies[by("Wing#2").index()].position - st.bodies[by("Lead#1").index()].position;
    for (l, w) in lead.waypoints.iter().zip(&wing.waypoints) {
        assert!((w.position.x - l.position.x - offset.x).abs() < 1e-6);
        assert!((w.position.z - l.position.z - offset.z).abs() < 1e-6);
        assert_eq!(w.position.y, l.position.y);
    }
    assert!(st.air.route(by("Other#2")).unwrap().waypoints.is_empty());
    // Saved and restored with the scenario rebuilt: the dates come back.
    let mut doc = opensh_save::SaveDoc::new();
    opensh_sim::save::save(st, &mut doc);
    let doc = opensh_save::SaveDoc::parse(&doc.to_text()).unwrap();
    let mut b = build_scenario(&f, 3, hand_class, |_| None).state;
    for u in &mut b.units {
        u.fit_date = None;
    }
    opensh_sim::save::restore(&mut b, &doc, None).unwrap();
    assert_eq!(b.units[by("Old#1").index()].fit_date, Some(19390415));
    assert!(opensh_sim::save::differences(st, &b).is_empty());
}

/// A save from before the units followed their countries (no country, the file's side and
/// fit date) loads into today's scenario: the units keep the fits they had and take their
/// countries' sides of the day the save was made on.
#[test]
fn an_old_save_takes_its_fits_and_the_countries_sides() {
    use opensh_sim::sides::{DatedSides, SideEntry, SideTable};
    let text = DATED.replace(
        "Name=Old#1\r\nClass=Freighter\r\nType=102\r\nSide=1\r\n",
        "Name=Old#1\r\nClass=Freighter\r\nType=102\r\nSide=1\r\nOrigin=American\r\n",
    );
    let f = mis::parse(text.as_bytes()).unwrap();
    let entry = |side, start, end| SideEntry {
        country: "American".into(),
        side,
        start,
        end,
    };
    let table: Arc<SideTable> =
        Arc::new(vec![entry(0, 19380101, 19430501), entry(1, 19430502, 19450825)].into());
    // Today's scenario: neutral on the start day, the fit brought up to date.
    let build = || {
        let mut s = build_scenario(&f, 3, hand_class, |_| None).state;
        let i = s.units.iter().position(|u| u.name == "Old#1").unwrap();
        assert_eq!(s.units[i].country.as_deref(), Some("American"));
        s.units[i].side = Side::Neutral;
        s.units[i].fit_date = Some(19430101);
        s.sides = Some(DatedSides::starting(Arc::clone(&table), 19430501, 2359));
        (s, i)
    };
    for (seconds, side) in [(10, Side::Neutral), (90, Side::Allies)] {
        let (mut old, i) = build();
        old.sides = None;
        for u in &mut old.units {
            u.country = None;
        }
        old.units[i].side = Side::Allies;
        old.units[i].fit_date = Some(19390415);
        let mut events = Vec::new();
        for _ in 0..seconds * opensh_sim::TICKS_PER_SECOND {
            opensh_sim::step(&mut old, &[], &mut events);
        }
        let mut doc = opensh_save::SaveDoc::new();
        opensh_sim::save::save(&old, &mut doc);
        let doc = opensh_save::SaveDoc::parse(&doc.to_text()).unwrap();
        let (mut new, _) = build();
        opensh_sim::save::restore(&mut new, &doc, None).unwrap();
        assert_eq!(new.units[i].fit_date, Some(19390415), "the fit she had");
        assert_eq!(new.units[i].country.as_deref(), Some("American"));
        assert_eq!(new.units[i].side, side, "{seconds} s after 23:59");
    }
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
    let want = opensh_core::visibility::mission_visibility_m(3, 0, 7.0);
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
        // Ten minutes: the watch's rate (the
        // player's crew: the record's 1 / `SweepPeriod`, the fog term's straight line
        // to the fog's end, the overcast's light) is slow at half the fog's range.
        for k in 0..20 * 600 {
            opensh_sim::step(&mut s, &[], &mut Vec::new());
            if s.sensors.holds(player, ship) {
                eprintln!(
                    "{range} m in heavy fog: sighted after {:.1} s",
                    k as f64 / 20.0
                );
                return true;
            }
        }
        false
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

/// A `DockedShip` lies at its berth: it does not steam off at its `Speed` along the data's
/// heading mark (one waypoint a few hundred metres off, here 5 kt both), and alerted by an explosion close
/// by it neither runs nor goes to flank speed; the same ship not docked does both.
#[test]
fn a_docked_ship_stays_at_its_berth() {
    let unit = |n: u32, name: &str, docked: bool, long: f64| {
        format!(
            "[Unit {n}]\r\nName={name}\r\nClass=Freighter\r\nType=102\r\nSide=1\r\n\
             DockedShip={docked}\r\nLong={long:.1}\r\nLat=6000000.0\r\nHeading=0.0\r\nSpeed=5.0\r\n\r\n\
             [Unit {n}.Waypoint 1]\r\nSpeed=5.000000\r\nRadius=0.000000\r\nLoop=-1\r\n\
             LoopProbability=100\r\nLong={long:.1}\r\nLat=6000400.0\r\nHeight=0.0\r\n\r\n"
        )
    };
    let head = SAMPLE.split("[Group 1]").next().unwrap();
    let text = format!(
        "{head}[Unit 1]\r\nName=Boat\r\nClass=SubClass\r\nType=200\r\nSide=2\r\nCommander=1\r\n\
         Long=-2390000.0\r\nLat=5990000.0\r\n\r\n{}{}",
        unit(2, "Docked#1", true, -2400000.0),
        unit(3, "Under way#1", false, -2399000.0),
    );
    let f = mis::parse(text.as_bytes()).unwrap();
    assert!(f.units[1].docked && !f.units[2].docked);
    // A small merchant with a real hull and plant (the hand class has none).
    let class = |name: &str| {
        let mut c = hand_class(name)?;
        if let ClassParams::Ship(p) = &mut c.params {
            p.hull = opensh_sim::physics::HullDims {
                length: 78.3,
                beam: 10.6,
                draught: 6.8,
            };
            p.mass = 2.325e6;
            p.propulsion.power = 2500.0 * 745.7;
            p.propulsion.rpm = 100.0;
            p.unit_type = 102;
        }
        Ok(c)
    };
    let mut s = build_scenario(&f, 1, class, |_| None).state;
    let id = |name: &str| {
        let i = s.units.iter().position(|u| u.name == name).unwrap();
        opensh_sim::UnitId(i as u32)
    };
    let (docked, free) = (id("Docked#1"), id("Under way#1"));
    assert!(s.units[docked.index()].docked && !s.units[free.index()].docked);
    let start = |s: &opensh_sim::SimState, u: opensh_sim::UnitId| s.bodies[u.index()].position;
    let (d0, f0) = (start(&s, docked), start(&s, free));
    let mut events = Vec::new();
    let run = |s: &mut opensh_sim::SimState, seconds: u64, events: &mut Vec<_>| {
        for _ in 0..seconds * u64::from(opensh_sim::TICKS_PER_SECOND) {
            opensh_sim::step(s, &[], events);
        }
    };
    run(&mut s, 120, &mut events);
    let moved = |s: &opensh_sim::SimState, u: opensh_sim::UnitId, p0: glam::DVec3| {
        (s.bodies[u.index()].position - p0).length()
    };
    assert!(
        moved(&s, docked, d0) < 1.0,
        "docked: {:.1} m",
        moved(&s, docked, d0)
    );
    assert!(
        moved(&s, free, f0) > 100.0,
        "under way: {:.1} m",
        moved(&s, free, f0)
    );
    // An explosion 300 m south of both alerts them: the free one runs at flank, the
    // docked one stays.
    let blast = opensh_sim::SimEvent {
        tick: s.tick,
        kind: opensh_sim::SimEventKind::Explosion {
            position: (start(&s, docked) + start(&s, free)) / 2.0
                + glam::DVec3::new(0.0, 0.0, 300.0),
            strength: 200.0,
        },
    };
    opensh_sim::ai::alarm(&mut s, 0, &[blast]);
    assert!(s.ai.alerted(docked) && s.ai.alerted(free));
    let (d1, f1) = (start(&s, docked), start(&s, free));
    run(&mut s, 120, &mut events);
    println!(
        "docked moved {:.1} m, the free ship {:.0} m at {:.1} kt",
        moved(&s, docked, d1),
        moved(&s, free, f1),
        s.bodies[free.index()].speed / KNOT
    );
    assert!(moved(&s, docked, d1) < 1.0);
    assert_eq!(s.bodies[docked.index()].speed, 0.0);
    assert!(s.bodies[free.index()].speed > 8.0 * KNOT);
}
