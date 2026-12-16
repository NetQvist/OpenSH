use super::*;
use crate::anim::{Key, NodeTrack};
use crate::crew::graph::{GraphAction, GraphBranch, GraphState, KIND_POLL};
use crate::model::ModelNode;

fn clip(name: &str, length: f32) -> Arc<Clip> {
    let mut track = NodeTrack::new("Head");
    track.positions = vec![
        Key {
            time: 0.0,
            value: glam::Vec3::ZERO,
        },
        Key {
            time: length,
            value: glam::Vec3::Y,
        },
    ];
    Arc::new(Clip {
        name: name.into(),
        source: String::new(),
        tracks: vec![track],
        morphs: Vec::new(),
        unresolved: Vec::new(),
    })
}

/// A run from 0 without a wave, `t` seconds in.
fn run(t: f64) -> DeckRun {
    DeckRun {
        epoch: 0,
        since: t,
        wave: None,
    }
}

/// The deck figures' graph shape: idle loops `idle` (2 s), now and then `wave` (1 s);
/// `Order Ahead_slow` goes to waving (state 2, `wave` looped) until `Order Dive`.
fn figure() -> DeckFigure {
    let play = |c: &str| GraphAction {
        command: "PlayAnim".into(),
        args: vec![c.into()],
    };
    let graph = StateGraph {
        name: "CoD_T".into(),
        states: vec![
            GraphState {
                id: 0,
                name: "Start".into(),
                branches: vec![GraphBranch {
                    to: 1,
                    kind: KIND_POLL,
                    condition: vec!["true".into()],
                    actions: vec![],
                }],
            },
            GraphState {
                id: 1,
                name: "Idle".into(),
                branches: vec![
                    GraphBranch {
                        to: 2,
                        kind: crate::crew::graph::KIND_EVENT,
                        condition: vec!["Order".into(), "Ahead_slow".into()],
                        actions: vec![],
                    },
                    GraphBranch {
                        to: 1,
                        kind: KIND_POLL,
                        condition: vec!["random".into(), "0.3".into()],
                        actions: vec![play("wave")],
                    },
                    GraphBranch {
                        to: 1,
                        kind: KIND_POLL,
                        condition: vec!["true".into()],
                        actions: vec![play("idle")],
                    },
                ],
            },
            GraphState {
                id: 2,
                name: "Winken".into(),
                branches: vec![
                    GraphBranch {
                        to: 3,
                        kind: crate::crew::graph::KIND_EVENT,
                        condition: vec!["Order".into(), "Dive".into()],
                        actions: vec![],
                    },
                    GraphBranch {
                        to: 2,
                        kind: KIND_POLL,
                        condition: vec!["true".into()],
                        actions: vec![play("wave")],
                    },
                ],
            },
            GraphState {
                id: 3,
                name: "Winken_Finish".into(),
                branches: vec![GraphBranch {
                    to: 1,
                    kind: KIND_POLL,
                    condition: vec!["true".into()],
                    actions: vec![],
                }],
            },
        ],
    };
    let model = Model {
        nodes: vec![
            ModelNode {
                name: "COD_T".into(),
                parent: None,
                local: Mat4::IDENTITY,
            },
            ModelNode {
                name: "<Head>".into(),
                parent: Some(0),
                local: Mat4::IDENTITY,
            },
        ],
        ..Model::default()
    };
    let clips = [clip("idle", 2.0), clip("wave", 1.0)]
        .into_iter()
        .map(|c| DeckClip {
            binding: ClipBinding::new(&model, c.clone(), 0, None),
            clip: c,
            body: None,
        })
        .collect();
    DeckFigure {
        node: 0,
        wave_cue: crate::fittings::GraphTriggers::of(&graph)
            .raise
            .first()
            .map(|(_, a)| a.clone()),
        graph: Arc::new(graph),
        clips,
        seed: 7,
    }
}

#[test]
fn a_figure_is_the_same_drawn_always_or_only_now() {
    let f = figure();
    let mut always = f.player(0);
    let mut t = 0.0;
    while t < 60.0 {
        f.advance(&mut always, run(t));
        t += 0.05;
    }
    f.advance(&mut always, run(60.0));
    let mut now = f.player(0);
    f.advance(&mut now, run(60.0));
    assert_eq!(f.pose(&always, 60.0), f.pose(&now, 60.0));
    assert!(f.pose(&now, 60.0).clip.is_some());
    // Both clips come up over a minute; going back replays from the start.
    let mut seen = std::collections::HashSet::new();
    let mut p = f.player(0);
    for i in 0..600 {
        f.advance(&mut p, run(f64::from(i) * 0.1));
        seen.insert(f.pose(&p, f64::from(i) * 0.1).clip);
    }
    assert!(
        seen.contains(&Some(0)) && seen.contains(&Some(1)),
        "{seen:?}"
    );
    f.advance(&mut p, run(1.0));
    let mut fresh = f.player(0);
    f.advance(&mut fresh, run(1.0));
    assert_eq!(f.pose(&p, 1.0), f.pose(&fresh, 1.0));
}

#[test]
fn the_head_follows_the_clip() {
    let f = figure();
    let mut p = f.player(0);
    f.advance(&mut p, run(0.5));
    let pose = f.pose(&p, 0.5);
    let (node, local) = pose.locals[0];
    assert_eq!(node, 1);
    // Idle (2 s) a quarter through, or the wave (1 s) half through.
    let y = local.w_axis.y;
    assert!((y - 0.25).abs() < 1e-5 || (y - 0.5).abs() < 1e-5, "{y}");
}

#[test]
fn the_wave_order_starts_a_wave_the_same_drawn_always_or_only_now() {
    let f = figure();
    assert_eq!(f.wave_cue.as_deref(), Some("Ahead_slow"));
    let waving = |t: f64| DeckRun {
        epoch: 3,
        since: t,
        wave: (t >= 10.0).then_some(10.0),
    };
    let mut always = f.player(3);
    let mut t = 0.0;
    while t < 30.0 {
        f.advance(&mut always, waving(t));
        t += 0.1;
    }
    f.advance(&mut always, waving(30.0));
    let mut now = f.player(0);
    f.advance(&mut now, waving(30.0));
    assert_eq!(f.pose(&always, 30.0), f.pose(&now, 30.0));
    // Once the current clip is over (at most 2 s after the order) only the wave plays.
    let mut p = f.player(3);
    for i in 130..300 {
        let t = f64::from(i) * 0.1;
        f.advance(&mut p, waving(t));
        assert_eq!(f.pose(&p, t).clip, Some(1), "{t}");
    }
    // Without the order it idles now and then.
    let mut q = f.player(3);
    let mut seen = std::collections::HashSet::new();
    for i in 0..600 {
        let t = f64::from(i) * 0.1;
        f.advance(
            &mut q,
            DeckRun {
                wave: None,
                ..waving(t)
            },
        );
        seen.insert(f.pose(&q, t).clip);
    }
    assert!(seen.contains(&Some(0)), "{seen:?}");
}
