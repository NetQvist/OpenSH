//! Morphing meshes on the world's models (`documentation/rendering/animation.md`, "Vertex
//! morphs"): the ships' and harbours' flags, pennants, sails and figures that wave by their
//! file's own morph, played in a loop on game time; the packs' boat flag that waves once
//! raised (its fitting's hold loop, [`opensh_assets::fittings::FittingWave`]); OAE's crew on
//! deck playing their graphs ([`opensh_assets::deck_crew`]: the body's morph here, the
//! head's tracks on the instances, `MorphRigs::pose_deck_instances`).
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
use opensh_assets::morph::{MeshMorph, MorphPose};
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
                        .map_or(0.0, |(_, lay)| {
                            // The round's kick, as the deck figures take it (`world::crew`).
                            let kick = super::guns::CREW_KICK_DEGREES * lay.recoil.share;
                            (lay.elevation.to_degrees() + kick) as f32
                        });
                    rig.morph.pose_at(crew.time_at(elevation))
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
