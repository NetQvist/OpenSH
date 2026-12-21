//! The debriefing and the mission's log lines on the stock data (`#[ignore]`,
//! `OPENSH_DATA`; relative roots are resolved against `src/`): the battleship mission played
//! headless to a win (scripted torpedo hits on the objective's battleship) fills the
//! debriefing page; the harbour mission's congratulation reaches the message log.
//! Run: `python tools/test.py area debrief`.

use std::path::PathBuf;

use opensh::menu::{FrontEnd, debrief_model, realism_model};
use opensh::session::{Session, load_scenario, open_vfs};
use opensh_formats::menu::ItemId;
use opensh_gamesound::events::EventLog;
use opensh_gamesound::messages::Messages;
use opensh_sim::mission::debrief::Debriefing;
use opensh_sim::mission::mis::ObjectiveKind;
use opensh_sim::mission::script::EndReason;
use opensh_sim::state::ShipCategory;
use opensh_sim::{SimEvent, SimEventKind, Snapshot, UnitId, UnitKind};
use opensh_testkit::stock_root;
use opensh_ui::screens::debrief::{ObjectiveState, ids};

/// A session of a stock mission with the data's message text.
fn session(root: &PathBuf, path: &str) -> Option<(Session, opensh_vfs::Vfs)> {
    let vfs = open_vfs(std::slice::from_ref(root)).unwrap();
    if !vfs.exists(path) {
        eprintln!("no {path}; skipped");
        return None;
    }
    let mut s = Session::new(load_scenario(&vfs, Some(path), "slice", 3).unwrap()).unwrap();
    s.log = EventLog::new(Messages::load(&vfs, "en"), Default::default());
    s.log.observe(&Snapshot::capture(&s.state));
    Some((s, vfs))
}

/// Ticks the session with an explosive hit of the player's torpedo on `target` every 20 s
/// until it sinks or `limit` seconds pass; the log takes every tick's events. Returns the
/// mission events.
fn torpedo_until_sunk(s: &mut Session, target: UnitId, limit: f64) -> Vec<SimEvent> {
    let player = s.state.player().unwrap();
    let end = s.state.tick.seconds() + limit;
    let mut out = Vec::new();
    let mut events: Vec<SimEvent> = Vec::new();
    let mut extra = 20;
    while s.state.tick.seconds() < end && extra > 0 {
        if !s.state.units[target.index()].alive {
            extra -= 1;
        }
        events.clear();
        if s.state.units[target.index()].alive && s.state.tick.0.is_multiple_of(20 * 20) {
            let position =
                s.state.bodies[target.index()].position + glam::DVec3::new(0.0, -4.0, 0.0);
            let tick = s.state.tick;
            for kind in [
                SimEventKind::TorpedoFired {
                    shooter: player,
                    torpedo: player,
                    tube: 0,
                    aimed: None,
                },
                SimEventKind::TorpedoHit {
                    torpedo: player,
                    target,
                    position,
                },
                SimEventKind::Explosion {
                    position,
                    strength: 2000.0,
                },
            ] {
                events.push(SimEvent { tick, kind });
            }
        }
        opensh_sim::step(&mut s.state, &[], &mut events);
        let snap = Snapshot::capture(&s.state);
        s.log.observe(&snap);
        s.log.extend(&events, Some(&snap));
        out.extend(
            events
                .iter()
                .filter(|e| {
                    matches!(
                        e.kind,
                        SimEventKind::ObjectiveChanged { .. }
                            | SimEventKind::MissionStatusChanged { .. }
                            | SimEventKind::MissionMessage { .. }
                    )
                })
                .cloned(),
        );
    }
    out
}

fn log_lines(s: &Session) -> Vec<String> {
    s.log.recent(usize::MAX).map(|(_, l)| l.clone()).collect()
}

/// The battleship mission won: the debriefing model and the page on the stock layout.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_debrief_battleship_win() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let path = "data/SingleMissions/English/Barham/Barham.mis";
    let Some((mut s, _vfs)) = session(&root, path) else {
        return;
    };
    let script = s.state.mission.as_deref().expect("a mission script");
    let ObjectiveKind::DestroyClass { class, .. } = script.objectives[0].kind.clone() else {
        panic!("the battleship objective")
    };
    let objective = script.objectives[0].name.clone();
    let target = s
        .state
        .ids()
        .find(|id| s.state.class_of(*id).name.eq_ignore_ascii_case(&class))
        .expect("the objective's battleship is in the mission");
    let events = torpedo_until_sunk(&mut s, target, 3600.0);
    assert!(!s.state.units[target.index()].alive, "the battleship sank");
    println!("mission events: {events:?}");

    // The player leaves the accomplished mission.
    let mut d = Debriefing::of(&s.state, None).unwrap();
    d.end = d.end.or(Some(EndReason::Quit));
    print!("{}", d.to_text());
    let m = debrief_model(&d);
    assert!(m.accomplished);
    assert!(m.ended);
    assert_eq!(m.title, d.title);
    assert_eq!(
        m.objectives[0],
        (objective.clone(), true, ObjectiveState::Complete)
    );
    assert!(m.numbers[0] > 10_000, "Allied tons sunk: {:?}", m.numbers);
    assert!(m.numbers[3] >= 1, "Allied units lost: {:?}", m.numbers);
    assert_eq!(m.crew[0], m.crew[1], "no losses aboard");
    assert!(m.crew[0].0 > 0, "a crew: {:?}", m.crew);
    let (primary, _) = m.objective_lines(["Incomplete", "Complete", "Failed"]);
    assert_eq!(primary, format!("{objective} - Complete"));

    // The log: the objective and the mission accomplished, from the data's strings.
    let lines = log_lines(&s);
    println!("log:\n{}", lines.join("\n"));
    assert!(
        lines.contains(&format!("{objective} - Complete")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l == "Primary Objectives Completed"),
        "{lines:?}"
    );

    // The page on the stock layout.
    let stock = open_vfs(std::slice::from_ref(&root)).unwrap();
    let realism = realism_model(&stock);
    let settings = opensh::config::defaults(&realism);
    let profile = opensh::profile::SetRules::detect(&stock).profile;
    let mut front = FrontEnd::open(&[root], settings, realism, false, profile).unwrap();
    front.debrief(m.clone());
    let _ = front.draw(1600, 900);
    assert_eq!(front.stack.current(), "debriefing");
    let st = front.stack.state().unwrap();
    assert_eq!(
        st.text(ItemId(ids::PRIMARY)),
        Some(format!("{objective} - Complete").as_str())
    );
    // No headline of its own for an accomplished mission ("Mission completed" labels a
    // campaign page's button; twoteam/behaviour_spec_two_team.md 4.4 (A), round 9); the
    // mission's title under the layout's "MISSION RESULTS".
    assert_eq!(st.text(ItemId(ids::HEADLINE)), None);
    assert_eq!(st.text(ItemId(ids::TITLE)), Some(m.title.as_str()));
    let values = st.text(ItemId(ids::VALUES)).unwrap_or_default();
    assert!(
        values.starts_with(&format!("{}|0|0|", m.numbers[0])),
        "{values}"
    );
}

/// The harbour mission: its tonnage trigger (warships sunk) runs the event that sends a
/// message; the radio man's lines reach the log. The mission file holds only the player's
/// boat (the harbour's ships come from elsewhere), so the sinking is credited to the
/// player's record directly: one warship of 30000 t.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_debrief_mission_message_in_log() {
    use opensh_sim::mission::script::KillRecord;
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let path = "data/SingleMissions/English/Scapa Flow/Scapa Flow.mis";
    let Some((mut s, _vfs)) = session(&root, path) else {
        return;
    };
    let player = s.state.player().expect("the player's boat");
    let tick = s.state.tick;
    s.state
        .mission
        .as_deref_mut()
        .expect("a mission script")
        .kills
        .push(KillRecord {
            unit: player,
            name: "Capital ship".into(),
            class: "Battleship".into(),
            kind: UnitKind::Ship,
            category: ShipCategory::Warship,
            side: opensh_sim::Side::Allies,
            tonnage: 30_000.0,
            tick,
            by_player: true,
        });
    let mut message = None;
    let mut events = Vec::new();
    for _ in 0..20 * 60 {
        events.clear();
        opensh_sim::step(&mut s.state, &[], &mut events);
        let snap = Snapshot::capture(&s.state);
        s.log.observe(&snap);
        s.log.extend(&events, Some(&snap));
        if let Some(e) = events
            .iter()
            .find(|e| matches!(e.kind, SimEventKind::MissionMessage { .. }))
        {
            message = Some(e.clone());
            break;
        }
    }
    let Some(SimEvent {
        kind: SimEventKind::MissionMessage { text, .. },
        ..
    }) = message
    else {
        let script = s.state.mission.as_deref().unwrap();
        panic!(
            "no mission message: triggers {:?}, events {:?}",
            script.fired_triggers(),
            script.events_run(),
        );
    };
    // The message drops time compression to the data's radio-report level.
    assert!(events.iter().any(|e| matches!(
        e.kind,
        SimEventKind::Attention {
            reason: opensh_sim::AttentionReason::MissionMessage { .. },
            ..
        }
    )));
    let lines = log_lines(&s);
    println!("message `{text}`; log:\n{}", lines.join("\n"));
    let i = lines
        .iter()
        .position(|l| l == "RA: Radio Message Received")
        .expect("the radio man's line");
    assert_eq!(lines[i + 1], format!("RA: {}", text.trim()));
}
