//! Morphing meshes on the world's models (`documentation/rendering/animation.md`, "Vertex
//! morphs"): the ships' and harbours' flags, pennants, sails and figures that wave by their
//! file's own morph, played in a loop on game time; the packs' boat flag that waves once
//! raised (its fitting's hold loop, [`opensh_assets::fittings::FittingWave`]); OAE's crew on
//! deck playing their graphs ([`opensh_assets::deck_crew`]: the body's morph here, the
//! head's tracks on the instances, `MorphRigs::pose_deck_instances`); the conning towers'
//! and the ship guns' crews at their gun's elevation ([`opensh_assets::tower_crew`],
//! [`opensh_assets::morph::gun_crews`]: the body's morph here, a ship gun crew's headgear
//! on the instances, `MorphRigs::pose_gun_crew_instances`).
//!
//! A pose is a function of game time (and the player's fitting state) alone: the camera
//! only decides which models are posed this frame (those drawn within [`MORPH_RANGE`]); a
//! model seen again is posed from the game time then. The renderer blends the poses on the
//! GPU into the models' scene meshes, which every unit of a class shares, so a class's
//! units wave in step.

use std::ops::Range;
use std::sync::{Arc, Mutex};

use glam::Mat4;
use opensh_assets::Model;
use opensh_assets::deck_crew::{DeckFigure, DeckPlayer, DeckPose, DeckRun};
use opensh_assets::fittings::{FittingPart, FittingRig, subtree_motions};
use opensh_assets::morph::{GunCrew, MeshMorph, MorphPose};
use opensh_assets::tower_crew::TowerCrew;
use opensh_render::import::{SceneImporter, morph_desc, morph_vertex_map};
use opensh_render::{
    DrawInstance, MorphHandle, MorphPoseDesc, MorphTarget, Renderer, UploadedScene,
};
use opensh_sim::pose::UnitPose;
use opensh_sim::snapshot::UnitView;

use super::fittings::FittingsPose;
use super::guns::{GunAims, GunRig, Lay};
use super::{SlotState, World, pose_transform};
use crate::view::ViewFrame;

/// Models farther than this from the render origin are not posed (m; *ours*: a flag is a
/// few pixels beyond it). They keep their last pose and are posed from the game time when
/// they come nearer.
pub const MORPH_RANGE: f32 = 2500.0;

/// What drives a morph.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drive {
    /// The file's own morph in a loop on game time, from `phase` seconds (*ours*: by the
    /// node, so a ship's flags do not wave in step).
    Loop { phase: f64 },
    /// A fitting's hold loop (the flag): waving while the player's fitting is held up,
    /// the rest shape otherwise.
    Fitting { part: FittingPart, rig: usize },
    /// The body of deck figure `figure` while it plays clip `clip`.
    Deck { figure: usize, clip: usize },
    /// A tower's own gun crew figure (`MorphRigs::towers[tower]`): its gun's crew clip at
    /// the lay of the boat's gun of that type.
    Tower { tower: usize },
    /// A ship gun's crew figure body (`MorphRigs::gun_crews[crew]`): its clip at its own
    /// mount's elevation.
    Gun { crew: usize },
}

/// A ship gun's crew figure ([`opensh_assets::morph::GunCrew`]) on a loaded model: which
/// of the model's gun rigs lays it, and the instances its clip's node tracks move.
#[derive(Debug, Clone)]
struct GunCrewRig {
    crew: GunCrew,
    /// The mount: the `nth` gun rig named `name` (the rigs follow the model's turrets in
    /// order, named by the turret's library name); `None` without a turret over the gun.
    mount: Option<(String, usize)>,
    /// Per bound node track, in node order: the track, its node's driven ancestor among
    /// the earlier entries (if any), the parent's rest transform, the node's inverse rest
    /// transform (model space), the left correction, and the scene instances it moves.
    tracks: Vec<CrewTrack>,
}

#[derive(Debug, Clone)]
struct CrewTrack {
    track: usize,
    above: Option<usize>,
    parent: Mat4,
    inverse: Mat4,
    adjust: Mat4,
    instances: Vec<usize>,
}

impl GunCrewRig {
    /// The elevation (degrees) of the crew's mount in `guns` (with the round's kick, as
    /// the tower crews take it), 0° without a laid mount.
    fn elevation(&self, guns: Option<(&[GunRig], &[Lay])>) -> f32 {
        let lay = self.mount.as_ref().and_then(|(name, nth)| {
            let (rigs, lays) = guns?;
            let i = rigs
                .iter()
                .enumerate()
                .filter(|(_, r)| r.name == *name)
                .nth(*nth)?
                .0;
            lays.get(i)
        });
        lay.map_or(0.0, crew_elevation)
    }

    /// Model-space motions of the tracks' nodes at clip time `t` (applied on the left of
    /// the rest transforms), in [`Self::tracks`] order.
    fn motions(&self, t: f64) -> Vec<Mat4> {
        let mut out: Vec<Mat4> = Vec::with_capacity(self.tracks.len());
        for ct in &self.tracks {
            let local = ct.adjust * self.crew.clip.tracks[ct.track].local_at(t);
            let parent = ct
                .above
                .and_then(|a| out.get(a))
                .map_or(ct.parent, |m| *m * ct.parent);
            out.push(parent * local * ct.inverse);
        }
        out
    }
}

/// The elevation (degrees) a gun crew's clip takes from its mount's lay: the lay's
/// elevation plus the round's kick (`world::guns::CREW_KICK_DEGREES` × the recoil share).
fn crew_elevation(lay: &Lay) -> f32 {
    let kick = super::guns::CREW_KICK_DEGREES * lay.recoil.share;
    (lay.elevation.to_degrees() + kick) as f32
}

/// One morphing mesh of a model: its morph, what drives it, and per scene mesh showing it
/// the vertex map; after the upload its GPU handles.
#[derive(Debug, Clone)]
struct MorphRig {
    morph: Arc<MeshMorph>,
    drive: Drive,
    meshes: Vec<(usize, Vec<u32>)>,
    handle: Option<MorphHandle>,
    targets: Vec<MorphTarget>,
}

impl MorphRig {
    fn new(
        morph: Arc<MeshMorph>,
        drive: Drive,
        mesh: &Arc<opensh_assets::MeshAsset>,
        importer: &SceneImporter,
    ) -> Option<MorphRig> {
        let meshes: Vec<(usize, Vec<u32>)> = (0..mesh.submeshes.len())
            .filter_map(|s| {
                let scene = importer.scene_mesh(mesh, s)?;
                Some((scene, morph_vertex_map(mesh, s, &morph.remap)?))
            })
            .collect();
        (!meshes.is_empty()).then_some(MorphRig {
            morph,
            drive,
            meshes,
            handle: None,
            targets: Vec::new(),
        })
    }

    /// Whether `other` writes any scene mesh this rig writes.
    fn shares_mesh(&self, other: &MorphRig) -> bool {
        self.meshes
            .iter()
            .any(|(s, _)| other.meshes.iter().any(|(o, _)| o == s))
    }

    fn pose(&self, renderer: &mut Renderer, p: MorphPose) {
        for &t in &self.targets {
            renderer.pose_morph(
                t,
                MorphPoseDesc {
                    a: p.a,
                    b: p.b,
                    weight: p.weight,
                },
            );
        }
    }
}

/// A deck figure and where its replay stands (shared by the body's morph and the head's
/// instances, which pose at the same time).
#[derive(Debug)]
struct DeckRig {
    figure: DeckFigure,
    player: Mutex<DeckPlayer>,
}

impl DeckRig {
    /// The figure's pose in its run (the crew's time on deck and wave).
    fn pose(&self, run: DeckRun) -> DeckPose {
        let mut p = self.player.lock().unwrap_or_else(|e| e.into_inner());
        self.figure.advance(&mut p, run);
        self.figure.pose(&p, run.since)
    }
}

/// The morphing meshes of a loaded model.
#[derive(Debug, Default)]
pub struct MorphRigs {
    rigs: Vec<MorphRig>,
    /// The fitting rigs the [`Drive::Fitting`] rigs follow (their timing).
    fittings: Vec<FittingRig>,
    deck: Vec<DeckRig>,
    /// The towers' own gun crews ([`Drive::Tower`]).
    towers: Vec<TowerCrew>,
    /// The ship guns' crew figures ([`Drive::Gun`]).
    gun_crews: Vec<GunCrewRig>,
    /// The model's node tree (no parts), rest node transforms and per node its scene
    /// instances: for the deck figures' heads.
    nodes: Arc<Model>,
    worlds: Vec<Mat4>,
    instances: Vec<Vec<usize>>,
}

impl MorphRigs {
    /// The morphing meshes of `model` as `importer` added it (`parts`: each part's scene
    /// instances): each part's fitting wave (from `fittings`) or deck figure body (from
    /// `deck`), else its file's own morph.
    pub fn of(
        model: &Model,
        fittings: &[FittingRig],
        deck: Vec<DeckFigure>,
        importer: &SceneImporter,
        parts: &[Range<usize>],
    ) -> MorphRigs {
        let mut rigs = Vec::new();
        for (f, figure) in deck.iter().enumerate() {
            for (c, clip) in figure.clips.iter().enumerate() {
                let Some((part, morph)) = &clip.body else {
                    continue;
                };
                let drive = Drive::Deck { figure: f, clip: c };
                let mesh = &model.morphs[*part].mesh;
                rigs.extend(MorphRig::new(morph.clone(), drive, mesh, importer));
            }
        }
        let deck_parts: Vec<usize> = deck
            .iter()
            .flat_map(|f| f.clips.iter().filter_map(|c| c.body.as_ref().map(|b| b.0)))
            .collect();
        for (i, pm) in model.morphs.iter().enumerate() {
            if deck_parts.contains(&i) {
                continue;
            }
            let wave = fittings.iter().enumerate().find_map(|(r, rig)| {
                rig.waves
                    .iter()
                    .find(|w| w.part == i)
                    .map(|w| (r, rig.part, w.morph.clone()))
            });
            let (morph, drive) = match (wave, &pm.own) {
                (Some((rig, part, m)), _) => (m, Drive::Fitting { part, rig }),
                (None, Some(m)) => {
                    let d = m.duration().max(1e-3);
                    let phase = (pm.node as f64 * 0.618).rem_euclid(1.0) * d;
                    (m.clone(), Drive::Loop { phase })
                }
                (None, None) => continue,
            };
            rigs.extend(MorphRig::new(morph, drive, &pm.mesh, importer));
        }
        let with_deck = !deck.is_empty();
        let mut instances = Vec::new();
        if with_deck {
            instances = vec![Vec::new(); model.nodes.len()];
            for (p, r) in model.parts.iter().zip(parts) {
                if let Some(list) = instances.get_mut(p.node) {
                    list.extend(r.clone());
                }
            }
        }
        MorphRigs {
            rigs,
            fittings: fittings.to_vec(),
            worlds: if with_deck {
                super::node_transforms(model)
            } else {
                Vec::new()
            },
            nodes: Arc::new(Model {
                nodes: if with_deck {
                    model.nodes.clone()
                } else {
                    Vec::new()
                },
                ..Model::default()
            }),
            deck: deck
                .into_iter()
                .map(|figure| DeckRig {
                    player: Mutex::new(figure.player(0)),
                    figure,
                })
                .collect(),
            towers: Vec::new(),
            gun_crews: Vec::new(),
            instances,
        }
    }

    /// Adds the towers' own gun crews of the model (`crews` from
    /// [`opensh_assets::tower_crew::tower_crews`]; their parts play no morph of their own).
    pub fn add_tower_crews(
        &mut self,
        model: &Model,
        crews: Vec<TowerCrew>,
        importer: &SceneImporter,
    ) {
        for crew in crews {
            let drive = Drive::Tower {
                tower: self.towers.len(),
            };
            let mesh = &model.morphs[crew.part].mesh;
            if let Some(rig) = MorphRig::new(crew.morph.clone(), drive, mesh, importer) {
                self.rigs.push(rig);
                self.towers.push(crew);
            }
        }
    }

    /// Adds the ship guns' crew figures of the model (`crews` from
    /// [`opensh_assets::morph::gun_crews`], which gave each body a mesh of its own; `parts`:
    /// each model part's scene instances): their bodies' morphs, and the instances their
    /// clips' node tracks move.
    pub fn add_gun_crews(
        &mut self,
        model: &Model,
        crews: Vec<GunCrew>,
        importer: &SceneImporter,
        parts: &[Range<usize>],
    ) {
        if crews.is_empty() {
            return;
        }
        let worlds = super::node_transforms(model);
        for crew in crews {
            let index = self.gun_crews.len();
            for (part, morph) in &crew.bodies {
                let drive = Drive::Gun { crew: index };
                let mesh = &model.morphs[*part].mesh;
                let Some(rig) = MorphRig::new(morph.clone(), drive, mesh, importer) else {
                    continue;
                };
                self.push_replacing_loops(rig);
            }
            // The mount holding the crew's dummy, else one over or under the gun's root.
            let mount = model
                .turrets
                .iter()
                .position(|t| model.is_descendant(crew.node, t.root))
                .or_else(|| {
                    model.turrets.iter().position(|t| {
                        model.is_descendant(crew.gun, t.root)
                            || model.is_descendant(t.root, crew.gun)
                    })
                })
                .map(|i| {
                    let name = model.turrets[i].name.to_ascii_lowercase();
                    let nth = model.turrets[..i]
                        .iter()
                        .filter(|t| t.name.eq_ignore_ascii_case(&name))
                        .count();
                    (name, nth)
                });
            let tracks = crew_tracks(model, &worlds, &crew, parts);
            self.gun_crews.push(GunCrewRig {
                crew,
                mount,
                tracks,
            });
        }
    }

    /// Adds `rig`, dropping the own-loop rigs that write any of its scene meshes: a gun
    /// crew's clip replaces the figure's own loop (one drive per mesh).
    fn push_replacing_loops(&mut self, rig: MorphRig) {
        self.rigs
            .retain(|r| !matches!(r.drive, Drive::Loop { .. }) || !r.shares_mesh(&rig));
        self.rigs.push(rig);
    }

    /// Whether the model has any.
    pub fn is_empty(&self) -> bool {
        self.rigs.is_empty() && self.deck.is_empty()
    }

    /// Uploads the morphs (shared between models showing the same frames) and binds them
    /// to the uploaded scene's meshes. Nothing on a device without compute shaders.
    pub fn upload(&mut self, renderer: &mut Renderer, scene: &UploadedScene) {
        for rig in &mut self.rigs {
            let data = &rig.morph.data;
            let key = Arc::as_ptr(data) as u64;
            let Some(h) = renderer.share_morph(key, || morph_desc(data)) else {
                continue;
            };
            rig.handle = Some(h);
            for (mesh, map) in &rig.meshes {
                if let Some(t) = scene
                    .meshes
                    .get(*mesh)
                    .and_then(|&m| renderer.bind_morph(h, m, map))
                {
                    rig.targets.push(t);
                }
            }
        }
    }

    /// Frees the GPU side.
    pub fn release(&mut self, renderer: &mut Renderer) {
        for rig in &mut self.rigs {
            for t in rig.targets.drain(..) {
                renderer.unbind_morph(t);
            }
            if let Some(h) = rig.handle.take() {
                renderer.remove_morph(h);
            }
        }
    }

    /// The deck figures' poses for the player's fittings (`None` while the crew is below):
    /// their run since the crew came up or the last wave ended, and the wave.
    fn deck_poses(&self, fittings: &FittingsPose) -> Option<Vec<DeckPose>> {
        if self.deck.is_empty() {
            return None;
        }
        let clock = fittings.fittings.deck_crew_clock(fittings.now)?;
        let run = DeckRun {
            epoch: clock.epoch,
            since: clock.since,
            wave: clock.wave,
        };
        Some(self.deck.iter().map(|d| d.pose(run)).collect())
    }

    /// Sets the poses at game time `now` (s): looped morphs always; the fittings' only for
    /// the player's boat (`player`: its fittings), whose pose wins over other units of the
    /// class.
    /// The towers' gun crews follow the lay of the unit's first gun of their type
    /// (`guns`: the model's gun rigs and their lays), else the gun's rest (0°).
    fn pose(
        &self,
        renderer: &mut Renderer,
        now: f64,
        player: Option<&FittingsPose>,
        guns: Option<(&[GunRig], &[Lay])>,
    ) {
        let deck = player.and_then(|f| self.deck_poses(f));
        for rig in &self.rigs {
            let pose = match rig.drive {
                Drive::Loop { phase } => rig.morph.looped(now + phase),
                Drive::Fitting { part, rig: r } => {
                    let Some(f) = player else { continue };
                    let (up, since) = f.state(part);
                    match self.fittings.get(r).and_then(|x| x.wave_time(up, since)) {
                        Some(t) => rig.morph.looped(t),
                        None => rig.morph.rest(),
                    }
                }
                Drive::Deck { figure, clip } => match &deck {
                    Some(poses) => match &poses[figure] {
                        DeckPose {
                            clip: Some(c),
                            body: Some(b),
                            ..
                        } if *c == clip => *b,
                        _ => continue,
                    },
                    // Below deck: the first clip's rig puts the stored body back.
                    None if player.is_some() && self.is_first_body(figure, clip) => {
                        rig.morph.rest()
                    }
                    None => continue,
                },
                Drive::Tower { tower } => {
                    let crew = &self.towers[tower];
                    let elevation = guns
                        .and_then(|(rigs, lays)| {
                            rigs.iter()
                                .zip(lays)
                                .find(|(r, _)| r.name.starts_with(&crew.gun))
                        })
                        // The round's kick, as the deck figures take it (`world::crew`).
                        .map_or(0.0, |(_, lay)| crew_elevation(lay));
                    rig.morph.pose_at(crew.time_at(elevation))
                }
                Drive::Gun { crew } => {
                    let c = &self.gun_crews[crew];
                    rig.morph.pose_at(c.crew.time_at(c.elevation(guns)))
                }
            };
            rig.pose(renderer, pose);
        }
    }

    /// Poses the looped morphs alone at game time `now` (s): models without fittings or
    /// deck crew (the lifeboat crews, `crate::hazards`).
    pub(crate) fn pose_loops(&self, renderer: &mut Renderer, now: f64) {
        self.pose(renderer, now, None, None);
    }

    /// Whether clip `clip` is the first of figure `figure` with a body.
    fn is_first_body(&self, figure: usize, clip: usize) -> bool {
        self.deck
            .get(figure)
            .is_some_and(|d| d.figure.clips.iter().position(|c| c.body.is_some()) == Some(clip))
    }

    /// Poses the instances of the deck figures' heads and headgear of the unit drawn from
    /// `first` on (`rest`: the model's instances at rest), on top of what moved them
    /// already (the crew raised by their fitting).
    pub(super) fn pose_deck_instances(
        &self,
        out: &mut [DrawInstance],
        first: usize,
        rest: &[DrawInstance],
        fittings: &FittingsPose,
    ) {
        let Some(poses) = self.deck_poses(fittings) else {
            return;
        };
        for (d, pose) in self.deck.iter().zip(&poses) {
            let motions = subtree_motions(&self.nodes, &self.worlds, d.figure.node, &pose.locals);
            for (node, motion) in motions {
                for &i in self.instances.get(node).map_or(&[][..], Vec::as_slice) {
                    if let (Some(o), Some(r)) = (out.get_mut(first + i), rest.get(i)) {
                        o.transform = o.transform * r.transform.inverse() * motion * r.transform;
                    }
                }
            }
        }
    }
}

impl MorphRigs {
    /// Whether the model has ship gun crews whose clips move instances (headgear).
    pub(super) fn has_gun_crew_instances(&self) -> bool {
        self.gun_crews.iter().any(|c| !c.tracks.is_empty())
    }

    /// Poses the instances the ship gun crews' node tracks move (the headgear), of the unit
    /// drawn from `first` on (`rest`: the model's instances at rest), at the clip time of
    /// each crew's mount's elevation (`guns`: the model's gun rigs and the unit's lays;
    /// `None`: 0°), on top of what turned them already (the mount's training).
    pub(super) fn pose_gun_crew_instances(
        &self,
        out: &mut [DrawInstance],
        first: usize,
        rest: &[DrawInstance],
        guns: Option<(&[GunRig], &[Lay])>,
    ) {
        for c in self.gun_crews.iter().filter(|c| !c.tracks.is_empty()) {
            let t = c.crew.time_at(c.elevation(guns));
            for (ct, motion) in c.tracks.iter().zip(c.motions(t)) {
                for &i in &ct.instances {
                    if let (Some(o), Some(r)) = (out.get_mut(first + i), rest.get(i)) {
                        o.transform = o.transform * r.transform.inverse() * motion * r.transform;
                    }
                }
            }
        }
    }
}

/// The bound node tracks of `crew` in node order (parents first), each with its driven
/// ancestor among the earlier ones, its rest transforms (`worlds`: the model's rest node
/// transforms) and the scene instances it moves: the parts at its node or below that no
/// later driven node takes.
fn crew_tracks(
    model: &Model,
    worlds: &[Mat4],
    crew: &GunCrew,
    parts: &[Range<usize>],
) -> Vec<CrewTrack> {
    let Some(binding) = &crew.binding else {
        return Vec::new();
    };
    let mut driven: Vec<(usize, usize, Mat4)> = binding
        .targets
        .iter()
        .zip(&binding.adjust)
        .enumerate()
        .filter_map(|(k, (t, a))| t.map(|node| (node, k, *a)))
        .collect();
    driven.sort_by_key(|d| d.0);
    driven.dedup_by_key(|d| d.0);
    let nodes: Vec<usize> = driven.iter().map(|d| d.0).collect();
    driven
        .iter()
        .enumerate()
        .filter_map(|(j, &(node, track, adjust))| {
            let rest = *worlds.get(node)?;
            let parent = model.nodes[node]
                .parent
                .and_then(|p| worlds.get(p).copied())
                .unwrap_or(Mat4::IDENTITY);
            let above = (0..j).rev().find(|&a| model.is_descendant(node, nodes[a]));
            // An instance belongs to the deepest driven node over it.
            let instances = model
                .parts
                .iter()
                .zip(parts)
                .filter(|(p, _)| {
                    model.is_descendant(p.node, node)
                        && !nodes[j + 1..]
                            .iter()
                            .any(|&n| model.is_descendant(p.node, n))
                })
                .flat_map(|(_, r)| r.clone())
                .collect();
            Some(CrewTrack {
                track,
                above,
                parent,
                inverse: rest.inverse(),
                adjust,
                instances,
            })
        })
        .collect()
}

/// What drives the morphs of a frame besides the units ([`World::pose_morphs`]).
#[derive(Debug, Clone, Copy)]
pub struct MorphDrive<'a> {
    /// The player's fittings (flag, deck crew).
    pub fittings: Option<&'a FittingsPose>,
    /// The guns' lays (the towers' gun crews).
    pub aims: Option<&'a GunAims>,
    /// Game time (s).
    pub now: f64,
}

impl World {
    /// Poses the morphing meshes of the units drawn this frame within [`MORPH_RANGE`] of
    /// the render origin at game time `drive.now` (s), the player's flag and deck crew
    /// from its fittings, the towers' gun crews from the guns' lays, the pennants flown,
    /// and blends them on the GPU ([`Renderer::apply_morphs`]). Returns the meshes blended.
    pub fn pose_morphs(
        &self,
        renderer: &mut Renderer,
        units: &[UnitView],
        poses: &[UnitPose],
        frame: &ViewFrame,
        drive: MorphDrive<'_>,
    ) -> usize {
        let MorphDrive {
            fittings,
            aims,
            now,
        } = drive;
        let player = fittings.map(|f| f.unit);
        // The player's boat last, so its fittings' poses win on the meshes it shares.
        let order = poses
            .iter()
            .filter(|p| Some(p.id) != player)
            .chain(poses.iter().filter(|p| Some(p.id) == player));
        for pose in order {
            let Some(unit) = opensh_sim::snapshot::unit_in(units, pose.id) else {
                continue;
            };
            if frame.hidden == Some(unit.id) {
                continue;
            }
            let Some(SlotState::Ready(m)) = self.state(unit) else {
                continue;
            };
            if m.morphs.is_empty()
                || pose_transform(pose, frame.origin)
                    .w_axis
                    .truncate()
                    .length()
                    > MORPH_RANGE
            {
                continue;
            }
            let theirs = fittings.filter(|f| f.unit == unit.id);
            let guns = aims
                .and_then(|a| a.of(unit.id))
                .map(|l| (m.guns.as_slice(), l));
            m.morphs.pose(renderer, now, theirs, guns);
        }
        self.hazards.pose_morphs(renderer, now);
        self.pennants.pose_morphs(renderer, now);
        renderer.apply_morphs()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Quat, Vec3};
    use opensh_assets::anim::{Clip, ClipBinding, Driver, Key, NodeTrack};
    use opensh_assets::model::{ModelNode, Part};

    /// A gun (0) with a crew dummy (1) whose figure's headgear (2) the clip tilts back 90°
    /// about x over 0.4 s.
    fn crew() -> (Model, GunCrew) {
        let node = |name: &str, parent, local| ModelNode {
            name: name.into(),
            parent,
            local,
        };
        let up = Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0));
        let mut model = Model {
            nodes: vec![
                node("40mmDouble", None, Mat4::IDENTITY),
                node("Dummy01_P_40mmD_AXA00", Some(0), up),
                node("<P_40mm_c_AXA00>", Some(1), up),
            ],
            ..Model::default()
        };
        model.parts.push(Part {
            name: "<P_40mm_c_AXA00>".into(),
            node: 2,
            transform: up * up,
            mesh: Arc::default(),
        });
        let mut track = NodeTrack::new("<P_40mm_c_AXA00>");
        track.rest_translation = Vec3::new(0.0, 1.0, 0.0);
        let r = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        track.rotations = vec![
            Key {
                time: 0.0,
                value: Quat::IDENTITY,
            },
            Key {
                time: 0.4,
                value: r,
            },
        ];
        let clip = Arc::new(Clip {
            name: "P_40mm_00".into(),
            source: "crew.dat".into(),
            tracks: vec![track],
            morphs: Vec::new(),
            unresolved: Vec::new(),
        });
        let range = Driver {
            min: -5.0,
            max: 75.0,
        };
        let binding = ClipBinding::new(&model, clip.clone(), 1, Some(range));
        let crew = GunCrew {
            gun: 0,
            node: 1,
            range,
            driver: range,
            clip,
            bodies: Vec::new(),
            binding,
        };
        (model, crew)
    }

    #[test]
    fn the_headgear_follows_the_gun_elevation() {
        let (model, crew) = crew();
        let worlds = super::super::node_transforms(&model);
        let parts: Vec<Range<usize>> = std::iter::once(0..1).collect();
        let tracks = crew_tracks(&model, &worlds, &crew, &parts);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].instances, [0]);
        let rig = GunCrewRig {
            crew,
            mount: None,
            tracks,
        };
        // Not laid: 0°, near the bottom of the range.
        assert_eq!(rig.elevation(None), 0.0);
        // At −5° the clip's first key: the rest pose, no motion.
        let low = rig.motions(rig.crew.time_at(-5.0));
        assert!(low[0].abs_diff_eq(Mat4::IDENTITY, 1e-5), "{:?}", low[0]);
        // At 75° the last key: the headgear tilted 90° about x at its own origin.
        let high = rig.motions(rig.crew.time_at(75.0));
        let rest = worlds[2];
        let posed = high[0] * rest;
        let want = worlds[1]
            * Mat4::from_rotation_translation(
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                Vec3::new(0.0, 1.0, 0.0),
            );
        assert!(posed.abs_diff_eq(want, 1e-5), "{posed:?} vs {want:?}");
    }

    #[test]
    fn a_gun_crew_clip_replaces_the_figures_own_loop() {
        let morph = Arc::new(MeshMorph {
            name: "P_40mm_00".into(),
            data: Arc::new(opensh_assets::morph::MorphData {
                keys: Vec::new(),
                frames: Vec::new(),
                bounds: opensh_core::bounds::Aabb::new(Vec3::ZERO, Vec3::ONE),
                stored_frames: 0,
            }),
            remap: Arc::from(Vec::<u32>::new()),
        });
        let rig = |drive, meshes: &[usize]| MorphRig {
            morph: morph.clone(),
            drive,
            meshes: meshes.iter().map(|&m| (m, Vec::new())).collect(),
            handle: None,
            targets: Vec::new(),
        };
        let mut rigs = MorphRigs {
            rigs: vec![
                rig(Drive::Loop { phase: 0.0 }, &[3]),
                rig(Drive::Loop { phase: 0.5 }, &[4]),
                rig(Drive::Tower { tower: 0 }, &[5]),
            ],
            ..MorphRigs::default()
        };
        rigs.push_replacing_loops(rig(Drive::Gun { crew: 0 }, &[3, 5]));
        let left: Vec<(Drive, usize)> =
            rigs.rigs.iter().map(|r| (r.drive, r.meshes[0].0)).collect();
        assert_eq!(
            left,
            [
                (Drive::Loop { phase: 0.5 }, 4),
                (Drive::Tower { tower: 0 }, 5),
                (Drive::Gun { crew: 0 }, 3),
            ],
            "the loop on the crew's mesh goes, other drives stay"
        );
    }

    #[test]
    fn the_crew_takes_the_rounds_kick() {
        let lay = Lay {
            elevation: 30f64.to_radians(),
            recoil: super::super::guns::Recoil {
                share: 1.0,
                back: 0.2,
            },
            ..Lay::default()
        };
        let e = crew_elevation(&lay);
        assert!((f64::from(e) - (30.0 + super::super::guns::CREW_KICK_DEGREES)).abs() < 1e-4);
        assert_eq!(crew_elevation(&Lay::default()), 0.0);
    }
}
