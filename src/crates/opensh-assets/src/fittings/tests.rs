use super::*;
use crate::anim::Key;
use crate::crew::graph::{GraphAction, GraphBranch, GraphState};
use crate::model::ModelNode;

fn branch(to: i32, kind: i32, condition: &[&str], clip: Option<&str>) -> GraphBranch {
    GraphBranch {
        to,
        kind,
        condition: condition.iter().map(|s| s.to_string()).collect(),
        actions: clip
            .map(|c| GraphAction {
                command: "PlayAnim".into(),
                args: vec![c.into()],
            })
            .into_iter()
            .collect(),
    }
}

fn state(id: i32, name: &str, branches: Vec<GraphBranch>) -> GraphState {
    GraphState {
        id,
        name: name.into(),
        branches,
    }
}

/// The shape of the packs' aerial graph.
fn aerial_graph() -> StateGraph {
    StateGraph {
        name: "DF_ANT".into(),
        states: vec![
            state(0, "Start", vec![branch(1, 1000, &["true"], None)]),
            state(
                1,
                "Idle",
                vec![
                    branch(2, 2, &["Order", "Radio_operator"], None),
                    branch(1, 1000, &["true"], None),
                ],
            ),
            state(2, "Up", vec![branch(3, 1000, &["true"], Some("DFA_Up"))]),
            state(
                3,
                "Rotate",
                vec![
                    branch(4, 2, &["Order", "Dive"], None),
                    branch(3, 1000, &["random", "0.2"], Some("DFA_s1")),
                    branch(3, 1000, &["true"], Some("DFA_Rot")),
                ],
            ),
            state(
                4,
                "StopRotate_Dn",
                vec![branch(1, 1000, &["true"], Some("DFA_Dn"))],
            ),
        ],
    }
}

#[test]
fn graph_names_pick_the_fitting() {
    assert_eq!(FittingPart::of_graph("DF_ANT"), Some(FittingPart::Aerial));
    assert_eq!(FittingPart::of_graph("subflg"), Some(FittingPart::Flag));
    assert_eq!(
        FittingPart::of_graph("CREW_TYPE9D"),
        Some(FittingPart::DeckCrew)
    );
    assert_eq!(
        FittingPart::of_graph("UCS_COD"),
        Some(FittingPart::DeckCrew)
    );
    assert_eq!(FittingPart::of_graph("DD_Hatch"), Some(FittingPart::Hatch));
    assert_eq!(FittingPart::of_graph("POSWatch"), None);
    assert_eq!(FittingPart::of_graph("TRS_V"), Some(FittingPart::Pennants));
}

#[test]
fn clips_come_from_the_graph_shape() {
    let c = GraphClips::of(&aerial_graph());
    assert_eq!(c.up.as_deref(), Some("DFA_Up"));
    assert_eq!(c.hold.as_deref(), Some("DFA_Rot"));
    assert_eq!(c.down.as_deref(), Some("DFA_Dn"));
}

/// A root with one child that the clips move: up 1 m over 2 s, a quarter turn loop
/// over 4 s, down over 1 s.
fn rig() -> (Model, FittingRig) {
    let model = Model {
        nodes: vec![
            ModelNode {
                name: "DMY_Ant01".into(),
                parent: None,
                local: Mat4::from_translation(Vec3::new(0.0, 5.0, 0.0)),
            },
            ModelNode {
                name: "<ant_df>".into(),
                parent: Some(0),
                local: Mat4::IDENTITY,
            },
        ],
        ..Model::default()
    };
    let clip = |name: &str, positions: Vec<Key<Vec3>>, rotations: Vec<Key<Quat>>| {
        let mut track = NodeTrack::new("ant_df");
        track.positions = positions;
        track.rotations = rotations;
        Arc::new(Clip {
            name: name.into(),
            source: String::new(),
            tracks: vec![track],
            morphs: Vec::new(),
            unresolved: Vec::new(),
        })
    };
    let k = |time: f32, y: f32| Key {
        time,
        value: Vec3::new(0.0, y, 0.0),
    };
    let r = |time: f32, a: f32| Key {
        time,
        value: Quat::from_rotation_y(a),
    };
    let up = clip("up", vec![k(0.0, 0.0), k(2.0, 1.0)], vec![]);
    let hold = clip("hold", vec![], vec![r(0.0, 0.0), r(2.0, 1.0), r(4.0, 0.0)]);
    let down = clip("down", vec![k(0.0, 1.0), k(1.0, 0.0)], vec![]);
    let b = |c| ClipBinding::new(&model, c, 0, None);
    let rig = FittingRig {
        part: FittingPart::Aerial,
        node: 0,
        graph: "DF_ANT".into(),
        up: b(up),
        hold: b(hold),
        down: b(down),
        waves: Vec::new(),
    };
    (model, rig)
}

#[test]
fn rises_then_turns_raised_then_lowers_to_rest() {
    let (model, rig) = rig();
    let worlds = crate::surfaces::node_worlds(&model);
    let lift = |up: bool, t: f64| {
        rig.motions(&model, &worlds, up, t)
            .iter()
            .find(|(n, _)| *n == 1)
            .map_or(0.0, |(_, m)| m.w_axis.y)
    };
    // Stowed: the down clip's end, here the stored pose (as OAE's).
    assert!(rig.at_rest(false, 1e9) && lift(false, 1e9).abs() < 1e-5);
    assert!(rig.at_rest(false, f64::INFINITY) && lift(false, f64::INFINITY).abs() < 1e-5);
    assert!((lift(true, 1.0) - 0.5).abs() < 1e-5);
    assert!((lift(true, 2.0) - 1.0).abs() < 1e-5);
    // Turning, it stays raised.
    let turning = rig.locals(true, 3.0);
    assert!((turning[0].1.w_axis.y - 1.0).abs() < 1e-5);
    let (_, angle) = Quat::from_mat4(&turning[0].1).to_axis_angle();
    assert!((angle - 0.5).abs() < 1e-3, "{angle}");
    assert!((lift(false, 0.5) - 0.5).abs() < 1e-5);
    assert!(rig.at_rest(false, 1.0));
}

#[test]
fn without_a_down_clip_the_up_clip_runs_backwards() {
    let (_, mut rig) = rig();
    rig.down = None;
    assert!(!rig.at_rest(false, 0.5));
    let l = rig.locals(false, 0.5);
    assert!((l[0].1.w_axis.y - 0.75).abs() < 1e-5);
}

#[test]
fn stowed_holds_the_down_clips_last_key() {
    let (model, mut rig) = rig();
    let worlds = crate::surfaces::node_worlds(&model);
    // A 0-s down clip ending 2 m under the stored pose (as GWX's flag ends under it).
    let mut track = NodeTrack::new("ant_df");
    track.positions = vec![Key {
        time: 0.0,
        value: Vec3::new(0.0, -2.0, 0.0),
    }];
    let down = Arc::new(Clip {
        name: "down".into(),
        source: String::new(),
        tracks: vec![track],
        morphs: Vec::new(),
        unresolved: Vec::new(),
    });
    rig.down = ClipBinding::new(&model, down, 0, None);
    assert_eq!(rig.down_seconds(), 0.0);
    for t in [0.0, 5.0, f64::INFINITY] {
        assert!(rig.at_rest(false, t));
        let m = rig.motions(&model, &worlds, false, t);
        let y = m.iter().find(|(n, _)| *n == 1).map(|(_, m)| m.w_axis.y);
        assert!(y.is_some_and(|y| (y + 2.0).abs() < 1e-5), "{t}: {y:?}");
    }
    // Without a down clip the stowed pose is the stored one.
    rig.down = None;
    assert!(rig.at_rest(false, 1e9) && rig.locals(false, 1e9).is_empty());
}

/// OAE's crew on deck: the node stored 3 m down, the up clip keys it from there (-3) to 0,
/// the down clip from 0 back to -3 after a 4 s hold.
#[test]
fn the_down_clip_takes_the_up_clips_correction() {
    let model = Model {
        nodes: vec![ModelNode {
            name: "a_cod".into(),
            parent: None,
            local: Mat4::from_translation(Vec3::new(0.0, -3.0, 0.0)),
        }],
        ..Model::default()
    };
    let clip = |name: &str, keys: &[(f32, f32)]| {
        let mut track = NodeTrack::new("a_cod");
        track.rest_translation = Vec3::new(0.0, keys[0].1, 0.0);
        track.positions = keys
            .iter()
            .map(|&(time, y)| Key {
                time,
                value: Vec3::new(0.0, y, 0.0),
            })
            .collect();
        Arc::new(Clip {
            name: name.into(),
            source: String::new(),
            tracks: vec![track],
            morphs: Vec::new(),
            unresolved: Vec::new(),
        })
    };
    let up = ClipBinding::new(&model, clip("up", &[(0.0, -3.0), (0.001, 0.0)]), 0, None).unwrap();
    let mut down = ClipBinding::new(
        &model,
        clip("down", &[(0.0, 0.0), (4.0, 0.0), (4.001, -3.0)]),
        0,
        None,
    )
    .unwrap();
    // Alone, the down clip's start would sit at the stored pose and its end 3 m under it.
    assert!((down.adjust[0].w_axis.y + 3.0).abs() < 1e-5);
    share_correction(&up, &mut down);
    let rig = FittingRig {
        part: FittingPart::DeckCrew,
        node: 0,
        graph: "UCS_COD".into(),
        up: Some(up),
        hold: None,
        down: Some(down),
        waves: Vec::new(),
    };
    let y = |up: bool, t: f64| rig.locals(up, t).first().map_or(-3.0, |(_, m)| m.w_axis.y);
    assert!((y(true, 1.0) - 0.0).abs() < 1e-5, "raised");
    assert!(
        (y(false, 2.0) - 0.0).abs() < 1e-5,
        "held up before going below"
    );
    assert!(
        (y(false, 1e9) + 3.0).abs() < 1e-5,
        "stowed at the stored pose"
    );
}

/// A telegraph handle as the packs build it: a node with a handle below it, a graph whose
/// idle state plays a handle clip per telegraph order, and the clips: each turns the handle
/// from upright to its step over 1 s (flank +50°, standard +20°, back standard −30°).
fn telegraph_prop() -> PropRig {
    let model = Model {
        nodes: vec![
            ModelNode {
                name: "EOT_1".into(),
                parent: None,
                local: Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0)),
            },
            ModelNode {
                name: "<handle>".into(),
                parent: Some(0),
                local: Mat4::IDENTITY,
            },
        ],
        ..Model::default()
    };
    let turn = |name: &str, degrees: f32| {
        let mut track = NodeTrack::new("handle");
        track.rotations = vec![
            Key {
                time: 0.0,
                value: Quat::IDENTITY,
            },
            Key {
                time: 1.0,
                value: Quat::from_rotation_x(degrees.to_radians()),
            },
        ];
        Arc::new(Clip {
            name: name.into(),
            source: String::new(),
            tracks: vec![track],
            morphs: Vec::new(),
            unresolved: Vec::new(),
        })
    };
    let graph = StateGraph {
        name: "DD_EOT".into(),
        states: vec![
            state(0, "Start", vec![branch(1, 1000, &["true"], None)]),
            state(
                1,
                "Idle",
                vec![
                    branch(2, 2, &["Order", "Ahead_flank"], None),
                    branch(3, 2, &["Order", "Back_standard"], None),
                    branch(4, 2, &["Order", "Ahead_standard"], None),
                    branch(1, 1000, &["true"], None),
                ],
            ),
            state(
                2,
                "Ahead_Flank",
                vec![branch(0, 1000, &["true"], Some("EOT_5"))],
            ),
            state(
                3,
                "Back_Standard",
                vec![branch(0, 1000, &["true"], Some("EOT_B2"))],
            ),
            state(
                4,
                "Ahead_Standard",
                vec![branch(0, 1000, &["true"], Some("EOT_3"))],
            ),
        ],
    };
    let clips = [
        turn("EOT_5", 50.0),
        turn("EOT_B2", -30.0),
        turn("EOT_3", 20.0),
    ]
    .into_iter()
    .filter_map(|c| ClipBinding::new(&model, c, 0, None))
    .collect();
    PropRig {
        node: 0,
        graph: Arc::new(graph),
        clips,
        stored: vec![(1, Mat4::IDENTITY)],
    }
}

/// The handle's angle about X (degrees) in a prop's locals.
fn handle_angle(locals: &[(usize, Mat4)]) -> Option<f32> {
    let (_, m) = locals.iter().find(|(n, _)| *n == 1)?;
    let (axis, angle) = Quat::from_mat4(m).to_axis_angle();
    Some(angle.to_degrees() * axis.x.signum())
}

/// Ahead flank, all stop, back standard (astern two steps): the handle takes the flank
/// pose and holds it through the stop (the graph has no branch for it), then takes the
/// back-standard pose.
#[test]
fn the_telegraph_prop_poses_its_handle_by_the_orders() {
    let prop = telegraph_prop();
    assert_eq!(prop.nodes(), vec![1]);
    assert_eq!(
        prop.clip_names().collect::<Vec<_>>(),
        ["EOT_5", "EOT_B2", "EOT_3"]
    );
    let mut set = PropSet::new(std::slice::from_ref(&prop));
    let rigs = std::slice::from_ref(&prop);
    let order = |name: &str| CrewCues {
        orders: vec![crate::crew::graph::CrewOrder {
            name: name.into(),
            group: "AnyManeuver",
            value: None,
        }],
        ..CrewCues::default()
    };
    let quiet = CrewCues::default();
    set.record(rigs, 0.0, &quiet);
    assert!(set.locals(rigs, 0.0).is_empty(), "the stored pose");
    set.record(rigs, 1.0, &order("Ahead_flank"));
    let half = handle_angle(&set.locals(rigs, 1.5)).expect("posed");
    assert!((half - 25.0).abs() < 0.1, "{half}");
    set.record(rigs, 3.0, &order("All_stop"));
    let flank = handle_angle(&set.locals(rigs, 3.0)).expect("posed");
    assert!((flank - 50.0).abs() < 0.1, "{flank}");
    set.record(rigs, 4.0, &order("Back_standard"));
    set.record(rigs, 6.0, &quiet);
    let back = handle_angle(&set.locals(rigs, 6.0)).expect("posed");
    assert!((back + 30.0).abs() < 0.1, "{back}");
}

/// Ahead flank, then ahead standard 0.1 s later while the flank clip still plays: the
/// standard order is kept and taken when the flank clip ends, so the handle ends on
/// standard, not on flank; an order the graph does not name is not kept.
#[test]
fn an_order_during_a_handle_clip_is_taken_when_it_ends() {
    let prop = telegraph_prop();
    let rigs = std::slice::from_ref(&prop);
    let mut set = PropSet::new(rigs);
    let order = |name: &str| CrewCues {
        orders: vec![crate::crew::graph::CrewOrder {
            name: name.into(),
            group: "AnyManeuver",
            value: None,
        }],
        ..CrewCues::default()
    };
    set.record(rigs, 0.0, &CrewCues::default());
    set.record(rigs, 1.0, &order("Ahead_flank"));
    set.record(rigs, 1.1, &order("Ahead_standard"));
    set.record(rigs, 1.5, &CrewCues::default());
    let flank = handle_angle(&set.locals(rigs, 1.5)).expect("posed");
    assert!((flank - 25.0).abs() < 0.1, "still the flank clip: {flank}");
    set.record(rigs, 4.0, &CrewCues::default());
    let standard = handle_angle(&set.locals(rigs, 4.0)).expect("posed");
    assert!((standard - 20.0).abs() < 0.1, "{standard}");
    // All stop is named by no branch: the handle stays where it is.
    set.record(rigs, 4.05, &order("Ahead_flank"));
    set.record(rigs, 4.1, &order("All_stop"));
    set.record(rigs, 8.0, &CrewCues::default());
    let held = handle_angle(&set.locals(rigs, 8.0)).expect("posed");
    assert!((held - 50.0).abs() < 0.1, "{held}");
}

/// A handle track that starts from the node's pose begins its first play at the stored
/// pose (no clip moved the node before), not at the clip's own first key.
#[test]
fn a_prop_track_from_the_current_pose_starts_at_the_stored_pose() {
    let mut prop = telegraph_prop();
    let clip = prop
        .clips
        .iter_mut()
        .find(|b| b.clip.name == "EOT_5")
        .expect("flank clip");
    let mut c = (*clip.clip).clone();
    c.tracks[0].rotation_flags.from_current = true;
    c.tracks[0].rotations[0].value = Quat::from_rotation_x(10f32.to_radians());
    clip.clip = Arc::new(c);
    let rigs = std::slice::from_ref(&prop);
    let mut set = PropSet::new(rigs);
    let flank = CrewCues {
        orders: vec![crate::crew::graph::CrewOrder {
            name: "Ahead_flank".into(),
            group: "AnyManeuver",
            value: None,
        }],
        ..CrewCues::default()
    };
    set.record(rigs, 0.0, &CrewCues::default());
    set.record(rigs, 1.0, &flank);
    let start = handle_angle(&set.locals(rigs, 1.0)).expect("posed");
    assert!(start.abs() < 0.1, "{start}");
    let half = handle_angle(&set.locals(rigs, 1.5)).expect("posed");
    assert!((half - 25.0).abs() < 0.1, "{half}");
}
