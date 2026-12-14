//! The crew mustered on deck playing their own graphs (OAE's `COD_OF_…` and `COD_CR_…`
//! figures, `notes/formats/dat/unit-assembly.md`, "Fittings"; `documentation/rendering/
//! moving-parts.md`, "Fittings").
//!
//! Each figure of the deck-crew library is a node with a state graph (`CoD_OF_1`,
//! `CoD_CR_2`, …) whose idle state loops `cod_idle_01` and now and then plays a pause
//! (`cod_idle_0n`) and a wave (`cod_wi_0n`). The clips are crew clips: a vertex morph of the
//! body (`Body02`) and node tracks of the head and headgear sockets, resting at the clip's
//! first pose (bound without the rest correction, as the crew kit binds them).
//!
//! The graph runs on the crew's own runner ([`GraphRunner`]). Its cues are the
//! simulation's wave (`opensh_sim::fittings`, the graphs' own triggers: ahead slow or one
//! third start it, hits, depth orders, guns, silent running and faster telegraphs end it):
//! a run starts when the crew comes up or a wave ends (the graph back in its idle state)
//! and is fed the wave's order when the wave starts ([`DeckRun`]). The figure is a function
//! of the run: [`DeckFigure::advance`] replays the graph's choices from its start (each a
//! clip end, the wave's cue at its time; the runner's random draws are seeded per figure
//! and run) and keeps its place, so a figure drawn every frame and one drawn only now
//! show the same.

use std::sync::Arc;

use glam::Mat4;
use opensh_vfs::Vfs;

use crate::anim::{Clip, ClipBinding, binding_key};
use crate::crew::Station;
use crate::crew::graph::{CrewCues, CrewOrder, GraphRunner, StateGraph};
use crate::model::{AssetCache, Model};
use crate::morph::{MeshMorph, MorphPose};

/// The graph names of the deck-crew figures start with this (case-insensitive).
pub const DECK_FIGURE_GRAPH_PREFIX: &str = "cod_";

/// Graph decisions a replay takes at most in one [`DeckFigure::advance`] (*ours*: past
/// it the figure starts its loop again from the current time, as the crew kit does after a
/// long absence).
pub const MAX_REPLAY_STEPS: usize = 4096;

/// One clip a deck figure can play.
#[derive(Debug, Clone, PartialEq)]
pub struct DeckClip {
    /// The clip.
    pub clip: Arc<Clip>,
    /// Its node tracks bound below the figure (the head and headgear sockets).
    pub binding: Option<ClipBinding>,
    /// Its body morph: the morphing part (index into [`Model::morphs`]) and the decoded
    /// morph.
    pub body: Option<(usize, Arc<MeshMorph>)>,
}

/// A deck figure: its node, graph and clips.
#[derive(Debug, Clone, PartialEq)]
pub struct DeckFigure {
    /// The node carrying the graph (index into [`Model::nodes`]).
    pub node: usize,
    /// The graph.
    pub graph: Arc<StateGraph>,
    /// The clips its graph can play (those that load and move a part of the figure).
    pub clips: Vec<DeckClip>,
    /// Seed of the runner's random draws (*ours*: from the node, so figures differ).
    pub seed: u64,
    /// The order that starts the figure's wave (its idle state's first `Order` event
    /// branch: `Ahead_slow`), if the graph has one.
    pub wave_cue: Option<String>,
}

/// A deck figure's run (from the simulation's `DeckCrewClock`): the tick it started (the
/// crew coming up, or the last wave's end), the seconds since then and when in that time
/// the wave started.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeckRun {
    /// The tick the run started (seeds its random draws).
    pub epoch: u64,
    /// Seconds since then.
    pub since: f64,
    /// Seconds into the run the wave started, if the crew waves.
    pub wave: Option<f64>,
}

/// Where a figure's replay stands: the runner, the clip playing and when it began.
#[derive(Debug, Clone)]
pub struct DeckPlayer {
    runner: GraphRunner,
    /// Clips queued after the current one (indices into [`DeckFigure::clips`]).
    queue: std::collections::VecDeque<usize>,
    /// The clip playing and the figure time it began at.
    current: Option<(usize, f64)>,
    /// The figure time reached.
    time: f64,
    /// The run it replays ([`DeckRun::epoch`]).
    epoch: u64,
    /// The wave's cue was fed, at this time.
    waved: Option<f64>,
}

/// A figure's pose: local transforms of the nodes its clip moves and its body's morph
/// pose (on the clip's morph).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DeckPose {
    /// The clip playing (index into [`DeckFigure::clips`]).
    pub clip: Option<usize>,
    /// Node → local transform (relative to its parent).
    pub locals: Vec<(usize, Mat4)>,
    /// The body's pose on the clip's morph.
    pub body: Option<MorphPose>,
}

impl DeckFigure {
    /// A replay at the start of run `epoch`.
    pub fn player(&self, epoch: u64) -> DeckPlayer {
        DeckPlayer {
            runner: GraphRunner::new(self.seed ^ epoch.wrapping_mul(0x2545_F491_4F6C_DD1D)),
            queue: Default::default(),
            current: None,
            time: 0.0,
            epoch,
            waved: None,
        }
    }

    fn clip_index(&self, name: &str) -> Option<usize> {
        self.clips
            .iter()
            .position(|c| c.clip.name.eq_ignore_ascii_case(name))
    }

    /// Brings the replay to the run's time: each time the clips queued have played, the
    /// graph picks the next ones; at the wave's start it is given the wave's order. A new
    /// run, an earlier time or a wave it was not given in time replays from the start.
    pub fn advance(&self, p: &mut DeckPlayer, run: DeckRun) {
        let t = run.since;
        if !t.is_finite() {
            return;
        }
        let stale = p.epoch != run.epoch
            || t < p.time
            || p.waved.is_some_and(|w| Some(w) != run.wave)
            || (p.waved.is_none() && run.wave.is_some_and(|w| w < p.time));
        if stale {
            *p = self.player(run.epoch);
        }
        if let Some(w) = run.wave.filter(|&w| p.waved.is_none() && w <= t) {
            self.play_to(p, w);
            self.cue(p, w);
            p.waved = Some(w);
        }
        self.play_to(p, t);
    }

    /// Gives the replay, at its time `t`, the order that starts the wave.
    fn cue(&self, p: &mut DeckPlayer, t: f64) {
        let Some(order) = &self.wave_cue else { return };
        let cues = CrewCues {
            orders: vec![CrewOrder {
                name: order.clone(),
                group: "AnyManeuver",
                value: None,
            }],
            ..CrewCues::default()
        };
        let out = p.runner.update(&self.graph, &cues, Station::Lookout, false);
        let queued: Vec<usize> = out
            .clips
            .iter()
            .filter_map(|c| self.clip_index(c))
            .collect();
        if out.interrupt {
            p.queue.clear();
            p.current = None;
        }
        p.queue.extend(queued);
        if p.current.is_none() {
            p.current = p.queue.pop_front().map(|c| (c, t));
        }
    }

    /// Plays the replay on to `t`: each time the clips queued have played, the graph picks
    /// the next ones.
    fn play_to(&self, p: &mut DeckPlayer, t: f64) {
        let cues = CrewCues::default();
        for _ in 0..MAX_REPLAY_STEPS {
            let end = p
                .current
                .map_or(p.time, |(c, s)| s + self.clips[c].clip.duration());
            if p.current.is_some() && end > t {
                break;
            }
            if let Some(next) = p.queue.pop_front() {
                p.current = Some((next, end));
                continue;
            }
            let out = p.runner.update(&self.graph, &cues, Station::Lookout, true);
            let queued: Vec<usize> = out
                .clips
                .iter()
                .filter_map(|c| self.clip_index(c))
                .collect();
            if queued.is_empty() {
                // Nothing to play: the figure holds its last clip's end.
                p.current = None;
                break;
            }
            p.queue.extend(queued);
            if p.current.is_none() {
                p.current = p.queue.pop_front().map(|c| (c, end));
            } else if let Some(next) = p.queue.pop_front() {
                p.current = Some((next, end));
            }
        }
        // Still behind after the cap: carry on from now.
        if let Some((c, s)) = p.current
            && s + self.clips[c].clip.duration() < t
        {
            p.current = Some((c, t));
        }
        p.time = t;
    }

    /// The pose of a replay brought to `t` ([`Self::advance`]).
    pub fn pose(&self, p: &DeckPlayer, t: f64) -> DeckPose {
        let Some((c, start)) = p.current else {
            return DeckPose::default();
        };
        let clip = &self.clips[c];
        let ct = (t - start).clamp(0.0, clip.clip.duration());
        let mut locals = Vec::new();
        if let Some(b) = &clip.binding {
            for (track, target) in b.clip.tracks.iter().zip(&b.targets) {
                if let Some(node) = *target {
                    locals.push((node, track.local_at(ct)));
                }
            }
        }
        DeckPose {
            clip: Some(c),
            locals,
            body: clip.body.as_ref().map(|(_, m)| m.pose_at(ct)),
        }
    }
}

/// The deck figures of `model`: nodes whose graph is a deck figure's
/// ([`DECK_FIGURE_GRAPH_PREFIX`]), with the clips their graph can reach bound below them.
pub fn deck_figures(vfs: &Vfs, cache: &mut AssetCache, model: &Model) -> Vec<DeckFigure> {
    let mut out = Vec::new();
    for (node, graph_name) in &model.graphs {
        if !graph_name
            .to_ascii_lowercase()
            .starts_with(DECK_FIGURE_GRAPH_PREFIX)
        {
            continue;
        }
        let Some(graph) = cache.state_graph(vfs, graph_name) else {
            continue;
        };
        let mut clips = Vec::new();
        for name in graph.reachable_clips() {
            let Some(clip) = cache.anm_clip(vfs, &name) else {
                continue;
            };
            let binding = ClipBinding::new(model, clip.clone(), *node, None).map(|mut b| {
                b.adjust.fill(Mat4::IDENTITY);
                b
            });
            let body = clip.morphs.first().and_then(|track| {
                let key = binding_key(&track.node);
                let part = model.morphs.iter().position(|m| {
                    model.is_descendant(m.node, *node)
                        && binding_key(&model.nodes[m.node].name).eq_ignore_ascii_case(key)
                })?;
                let base = model.morphs[part].base.clone();
                let cache_key = format!(
                    "{}|{}|{}|{}",
                    clip.source,
                    clip.name,
                    track.node,
                    base.count()
                );
                let decoded = (!cache.has_morph(&cache_key))
                    .then(|| {
                        crate::crew::face::clip_morph(
                            vfs,
                            cache,
                            &clip,
                            &track.node,
                            &base.raw.positions,
                        )
                    })
                    .flatten();
                let data = cache.morph_data(cache_key, || {
                    let d = decoded?;
                    let keys = d.keys.iter().map(|&(t, f)| (t, f as u32)).collect();
                    base.data(keys, &d.frames)
                })?;
                Some((part, Arc::new(base.with(&clip.name, data))))
            });
            if binding.is_some() || body.is_some() {
                clips.push(DeckClip {
                    clip,
                    binding,
                    body,
                });
            }
        }
        if clips.is_empty() {
            tracing::debug!("deck figure graph {graph_name}: no clip moves the figure");
            continue;
        }
        let wave_cue = crate::fittings::GraphTriggers::of(&graph)
            .raise
            .into_iter()
            .find(|(c, _)| c == "Order")
            .map(|(_, a)| a);
        out.push(DeckFigure {
            node: *node,
            graph,
            clips,
            seed: (*node as u64).wrapping_mul(0x9E37_79B9).wrapping_add(17),
            wave_cue,
        });
    }
    out
}

#[cfg(test)]
mod tests {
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
}
