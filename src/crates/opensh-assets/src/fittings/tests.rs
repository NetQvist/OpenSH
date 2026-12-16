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
    assert!(rig.at_rest(false, 1e9) && rig.locals(false, 1e9).is_empty());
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
