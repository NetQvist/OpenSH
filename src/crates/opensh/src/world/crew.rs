//! Crew figures on the player's boat (`documentation/rendering/animation.md`, "Crew figures"): the
//! bridge watch (lookouts and the watch officer at the conning tower's sockets) and the gun
//! crews (at the gun mounts' sockets, posed by the gun's lay), shown only while the boat is
//! surfaced, as many as the simulation has men in the bridge, deck-gun and flak
//! compartments, and only within [`CREW_RANGE`] of the camera. Figures whose socket is at
//! the camera (the player's own place on the bridge) are hidden.
//!
//! The figures are built once per boat model from the type's first roster (the
//! simulation's men have no looks) with every socket filled, uploaded as their own scene,
//! and each frame posed and appended to the world's draw list. They react to the cues
//! [`cues`] derives from the simulation (the same cues drive the room's crew indoors); the
//! loaders' firing cycle follows their gun's last shot. Men the crew page sends up or down
//! walk between the hatch area (the middle of the bridge seats) and their seats; lookouts
//! turn to a contact the boat gains in their quarter; the eyes of a man the player looks
//! at follow him.

pub mod cues;

use std::sync::Arc;

use anyhow::Result;
use glam::{Mat4, Vec3};
use opensh_assets::crew::{self, CrewCues, CrewFigure, CrewKit, CrewSet, CrewSocket, Station};
use opensh_assets::{AssetCache, Model};
use opensh_audio::speaker::SpeechPlayer;
use opensh_render::import::{CrewInstances, SceneImporter};
use opensh_render::{DrawInstance, Renderer, UploadedScene};
use opensh_sim::SimEvent;
use opensh_sim::UnitId;
use opensh_sim::crew::CrewView;
use opensh_sim::snapshot::{Snapshot, UnitView};
use opensh_vfs::Vfs;

use super::guns::GunAims;
use super::{World, pose_transform};
use crate::view::ViewFrame;
use opensh_sim::pose::UnitPose;

/// Figures are drawn when the camera is within this distance of the boat (m). *Our choice*:
/// a man is a few pixels tall beyond it.
pub const CREW_RANGE: f64 = 400.0;
/// A figure whose socket is this close to the camera (m) is the player's own (hidden).
const OWN_PLACE: f32 = 0.8;

/// The crew sockets of a model and their rest transforms (model space).
#[derive(Debug, Clone, Default)]
pub struct CrewSockets {
    /// Sockets (`Model::crew_sockets`).
    pub sockets: Vec<CrewSocket>,
    /// Rest transform of each socket (model space).
    pub rest: Vec<Mat4>,
}

impl CrewSockets {
    /// The outdoor sockets of a unit model (bridge and guns).
    pub fn of(model: &Model) -> Self {
        let rest = crew::socket_transforms(model);
        let (sockets, rest) = model
            .crew_sockets
            .iter()
            .cloned()
            .zip(rest)
            .filter(|(s, _)| !s.station.interior())
            .unzip();
        CrewSockets { sockets, rest }
    }
}

/// The figures of one boat model, uploaded.
struct BoatCrew {
    unit: UnitId,
    model: String,
    sockets: Arc<CrewSockets>,
    crew: CrewSet,
    instances: CrewInstances,
    scene: UploadedScene,
    posed: Vec<DrawInstance>,
}

/// The player's boat's outdoor crew.
#[derive(Default)]
pub struct Crews {
    kit: CrewKit,
    cache: AssetCache,
    boat: Option<BoatCrew>,
    /// Running time of the clips (seconds).
    time: f64,
    /// The simulation's events and state for the crew.
    tracker: cues::CueTracker,
    /// The speakers' mouths.
    lips: cues::SpeechLips,
    /// This frame's cues ([`Crews::frame_cues`]).
    cues: CrewCues,
}

impl std::fmt::Debug for Crews {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Crews")
            .field("figures", &self.boat.as_ref().map(|b| b.crew.figures.len()))
            .finish_non_exhaustive()
    }
}

/// One frame's input to [`Crews::draw`].
#[derive(Debug, Clone, Copy)]
pub struct CrewInput<'a> {
    /// The player's boat.
    pub boat: &'a UnitView,
    /// Its pose.
    pub pose: &'a UnitPose,
    /// Surfaced (bridge and guns manned only then).
    pub surfaced: bool,
    /// The boat's crew (men per compartment); `None`: the men of the cues
    /// ([`CrewCues::men`]; none there: every post manned).
    pub crew: Option<&'a CrewView>,
    /// The gun mounts' lays.
    pub guns: Option<&'a GunAims>,
    /// Seconds since the previous frame.
    pub dt: f64,
}

impl Crews {
    /// Takes in a batch of simulation events (orders, shocks, hits, shots).
    pub fn on_events(&mut self, events: &[SimEvent], snap: &Snapshot) {
        let player = snap.player.as_ref().and_then(|p| {
            let u = snap.units.get(p.id.index()).filter(|u| u.id == p.id)?;
            Some((p.id, u.position))
        });
        self.tracker.on_events(events, player);
        // Contacts the boat gains, for the bridge watch: bearing from the bow.
        let Some(p) = snap.player.as_ref() else {
            return;
        };
        let Some(me) = snap.units.get(p.id.index()).filter(|u| u.id == p.id) else {
            return;
        };
        for e in events {
            if let opensh_sim::SimEventKind::ContactGained { observer, target } = e.kind
                && observer == p.id
                && let Some(t) = snap.units.get(target.index()).filter(|u| u.id == target)
            {
                let bearing = opensh_sim::ai::bearing_of(t.position - me.position);
                self.tracker
                    .on_contact(crate::periscope::relative_bearing(bearing, me.heading));
            }
        }
    }

    /// Takes the voice lines the figures' graphs said (`PlayPhrase`), with their stations.
    pub fn take_phrases(&mut self) -> Vec<(Station, String)> {
        self.boat
            .as_mut()
            .map_or_else(Vec::new, |b| b.crew.take_phrases())
    }

    /// The crew's cues for this frame (events since the last frame, the boat's state, who
    /// speaks); also kept for [`Crews::draw_player`]. Give them to the room's crew too.
    pub fn frame_cues(
        &mut self,
        vfs: &Vfs,
        dt: f64,
        snap: &Snapshot,
        speech: Option<&SpeechPlayer>,
    ) -> CrewCues {
        let speaking = speech.map_or_else(Vec::new, |s| self.lips.speaking(vfs, s));
        self.cues = self.tracker.frame(dt, snap, speaking);
        self.cues.clone()
    }

    /// Builds and uploads the figures when the player's boat model changes; drops them
    /// when there is no boat.
    pub fn prepare(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        world: &World,
        boat: Option<&UnitView>,
    ) {
        let Some(boat) = boat else {
            self.release(renderer);
            return;
        };
        if self
            .boat
            .as_ref()
            .is_some_and(|b| b.unit == boat.id && *b.model == *boat.model)
        {
            return;
        }
        let Some(sockets) = world.crew_sockets(boat) else {
            return;
        };
        self.release(renderer);
        match self.build(renderer, vfs, boat, sockets) {
            Ok(b) => self.boat = Some(b),
            Err(e) => tracing::warn!("crew of {}: {e:#}", boat.model),
        }
    }

    fn build(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        boat: &UnitView,
        sockets: Arc<CrewSockets>,
    ) -> Result<BoatCrew> {
        let label = crew::roster_label_of_model(&boat.model);
        let roster = label
            .map(|l| crew::read_roster(vfs, &crew::roster_path(l, 1)))
            .unwrap_or_default();
        let crew = self
            .kit
            .crew_on(vfs, &mut self.cache, &sockets.sockets, &roster, |_| true);
        let mut importer = SceneImporter::new();
        let mut instances = CrewInstances::add(&mut importer, &crew);
        let scene = renderer.upload_scene(&importer.finish())?;
        instances.bind(&scene.meshes);
        tracing::info!(
            "crew of {}: {} figures, crew assets {:.1} MB",
            boat.model,
            crew.figures.len(),
            self.kit.bytes() as f64 / 1e6
        );
        Ok(BoatCrew {
            unit: boat.id,
            model: boat.model.to_string(),
            sockets,
            posed: scene.instances.clone(),
            crew,
            instances,
            scene,
        })
    }

    /// The player's boat's crew for one frame: builds the figures when the boat changes,
    /// then poses and appends them to `out` (nothing without a player boat).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_player(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        world: &World,
        snap: &Snapshot,
        poses: &[UnitPose],
        guns: &GunAims,
        frame: &ViewFrame,
        dt: f64,
        out: &mut Vec<DrawInstance>,
    ) {
        let Some(p) = &snap.player else {
            self.release(renderer);
            return;
        };
        let (Some(boat), Some(pose)) = (
            snap.units.get(p.id.index()).filter(|u| u.id == p.id),
            poses.iter().find(|q| q.id == p.id),
        ) else {
            return;
        };
        self.prepare(renderer, vfs, world, Some(boat));
        let input = CrewInput {
            boat,
            pose,
            surfaced: p.surfaced,
            crew: p.crew.as_ref(),
            guns: Some(guns),
            dt,
        };
        self.draw(renderer, world, &input, frame, out);
    }

    /// Frees the uploaded figures.
    pub fn release(&mut self, renderer: &mut Renderer) {
        if let Some(b) = self.boat.take() {
            renderer.release_scene(b.scene);
        }
    }

    /// Poses the figures, writes their bodies and faces and appends the visible ones to
    /// `out`.
    pub fn draw(
        &mut self,
        renderer: &mut Renderer,
        world: &World,
        input: &CrewInput<'_>,
        frame: &ViewFrame,
        out: &mut Vec<DrawInstance>,
    ) {
        if input.dt.is_finite() {
            self.time += input.dt.clamp(0.0, 1.0);
        }
        let Some(b) = self.boat.as_mut() else { return };
        if b.unit != input.boat.id || !input.surfaced || frame.hidden == Some(b.unit) {
            return;
        }
        let at = input.pose.position - frame.origin;
        let camera = frame.camera.position.as_dvec3();
        if camera.distance(at) > CREW_RANGE {
            return;
        }
        let rigs = world.gun_rigs(input.boat);
        let lays = input.guns.and_then(|g| g.of(input.boat.id));
        // The gun turn carrying a figure's socket, and the controlling value of its clip
        // (bearing for a clip over a full turn, else elevation; degrees).
        let tracker = &self.tracker;
        let turn = |f: &CrewFigure| -> (Mat4, Option<f32>) {
            let Some(lays) = lays else {
                return (Mat4::IDENTITY, None);
            };
            for (mount, (rig, lay)) in rigs.iter().zip(lays).enumerate() {
                if rig.carries(f.node) {
                    // The loader: seconds since the mount's last shot (mount = rig order,
                    // Likely the simulation's mount index).
                    if f.fire {
                        let shot = u8::try_from(mount).ok().and_then(|m| tracker.since_shot(m));
                        return (rig.transforms(*lay).0, shot);
                    }
                    let value = f.driver.map(|d| {
                        if d.max.max(d.min) > 90.0 {
                            lay.train.to_degrees().rem_euclid(360.0) as f32
                        } else {
                            lay.elevation.to_degrees() as f32
                        }
                    });
                    return (rig.transforms(*lay).0, value);
                }
            }
            (Mat4::IDENTITY, None)
        };
        let transform = pose_transform(input.pose, frame.origin);
        let eye = frame.camera.position;
        let rest = &b.sockets.rest;
        // As many figures per compartment as it has men (in socket order); the bridge
        // watch walks to and from its seats, gun crews turn with their gun and appear.
        let manned = match input.crew {
            Some(c) => b.crew.manned(&CrewCues {
                men: cues::men(c),
                ..CrewCues::default()
            }),
            None => b.crew.manned(&self.cues),
        };
        let seat = |f: &CrewFigure| -> Option<Vec3> {
            (f.driver.is_none())
                .then(|| rest.get(f.socket).map(|m| m.w_axis.truncate()))
                .flatten()
        };
        b.crew.walk(input.dt, &manned, seat, None);
        // A figure's socket now (boat → world, walking and the gun's turn).
        let socket = |f: &CrewFigure| -> Option<Mat4> {
            let r = *rest.get(f.socket)?;
            let p = r.w_axis.truncate();
            Some(transform * Mat4::from_translation(f.walk.position(p) - p) * turn(f).0 * r)
        };
        for f in &mut b.crew.figures {
            let Some(m) = socket(f) else { continue };
            let at = m.transform_point3(crew::figure_centre(f));
            f.runner.camera = f.walk.shown() && opensh_render::interior::watched(&frame.camera, at);
            f.eye_target = Some(m.inverse().transform_point3(eye));
        }
        b.crew.update(self.time, &self.cues, |f| turn(f).1);
        // Events are seen by one update only.
        self.cues.orders.clear();
        self.cues.shock = None;
        self.cues.collision = false;
        self.cues.contact = None;
        let place = |f: &CrewFigure| {
            if !f.walk.shown() {
                return None;
            }
            let world = socket(f)?;
            (world.w_axis.truncate().distance(eye) >= OWN_PLACE).then_some(world)
        };
        b.instances.update(&b.crew, place, &mut b.posed);
        b.instances.flush(&b.crew, renderer);
        out.extend_from_slice(&b.posed);
    }
}
