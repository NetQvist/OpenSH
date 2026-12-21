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
//!
//! Every other node with a state graph that is not a crew station or a crew figure is a
//! prop ([`PropRig`], [`prop_rigs`]): the rooms' telegraph handles, gramophone, the sound
//! man's periscope well and the trim handle. A prop runs its own graph on the crew's cue
//! stream ([`PropRunner`], [`PropSet`]) and shows the clip on it.

use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use opensh_vfs::Vfs;

use crate::anim::{Clip, ClipBinding, NodeTrack, binding_key};
use crate::crew::graph::{CrewCues, KIND_EVENT, PropRunner, StateGraph};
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
        let up = bind(vfs, cache, model, *node, clips.up.as_deref());
        let mut hold = bind(vfs, cache, model, *node, clips.hold.as_deref());
        let mut down = bind(vfs, cache, model, *node, clips.down.as_deref());
        if let Some(up) = &up {
            for b in [&mut hold, &mut down].into_iter().flatten() {
                share_correction(up, b);
            }
        }
        let rig = FittingRig {
            part,
            node: *node,
            graph: graph_name.clone(),
            up,
            hold,
            down,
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

/// Gives the nodes `to` drives that `from` drives too `from`'s rest correction
/// ([`ClipBinding::adjust`]). A fitting's clips key the nodes' local transforms in one frame
/// (the down clip starts where the up clip ends: OAE's `UCS_CRW_Dn` at the crew's raised
/// 0 m, `DFA_Dn` at the aerial's 1 m); the graph's idle state is the stored pose, where the
/// up clip starts, so the up clip's correction is the fitting's. Each clip's own (its first
/// key against the stored pose) would put the down clip's raised start at the stored pose
/// and its end that far below it.
fn share_correction(from: &ClipBinding, to: &mut ClipBinding) {
    for (target, adjust) in to.targets.iter().zip(to.adjust.iter_mut()) {
        let Some(node) = target else { continue };
        if let Some(k) = from.targets.iter().position(|t| t == &Some(*node)) {
            *adjust = from.adjust[k];
        }
    }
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

    /// Whether the fitting is stowed: lowered and its lowering (the down clip, or the up
    /// clip backwards without one) played out. A fitting never raised is stowed (the
    /// graphs start in their idle, lowered state).
    pub fn at_rest(&self, up: bool, elapsed: f64) -> bool {
        let lowering = if self.down.is_some() {
            self.down_seconds()
        } else {
            self.up_seconds()
        };
        !up && elapsed >= lowering
    }

    /// The local transforms (relative to the parent node) of the nodes the fitting moves,
    /// `up` for `elapsed` seconds of simulation time since it last changed. Up: the up
    /// clip, after it the hold loop (a node keeps the up clip's last position or rotation
    /// where the loop keys only the other). Down: the down clip (or the up clip backwards
    /// without one). Stowed ([`Self::at_rest`]): the down clip's last key, the data's
    /// lowered pose (the stored pose for most; GWX's flag 5.79 m under it); empty without a
    /// down clip (the stored pose).
    pub fn locals(&self, up: bool, elapsed: f64) -> Vec<(usize, Mat4)> {
        let mut out = Vec::new();
        if self.at_rest(up, elapsed) {
            if let Some(b) = &self.down {
                each(b, None, b.clip.duration(), 0.0, &mut out);
            }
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
    /// rest node transforms (parents precede children). Empty when stowed without a down clip.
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

/// A prop: a node whose state graph is neither a crew station's (its node is a crew
/// socket), a crew figure's (its clips morph a body: the deck crew, the gun crews) nor one
/// of the fittings the simulation moves ([`FittingPart`]), with the graph's clips that move
/// nodes below it. The packs' command rooms carry the telegraph handles (`DD_EOT`), the
/// gramophone (`DD_Gramm`), the sound man's periscope well (`DD_Periscope`) and the trim
/// handle (`UCS_trg`); the boats' towers and sensors a few more. Which graph is a prop is
/// read from the data (the node's graph and the clips it names), not from a list.
///
/// A prop plays its graph on its own runner ([`PropRunner`]) from the cue stream the
/// stations get; [`PropSet`] keeps the runners of a model's props.
#[derive(Debug, Clone, PartialEq)]
pub struct PropRig {
    /// The node carrying the graph (index into [`Model::nodes`]).
    pub node: usize,
    /// The graph.
    pub graph: Arc<StateGraph>,
    /// The graph's clips that move a node below the prop, in the graph's order. A node
    /// takes the rest correction of the first clip that moves it (the graph starts at the
    /// stored pose; see [`share_correction`]).
    clips: Vec<ClipBinding>,
    /// The stored local transform of every node a clip moves: where a track that starts
    /// from the node's pose starts when no clip before moved that node.
    stored: Vec<(usize, Mat4)>,
}

/// The props of `model` ([`PropRig`]): every node with a state graph that is not a crew
/// station, a crew figure or a simulation fitting, whose graph is in the library and names
/// at least one clip that moves a node below it.
pub fn prop_rigs(vfs: &Vfs, cache: &mut AssetCache, model: &Model) -> Vec<PropRig> {
    let mut out = Vec::new();
    for (node, graph_name) in &model.graphs {
        let station = model.crew_sockets.iter().any(|s| s.node == *node);
        let deck_figure = graph_name
            .to_ascii_lowercase()
            .starts_with(crate::deck_crew::DECK_FIGURE_GRAPH_PREFIX);
        if station || deck_figure || FittingPart::of_graph(graph_name).is_some() {
            continue;
        }
        let Some(graph) = cache.state_graph(vfs, graph_name) else {
            tracing::debug!("prop graph {graph_name} not in the library");
            continue;
        };
        let mut clips: Vec<ClipBinding> = Vec::new();
        let mut figure = false;
        for name in graph.clips() {
            let Some(clip) = cache.anm_clip(vfs, &name) else {
                continue;
            };
            if !clip.morphs.is_empty() {
                figure = true;
                break;
            }
            let Some(mut b) = ClipBinding::new(model, clip, *node, None) else {
                continue;
            };
            // The first clip that moves a node gives it its correction.
            for earlier in clips.iter().rev() {
                share_correction(earlier, &mut b);
            }
            clips.push(b);
        }
        if figure {
            continue;
        }
        if clips.is_empty() {
            tracing::debug!("prop graph {graph_name}: no clip moves a node");
            continue;
        }
        let mut rig = PropRig {
            node: *node,
            graph,
            clips,
            stored: Vec::new(),
        };
        rig.stored = rig
            .nodes()
            .into_iter()
            .map(|n| (n, model.nodes[n].local))
            .collect();
        out.push(rig);
    }
    out
}

impl PropRig {
    /// The graph's name.
    pub fn graph_name(&self) -> &str {
        &self.graph.name
    }

    /// The names of the clips the prop plays.
    pub fn clip_names(&self) -> impl Iterator<Item = &str> + '_ {
        self.clips.iter().map(|b| b.clip.name.as_str())
    }

    /// The bound clip `name` (case-insensitive).
    fn clip(&self, name: &str) -> Option<&ClipBinding> {
        self.clips
            .iter()
            .find(|b| b.clip.name.eq_ignore_ascii_case(name))
    }

    /// Length of clip `name` (s); `None` when the prop has no such clip.
    pub fn length(&self, name: &str) -> Option<f64> {
        self.clip(name).map(|b| b.clip.duration())
    }

    /// Every node a clip of the prop moves.
    pub fn nodes(&self) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        for n in self.clips.iter().flat_map(|b| b.targets.iter().flatten()) {
            if !out.contains(n) {
                out.push(*n);
            }
        }
        out
    }

    /// A runner at the graph's start, its random draws seeded from the node (*ours*: so
    /// props differ and a room always plays the same).
    pub fn runner(&self) -> PropRunner {
        PropRunner::new(self.node as u64 + 1)
    }

    /// Gives `runner` the cues of game time `time` ([`PropRunner::record`]).
    pub fn record(&self, runner: &mut PropRunner, time: f64, cues: &CrewCues) {
        runner.record(&self.graph, time, cues, |n| self.length(n));
    }

    /// The local transforms (relative to the parent node) of the nodes the clip on the
    /// prop moves at game time `time`: playing, held at its end, or where `StopAnim`
    /// stopped it. Tracks that start from the node's pose start where the clip before left
    /// it, or at the stored pose when no clip before moved the node. Empty before any clip
    /// played (the stored pose).
    pub fn locals(&self, runner: &PropRunner, time: f64) -> Vec<(usize, Mat4)> {
        let Some(c) = runner.current() else {
            return Vec::new();
        };
        let Some(b) = self.clip(&c.name) else {
            return Vec::new();
        };
        let t = c.at(time);
        let from = runner.from().and_then(|(n, t)| Some((self.clip(n)?, t)));
        let mut out = Vec::new();
        for ((track, target), adjust) in b.clip.tracks.iter().zip(&b.targets).zip(&b.adjust) {
            let Some(node) = *target else { continue };
            let start = track
                .starts_from_current()
                .then(|| {
                    from.and_then(|(f, ft)| {
                        let k = f.targets.iter().position(|x| *x == Some(node))?;
                        Some(f.adjust[k] * f.clip.tracks[k].local_at(ft))
                    })
                    .or_else(|| {
                        self.stored
                            .iter()
                            .find(|(n, _)| *n == node)
                            .map(|(_, m)| *m)
                    })
                })
                .flatten()
                .map(|local| adjust.inverse() * local)
                .filter(|m| m.is_finite());
            out.push((node, *adjust * track.local_from(t, start)));
        }
        out
    }
}

/// The runners of a model's props ([`PropRig`]), in the rigs' order. Each prop has its own
/// runner and state: they take the same cues and never read one another.
#[derive(Debug, Clone, Default)]
pub struct PropSet {
    runners: Vec<PropRunner>,
}

impl PropSet {
    /// The props of `rigs` at their graphs' start.
    pub fn new(rigs: &[PropRig]) -> Self {
        PropSet {
            runners: rigs.iter().map(PropRig::runner).collect(),
        }
    }

    /// The runners, in the rigs' order.
    pub fn runners(&self) -> &[PropRunner] {
        &self.runners
    }

    /// Gives every prop the cues of game time `time` (every frame, the prop shown or not:
    /// cheap, no posing).
    pub fn record(&mut self, rigs: &[PropRig], time: f64, cues: &CrewCues) {
        for (rig, runner) in rigs.iter().zip(&mut self.runners) {
            rig.record(runner, time, cues);
        }
    }

    /// The nodes the props move with their local transforms at game time `time`
    /// ([`PropRig::locals`]); nodes of a prop not on the list take their stored pose.
    pub fn locals(&self, rigs: &[PropRig], time: f64) -> Vec<(usize, Mat4)> {
        rigs.iter()
            .zip(&self.runners)
            .flat_map(|(rig, runner)| rig.locals(runner, time))
            .collect()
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
mod tests;
