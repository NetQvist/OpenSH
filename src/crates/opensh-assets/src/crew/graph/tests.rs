use super::*;
use crate::crew::Station;

fn rec(tag: [u8; 4], ints: &[i32], strs: &[&str]) -> Vec<u8> {
    let mut v = tag.to_vec();
    for i in ints {
        v.extend_from_slice(&i.to_le_bytes());
    }
    for s in strs {
        v.extend_from_slice(s.as_bytes());
        v.push(0);
    }
    v
}

/// A small graph: idle loop, an order with an interrupting clip, a state change, a
/// hit reaction and a talking wait.
fn body() -> Vec<u8> {
    let mut b = b"\x00\x00\x00\x0fA;Bhelm_x\x00\x01\x02".to_vec();
    b.extend(rec(STATE_TAG, &[0], &["Start"]));
    b.extend(rec(BRANCH_TAG, &[0, 1, 1000], &["true"]));
    b.extend(rec(STATE_TAG, &[1], &["Stalker_Idle"]));
    b.extend(rec(BRANCH_TAG, &[1, 2, 2], &["Order", "Crash_dive"]));
    b.extend(rec(ACTION_TAG, &[1, 0], &["PlayAnimIntr", "X_s1p4"]));
    b.extend(rec(ACTION_TAG, &[1, 0], &["PlayAnim", "X_turn_l"]));
    b.extend(rec(BRANCH_TAG, &[1, 3, 2], &["UboatState", "Prey"]));
    b.extend(rec(
        ACTION_TAG,
        &[1, 1],
        &["FacialChangeSet", "ExpressionAngry"],
    ));
    b.extend(rec(ACTION_TAG, &[1, 1], &["PlayAnimIntr", "X_s1p4"]));
    b.extend(rec(BRANCH_TAG, &[1, 4, 2], &["HasExtMsg"]));
    b.extend(rec(ACTION_TAG, &[1, 2], &["PlayAnimIntr", "X_turn_d"]));
    b.extend(rec(BRANCH_TAG, &[1, 1, 1000], &["true"]));
    b.extend(rec(ACTION_TAG, &[1, 3], &["PlayAnim", "X_idle1"]));
    b.extend(rec(STATE_TAG, &[2], &["Stalker_Idle_Finish"]));
    b.extend(rec(BRANCH_TAG, &[2, 1, 1000], &["true"]));
    b.extend(rec(STATE_TAG, &[3], &["Prey_Idle"]));
    b.extend(rec(BRANCH_TAG, &[3, 3, 2], &["OnHitGreaterThan", "15"]));
    b.extend(rec(ACTION_TAG, &[3, 0], &["PlayAnimIntr", "X_shake"]));
    b.extend(rec(BRANCH_TAG, &[3, 1, 2], &["UboatState", "Stalker"]));
    b.extend(rec(ACTION_TAG, &[3, 1], &["PlayAnimIntr", "X_p4s1"]));
    b.extend(rec(BRANCH_TAG, &[3, 3, 1000], &["true"]));
    b.extend(rec(ACTION_TAG, &[3, 2], &["PlayAnim", "X_idle_p"]));
    b.extend(rec(STATE_TAG, &[4], &["Stalker_Idle_Warning_Finish"]));
    b.extend(rec(BRANCH_TAG, &[4, 4, 1000], &["IsTalking"]));
    b.extend(rec(BRANCH_TAG, &[4, 1, 1000], &["true"]));
    b.extend(rec(ACTION_TAG, &[4, 1], &["PlayAnim", "X_turn_r"]));
    b
}

#[test]
fn decodes_states_branches_actions() {
    let g = StateGraph::decode(&body()).expect("graph");
    assert_eq!(g.name, "helm_x");
    assert_eq!(g.states.len(), 5);
    assert_eq!(g.states[1].name, "Stalker_Idle");
    let b = &g.states[1].branches[0];
    assert_eq!((b.to, b.kind), (2, KIND_EVENT));
    assert_eq!(b.condition, ["Order", "Crash_dive"]);
    assert_eq!(
        b.clips().collect::<Vec<_>>(),
        [("X_s1p4", true), ("X_turn_l", false)]
    );
    assert_eq!(g.idle_clips(), ["X_idle1"]);
    assert_eq!(g.clips().len(), 8);
    assert!(StateGraph::decode(b"nothing here").is_none());
}

#[test]
fn runner_follows_events_and_idle_loops() {
    let g = StateGraph::decode(&body()).unwrap();
    let st = Station::HelmAft;
    let mut r = GraphRunner::new(1);
    let calm = CrewCues::default();
    // Start → idle loop (polled when idle).
    let o = r.update(&g, &calm, st, true);
    assert_eq!(o.clips, ["X_idle1"]);
    assert!(!o.interrupt);
    // While the idle clip plays nothing new.
    assert_eq!(r.update(&g, &calm, st, false), GraphOutput::default());
    // An order interrupts and queues the turn; the finish state returns to the loop.
    let order = CrewCues {
        orders: vec![CrewOrder {
            name: "Crash_dive".into(),
            group: "AnyManeuver",
            value: None,
        }],
        ..CrewCues::default()
    };
    let o = r.update(&g, &order, st, false);
    assert!(o.interrupt);
    assert_eq!(o.clips, ["X_s1p4", "X_turn_l"]);
    assert_eq!(g.states[r.state].name, "Stalker_Idle_Finish");
    assert_eq!(r.update(&g, &calm, st, true).clips, ["X_idle1"]);
    // The boat comes under attack: once, with the angry face.
    let prey = CrewCues {
        state: BoatState::Prey,
        ..CrewCues::default()
    };
    let o = r.update(&g, &prey, st, false);
    assert_eq!(
        (o.interrupt, o.clips.as_slice()),
        (true, &["X_s1p4".to_string()][..])
    );
    assert_eq!(r.expression, "ExpressionAngry");
    assert_eq!(r.update(&g, &prey, st, true).clips, ["X_idle_p"]);
    // A close charge shakes him; a weak one does not.
    let weak = CrewCues {
        state: BoatState::Prey,
        shock: Some(10.0),
        ..CrewCues::default()
    };
    assert!(r.update(&g, &weak, st, false).clips.is_empty());
    let hit = CrewCues {
        shock: Some(40.0),
        ..weak.clone()
    };
    assert_eq!(r.update(&g, &hit, st, false).clips, ["X_shake"]);
    // Back to normal duty.
    let o = r.update(&g, &calm, st, false);
    assert_eq!(o.clips, ["X_p4s1"]);
    assert_eq!(g.states[r.state].name, "Stalker_Idle");
}

#[test]
fn talking_holds_a_waiting_state() {
    let g = StateGraph::decode(&body()).unwrap();
    let st = Station::Weapons;
    let mut r = GraphRunner::new(7);
    r.update(&g, &CrewCues::default(), st, true);
    let speaking = |started| CrewCues {
        speaking: vec![Speaking {
            station: st,
            phrase: "WeO_K_Yes_Sir".into(),
            time: 0.0,
            duration: 1.0,
            started,
            mouth: crate::crew::lips::MouthPose::REST,
        }],
        ..CrewCues::default()
    };
    // The line starts: he turns to the captain, then waits while he talks.
    assert_eq!(r.update(&g, &speaking(true), st, false).clips, ["X_turn_d"]);
    assert!(r.update(&g, &speaking(false), st, true).clips.is_empty());
    assert_eq!(g.states[r.state].name, "Stalker_Idle_Warning_Finish");
    // Done talking: he turns back.
    assert_eq!(
        r.update(&g, &CrewCues::default(), st, true).clips,
        ["X_turn_r"]
    );
}

/// Idle (0) → camera (1, `Camera on`: never taken) → back; a cheer on a hit; Prey (2) with a talk state (3)
/// left by `TrueDebug`.
fn reaction_graph() -> StateGraph {
    let mut b = b"\x00\x00\x00\x0fA;Bpump_x\x00".to_vec();
    b.extend(rec(STATE_TAG, &[0], &["Stalker_Idle"]));
    b.extend(rec(BRANCH_TAG, &[0, 1, 2], &["Camera", "on"]));
    b.extend(rec(ACTION_TAG, &[0, 0], &["PlayAnimIntr", "X_look"]));
    b.extend(rec(
        BRANCH_TAG,
        &[0, 0, 2],
        &["UboatState", "Hunter_Success"],
    ));
    b.extend(rec(
        ACTION_TAG,
        &[0, 1],
        &["FacialChangeSet", "ExpressionHappy"],
    ));
    b.extend(rec(ACTION_TAG, &[0, 1], &["PlayAnimIntr", "X_happy"]));
    b.extend(rec(
        BRANCH_TAG,
        &[0, 0, 2],
        &["UboatState", "Hunter_Failed"],
    ));
    b.extend(rec(ACTION_TAG, &[0, 2], &["PlayAnimIntr", "X_sad"]));
    b.extend(rec(BRANCH_TAG, &[0, 2, 2], &["UboatState", "Prey"]));
    b.extend(rec(ACTION_TAG, &[0, 3], &["PlayAnimIntr", "X_alarm"]));
    b.extend(rec(BRANCH_TAG, &[0, 0, 1000], &["true"]));
    b.extend(rec(ACTION_TAG, &[0, 4], &["PlayAnim", "X_idle"]));
    b.extend(rec(STATE_TAG, &[1], &["Stalker_WaitOrder"]));
    b.extend(rec(BRANCH_TAG, &[1, 0, 2], &["Camera", "off"]));
    b.extend(rec(ACTION_TAG, &[1, 0], &["PlayAnimIntr", "X_back"]));
    b.extend(rec(STATE_TAG, &[2], &["Prey_Idle"]));
    b.extend(rec(BRANCH_TAG, &[2, 3, 1000], &["true"]));
    b.extend(rec(ACTION_TAG, &[2, 0], &["PlayAnim", "X_talk"]));
    b.extend(rec(STATE_TAG, &[3], &["Prey_TalkToMega"]));
    b.extend(rec(BRANCH_TAG, &[3, 2, 1000], &["TrueDebug"]));
    b.extend(rec(ACTION_TAG, &[3, 0], &["PlayAnim", "X_done"]));
    StateGraph::decode(&b).expect("graph")
}

#[test]
fn no_camera_reaction_outcomes_and_surface_shake() {
    let g = reaction_graph();
    let st = Station::Pump;
    let calm = CrewCues::default();
    let mut r = GraphRunner::new(5);
    assert_eq!(r.update(&g, &calm, st, true).clips, ["X_idle"]);
    // `Camera on` never holds: the player's eye is no cue (the camera never feeds
    // the world), so he stays idle however long the eye rests on him.
    for _ in 0..5 {
        assert!(r.update(&g, &calm, st, false).clips.is_empty());
        assert_eq!(g.states[r.state].name, "Stalker_Idle");
    }
    // A hit cheers, a miss saddens: one update each.
    let hit = CrewCues {
        outcome: Some(AttackOutcome::Success),
        ..CrewCues::default()
    };
    assert_eq!(r.update(&g, &hit, st, false).clips, ["X_happy"]);
    assert_eq!(r.expression, "ExpressionHappy");
    let miss = CrewCues {
        outcome: Some(AttackOutcome::Failed),
        ..CrewCues::default()
    };
    assert_eq!(r.update(&g, &miss, st, false).clips, ["X_sad"]);
    // Shaken surfaced: a graph without its own states takes it as Prey.
    let surface = CrewCues {
        state: BoatState::ReadyForShakeSurface,
        ..CrewCues::default()
    };
    assert_eq!(r.update(&g, &surface, st, false).clips, ["X_alarm"]);
    assert_eq!(g.states[r.state].name, "Prey_Idle");
    // `TrueDebug` leaves the talk state.
    assert_eq!(r.update(&g, &surface, st, true).clips, ["X_talk"]);
    assert_eq!(r.update(&g, &surface, st, true).clips, ["X_done"]);
    assert_eq!(g.states[r.state].name, "Prey_Idle");
    // Moods by compartment.
    let moody = CrewCues {
        moods: vec![CompartmentMood {
            compartment: 2,
            fatigue: 0.9,
            morale: 0.2,
        }],
        ..CrewCues::default()
    };
    assert_eq!(moody.mood(2).map(|m| m.fatigue), Some(0.9));
    assert!(moody.mood(1).is_none());
}

#[test]
fn random_branches_are_reproducible() {
    let mut a = GraphRunner::new(3);
    let mut b = GraphRunner::new(3);
    let xs: Vec<f64> = (0..8).map(|_| a.random()).collect();
    let ys: Vec<f64> = (0..8).map(|_| b.random()).collect();
    assert_eq!(xs, ys);
    assert!(xs.iter().all(|x| (0.0..1.0).contains(x)));
}
