//! Small synthetic crew figures for tests (here, and with the `test-util` feature in the
//! crates that place crew): a two-node figure whose `Arm` node (one small triangle) moves
//! with its clips.

use super::graph::{self, GraphBranch};
use super::*;

/// A clip moving node `Arm` from 0 to `X` over `duration` seconds.
pub fn baked(name: &str, duration: f32) -> Arc<BakedClip> {
    let mut t = crate::anim::NodeTrack::new("Arm");
    t.positions = vec![
        crate::anim::Key {
            time: 0.0,
            value: Vec3::ZERO,
        },
        crate::anim::Key {
            time: duration,
            value: Vec3::X,
        },
    ];
    let clip = Arc::new(Clip {
        name: name.into(),
        source: "s".into(),
        tracks: vec![t],
        morphs: vec![],
        unresolved: vec![],
    });
    let n = 5;
    Arc::new(BakedClip {
        clip,
        times: (0..n)
            .map(|i| f64::from(duration) * i as f64 / (n - 1) as f64)
            .collect(),
        bodies: vec![],
        quant: (Vec3::ZERO, Vec3::ZERO),
        rest: None,
    })
}

pub fn branch(kind: i32, condition: &[&str], actions: &[(&str, &str)]) -> GraphBranch {
    GraphBranch {
        to: 0,
        kind,
        condition: condition.iter().map(|s| s.to_string()).collect(),
        actions: actions
            .iter()
            .map(|(c, a)| graph::GraphAction {
                command: c.to_string(),
                args: vec![a.to_string()],
            })
            .collect(),
    }
}

/// A figure with an `idle` loop and a `dive` clip that the order `CrashDive`
/// interrupts with.
pub fn figure(driver: Option<Driver>, fire: bool) -> CrewFigure {
    let mut model = Model {
        nodes: vec![
            crate::ModelNode {
                name: "root".into(),
                parent: None,
                local: Mat4::IDENTITY,
            },
            crate::ModelNode {
                name: "<Arm>".into(),
                parent: Some(0),
                local: Mat4::IDENTITY,
            },
        ],
        materials: vec![crate::MaterialAsset::fallback()],
        ..Model::default()
    };
    model.parts.push(crate::Part {
        name: "arm".into(),
        node: 1,
        transform: Mat4::IDENTITY,
        mesh: Arc::new(crate::MeshAsset {
            positions: vec![Vec3::ZERO, Vec3::X * 0.1, Vec3::Y * 0.1],
            normals: vec![Vec3::Z; 3],
            uv0: vec![glam::Vec2::ZERO; 3],
            indices: vec![0, 1, 2],
            submeshes: vec![crate::Submesh {
                material: 0,
                first_index: 0,
                index_count: 3,
            }],
            ..crate::MeshAsset::default()
        }),
    });
    let figure = Arc::new(FigureModel {
        model,
        normal_maps: Vec::new(),
        body: None,
        head: None,
        face: None,
        eyes: Vec::new(),
        base: Mat4::IDENTITY,
    });
    let clips: Vec<(Arc<BakedClip>, ClipBinding)> = [baked("idle", 1.0), baked("dive", 0.5)]
        .into_iter()
        .map(|c| {
            let b = ClipBinding::new(&figure.model, c.clip.clone(), 0, None)
                .expect("the sample figure has the clip's node");
            (c, b)
        })
        .collect();
    let graph = StateGraph {
        name: "g".into(),
        states: vec![graph::GraphState {
            id: 0,
            name: "Stalker_Idle".into(),
            branches: vec![
                branch(
                    graph::KIND_EVENT,
                    &["Order", "CrashDive"],
                    &[("PlayAnimIntr", "dive")],
                ),
                branch(graph::KIND_POLL, &["true"], &[("PlayAnim", "idle")]),
            ],
        }],
    };
    let pose = Pose::new(&figure.model);
    CrewFigure {
        socket: 0,
        node: 0,
        station: Station::Chief,
        look: CrewLook::default_for(true, 0),
        figure,
        clips,
        driver,
        fire,
        phase: 0.0,
        graph: driver.is_none().then(|| Arc::new(graph)),
        runner: GraphRunner::new(1),
        idle: vec![],
        playing: None,
        clip_time: 0.0,
        queue: VecDeque::new(),
        clock: None,
        fade: None,
        yaw: 0.0,
        sweep_dir: 0.0,
        face_state: None,
        pose,
        current: None,
        between: None,
        said: Vec::new(),
        walk: Walk::Unset,
        before: None,
        last_walk: Walk::Unset,
        frac: 0.0,
        fade_w: 1.0,
        stride: Stride::default(),
    }
}
