//! The mission script (objectives, triggers, events) on small synthetic missions authored
//! here (not copied from the data): one test per trigger and action kind, the mission's
//! end states and the debriefing.

use glam::DVec3;
use opensh_sim::data::DataError;
use opensh_sim::mission::debrief::Debriefing;
use opensh_sim::mission::mis::{self, EventAction, TonnageType, TriggerKind};
use opensh_sim::mission::script::{EndReason, MissionStatus, ObjectiveStatus};
use opensh_sim::mission::{Scenario, build_scenario};
use opensh_sim::physics::params::LONG_TON;
use opensh_sim::physics::{KNOT, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{SimEvent, SimEventKind, SimState, Tick, UnitClass, UnitId, step};

/// Header, the player's boat at 0/0 and two merchants and an escort 5 km north.
const BASE: &str = "\r
[Mission]\r
Title=Script test\r
Year=1941\r
Month=6\r
Day=1\r
Hour=12\r
Minute=0\r
\r
[Group 1]\r
GroupName=Convoy\r
CommandUnitName=Cargo#1\r
\r
[Group 1.Unit 1]\r
Name=Cargo#1\r
Class=Cargo\r
Type=102\r
Side=1\r
Long=0.000000\r
Lat=5000.000000\r
\r
[Group 1.Unit 2]\r
Name=Cargo#2\r
Class=Cargo\r
Type=102\r
Side=1\r
Long=500.000000\r
Lat=5000.000000\r
\r
[Unit 1]\r
Name=Boat\r
Class=Boat\r
Type=200\r
Side=2\r
Commander=1\r
Long=0.000000\r
Lat=0.000000\r
\r
[Unit 2]\r
Name=Escort#1\r
Class=Escort\r
Type=4\r
Side=1\r
Long=-500.000000\r
Lat=5000.000000\r
";

fn class(name: &str) -> Result<UnitClass, DataError> {
    let mut ship = ShipParams::default();
    ship.propulsion.max_speed = 12.0 * KNOT;
    // 5 000 and 1 200 long tons (the `.sim`'s tons are long tons for ships too).
    ship.mass = 5_000.0 * LONG_TON;
    let params = match name {
        "Cargo" => {
            ship.unit_type = 102;
            ClassParams::Ship(ship)
        }
        "Escort" => {
            ship.unit_type = 4;
            ship.mass = 1_200.0 * LONG_TON;
            ClassParams::Ship(ship)
        }
        "Boat" => ClassParams::Submarine(SubmarineParams {
            ship,
            ..SubmarineParams::default()
        }),
        // An aircraft (class counts take it), a land unit's class and the uncounted types
        // (an environmental prop, an environmental "submarine", a mine field, a net: class
        // counts never take them).
        "Plane" => ClassParams::Aircraft(opensh_sim::air::AircraftParams::stand_in_patrol()),
        "Depot" | "Special" | "Mines" | "Net" => {
            ship.unit_type = match name {
                "Depot" => 404,
                "Special" => 105,
                "Mines" => 500,
                _ => 501,
            };
            ClassParams::Ship(ship)
        }
        "Hunter" => {
            ship.unit_type = 203;
            ClassParams::Submarine(SubmarineParams {
                ship,
                ..SubmarineParams::default()
            })
        }
        _ => return Err(DataError::NotFound(name.to_string())),
    };
    Ok(UnitClass {
        name: name.to_string(),
        model: String::new(),
        params,
    })
}

fn load(extra: &str) -> Scenario {
    let f = mis::parse(format!("{BASE}{extra}").as_bytes()).unwrap();
    build_scenario(&f, 7, class, |_| None)
}

fn id(state: &SimState, name: &str) -> UnitId {
    UnitId(state.units.iter().position(|u| u.name == name).unwrap() as u32)
}

/// Steps `seconds`; returns the mission events.
fn run(state: &mut SimState, seconds: f64) -> Vec<SimEvent> {
    let mut events = Vec::new();
    for _ in 0..(seconds * 20.0).round() as u64 {
        step(state, &[], &mut events);
    }
    events.retain(|e| is_mission(&e.kind));
    events
}

fn is_mission(k: &SimEventKind) -> bool {
    matches!(
        k,
        SimEventKind::MissionMessage { .. }
            | SimEventKind::ObjectiveChanged { .. }
            | SimEventKind::MissionStatusChanged { .. }
            | SimEventKind::MissionUnitsEntered { .. }
    )
}

/// One tick with `extra` events of this tick in front (as weapons would emit them).
fn step_with(state: &mut SimState, extra: Vec<SimEventKind>) -> Vec<SimEvent> {
    let mut events: Vec<SimEvent> = extra
        .into_iter()
        .map(|kind| SimEvent {
            tick: state.tick,
            kind,
        })
        .collect();
    step(state, &[], &mut events);
    events.retain(|e| is_mission(&e.kind));
    events
}

/// The unit dies (as `damage` leaves a sunk ship: not alive, not removed) with no hit of
/// the player's.
fn lose(state: &mut SimState, unit: UnitId) {
    state.units[unit.index()].alive = false;
}

/// The player's shell hits the unit, a tick later it dies.
fn kill(state: &mut SimState, unit: UnitId) {
    let hit = SimEventKind::ShellHit {
        shooter: state.player().unwrap(),
        mount: 0,
        target: unit,
        position: state.bodies[unit.index()].position,
    };
    step_with(state, vec![hit]);
    lose(state, unit);
}

/// [`kill`] by name.
fn kill_named(state: &mut SimState, name: &str) {
    let unit = id(state, name);
    kill(state, unit);
}

/// The player's torpedo hits `target` this tick.
fn player_torpedo_hit(state: &SimState, target: UnitId) -> Vec<SimEventKind> {
    let player = state.player().unwrap();
    // The torpedo id is a unit nobody uses as a weapon here (the escort is fine: only the
    // `TorpedoFired` pairing matters).
    let torpedo = UnitId(state.units.len() as u32 - 1);
    vec![
        SimEventKind::TorpedoFired {
            shooter: player,
            torpedo,
            tube: 0,
            aimed: None,
        },
        SimEventKind::TorpedoHit {
            torpedo,
            target,
            position: state.bodies[target.index()].position,
        },
    ]
}

fn script(state: &SimState) -> &opensh_sim::mission::script::MissionScript {
    state.mission.as_deref().unwrap()
}

#[test]
fn parses_zones_triggers_and_events() {
    let f = mis::parse(
        format!(
            "{BASE}[MapZone 1]\r\nName=Z\r\nRadius=2.5\r\nMaxHeight=10\r\nMinHeight=-50\r\nLong=1\r\nLat=2\r\n\
             [Trigger 1]\r\nTrigName=A\r\nType=0\r\nZoneName=Z\r\n\
             [Trigger 2]\r\nTrigName=B\r\nType=5\r\nTonnage=900\r\nTonnageType=2\r\n\
             [Trigger 3]\r\nTrigName=C\r\nType=9\r\n\
             [Event 1]\r\nEventName=E\r\nType=0\r\nTriggersNo=2\r\nTrigger1=A\r\nTrigger2=B\r\nMessage=Hi|there\r\nRepeatedUntilReceived=true\r\nCritical=false\r\n\
             [Event 2]\r\nEventName=F\r\nType=2\r\nTriggersNo=1\r\nTrigger1=C\r\nInst=Convoy\r\nCmd=1\r\n"
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(f.zones.len(), 1);
    assert_eq!(f.zones[0].radius_km, 2.5);
    assert_eq!(f.zones[0].heights, Some((-50.0, 10.0)));
    assert_eq!(
        f.triggers[1].kind,
        TriggerKind::Tonnage {
            tonnage: 900.0,
            tonnage_type: TonnageType::Warship
        }
    );
    assert_eq!(f.triggers[2].kind, TriggerKind::Other(9));
    assert_eq!(f.events[0].triggers, vec!["A".to_string(), "B".to_string()]);
    assert_eq!(
        f.events[0].action,
        EventAction::Message {
            text: "Hi|there".into(),
            repeated: true,
            critical: false
        }
    );
    // The script lists what it does not understand instead of failing.
    let s = build_scenario(&f, 1, class, |_| None);
    let r = &script(&s.state).report;
    assert_eq!(r.unknown_kinds.get("Trigger Type=9"), Some(&1));
}

#[test]
fn time_trigger_sends_a_message_at_its_minute() {
    let mut s = load(
        "[Trigger 1]\r\nTrigName=T\r\nType=1\r\nTime=1\r\n\
         [Event 1]\r\nEventName=M\r\nType=0\r\nTriggersNo=1\r\nTrigger1=T\r\nMessage=One minute\r\nRepeatedUntilReceived=false\r\nCritical=true\r\n",
    );
    let early = run(&mut s.state, 59.0);
    assert!(early.is_empty(), "{early:?}");
    let ev = run(&mut s.state, 2.0);
    assert_eq!(
        ev.iter().map(|e| &e.kind).collect::<Vec<_>>(),
        vec![&SimEventKind::MissionMessage {
            text: "One minute".into(),
            critical: true
        }]
    );
    assert_eq!(ev[0].tick, Tick(60 * 20));
    // Once only.
    assert!(run(&mut s.state, 5.0).is_empty());
    assert_eq!(script(&s.state).messages.len(), 1);
}

#[test]
fn repeated_message_waits_until_the_boat_can_listen() {
    let mut s = load(
        "[Trigger 1]\r\nTrigName=T\r\nType=1\r\nTime=0\r\n\
         [Event 1]\r\nEventName=M\r\nType=0\r\nTriggersNo=1\r\nTrigger1=T\r\nMessage=Signal\r\nRepeatedUntilReceived=true\r\nCritical=false\r\n",
    );
    let p = s.state.player().unwrap();
    s.state.bodies[p.index()].position.y = -60.0;
    let deep = step_with(&mut s.state, Vec::new());
    assert!(deep.is_empty());
    s.state.bodies[p.index()].position.y = -0.0;
    let up = step_with(&mut s.state, Vec::new());
    assert!(matches!(&up[0].kind, SimEventKind::MissionMessage { text, .. } if text == "Signal"));
}

#[test]
fn unit_destroyed_trigger_completes_an_objective_by_event() {
    let mut s = load(
        "[Objective 1]\r\nObjName=Sink the escort\r\nObj=0\r\nObjType=0\r\nRenownAwarded=250\r\nClassName=Nothing\r\nNo=1\r\n\
         [Trigger 1]\r\nTrigName=Gone\r\nType=3\r\nUnitName=Escort#1\r\n\
         [Event 1]\r\nEventName=Done\r\nType=1\r\nTriggersNo=1\r\nTrigger1=Gone\r\nObj=Sink the escort\r\nCmd=4\r\n",
    );
    assert!(run(&mut s.state, 1.0).is_empty());
    let escort = id(&s.state, "Escort#1");
    kill(&mut s.state, escort);
    let ev = step_with(&mut s.state, Vec::new());
    assert!(ev.iter().any(|e| e.kind
        == SimEventKind::ObjectiveChanged {
            objective: 0,
            name: "Sink the escort".into(),
            status: ObjectiveStatus::Complete,
            shown: true
        }));
    assert!(ev.iter().any(|e| e.kind
        == SimEventKind::MissionStatusChanged {
            status: MissionStatus::Accomplished
        }));
    assert_eq!(script(&s.state).renown(), 250.0);
}

#[test]
fn class_destroyed_objective_counts_units_of_the_class() {
    let mut s = load(
        "[Objective 1]\r\nObjName=Sink two cargo ships\r\nObj=0\r\nObjType=0\r\nRenownAwarded=0\r\nClassName=cargo\r\nNo=2\r\n",
    );
    kill_named(&mut s.state, "Cargo#1");
    run(&mut s.state, 0.5);
    assert_eq!(
        script(&s.state).objectives[0].status,
        ObjectiveStatus::Incomplete
    );
    kill_named(&mut s.state, "Cargo#2");
    run(&mut s.state, 0.5);
    assert_eq!(
        script(&s.state).objectives[0].status,
        ObjectiveStatus::Complete
    );
    assert_eq!(script(&s.state).status, MissionStatus::Accomplished);
}

#[test]
fn only_the_players_kills_reach_the_destruction_goals() {
    let mut s = load(
        "[Objective 1]\r\nObjName=Sink a cargo ship\r\nObj=0\r\nObjType=0\r\nRenownAwarded=0\r\nClassName=Cargo\r\nNo=1\r\n\
         [Trigger 1]\r\nTrigName=OneCargo\r\nType=4\r\nClassName=Cargo\r\nNo=1\r\n\
         [Trigger 2]\r\nTrigName=Escort\r\nType=3\r\nUnitName=Escort#1\r\n",
    );
    // Another ship's guns, a mine or the sea.
    for name in ["Cargo#1", "Escort#1"] {
        let unit = id(&s.state, name);
        lose(&mut s.state, unit);
    }
    run(&mut s.state, 0.5);
    let m = script(&s.state);
    assert_eq!(m.kills.len(), 2, "both are on record");
    assert_eq!(m.objectives[0].status, ObjectiveStatus::Incomplete);
    assert!(m.fired_triggers().is_empty(), "{:?}", m.fired_triggers());
    kill_named(&mut s.state, "Cargo#2");
    run(&mut s.state, 0.5);
    let m = script(&s.state);
    assert_eq!(m.objectives[0].status, ObjectiveStatus::Complete);
    assert_eq!(m.fired_triggers().len(), 1);
}

#[test]
fn event_waits_for_all_its_triggers() {
    // One of each class, as the data's "part 1 / part 2" events do.
    let mut s = load(
        "[Trigger 1]\r\nTrigName=OneCargo\r\nType=4\r\nClassName=Cargo\r\nNo=1\r\n\
         [Trigger 2]\r\nTrigName=OneEscort\r\nType=4\r\nClassName=Escort\r\nNo=1\r\n\
         [Event 1]\r\nEventName=Both\r\nType=0\r\nTriggersNo=2\r\nTrigger1=OneCargo\r\nTrigger2=OneEscort\r\nMessage=Both gone\r\nRepeatedUntilReceived=false\r\nCritical=false\r\n",
    );
    kill_named(&mut s.state, "Cargo#1");
    assert!(
        run(&mut s.state, 1.0).is_empty(),
        "one trigger is not enough"
    );
    assert_eq!(script(&s.state).fired_triggers().len(), 1);
    kill_named(&mut s.state, "Escort#1");
    let ev = run(&mut s.state, 0.5);
    assert_eq!(ev.len(), 1, "{ev:?}");
    assert_eq!(script(&s.state).events_run(), vec!["Both"]);
}

#[test]
fn reach_zone_objective_and_trigger() {
    let mut s = load(
        "[MapZone 1]\r\nName=Area\r\nRadius=1.0\r\nLong=0\r\nLat=3000\r\nHeight=0\r\n\
         [Objective 1]\r\nObjName=Reach the area\r\nObj=1\r\nObjType=0\r\nRenownAwarded=0\r\nZoneName=Area\r\n\
         [Trigger 1]\r\nTrigName=In\r\nType=0\r\nZoneName=Area\r\n\
         [Event 1]\r\nEventName=Say\r\nType=0\r\nTriggersNo=1\r\nTrigger1=In\r\nMessage=Arrived\r\nRepeatedUntilReceived=false\r\nCritical=false\r\n",
    );
    assert!(run(&mut s.state, 1.0).is_empty());
    let p = s.state.player().unwrap();
    // 2.5 km north: inside the 1 km circle around 3 km north.
    s.state.bodies[p.index()].position = DVec3::new(0.0, 0.0, -2500.0);
    let ev = step_with(&mut s.state, Vec::new());
    let kinds: Vec<_> = ev.iter().map(|e| &e.kind).collect();
    assert!(
        kinds.contains(&&SimEventKind::MissionMessage {
            text: "Arrived".into(),
            critical: false
        }),
        "{kinds:?}"
    );
    assert_eq!(script(&s.state).status, MissionStatus::Accomplished);
}

#[test]
fn zone_height_band_limits_the_trigger() {
    let mut s = load(
        "[MapZone 1]\r\nName=Deep\r\nRadius=1.0\r\nMaxHeight=-20\r\nMinHeight=-100\r\nLong=0\r\nLat=0\r\nHeight=0\r\n\
         [Trigger 1]\r\nTrigName=Under\r\nType=0\r\nZoneName=Deep\r\n",
    );
    run(&mut s.state, 0.5);
    assert!(script(&s.state).fired_triggers().is_empty(), "surfaced");
    let p = s.state.player().unwrap();
    s.state.bodies[p.index()].position.y = -30.0;
    step_with(&mut s.state, Vec::new());
    assert_eq!(script(&s.state).fired_triggers().len(), 1);
}

#[test]
fn tonnage_counts_only_the_players_kills_of_the_type() {
    // 5000 t merchants, a 1200 t escort.
    let mut s = load(
        "[Objective 1]\r\nObjName=Sink merchant tonnage\r\nObj=2\r\nObjType=0\r\nRenownAwarded=100\r\nTonnage=9000\r\nTonnageType=1\r\n\
         [Trigger 1]\r\nTrigName=Warships\r\nType=5\r\nTonnage=1000\r\nTonnageType=2\r\n",
    );
    let (c1, c2, esc) = (
        id(&s.state, "Cargo#1"),
        id(&s.state, "Cargo#2"),
        id(&s.state, "Escort#1"),
    );
    // Cargo#1 dies without the player's doing: not credited.
    lose(&mut s.state, c1);
    run(&mut s.state, 0.5);
    assert_eq!(script(&s.state).tonnage(TonnageType::Any), 0.0);
    // The player's torpedo hits Cargo#2 and the escort; both die.
    let hit = player_torpedo_hit(&s.state, c2);
    step_with(&mut s.state, hit);
    let hit = player_torpedo_hit(&s.state, esc);
    step_with(&mut s.state, hit);
    lose(&mut s.state, c2);
    lose(&mut s.state, esc);
    run(&mut s.state, 0.5);
    let sc = script(&s.state);
    assert_eq!(sc.tonnage(TonnageType::Merchant), 5000.0);
    assert_eq!(sc.tonnage(TonnageType::Warship), 1200.0);
    assert_eq!(sc.tonnage(TonnageType::Any), 6200.0);
    assert_eq!(sc.fired_triggers().len(), 1, "warship tonnage reached");
    assert_eq!(
        sc.objectives[0].status,
        ObjectiveStatus::Incomplete,
        "5000 of 9000 merchant tons"
    );
}

#[test]
fn objective_trigger_chains_in_the_same_tick() {
    let mut s = load(
        "[Objective 1]\r\nObjName=First\r\nObj=0\r\nObjType=1\r\nRenownAwarded=0\r\nClassName=Escort\r\nNo=1\r\n\
         [Objective 2]\r\nObjName=Second\r\nObj=0\r\nObjType=1\r\nRenownAwarded=0\r\nClassName=Nothing\r\nNo=1\r\n\
         [Trigger 1]\r\nTrigName=FirstDone\r\nType=2\r\nObjName=First\r\nObjState=0\r\n\
         [Trigger 2]\r\nTrigName=SecondDone\r\nType=2\r\nObjName=Second\r\nObjState=0\r\n\
         [Event 1]\r\nEventName=Next\r\nType=1\r\nTriggersNo=1\r\nTrigger1=FirstDone\r\nObj=Second\r\nCmd=4\r\n\
         [Event 2]\r\nEventName=Last\r\nType=0\r\nTriggersNo=1\r\nTrigger1=SecondDone\r\nMessage=All done\r\nRepeatedUntilReceived=false\r\nCritical=false\r\n",
    );
    kill_named(&mut s.state, "Escort#1");
    let ev = step_with(&mut s.state, Vec::new());
    assert_eq!(ev.len(), 3, "{ev:?}");
    assert!(matches!(&ev[2].kind, SimEventKind::MissionMessage { text, .. } if text == "All done"));
    // No primary objective: never accomplished.
    assert_eq!(script(&s.state).status, MissionStatus::InProgress);
}

#[test]
fn show_and_fail_commands() {
    let mut s = load(
        "[Objective 1]\r\nObjName=Hidden goal\r\nObj=0\r\nObjType=2\r\nRenownAwarded=0\r\nClassName=Nothing\r\nNo=1\r\n\
         [Objective 2]\r\nObjName=Main goal\r\nObj=0\r\nObjType=0\r\nRenownAwarded=0\r\nClassName=Nothing\r\nNo=1\r\n\
         [Trigger 1]\r\nTrigName=Soon\r\nType=1\r\nTime=0\r\n\
         [Trigger 2]\r\nTrigName=Later\r\nType=1\r\nTime=1\r\n\
         [Event 1]\r\nEventName=Reveal\r\nType=1\r\nTriggersNo=1\r\nTrigger1=Soon\r\nObj=Hidden goal\r\nCmd=1\r\n\
         [Event 2]\r\nEventName=Lose\r\nType=1\r\nTriggersNo=1\r\nTrigger1=Later\r\nObj=Main goal\r\nCmd=2\r\n",
    );
    assert!(!script(&s.state).objectives[0].shown);
    run(&mut s.state, 1.0);
    assert!(script(&s.state).objectives[0].shown);
    let ev = run(&mut s.state, 60.0);
    assert!(ev.iter().any(|e| e.kind
        == SimEventKind::MissionStatusChanged {
            status: MissionStatus::Failed
        }));
    assert_eq!(
        script(&s.state).objectives[1].status,
        ObjectiveStatus::Failed
    );
}

#[test]
fn bonus_objective_is_shown_when_completed() {
    let mut s = load(
        "[Objective 1]\r\nObjName=Bonus\r\nObj=0\r\nObjType=3\r\nRenownAwarded=40\r\nClassName=Escort\r\nNo=1\r\n",
    );
    assert!(!script(&s.state).objectives[0].shown);
    kill_named(&mut s.state, "Escort#1");
    run(&mut s.state, 0.1);
    let o = &script(&s.state).objectives[0];
    assert!(o.shown && o.status == ObjectiveStatus::Complete);
}

#[test]
fn delayed_group_is_dormant_until_its_spawn_event() {
    let text = BASE.replace(
        "Name=Cargo#1\r\nClass=Cargo\r\n",
        "Name=Cargo#1\r\nClass=Cargo\r\nDelayMin=142560\r\n",
    );
    let f = mis::parse(
        format!(
            "{text}[Trigger 1]\r\nTrigName=T\r\nType=1\r\nTime=2\r\n\
             [Event 1]\r\nEventName=Come\r\nType=2\r\nTriggersNo=1\r\nTrigger1=T\r\nInst=Convoy\r\nCmd=1\r\n"
        )
        .as_bytes(),
    )
    .unwrap();
    let mut s = build_scenario(&f, 7, class, |_| None);
    assert_eq!(s.report.delayed, 2, "the whole group waits with its leader");
    let (c1, c2) = (id(&s.state, "Cargo#1"), id(&s.state, "Cargo#2"));
    for u in [c1, c2] {
        assert!(s.state.units[u.index()].removed && !s.state.units[u.index()].alive);
    }
    let snap = opensh_sim::Snapshot::capture(&s.state);
    assert!(snap.unit(c1).is_none(), "removed units leave the snapshot");
    assert!(
        s.state.convoy.convoy_of(c2).is_none(),
        "formed when it enters"
    );
    let before = s.state.bodies[c1.index()].position;
    assert!(run(&mut s.state, 119.0).is_empty());
    assert_eq!(
        s.state.bodies[c1.index()].position,
        before,
        "frozen while dormant"
    );
    let ev = run(&mut s.state, 2.0);
    assert_eq!(
        ev[0].kind,
        SimEventKind::MissionUnitsEntered {
            units: vec![c1, c2]
        }
    );
    assert!(s.state.units[c1.index()].alive && !s.state.units[c1.index()].removed);
    assert_eq!(
        s.state.convoy.member_state(c2),
        Some(opensh_sim::convoy::MemberState::OnStation)
    );
    // Entering is not a death.
    assert!(script(&s.state).kills.is_empty());
}

#[test]
fn start_delay_wakes_a_unit_by_itself() {
    let text = BASE.replace(
        "Name=Escort#1\r\nClass=Escort\r\n",
        "Name=Escort#1\r\nClass=Escort\r\nDelayMin=1\r\n",
    );
    let f = mis::parse(text.as_bytes()).unwrap();
    let mut s = build_scenario(&f, 7, class, |_| None);
    let esc = id(&s.state, "Escort#1");
    assert!(s.state.units[esc.index()].removed);
    run(&mut s.state, 59.0);
    assert!(s.state.units[esc.index()].removed);
    run(&mut s.state, 2.0);
    assert!(s.state.units[esc.index()].alive);
}

#[test]
fn delete_command_removes_units() {
    let mut s = load(
        "[Trigger 1]\r\nTrigName=T\r\nType=1\r\nTime=0\r\n\
         [Event 1]\r\nEventName=Go\r\nType=2\r\nTriggersNo=1\r\nTrigger1=T\r\nInst=Escort#1\r\nCmd=2\r\n",
    );
    run(&mut s.state, 0.1);
    let esc = id(&s.state, "Escort#1");
    assert!(s.state.units[esc.index()].removed);
    assert!(
        script(&s.state).kills.is_empty(),
        "removed is not destroyed"
    );
}

#[test]
fn losing_the_boat_ends_the_mission() {
    let mut s = load(
        "[Objective 1]\r\nObjName=Sink the escort\r\nObj=0\r\nObjType=0\r\nRenownAwarded=0\r\nClassName=Escort\r\nNo=1\r\n",
    );
    run(&mut s.state, 1.0);
    let p = s.state.player().unwrap();
    kill(&mut s.state, p);
    let ev = step_with(&mut s.state, Vec::new());
    assert!(ev.iter().any(|e| e.kind
        == SimEventKind::MissionStatusChanged {
            status: MissionStatus::BoatLost
        }));
    let sc = script(&s.state);
    assert_eq!(sc.ended.map(|e| e.0), Some(EndReason::BoatLost));
    // Nothing is evaluated after the end.
    kill_named(&mut s.state, "Escort#1");
    run(&mut s.state, 1.0);
    assert_eq!(
        script(&s.state).objectives[0].status,
        ObjectiveStatus::Incomplete
    );
    let d = Debriefing::of(&s.state, None).unwrap();
    assert_eq!(d.status, MissionStatus::BoatLost);
    assert_eq!(d.end, Some(EndReason::BoatLost));
    assert_eq!(d.units_lost.axis, 1.0, "the boat");
}

#[test]
fn debriefing_lists_objectives_kills_and_side_totals() {
    let mut s = load(
        "[Objective 1]\r\nObjName=Optional\r\nObj=0\r\nObjType=1\r\nRenownAwarded=50\r\nClassName=Escort\r\nNo=1\r\n\
         [Objective 2]\r\nObjName=Main\r\nObj=0\r\nObjType=0\r\nRenownAwarded=500\r\nClassName=Cargo\r\nNo=1\r\n\
         [Objective 3]\r\nObjName=Secret\r\nObj=0\r\nObjType=2\r\nRenownAwarded=9\r\nClassName=Cargo\r\nNo=9\r\n",
    );
    let c1 = id(&s.state, "Cargo#1");
    let hit = player_torpedo_hit(&s.state, c1);
    step_with(&mut s.state, hit);
    kill(&mut s.state, c1);
    run(&mut s.state, 2.0);
    let d = Debriefing::of(&s.state, Some(EndReason::Quit)).unwrap();
    assert_eq!(d.title, "Script test");
    assert_eq!(d.status, MissionStatus::Accomplished);
    assert_eq!(d.end, Some(EndReason::Quit));
    let names: Vec<_> = d.objectives.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["Main", "Optional"],
        "primary first; hidden left out"
    );
    assert_eq!(d.kills.len(), 1);
    assert_eq!(d.kills[0].name, "Cargo#1");
    assert_eq!(d.kills[0].tonnage, 5000.0);
    assert_eq!(d.renown, 500.0);
    assert_eq!(d.tonnage_sunk.allied, 5000.0);
    assert_eq!(d.summary_values()[0], "5000");
    assert_eq!(d.summary_values()[3], "1");
    assert!(d.to_text().contains("Main"));
}

#[test]
fn quit_ends_the_mission_and_stops_the_script() {
    let mut s = load(
        "[Trigger 1]\r\nTrigName=T\r\nType=1\r\nTime=1\r\n\
         [Event 1]\r\nEventName=M\r\nType=0\r\nTriggersNo=1\r\nTrigger1=T\r\nMessage=Late\r\nRepeatedUntilReceived=false\r\nCritical=false\r\n",
    );
    let tick = s.state.tick;
    s.state.mission.as_mut().unwrap().end(EndReason::Quit, tick);
    assert!(run(&mut s.state, 61.0).is_empty());
}

#[test]
fn script_runs_are_deterministic() {
    let text = "[Objective 1]\r\nObjName=Main\r\nObj=0\r\nObjType=0\r\nRenownAwarded=0\r\nClassName=Cargo\r\nNo=2\r\n\
         [Trigger 1]\r\nTrigName=T\r\nType=1\r\nTime=0.5\r\n\
         [Event 1]\r\nEventName=M\r\nType=0\r\nTriggersNo=1\r\nTrigger1=T\r\nMessage=x\r\nRepeatedUntilReceived=false\r\nCritical=false\r\n";
    let go = || {
        let mut s = load(text);
        kill_named(&mut s.state, "Cargo#2");
        let ev = run(&mut s.state, 40.0);
        (ev, format!("{:?}", script(&s.state).kills))
    };
    assert_eq!(go(), go());
}

#[test]
fn keys_not_read_are_counted_and_known_ones_explained() {
    let f = mis::parse(
        format!(
            "{BASE}[Trigger 1]\r\nTrigName=T\r\nType=1\r\nTime=0\r\nRepeat=3\r\n\
             [Event 1]\r\nEventName=E\r\nType=0\r\nTriggersNo=1\r\nTrigger1=T\r\nMessage=x\r\n\
             [Unit 3]\r\nName=X\r\nClass=Cargo\r\nType=102\r\nLong=0\r\nLat=9000\r\nCfgDate=19410101\r\nNextWP=0\r\n"
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(f.unread_keys.get("Trigger.Repeat"), Some(&1));
    assert_eq!(f.unread_keys.get("Unit.NextWP"), Some(&1));
    // `CfgDate` is read (the AI unit's fit date).
    assert_eq!(f.unread_keys.get("Unit.CfgDate"), None);
    assert!(!f.unread_keys.keys().any(|k| k.starts_with("Event.")));
    assert!(mis::unapplied_reason("Unit.NextWP").is_some());
    assert!(mis::unapplied_reason("Trigger.Repeat").is_none());
    let s = build_scenario(&f, 7, class, |_| None);
    assert_eq!(s.report.unread_keys, f.unread_keys);
}

/// The loaded position (mission frame) of unit `name` in `text` for `seed`.
fn placed(text: &str, seed: u64, name: &str) -> (DVec3, Vec<DVec3>) {
    let f = mis::parse(format!("{BASE}{text}").as_bytes()).unwrap();
    let s = build_scenario(&f, seed, class, |_| None);
    let u = id(&s.state, name);
    let route = s
        .state
        .ai
        .helmsman(u)
        .map(|h| h.route.waypoints.iter().map(|w| w.position).collect())
        .unwrap_or_default();
    (s.state.bodies[u.index()].position, route)
}

#[test]
fn start_and_waypoint_radii_place_units_by_the_seed() {
    let lone = |r: &str, wr: &str| {
        format!(
            "[Unit 3]\r\nName=Lone\r\nClass=Cargo\r\nType=102\r\nLong=10000\r\nLat=0\r\nRandStartRadius={r}\r\n\
             [Unit 3.Waypoint 1]\r\nSpeed=8\r\nRadius={wr}\r\nLoop=-1\r\nLoopProbability=100\r\nLong=30000\r\nLat=0\r\n"
        )
    };
    let (home, route) = placed(&lone("0", "0"), 7, "Lone");
    let (a, ra) = placed(&lone("2.0", "1.5"), 7, "Lone");
    let (b, rb) = placed(&lone("2.0", "1.5"), 7, "Lone");
    let (c, _) = placed(&lone("2.0", "1.5"), 8, "Lone");
    assert_eq!((a, &ra), (b, &rb), "one seed, one placement");
    assert_ne!(a, c, "another seed, another placement");
    let flat = |v: DVec3| v.x.hypot(v.z);
    assert!(
        flat(a - home) > 0.0 && flat(a - home) <= 2000.0,
        "{a} {home}"
    );
    assert!(flat(ra[0] - route[0]) > 0.0 && flat(ra[0] - route[0]) <= 1500.0);
    let s = {
        let f = mis::parse(format!("{BASE}{}", lone("2.0", "1.5")).as_bytes()).unwrap();
        build_scenario(&f, 7, class, |_| None)
    };
    assert_eq!(s.report.scattered, 1);
}

#[test]
fn a_group_start_radius_moves_the_group_whole() {
    let text = BASE.replace(
        "CommandUnitName=Cargo#1\r\n",
        "CommandUnitName=Cargo#1\r\nRandStartRadius=4.0\r\n",
    );
    let f = mis::parse(text.as_bytes()).unwrap();
    let plain = build_scenario(&mis::parse(BASE.as_bytes()).unwrap(), 7, class, |_| None);
    let s = build_scenario(&f, 7, class, |_| None);
    let pos = |st: &SimState, n: &str| st.bodies[id(st, n).index()].position;
    let (d1, d2) = (
        pos(&s.state, "Cargo#1") - pos(&plain.state, "Cargo#1"),
        pos(&s.state, "Cargo#2") - pos(&plain.state, "Cargo#2"),
    );
    assert!(d1.x.hypot(d1.z) > 0.0 && d1.x.hypot(d1.z) <= 4000.0);
    assert!((d1 - d2).length() < 1e-6, "stations kept: {d1} {d2}");
    assert_eq!(pos(&s.state, "Escort#1"), pos(&plain.state, "Escort#1"));
}

#[test]
fn a_unit_leaves_at_its_last_waypoint() {
    let leaver = |delete: &str| {
        format!(
            "[Unit 3]\r\nName=Leaver\r\nClass=Cargo\r\nType=102\r\nLong=0\r\nLat=-5000\r\nHeading=0\r\nSpeed=10\r\nDeleteOnLastWaypoint={delete}\r\n\
             [Unit 3.Waypoint 1]\r\nSpeed=10\r\nRadius=0\r\nLoop=-1\r\nLoopProbability=100\r\nLong=0\r\nLat=-4200\r\n"
        )
    };
    let mut s = load(&leaver("true"));
    assert_eq!(s.report.leave_at_end, 1);
    let u = id(&s.state, "Leaver");
    let mut left = None;
    let mut events = Vec::new();
    for _ in 0..(400 * 20) {
        step(&mut s.state, &[], &mut events);
        if let Some(e) = events.iter().find(
            |e| matches!(&e.kind, SimEventKind::MissionUnitsLeft { units } if units == &vec![u]),
        ) {
            left = Some(e.tick);
            break;
        }
        events.clear();
    }
    assert!(left.is_some(), "left at its last waypoint");
    assert!(s.state.units[u.index()].removed && !s.state.units[u.index()].alive);
    assert!(script(&s.state).kills.is_empty(), "leaving is not a loss");
    // Without the key she holds her course after it.
    let mut s = load(&leaver("false"));
    assert_eq!(s.report.leave_at_end, 0);
    run(&mut s.state, 400.0);
    let u = id(&s.state, "Leaver");
    assert!(s.state.units[u.index()].alive);
}

#[test]
fn an_entry_time_later_on_the_start_day_holds_the_unit_until_then() {
    let mut s = load(
        "[Unit 3]\r\nName=Late\r\nClass=Cargo\r\nType=102\r\nLong=0\r\nLat=9000\r\nGameEntryDate=19410601\r\nGameEntryTime=1202\r\n\
         [Unit 4]\r\nName=Gone\r\nClass=Cargo\r\nType=102\r\nLong=0\r\nLat=9500\r\nGameExitDate=19410601\r\nGameExitTime=1130\r\n",
    );
    assert_eq!(s.report.out_of_service, 1, "exit before the start time");
    assert!(!s.state.units.iter().any(|u| u.name == "Gone"));
    let late = id(&s.state, "Late");
    assert!(s.state.units[late.index()].removed);
    run(&mut s.state, 119.0);
    assert!(s.state.units[late.index()].removed);
    run(&mut s.state, 2.0);
    assert!(s.state.units[late.index()].alive);
}

#[test]
fn units_leave_on_their_exit_time_during_play() {
    // A stopped group leaves whole on its command unit's exit time (the member's own later
    // exit does not count); a single unit on its own.
    let mut s = load(
        "[Group 2]\r\nGroupName=Stopped\r\nCommandUnitName=Lead\r\n\
         [Group 2.Unit 1]\r\nName=Lead\r\nClass=Cargo\r\nType=102\r\nSide=1\r\nLong=0\r\nLat=12000\r\nSpeed=0\r\nGameExitDate=19410601\r\nGameExitTime=1202\r\n\
         [Group 2.Unit 2]\r\nName=Member\r\nClass=Cargo\r\nType=102\r\nSide=1\r\nLong=500\r\nLat=12000\r\nSpeed=0\r\nGameExitDate=19410602\r\nGameExitTime=0\r\n\
         [Unit 5]\r\nName=Single\r\nClass=Cargo\r\nType=102\r\nSide=1\r\nLong=0\r\nLat=15000\r\nGameExitDate=19410601\r\nGameExitTime=1203\r\n",
    );
    assert_eq!(s.report.exit_in_play, 3);
    let (lead, member, single) = (
        id(&s.state, "Lead"),
        id(&s.state, "Member"),
        id(&s.state, "Single"),
    );
    let alive = |st: &SimState, u: UnitId| st.units[u.index()].alive;
    // The first minute later than the exit time: 12:02 stays, 12:03 goes.
    run(&mut s.state, 179.0);
    assert!(alive(&s.state, lead) && alive(&s.state, member) && alive(&s.state, single));
    let mut ev = Vec::new();
    for _ in 0..40 {
        step(&mut s.state, &[], &mut ev);
    }
    assert!(
        ev.iter().any(|e| matches!(&e.kind,
            SimEventKind::MissionUnitsLeft { units } if units == &vec![lead, member])),
        "{ev:?}"
    );
    assert!(s.state.units[lead.index()].removed && s.state.units[member.index()].removed);
    assert!(alive(&s.state, single));
    run(&mut s.state, 62.0);
    assert!(!alive(&s.state, single) && s.state.units[single.index()].removed);
    assert!(script(&s.state).kills.is_empty(), "leaving is not a loss");
}

#[test]
fn dangling_triggers_are_reported_and_harmless() {
    let mut s = load(
        "[Trigger 1]\r\nTrigName=Lonely\r\nType=1\r\nTime=0\r\n\
         [Event 1]\r\nEventName=Never\r\nType=0\r\nTriggersNo=1\r\nTrigger1=Missing\r\nMessage=x\r\nRepeatedUntilReceived=false\r\nCritical=false\r\n",
    );
    let r = &script(&s.state).report;
    assert_eq!(r.unreferenced_triggers, vec!["Lonely".to_string()]);
    assert!(
        r.unresolved
            .contains(&"event trigger 'Missing'".to_string())
    );
    let ev = run(&mut s.state, 5.0);
    assert!(ev.is_empty(), "{ev:?}");
    let sc = script(&s.state);
    assert_eq!(sc.fired_triggers().len(), 1);
    assert!(sc.events_run().is_empty());
}

/// [`BASE`] with a second commander boat 2 km east, both seated (multiplayer).
fn load_seated(extra: &str) -> Scenario {
    let second = "[Unit 3]\r\nName=Boat#2\r\nClass=Boat\r\nType=200\r\nSide=2\r\nCommander=1\r\nLong=2000.000000\r\nLat=0.000000\r\n";
    let f = mis::parse(format!("{BASE}{second}{extra}").as_bytes()).unwrap();
    opensh_sim::mission::build_scenario_with(
        &f,
        7,
        class,
        |_| None,
        opensh_sim::mission::BuildOptions { seated: true },
    )
}

#[test]
fn seated_boats_share_zones_kills_and_the_loss() {
    let mut s = load_seated(
        "[MapZone 1]\r\nName=Area\r\nRadius=1.0\r\nLong=2000\r\nLat=3000\r\nHeight=0\r\n\
         [Objective 1]\r\nObjName=Reach the area\r\nObj=1\r\nObjType=0\r\nRenownAwarded=0\r\nZoneName=Area\r\n",
    );
    let (a, b) = (id(&s.state, "Boat"), id(&s.state, "Boat#2"));
    assert_eq!(s.state.players().collect::<Vec<_>>(), [a, b]);
    run(&mut s.state, 0.5);
    assert_eq!(
        script(&s.state).players().collect::<Vec<_>>(),
        [a, b],
        "both boats are the script's"
    );
    // The second boat reaches the zone: the pack's objective is complete.
    s.state.bodies[b.index()].position = DVec3::new(2000.0, 0.0, -2500.0);
    run(&mut s.state, 0.1);
    assert_eq!(
        script(&s.state).objectives[0].status,
        ObjectiveStatus::Complete
    );
    // The second boat's shell kills the escort: the pack's kill, credited to it.
    let esc = id(&s.state, "Escort#1");
    step_with(
        &mut s.state,
        vec![SimEventKind::ShellHit {
            shooter: b,
            mount: 0,
            target: esc,
            position: DVec3::ZERO,
        }],
    );
    lose(&mut s.state, esc);
    run(&mut s.state, 0.1);
    let sc = script(&s.state);
    let k = sc.kills.iter().position(|k| k.unit == esc).unwrap();
    assert!(sc.kills[k].by_player);
    assert_eq!(sc.killer(k), Some(b));
    let da = Debriefing::of_boat(&s.state, None, a).unwrap();
    let db = Debriefing::of_boat(&s.state, None, b).unwrap();
    assert!(da.kills.is_empty());
    assert_eq!(db.kills.len(), 1);
    assert_eq!(Debriefing::of(&s.state, None).unwrap().kills.len(), 1);
    // One boat lost: the others play on; both lost: the mission's boat is lost.
    kill(&mut s.state, a);
    run(&mut s.state, 0.1);
    assert_ne!(script(&s.state).status, MissionStatus::BoatLost);
    kill(&mut s.state, b);
    run(&mut s.state, 0.1);
    assert_eq!(script(&s.state).status, MissionStatus::BoatLost);
}

#[test]
fn time_triggers_count_from_the_scripts_start() {
    let mut s = load(
        "[Trigger 1]\r\nTrigName=T\r\nType=1\r\nTime=0.5\r\n\
         [Event 1]\r\nEventName=M\r\nType=0\r\nTriggersNo=1\r\nTrigger1=T\r\nMessage=Half a minute\r\nRepeatedUntilReceived=false\r\nCritical=false\r\n",
    );
    // The script starts at its first tick, whatever the clock reads then.
    s.state.tick = Tick(5_000);
    assert!(run(&mut s.state, 29.9).is_empty());
    let ev = run(&mut s.state, 0.2);
    assert_eq!(ev.len(), 1, "{ev:?}");
    assert_eq!(ev[0].tick, Tick(5_000 + 30 * 20));
}

#[test]
fn a_mission_message_drops_time_compression_to_one() {
    let mut s = load(
        "[Trigger 1]\r\nTrigName=T\r\nType=1\r\nTime=0\r\n\
         [Event 1]\r\nEventName=M\r\nType=0\r\nTriggersNo=1\r\nTrigger1=T\r\nMessage=Report in\r\nRepeatedUntilReceived=false\r\nCritical=false\r\n",
    );
    let mut events = Vec::new();
    step(&mut s.state, &[], &mut events);
    assert!(
        events
            .iter()
            .any(|e| matches!(e.kind, SimEventKind::MissionMessage { .. }))
    );
    assert_eq!(opensh_sim::attention::limit(&events), Some(1));
}

#[test]
fn a_message_not_repeated_counts_as_delivered_when_not_received() {
    let mut s = load(
        "[Trigger 1]\r\nTrigName=T\r\nType=1\r\nTime=0\r\n\
         [Event 1]\r\nEventName=M\r\nType=0\r\nTriggersNo=1\r\nTrigger1=T\r\nMessage=Once only\r\nRepeatedUntilReceived=false\r\nCritical=false\r\n",
    );
    let p = s.state.player().unwrap();
    s.state.bodies[p.index()].position.y = -60.0;
    assert!(
        step_with(&mut s.state, Vec::new()).is_empty(),
        "deep: not received"
    );
    assert_eq!(
        script(&s.state).events_run(),
        vec!["M"],
        "delivered all the same"
    );
    s.state.bodies[p.index()].position.y = 0.0;
    assert!(run(&mut s.state, 2.0).is_empty(), "never sent again");
    assert!(script(&s.state).messages.is_empty());
}

#[test]
fn shown_hidden_objectives_become_primary_and_secondary() {
    let mut s = load(
        "[Objective 1]\r\nObjName=Hidden primary\r\nObj=0\r\nObjType=2\r\nRenownAwarded=0\r\nClassName=Escort\r\nNo=1\r\n\
         [Objective 2]\r\nObjName=Hidden secondary\r\nObj=0\r\nObjType=3\r\nRenownAwarded=0\r\nClassName=Nothing\r\nNo=1\r\n\
         [Trigger 1]\r\nTrigName=Later\r\nType=1\r\nTime=1\r\n\
         [Event 1]\r\nEventName=Show1\r\nType=1\r\nTriggersNo=1\r\nTrigger1=Later\r\nObj=Hidden primary\r\nCmd=1\r\n\
         [Event 2]\r\nEventName=Show2\r\nType=1\r\nTriggersNo=1\r\nTrigger1=Later\r\nObj=Hidden secondary\r\nCmd=1\r\n",
    );
    // Hidden, the primary counts nothing: its goal met, the mission is not accomplished.
    kill_named(&mut s.state, "Escort#1");
    run(&mut s.state, 1.0);
    let sc = script(&s.state);
    assert_eq!(sc.objectives[0].status, ObjectiveStatus::Complete);
    assert!(!sc.objectives[0].counts_as_primary());
    assert_eq!(sc.status, MissionStatus::InProgress);
    // Shown: a primary (now the mission's only one, complete) and a secondary.
    run(&mut s.state, 60.0);
    let sc = script(&s.state);
    assert!(sc.objectives.iter().all(|o| o.shown));
    assert!(sc.objectives[0].counts_as_primary());
    assert!(!sc.objectives[1].counts_as_primary());
    assert_eq!(sc.objectives[1].status, ObjectiveStatus::Incomplete);
    assert_eq!(sc.status, MissionStatus::Accomplished);
    let d = Debriefing::of(&s.state, None).unwrap();
    let listed: Vec<_> = d
        .objectives
        .iter()
        .map(|o| (o.name.as_str(), o.primary))
        .collect();
    assert_eq!(
        listed,
        vec![("Hidden primary", true), ("Hidden secondary", false)]
    );
}

#[test]
fn a_finished_objective_never_changes() {
    let mut s = load(
        "[Objective 1]\r\nObjName=Won\r\nObj=0\r\nObjType=1\r\nRenownAwarded=10\r\nClassName=Nothing\r\nNo=1\r\n\
         [Objective 2]\r\nObjName=Lost\r\nObj=0\r\nObjType=1\r\nRenownAwarded=20\r\nClassName=Escort\r\nNo=1\r\n\
         [Trigger 1]\r\nTrigName=Now\r\nType=1\r\nTime=0\r\n\
         [Trigger 2]\r\nTrigName=Later\r\nType=1\r\nTime=1\r\n\
         [Event 1]\r\nEventName=Win\r\nType=1\r\nTriggersNo=1\r\nTrigger1=Now\r\nObj=Won\r\nCmd=4\r\n\
         [Event 2]\r\nEventName=Lose\r\nType=1\r\nTriggersNo=1\r\nTrigger1=Now\r\nObj=Lost\r\nCmd=2\r\n\
         [Event 3]\r\nEventName=Unwin\r\nType=1\r\nTriggersNo=1\r\nTrigger1=Later\r\nObj=Won\r\nCmd=2\r\n\
         [Event 4]\r\nEventName=Unlose\r\nType=1\r\nTriggersNo=1\r\nTrigger1=Later\r\nObj=Lost\r\nCmd=4\r\n",
    );
    let first = run(&mut s.state, 0.5);
    let settled_at: Vec<_> = script(&s.state)
        .objectives
        .iter()
        .map(|o| o.settled_at)
        .collect();
    // The failed objective's own goal is met later: it stays failed.
    kill_named(&mut s.state, "Escort#1");
    let later = run(&mut s.state, 61.0);
    assert_eq!(script(&s.state).events_run().len(), 4, "every event ran");
    let sc = script(&s.state);
    assert_eq!(sc.objectives[0].status, ObjectiveStatus::Complete);
    assert_eq!(sc.objectives[1].status, ObjectiveStatus::Failed);
    let now: Vec<_> = sc.objectives.iter().map(|o| o.settled_at).collect();
    assert_eq!(now, settled_at);
    assert_eq!(sc.renown(), 10.0);
    let changes = |ev: &[SimEvent]| {
        ev.iter()
            .filter(|e| matches!(e.kind, SimEventKind::ObjectiveChanged { .. }))
            .count()
    };
    assert_eq!(changes(&first), 2);
    assert_eq!(changes(&later), 0, "{later:?}");
}

#[test]
fn completion_wins_when_one_event_completes_and_fails() {
    let mut s = load(
        "[Objective 1]\r\nObjName=Both\r\nObj=0\r\nObjType=0\r\nRenownAwarded=0\r\nClassName=Nothing\r\nNo=1\r\n\
         [Trigger 1]\r\nTrigName=Now\r\nType=1\r\nTime=0\r\n\
         [Event 1]\r\nEventName=Both\r\nType=1\r\nTriggersNo=1\r\nTrigger1=Now\r\nObj=Both\r\nCmd=6\r\n",
    );
    let ev = run(&mut s.state, 0.5);
    let changes: Vec<_> = ev
        .iter()
        .filter_map(|e| match &e.kind {
            SimEventKind::ObjectiveChanged { status, .. } => Some(*status),
            _ => None,
        })
        .collect();
    assert_eq!(changes, vec![ObjectiveStatus::Complete]);
    assert_eq!(script(&s.state).status, MissionStatus::Accomplished);
}

/// [`BASE`] with an aircraft and one unit of each kind a class count never takes, 5 km
/// south.
fn load_uncounted(extra: &str) -> Scenario {
    let units = [
        ("Plane#1", "Plane", 304),
        ("Depot#1", "Depot", 102),
        ("Special#1", "Special", 105),
        ("Hunter#1", "Hunter", 203),
        ("Mines#1", "Mines", 102),
        ("Net#1", "Net", 102),
    ];
    let mut text = BASE.to_string();
    for (i, (name, class, ty)) in units.iter().enumerate() {
        text.push_str(&format!(
            "[Unit {}]\r\nName={name}\r\nClass={class}\r\nType={ty}\r\nSide=1\r\nLong={}\r\nLat=-5000\r\nHeight={}\r\n",
            10 + i,
            i * 500,
            if *class == "Plane" { 300 } else { 0 },
        ));
    }
    let f = mis::parse(format!("{text}{extra}").as_bytes()).unwrap();
    build_scenario(&f, 7, class, |_| None)
}

#[test]
fn class_counts_skip_land_units_and_uncounted_types_but_take_aircraft() {
    let skipped = ["Depot", "Special", "Hunter", "Mines", "Net"];
    let mut extra = String::from(
        "[Objective 1]\r\nObjName=Down a plane\r\nObj=0\r\nObjType=0\r\nRenownAwarded=0\r\nClassName=Plane\r\nNo=1\r\n\
         [Objective 2]\r\nObjName=Sink a depot ship\r\nObj=0\r\nObjType=1\r\nRenownAwarded=0\r\nClassName=Depot\r\nNo=1\r\n",
    );
    for (i, c) in skipped.iter().enumerate() {
        extra.push_str(&format!(
            "[Trigger {}]\r\nTrigName={c}\r\nType=4\r\nClassName={c}\r\nNo=1\r\n",
            i + 1
        ));
    }
    extra.push_str("[Trigger 6]\r\nTrigName=Plane\r\nType=4\r\nClassName=Plane\r\nNo=1\r\n");
    let mut s = load_uncounted(&extra);
    for c in skipped {
        kill_named(&mut s.state, &format!("{c}#1"));
    }
    run(&mut s.state, 0.5);
    let sc = script(&s.state);
    assert_eq!(sc.kills.len(), 5, "each death is still recorded");
    assert!(sc.fired_triggers().is_empty(), "{:?}", sc.fired_triggers());
    assert_eq!(sc.objectives[1].status, ObjectiveStatus::Incomplete);
    // An aircraft counts (the flak course's objectives are aircraft classes), whatever
    // brought it down.
    kill_named(&mut s.state, "Plane#1");
    run(&mut s.state, 0.5);
    let sc = script(&s.state);
    let fired: Vec<_> = sc.fired_triggers().into_iter().map(|(n, _)| n).collect();
    assert_eq!(fired, vec!["Plane"]);
    assert_eq!(sc.objectives[0].status, ObjectiveStatus::Complete);
    assert_eq!(sc.status, MissionStatus::Accomplished);
}
