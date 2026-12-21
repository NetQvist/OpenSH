//! Mission-logic faults OpenSH rules out, on small synthetic missions authored here (not
//! copied from the data): time triggers whose time falls on the next day, events naming
//! triggers the file does not define, and messages held while the boat cannot listen
//! (`documentation/simulation/mission-script.md`; `documentation/game/fixes-world-and-interface.md`, "Mission
//! logic").

use opensh_sim::data::DataError;
use opensh_sim::mission::mis;
use opensh_sim::mission::script::MissionScript;
use opensh_sim::mission::{Scenario, build_scenario};
use opensh_sim::mission_info::MissionInfo;
use opensh_sim::physics::{KNOT, ShipParams, SubmarineParams};
use opensh_sim::state::ClassParams;
use opensh_sim::{SimEvent, SimEventKind, SimState, TICKS_PER_SECOND, Tick, UnitClass, step};

/// The player's boat alone at 0/0, the mission starting at `hour:minute` on 31 December 1941
/// (so the next day is also the next month and year).
fn base(hour: u32, minute: u32) -> String {
    format!(
        "\r
[Mission]\r
Title=Fault test\r
Year=1941\r
Month=12\r
Day=31\r
Hour={hour}\r
Minute={minute}\r
\r
[Unit 1]\r
Name=Boat\r
Class=Boat\r
Type=200\r
Side=2\r
Commander=1\r
Long=0.000000\r
Lat=0.000000\r
"
    )
}

fn class(name: &str) -> Result<UnitClass, DataError> {
    if name != "Boat" {
        return Err(DataError::NotFound(name.to_string()));
    }
    let mut ship = ShipParams::default();
    ship.propulsion.max_speed = 12.0 * KNOT;
    Ok(UnitClass {
        name: name.to_string(),
        model: String::new(),
        params: ClassParams::Submarine(SubmarineParams {
            ship,
            ..SubmarineParams::default()
        }),
    })
}

fn load(hour: u32, minute: u32, script: &str) -> Scenario {
    let f = mis::parse(format!("{}{script}", base(hour, minute)).as_bytes()).unwrap();
    build_scenario(&f, 7, class, |_| None)
}

fn script(state: &SimState) -> &MissionScript {
    state.mission.as_deref().unwrap()
}

/// Steps until the tick is `until` (exclusive of a step at `until`); returns the mission
/// messages.
fn run_to(state: &mut SimState, until: u64) -> Vec<SimEvent> {
    let mut out = Vec::new();
    let mut events = Vec::new();
    while state.tick.0 < until {
        events.clear();
        step(state, &[], &mut events);
        out.extend(
            events
                .drain(..)
                .filter(|e| matches!(e.kind, SimEventKind::MissionMessage { .. })),
        );
    }
    out
}

fn texts(events: &[SimEvent]) -> Vec<(&str, Tick)> {
    events
        .iter()
        .filter_map(|e| match &e.kind {
            SimEventKind::MissionMessage { text, .. } => Some((text.as_str(), e.tick)),
            _ => None,
        })
        .collect()
}

/// A message event `name` on trigger list `triggers`, repeated until received or not.
fn message(n: u32, name: &str, triggers: &[&str], text: &str, repeated: bool) -> String {
    let mut s = format!(
        "[Event {n}]\r\nEventName={name}\r\nType=0\r\nTriggersNo={}\r\n",
        triggers.len()
    );
    for (k, t) in triggers.iter().enumerate() {
        s.push_str(&format!("Trigger{}={t}\r\n", k + 1));
    }
    s.push_str(&format!(
        "Message={text}\r\nRepeatedUntilReceived={repeated}\r\nCritical=false\r\n"
    ));
    s
}

fn time_trigger(n: u32, name: &str, minutes: f64) -> String {
    format!("[Trigger {n}]\r\nTrigName={name}\r\nType=1\r\nTime={minutes}\r\n")
}

const TPM: u64 = 60 * TICKS_PER_SECOND as u64;

/// A mission starting at 23:30 with events due at midnight (+30 min) and at 00:30 the next
/// day (+60 min): each fires on its own tick, never at the first check after the start and
/// never a tick early; the mission clock then reads the next day.
#[test]
fn a_time_trigger_past_midnight_fires_at_its_minute_on_the_next_day() {
    let text = [
        time_trigger(1, "Midnight", 30.0),
        time_trigger(2, "Later", 60.0),
        message(1, "AtMidnight", &["Midnight"], "Midnight", false),
        message(2, "AfterMidnight", &["Later"], "Half past", false),
    ]
    .concat();
    let mut s = load(23, 30, &text);
    let info = MissionInfo::of(&s).unwrap();
    assert_eq!(
        (info.start.day, info.start.hour, info.start.minute),
        (31, 23, 30)
    );
    let start = s.state.tick.0;

    // The first check after the start: nothing due yet.
    assert!(run_to(&mut s.state, start + 1).is_empty());
    assert!(script(&s.state).fired_triggers().is_empty());

    // Midnight: not a tick early, then on its tick.
    let midnight = start + 30 * TPM;
    assert!(run_to(&mut s.state, midnight).is_empty());
    let got = run_to(&mut s.state, midnight + 1);
    assert_eq!(texts(&got), vec![("Midnight", Tick(midnight))]);
    let at = info.time_at((midnight - start) as f64 / f64::from(TICKS_PER_SECOND));
    assert_eq!(
        (at.year, at.month, at.day, at.hour, at.minute),
        (1942, 1, 1, 0, 0)
    );

    // 00:30 the next day.
    let later = start + 60 * TPM;
    assert!(run_to(&mut s.state, later).is_empty());
    let got = run_to(&mut s.state, later + 1);
    assert_eq!(texts(&got), vec![("Half past", Tick(later))]);
    let at = info.time_at((later - start) as f64 / f64::from(TICKS_PER_SECOND));
    assert_eq!(
        (at.year, at.month, at.day, at.hour, at.minute),
        (1942, 1, 1, 0, 30)
    );
    let sc = script(&s.state);
    assert_eq!(
        sc.fired_triggers(),
        vec![("Midnight", Tick(midnight)), ("Later", Tick(later))]
    );
    assert_eq!(sc.events_run(), vec!["AtMidnight", "AfterMidnight"]);
}

/// A mission starting a minute before midnight with an event due an hour later: the
/// trigger counts the minutes since the start, so the clock passing midnight neither fires
/// it early nor loses it.
#[test]
fn a_mission_started_just_before_midnight_keeps_its_timers() {
    let text = [
        time_trigger(1, "Hour", 60.0),
        message(1, "M", &["Hour"], "An hour in", false),
    ]
    .concat();
    let mut s = load(23, 59, &text);
    let start = s.state.tick.0;
    let due = start + 60 * TPM;
    assert!(run_to(&mut s.state, due).is_empty(), "nothing before 00:59");
    let got = run_to(&mut s.state, due + 1);
    assert_eq!(texts(&got), vec![("An hour in", Tick(due))]);
}

/// An event whose triggers are all names the file does not define never runs, and the
/// names are reported.
#[test]
fn an_event_naming_only_unknown_triggers_never_runs() {
    let text = message(1, "Ghost", &["Nowhere", "Nobody"], "Never", false);
    let mut s = load(12, 0, &text);
    let r = &script(&s.state).report;
    for name in ["Nowhere", "Nobody"] {
        assert!(
            r.unresolved.contains(&format!("event trigger '{name}'")),
            "{name}: {r:?}"
        );
    }
    assert!(run_to(&mut s.state, 5 * TPM).is_empty());
    assert!(script(&s.state).events_run().is_empty());
}

/// An event naming a known trigger and an unknown one never runs, though the known one
/// fires; an event on the known one alone runs as usual.
#[test]
fn an_event_naming_a_known_and_an_unknown_trigger_never_runs() {
    let text = [
        time_trigger(1, "Soon", 0.5),
        message(1, "Mixed", &["Soon", "Missing"], "Mixed", false),
        message(2, "Plain", &["Soon"], "Plain", false),
    ]
    .concat();
    let mut s = load(12, 0, &text);
    let got = run_to(&mut s.state, 5 * TPM);
    assert_eq!(texts(&got), vec![("Plain", Tick(TPM / 2))]);
    let sc = script(&s.state);
    assert_eq!(sc.fired_triggers(), vec![("Soon", Tick(TPM / 2))]);
    assert_eq!(sc.events_run(), vec!["Plain"]);
    assert_eq!(
        sc.report.unresolved,
        vec!["event trigger 'Missing'".to_string()]
    );
}

/// The load report lists each unknown name once: running the mission adds nothing to it.
#[test]
fn the_report_of_unknown_trigger_names_does_not_grow_while_the_mission_runs() {
    let text = [
        time_trigger(1, "Soon", 0.0),
        message(1, "A", &["Soon", "Missing"], "a", false),
        message(2, "B", &["Missing"], "b", true),
    ]
    .concat();
    let mut s = load(12, 0, &text);
    let at_load = script(&s.state).report.clone();
    assert_eq!(
        at_load.unresolved,
        vec![
            "event trigger 'Missing'".to_string(),
            "event trigger 'Missing'".to_string()
        ],
        "one line per event naming it"
    );
    assert!(run_to(&mut s.state, 2 * TPM).is_empty());
    assert_eq!(script(&s.state).report, at_load);
}

/// Three messages repeated until received, sent while the boat is deep, all reach her on
/// the first tick she can listen, in file order; none is left for a later tick.
#[test]
fn held_messages_are_all_received_on_the_first_tick_the_boat_can_listen() {
    let text = [
        time_trigger(1, "T", 0.0),
        message(1, "M1", &["T"], "First", true),
        message(2, "M2", &["T"], "Second", true),
        message(3, "M3", &["T"], "Third", true),
    ]
    .concat();
    let mut s = load(12, 0, &text);
    let p = s.state.player().unwrap();
    // Held at 60 m for ten seconds.
    for _ in 0..10 * TICKS_PER_SECOND {
        s.state.bodies[p.index()].position.y = -60.0;
        let next = s.state.tick.0 + 1;
        assert!(run_to(&mut s.state, next).is_empty());
    }
    assert_eq!(script(&s.state).events_run(), vec!["M1", "M2", "M3"]);
    assert!(script(&s.state).messages.is_empty(), "deep: held");

    s.state.bodies[p.index()].position.y = 0.0;
    let up = s.state.tick;
    let got = run_to(&mut s.state, up.0 + 1);
    assert_eq!(
        texts(&got),
        vec![("First", up), ("Second", up), ("Third", up)]
    );
    assert!(run_to(&mut s.state, up.0 + 40).is_empty(), "none left");
    assert_eq!(script(&s.state).messages.len(), 3);
}
