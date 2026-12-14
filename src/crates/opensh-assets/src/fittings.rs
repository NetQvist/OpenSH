//! The boat's moving fittings on its models: the radio direction-finding aerial, the flag,
//! the crew on deck and the hatches (`documentation/rendering/moving-parts.md`, "Fittings";
//! data: `notes/formats/dat/unit-assembly.md`, "Fittings").
//!
//! In the mod packs each fitting is a node with a state graph (`StateMachineCtl.GraphName`,
//! [`Model::graphs`]) whose states play clips of `data/Animations/*.anm` on the node's
//! subtree: an idle (lowered) state, an order raises it with an *up* clip, a *hold* state
//! loops a clip while it is up (the aerial turning, the flag waving), and an order (the
//! officer's end order or any depth order) lowers it with a *down* clip. Which graph is
//! which fitting is read from the graph's name ([`FittingPart::of_graph`]): the packs share
//! the names. Stock has none.
//!
//! [`FittingRig`] poses a fitting from whether it is up and for how long it has been
//! (simulation time since the last change): the up clip, then the hold loop (each node's
//! position and rotation from the last clip that keys them); the down clip, then rest.

use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use opensh_vfs::Vfs;

use crate::anim::{Clip, ClipBinding, NodeTrack, binding_key};
use crate::crew::graph::{KIND_EVENT, StateGraph};
use crate::model::{AssetCache, Model};
use crate::morph::MeshMorph;

/// A moving fitting on a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FittingPart {
    /// The radio direction-finding aerial on the tower (graph `DF_ANT`): rises and turns.
    Aerial,
    /// The flag on its staff (graph `SubFLG`): raised, then waving.
    Flag,
    /// Crew mustered on the deck (OAE `UCS_COD`, GWX `CREW_TYPE…`): they come up.
    DeckCrew,
    /// A hatch or watertight door of the rooms (graph `DD_Hatch`): opens.
    Hatch,
    /// OAE's victory pennant line on the tower (graphs `TROS`, `TRS_V`, `TRS_S`): comes up
    /// with the pennant points under it (`crate::pennants`).
    Pennants,
}

impl FittingPart {
    /// The fitting a state graph moves, by the graph's name (case-insensitive): `DF_ANT`
    /// and `DF_2D1_ANT` the aerial, `SubFLG` the flag, `UCS_COD` (OAE) and
    /// `CREW_TYPE<boat>` (GWX) the deck crew, `DD_Hatch` the hatches, `TROS`, `TRS_V` and
    /// `TRS_S` (OAE) the pennant line.
    pub fn of_graph(name: &str) -> Option<FittingPart> {
        let n = name.trim().to_ascii_lowercase();
        match n.as_str() {
            "df_ant" | "df_2d1_ant" => Some(FittingPart::Aerial),
            "subflg" => Some(FittingPart::Flag),
            "ucs_cod" => Some(FittingPart::DeckCrew),
            "dd_hatch" => Some(FittingPart::Hatch),
            "tros" | "trs_v" | "trs_s" => Some(FittingPart::Pennants),
            _ if n.starts_with("crew_type") => Some(FittingPart::DeckCrew),
            _ => None,
        }
    }
}

/// The clips a fitting's graph plays: up, the hold loop, down.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GraphClips {
    /// Played when the order raises it.
    pub up: Option<String>,
    /// Looped while it is up.
    pub hold: Option<String>,
    /// Played when it is lowered.
    pub down: Option<String>,
}

impl GraphClips {
    /// Reads the clips from the graph's shape: `Start` → idle; idle's first `Order` branch
    /// → the up state, whose branch plays the up clip on its way to the hold state; the
    /// hold state's `true` branch back to itself plays the loop; its first `Order` branch
    /// leads to the down state, whose branch plays the down clip. Random fidgets are left
    /// out.
    pub fn of(graph: &StateGraph) -> GraphClips {
        let state = |id: i32| graph.state_index(id).map(|i| &graph.states[i]);
        let first_clip = |id: i32| {
            state(id)?
                .branches
                .iter()
                .find_map(|b| b.clips().next().map(|(c, _)| c.to_string()))
        };
        let Some(idle) = graph
            .states
            .first()
            .and_then(|s| s.branches.first())
            .and_then(|b| state(b.to))
        else {
            return GraphClips::default();
        };
        let order = |s: &crate::crew::graph::GraphState| {
            s.branches
                .iter()
                .find(|b| b.kind == KIND_EVENT && b.condition_name() == "Order")
                .map(|b| b.to)
        };
        let Some(up_id) = order(idle) else {
            return GraphClips::default();
        };
        let up = first_clip(up_id);
        let hold = state(up_id)
            .and_then(|s| s.branches.first())
            .and_then(|b| state(b.to));
        let Some(hold) = hold else {
            return GraphClips {
                up,
                ..GraphClips::default()
            };
        };
        let looped = hold
            .branches
            .iter()
            .filter(|b| b.to == hold.id && b.condition_name() == "true")
            .find_map(|b| b.clips().next().map(|(c, _)| c.to_string()));
        let down = order(hold).and_then(first_clip);
        GraphClips {
            up,
            hold: looped,
            down,
        }
    }
}

/// What raises and lowers a fitting in its graph: the event branches out of the idle
/// state (raise) and out of the held state (lower), each as (condition, argument)
/// (`Order`, `Crash_dive`; `OnCollision`, ``; …). The simulation maps them to its cues
/// (`opensh_sim::fittings::FittingRules`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GraphTriggers {
    /// Conditions that raise it (start it: the deck figures' wave).
    pub raise: Vec<(String, String)>,
    /// Conditions that lower it (end it).
    pub lower: Vec<(String, String)>,
}

impl GraphTriggers {
    /// Reads the triggers from the graph's shape: `Start` → idle; idle's event branches to
    /// another state raise; from their target the first branches lead on (the up state's
    /// clip) to the first state with event branches of its own, the held state (the
    /// fittings' `Rotate`, `FlagPlay`, `Conditional`; the deck figures' `Winken`), whose
    /// event branches to another state lower.
    pub fn of(graph: &StateGraph) -> GraphTriggers {
        let state = |id: i32| graph.state_index(id).map(|i| &graph.states[i]);
        let events = |s: &crate::crew::graph::GraphState| -> Vec<(String, String)> {
            s.branches
                .iter()
                .filter(|b| b.kind == KIND_EVENT && b.to != s.id)
                .map(|b| {
                    (
                        b.condition_name().to_string(),
                        b.condition_arg().to_string(),
                    )
                })
                .collect()
        };
        let Some(idle) = graph
            .states
            .first()
            .and_then(|s| s.branches.first())
            .and_then(|b| state(b.to))
        else {
            return GraphTriggers::default();
        };
        let raise = events(idle);
        let mut at = idle
            .branches
            .iter()
            .find(|b| b.kind == KIND_EVENT && b.to != idle.id)
            .and_then(|b| state(b.to));
        let mut lower = Vec::new();
        for _ in 0..graph.states.len() {
            let Some(s) = at else { break };
            if s.id == idle.id {
                break;
            }
            let ev = events(s);
            if !ev.is_empty() {
                lower = ev;
                break;
            }
            at = s.branches.first().and_then(|b| state(b.to));
        }
        GraphTriggers { raise, lower }
    }
}

/// A fitting of a model, ready to pose.
#[derive(Debug, Clone, PartialEq)]
pub struct FittingRig {
    /// Which fitting.
    pub part: FittingPart,
    /// The node carrying the graph (index into [`Model::nodes`]).
    pub node: usize,
    /// The graph's name.
    pub graph: String,
    up: Option<ClipBinding>,
    hold: Option<ClipBinding>,
    down: Option<ClipBinding>,
    /// The hold loop's vertex morphs on parts below the node (the flag waving: `FLG_Play`
    /// on `<subs_flag>`), played while the fitting is held up ([`Self::wave_time`]).
    pub waves: Vec<FittingWave>,
}

/// A vertex morph of a fitting's hold loop on a morphing part of the model.
#[derive(Debug, Clone, PartialEq)]
pub struct FittingWave {
    /// Index into [`Model::morphs`].
    pub part: usize,
    /// The decoded morph.
    pub morph: Arc<MeshMorph>,
}

/// The morph tracks of clip `name` on the morphing parts of `model` below `root`, decoded
/// against each part's mesh.
fn waves(
    vfs: &Vfs,
    cache: &mut AssetCache,
    model: &Model,
    root: usize,
    name: Option<&str>,
) -> Vec<FittingWave> {
    let Some(clip) = name.and_then(|n| cache.anm_clip(vfs, n)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for track in &clip.morphs {
        let key = binding_key(&track.node);
        let found = model.morphs.iter().position(|m| {
            model.is_descendant(m.node, root)
                && binding_key(&model.nodes[m.node].name).eq_ignore_ascii_case(key)
        });
        let Some(part) = found else { continue };
        let base = model.morphs[part].base.clone();
        let key = format!(
            "{}|{}|{}|{}",
            clip.source,
            clip.name,
            track.node,
            base.count()
        );
        // The clip's file is read again only when the frames are not cached.
        let decoded = (!cache.has_morph(&key))
            .then(|| {
                crate::crew::face::clip_morph(vfs, cache, &clip, &track.node, &base.raw.positions)
            })
            .flatten();
        let data = cache.morph_data(key, || {
            let d = decoded?;
            let keys = d.keys.iter().map(|&(t, f)| (t, f as u32)).collect();
            base.data(keys, &d.frames)
        });
        let morph = data.map(|d| base.with(&clip.name, d));
        match morph {
            Some(m) => out.push(FittingWave {
                part,
                morph: Arc::new(m),
            }),
            None => tracing::debug!(
                "{}: morph on {} does not fit its mesh",
                clip.name,
                track.node
            ),
        }
    }
    out
}

/// A clip bound below `root`, if it moves a node there.
fn bind(
    vfs: &Vfs,
    cache: &mut AssetCache,
    model: &Model,
    root: usize,
    name: Option<&str>,
) -> Option<ClipBinding> {
    let clip: Arc<Clip> = cache.anm_clip(vfs, name?)?;
    ClipBinding::new(model, clip, root, None)
}

/// The moving fittings of `model` (its state-graph nodes whose graph is a fitting's and
/// whose clips move a node below them).
pub fn fitting_rigs(vfs: &Vfs, cache: &mut AssetCache, model: &Model) -> Vec<FittingRig> {
    let mut out = Vec::new();
    for (node, graph_name) in &model.graphs {
        let Some(part) = FittingPart::of_graph(graph_name) else {
            continue;
        };
        let Some(graph) = cache.state_graph(vfs, graph_name) else {
            tracing::debug!("fitting graph {graph_name} not in the library");
            continue;
        };
        let clips = GraphClips::of(&graph);
        let rig = FittingRig {
            part,
            node: *node,
            graph: graph_name.clone(),
            up: bind(vfs, cache, model, *node, clips.up.as_deref()),
            hold: bind(vfs, cache, model, *node, clips.hold.as_deref()),
            down: bind(vfs, cache, model, *node, clips.down.as_deref()),
            waves: waves(vfs, cache, model, *node, clips.hold.as_deref()),
        };
        if rig.up.is_some() || rig.down.is_some() {
            out.push(rig);
        } else {
            tracing::debug!("fitting graph {graph_name}: no clip moves a node");
        }
    }
    out
}

/// Length of a bound clip (s; 0 without one).
fn length(b: Option<&ClipBinding>) -> f64 {
    b.map_or(0.0, |b| b.clip.duration())
}

impl FittingRig {
    /// Seconds the up clip takes.
    pub fn up_seconds(&self) -> f64 {
        length(self.up.as_ref())
    }

    /// Seconds the down clip takes.
    pub fn down_seconds(&self) -> f64 {
        length(self.down.as_ref())
    }

    /// The hold loop's length (s; 0 without a loop).
    pub fn hold_seconds(&self) -> f64 {
        length(self.hold.as_ref())
    }

    /// Seconds into the hold loop's morphs ([`Self::waves`]) for a fitting `up` for
    /// `elapsed` seconds: from the end of the up clip while it is up; `None` otherwise (the
    /// parts show their rest shape).
    pub fn wave_time(&self, up: bool, elapsed: f64) -> Option<f64> {
        let held = elapsed - self.up_seconds();
        (up && !self.waves.is_empty() && held >= 0.0).then_some(held)
    }

    /// Every node a clip of the fitting moves.
    pub fn nodes(&self) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        for b in [&self.up, &self.hold, &self.down].into_iter().flatten() {
            for n in b.targets.iter().flatten() {
                if !out.contains(n) {
                    out.push(*n);
                }
            }
        }
        out
    }

    /// Whether the fitting rests in its modelled pose (lowered, the down clip, or the up
    /// clip backwards, played out): nothing to pose.
    pub fn at_rest(&self, up: bool, elapsed: f64) -> bool {
        let lowering = if self.down.is_some() {
            self.down_seconds()
        } else {
            self.up_seconds()
        };
        !up && elapsed >= lowering
    }

    /// The local transforms (relative to the parent node) of the nodes the fitting moves,
    /// `up` for `elapsed` seconds of simulation time since it last changed; empty at rest
    /// ([`Self::at_rest`]). Up: the up clip, after it the hold loop (a node keeps the up
    /// clip's last position or rotation where the loop keys only the other). Down: the down
    /// clip (or the up clip backwards without one).
    pub fn locals(&self, up: bool, elapsed: f64) -> Vec<(usize, Mat4)> {
        let mut out = Vec::new();
        if self.at_rest(up, elapsed) {
            return out;
        }
        let elapsed = elapsed.max(0.0);
        if up {
            let Some(b) = &self.up else {
                if let Some(h) = &self.hold {
                    let t = h.clip.time(elapsed, crate::anim::Wrap::Loop);
                    each(h, None, t, 0.0, &mut out);
                }
                return out;
            };
            let d = b.clip.duration();
            match &self.hold {
                Some(h) if elapsed >= d => {
                    let t = h.clip.time(elapsed - d, crate::anim::Wrap::Loop);
                    each(b, Some(h), d, t, &mut out);
                }
                _ => each(b, None, elapsed.min(d), 0.0, &mut out),
            }
        } else if let Some(b) = &self.down {
            each(b, None, elapsed.min(b.clip.duration()), 0.0, &mut out);
        } else if let Some(b) = &self.up {
            let d = b.clip.duration();
            each(b, None, (d - elapsed).max(0.0), 0.0, &mut out);
        }
        out
    }

    /// Model-space motions (applied on the left of the rest transforms) of every node of
    /// `model` under the fitting, `up` for `elapsed` seconds; `worlds` are the model's
    /// rest node transforms (parents precede children). Empty at rest.
    pub fn motions(
        &self,
        model: &Model,
        worlds: &[Mat4],
        up: bool,
        elapsed: f64,
    ) -> Vec<(usize, Mat4)> {
        subtree_motions(model, worlds, self.node, &self.locals(up, elapsed))
    }
}

/// Model-space motions (applied on the left of the rest transforms) of every node of
/// `model` under `root` when the nodes in `locals` take those local transforms; `worlds`
/// are the model's rest node transforms (parents precede children). Empty without locals.
pub fn subtree_motions(
    model: &Model,
    worlds: &[Mat4],
    root: usize,
    locals: &[(usize, Mat4)],
) -> Vec<(usize, Mat4)> {
    if locals.is_empty() {
        return Vec::new();
    }
    let mut posed: Vec<(usize, Mat4)> = Vec::new();
    let mut out = Vec::new();
    for i in root..model.nodes.len() {
        if !model.is_descendant(i, root) {
            continue;
        }
        let node = &model.nodes[i];
        let local = locals
            .iter()
            .find(|(n, _)| *n == i)
            .map_or(node.local, |(_, l)| *l);
        let parent = match node.parent {
            Some(p) if p != i => posed
                .iter()
                .find(|(n, _)| *n == p)
                .map(|(_, w)| *w)
                .or_else(|| worlds.get(p).copied()),
            _ => None,
        };
        let world = parent.map_or(local, |p| p * local);
        posed.push((i, world));
        if let Some(rest) = worlds.get(i) {
            out.push((i, world * rest.inverse()));
        }
    }
    out
}

/// Pushes the local transform of every node `b` drives at `t`; with `over`, the nodes'
/// position and rotation where `over` keys them come from `over` at `t_over`.
fn each(
    b: &ClipBinding,
    over: Option<&ClipBinding>,
    t: f64,
    t_over: f64,
    out: &mut Vec<(usize, Mat4)>,
) {
    let mut push = |node: usize, local: Mat4| {
        if let Some(slot) = out.iter_mut().find(|(n, _)| *n == node) {
            slot.1 = local;
        } else {
            out.push((node, local));
        }
    };
    for ((track, target), adjust) in b.clip.tracks.iter().zip(&b.targets).zip(&b.adjust) {
        let Some(node) = *target else { continue };
        let top = over.and_then(|o| {
            o.clip
                .tracks
                .iter()
                .zip(&o.targets)
                .find(|(_, t)| **t == Some(node))
                .map(|(tr, _)| tr)
        });
        let local = match top {
            Some(o) => layered(track, t, o, t_over),
            None => track.local_at(t),
        };
        push(node, *adjust * local);
    }
    // Nodes only the loop drives.
    if let Some(o) = over {
        for ((track, target), adjust) in o.clip.tracks.iter().zip(&o.targets).zip(&o.adjust) {
            let Some(node) = *target else { continue };
            if b.targets.contains(&Some(node)) {
                continue;
            }
            push(node, *adjust * track.local_at(t_over));
        }
    }
}

/// `base` at `t` with `top`'s keyed channels at `t_top` laid over it.
fn layered(base: &NodeTrack, t: f64, top: &NodeTrack, t_top: f64) -> Mat4 {
    let position: Vec3 = if top.positions.is_empty() {
        base.translation_at(t)
    } else {
        top.translation_at(t_top)
    };
    let rotation: Quat = if top.rotations.is_empty() {
        base.rotation_at(t)
    } else {
        top.rotation_at(t_top)
    };
    base.pre * Mat4::from_rotation_translation(rotation, position) * base.post
}

#[cfg(test)]
mod tests {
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
}
