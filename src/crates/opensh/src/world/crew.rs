//! Crew figures on the player's boat (`documentation/rendering/animation-crew.md`, "Crew figures"): the
//! bridge watch (lookouts and the watch officer at the conning tower's sockets) and the gun
//! crews (at the gun mounts' sockets, posed by the gun's lay), shown only while the boat is
//! surfaced, as many as the simulation has men in the bridge, deck-gun and flak
//! compartments, and only within [`CREW_RANGE`] of the camera. Figures whose socket is at
//! the camera (the player's own place on the bridge) are hidden; at a gun station (F10,
//! F11) the whole crew of the mount looked from and any figure close in front of the
//! camera are hidden too, so the sight and the view stay clear (the observed stations show
//! no man in view); at the bridge, the binoculars and the UZO the men standing in the eye's
//! way ([`in_the_eyes_way`]).
//!
//! The figures are built once per boat model from the type's first roster (the
//! simulation's men have no looks) with every socket filled, uploaded as their own scene,
//! and each frame posed and appended to the world's draw list. They react to the cues
//! [`cues`] derives from the simulation (the same cues drive the room's crew indoors); the
//! loader's reload clip starts when his gun's reload ends (the gun's `anm_reload` names his
//! socket, `GunAims::reloads_of`). With crew life (the OpenSH+ extra `crew_life`,
//! [`Crews::set_life`]) men the crew page sends up or down walk between the hatch area (the
//! middle of the bridge seats) and their seats; without it they appear and go there. The bridge
//! watch sweeps the sectors the data gives each post, turns to a contact the boat gains and
//! scans again when it is lost, and stands at the conning tower's storm sockets while the
//! bridge is in a storm (the snapshot's `PlayerView::bridge_storm`; each man moves at the
//! end of a clip, `CrewSet::set_storm`). The figures advance from the game alone, never
//! from the camera; the camera decides which of them are drawn and, with the view setting
//! "crew look at you" ([`Crews::set_attention`]), feeds the viewer attention: the men's eyes
//! turn to the view and a man looked at takes his graph's `Camera` branches
//! (`CrewSet::attend`; presentation only, never recorded with the cues).

pub mod cues;

use opensh_core::angle::compass_degrees;
use std::sync::Arc;

use anyhow::Result;
use glam::{Mat4, Vec3};
use opensh_assets::crew::{
    self, CrewCues, CrewFigure, CrewKit, CrewSet, CrewSocket, CrewTimeline, Station,
};
use opensh_assets::{AssetCache, FEW_MODELS_CACHE_BYTES, Model};
use opensh_audio::speaker::SpeechPlayer;
use opensh_render::import::{CrewInstances, SceneImporter};
use opensh_render::{DrawInstance, Renderer, SceneDesc, SceneUpload, UploadedScene};
use opensh_sim::SimEvent;
use opensh_sim::UnitId;
use opensh_sim::crew::CrewView;
use opensh_sim::snapshot::{Snapshot, UnitView};
use opensh_vfs::Vfs;

use super::guns::{CREW_KICK_DEGREES, GunAims, GunRig, Lay, ReloadClip};
use super::{World, pose_transform};
use crate::view::{ViewFrame, ViewMode};
use opensh_sim::pose::UnitPose;

/// Figures are drawn when the camera is within this distance of the boat (m). *Our choice*:
/// a man is a few pixels tall beyond it.
pub const CREW_RANGE: f64 = 400.0;
/// A figure whose socket is this close to the camera (m) is the player's own (hidden).
const OWN_PLACE: f32 = 0.8;
/// At a gun station, a figure whose centre is this close in front of the camera (m) is
/// hidden (*our choice*: the next mount's crew a few metres ahead would fill the view).
const GUN_VIEW_CLEAR: f32 = 6.0;

/// At the bridge stations, a man whose post is this close to the eye (m, horizontally) is
/// in the eye's near field ([`in_the_eyes_way`]): every post of the bridge watch is.
pub const BRIDGE_NEAR: f32 = 4.0;
/// At the bridge stations (F4 and its binoculars, the UZO), a man whose post lies within
/// this angle (degrees) of the eye's rest line ahead stands in the player's way and is not
/// drawn ([`in_the_eyes_way`]). *Our choice*: the original's bridge view has the UZO clear
/// in the middle and the watch officer at its left edge, 32° off the line on the stock
/// type VIIC (observed in the original stock game); the type II and some mod towers put a
/// man's post almost straight ahead of the eye (stock type IID: the officer 7° off).
pub const BRIDGE_FRONT_DEGREES: f32 = 20.0;
/// At the bridge stations, a man whose post is this close to the eye (m, horizontally)
/// and within 45° of the line ahead stands at the player's shoulder, in his way
/// ([`in_the_eyes_way`]). *Our choice*: the stock type VIIC's watch officer, shown at the
/// left edge in the original, stands 0.77 m off at 32°; the mod towers' bow lookouts 0.45–
/// 0.73 m off at 33–42° would sweep their binoculars across the UZO.
pub const BRIDGE_SHOULDER: f32 = 0.75;
/// At the bridge stations, a man whose post is this close to the eye (m, horizontally, any
/// side) stands where the player stands ([`in_the_eyes_way`]; GWX's type IID puts its
/// port lookout 0.30 m beside the eye). *Our choice.*
pub const BRIDGE_OWN_PLACE: f32 = 0.5;

/// Whether a figure standing at `post` (boat space) is kept out of a bridge station's view
/// from `eye` (boat space; the station looks ahead along −Z at rest). At the bridge and the
/// UZO ([`ViewMode::Bridge`], [`ViewMode::Uzo`]): a man whose post is within
/// [`BRIDGE_NEAR`] of the eye and [`BRIDGE_FRONT_DEGREES`] of the line ahead, at the
/// player's shoulder ([`BRIDGE_SHOULDER`]) or on his own place ([`BRIDGE_OWN_PLACE`]).
/// Through the UZO or the binoculars (`optic`): every man within [`BRIDGE_NEAR`] (*our
/// choice*: a man a metre from an optic would fill it; the bridge's optics show the sea,
/// not the cap of a man beside the player). Static per post and station, so nobody blinks
/// out while the player looks round or the man turns; the camera still never feeds the
/// crew's state.
pub fn in_the_eyes_way(mode: ViewMode, optic: bool, eye: Vec3, post: Vec3) -> bool {
    if !matches!(mode, ViewMode::Bridge | ViewMode::Uzo) {
        return false;
    }
    let d = post - eye;
    let flat = glam::Vec2::new(d.x, d.z);
    if flat.length() > BRIDGE_NEAR {
        return false;
    }
    if optic || flat.length() < BRIDGE_OWN_PLACE {
        return true;
    }
    let off = d.x.abs().atan2(-d.z);
    off < BRIDGE_FRONT_DEGREES.to_radians()
        || (off < std::f32::consts::FRAC_PI_4 && flat.length() < BRIDGE_SHOULDER)
}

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
    /// The game's cues for the figures, recorded every frame.
    timeline: CrewTimeline,
    instances: CrewInstances,
    scene: UploadedScene,
    posed: Vec<DrawInstance>,
}

/// Figures built on a worker ([`Crews::prepare_job`]) for [`Crews::begin_prepared`].
pub struct PreparedCrew {
    kit: CrewKit,
    cache: AssetCache,
    unit: UnitId,
    model: String,
    sockets: Arc<CrewSockets>,
    built: Result<(CrewSet, CrewInstances, SceneUpload)>,
}

impl std::fmt::Debug for PreparedCrew {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreparedCrew")
            .field("model", &self.model)
            .finish_non_exhaustive()
    }
}

/// Figures waiting for their upload ([`Crews::upload_step`]).
struct PendingCrew {
    unit: UnitId,
    model: String,
    sockets: Arc<CrewSockets>,
    crew: CrewSet,
    instances: CrewInstances,
    upload: SceneUpload,
}

/// The player's boat's crew's frame ([`Crews::draw_player`]): the snapshot, the units'
/// poses, the guns' lay and the shown time.
#[derive(Clone, Copy)]
pub struct PlayerFrame<'a> {
    /// The snapshot.
    pub snap: &'a Snapshot,
    /// The units' poses.
    pub poses: &'a [UnitPose],
    /// The guns' lay.
    pub guns: &'a GunAims,
    /// The shown time.
    pub time: f64,
}

impl std::fmt::Debug for PlayerFrame<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerFrame")
            .field("time", &self.time)
            .finish_non_exhaustive()
    }
}

/// The player's boat's outdoor crew.
#[derive(Default)]
pub struct Crews {
    kit: CrewKit,
    cache: AssetCache,
    boat: Option<BoatCrew>,
    /// Figures built behind the loading screen, waiting for their upload.
    pending: Option<PendingCrew>,
    /// The simulation's events and state for the crew.
    tracker: cues::CueTracker,
    /// The speakers' mouths.
    lips: cues::SpeechLips,
    /// This frame's cues ([`Crews::frame_cues`]).
    cues: CrewCues,
    /// The time compression is above the data's `CharacterAnim` ([`Crews::set_quick`]): the
    /// men's clips play out and their graphs move on without new clips
    /// ([`CrewCues::quick`]).
    quick: bool,
    /// The player's bridge is in a storm (the snapshot's `PlayerView::bridge_storm`, taken
    /// by [`Crews::draw_player`] and [`Crews::record_player`]).
    storm: bool,
    /// Crew life is on (the game's `crew_life` switch, [`Crews::set_life`]).
    life: bool,
    /// The view setting "crew look at you" is off ([`Crews::set_attention`]).
    attention_off: bool,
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
    /// Game time (seconds).
    pub time: f64,
}

impl Crews {
    /// Whether the time compression is above the data's `CharacterAnim` (`above`, set by
    /// the window each frame before [`Self::frame_cues`]). Above it the crew's cues say so
    /// ([`CrewCues::quick`], outside and in the rooms): each man's clip runs to its end on
    /// the game clock and holds its last pose, and his graph moves on with its clip
    /// starts, interrupts and voice lines done at once. Recorded with the cues, so a crew
    /// caught up later runs the same ticks.
    pub fn set_quick(&mut self, above: bool) {
        self.quick = above;
        self.cues.quick = above;
    }

    /// Crew life (the game's fidelity switch `crew_life`, an OpenSH+ extra; off by default):
    /// the cues say so ([`CrewCues::life`], outside and in the rooms, recorded with the other
    /// cues): men walk to and from their seats, tired men play their clips slower and the
    /// faces show the moods. Off, men appear and go at their seats, clips play at speed 1 and
    /// faces follow the graphs alone.
    pub fn set_life(&mut self, on: bool) {
        self.life = on;
        self.cues.life = on;
    }

    /// The view setting "crew look at you" (on by default): the men's eyes turn to the view
    /// and the graphs' `Camera` condition holds for a man the view looks at
    /// ([`attend`]). Off, the eyes look ahead and nobody is looked at.
    pub fn set_attention(&mut self, on: bool) {
        self.attention_off = !on;
    }

    /// Takes in a batch of simulation events (orders, shocks, hits, shots).
    pub fn on_events(&mut self, events: &[SimEvent], snap: &Snapshot) {
        let player = snap.player.as_ref().and_then(|p| {
            let u = snap.unit(p.id)?;
            Some((p.id, u.position))
        });
        self.tracker.on_events(events, player);
        self.tracker.on_contacts(events, snap);
    }

    /// The port the boat lies in (`None`: at sea): the bridge watch stands idle there and
    /// turns to no contact (`cues::CueTracker::set_harbour`).
    pub fn set_harbour(&mut self, harbour: Option<cues::Harbour>) {
        self.tracker.set_harbour(harbour);
    }

    /// The officer whose menu the HUD shows (`None`: none): its opening and closing
    /// reach the crew and the rooms' props as the data's orders
    /// (`cues::CueTracker::set_officer`).
    pub fn set_officer(&mut self, officer: Option<opensh_ui::hud::Officer>) {
        self.tracker.set_officer(officer);
    }

    /// The crew's reaction clocks (saved with a patrol, `crate::saves::save_crew`).
    pub fn tracker(&self) -> &cues::CueTracker {
        &self.tracker
    }

    /// The crew's reaction clocks, to restore them from a save.
    pub fn tracker_mut(&mut self) -> &mut cues::CueTracker {
        &mut self.tracker
    }

    /// Takes the voice lines the figures' graphs said (`PlayPhrase`), with their stations.
    pub fn take_phrases(&mut self) -> Vec<(Station, String)> {
        self.boat
            .as_mut()
            .map_or_else(Vec::new, |b| b.crew.take_phrases())
    }

    /// Seconds the watch officer on the bridge needs after a report before his next: his
    /// graph's clips (he turns back and raises his binoculars). 0 with nobody there.
    pub fn watch_rest(&self) -> f64 {
        self.boat
            .iter()
            .flat_map(|b| &b.crew.figures)
            .filter(|f| f.station == Station::WatchOfficer)
            .map(opensh_assets::crew::CrewFigure::rest_after_report)
            .fold(0.0, f64::max)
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
        self.cues.quick = self.quick;
        self.cues.life = self.life;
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

    /// The CPU half of [`Self::prepare`] for the player's boat, as a job for a worker
    /// thread behind the loading screen (`crate::preload`): it reads the data under
    /// `roots`, builds the figures and prepares their upload. The kit and cache go with the
    /// job; hand its result to [`Self::begin_prepared`]. `None` when there is nothing to
    /// build for `boat` (no boat: call [`Self::prepare`]; the same boat; no sockets).
    pub fn prepare_job(
        &mut self,
        roots: Vec<std::path::PathBuf>,
        world: &World,
        boat: &UnitView,
    ) -> Option<impl FnOnce() -> PreparedCrew + Send + 'static> {
        if self
            .boat
            .as_ref()
            .is_some_and(|b| b.unit == boat.id && *b.model == *boat.model)
        {
            return None;
        }
        let sockets = world.crew_sockets(boat)?;
        let mut kit = std::mem::take(&mut self.kit);
        let mut cache = std::mem::take(&mut self.cache);
        let (unit, model) = (boat.id, boat.model.to_string());
        Some(move || {
            let built = Vfs::shared(roots)
                .map_err(anyhow::Error::from)
                .and_then(|vfs| {
                    let (crew, instances, scene) =
                        Self::build_figures(&vfs, &mut kit, &mut cache, &model, &sockets);
                    let upload = SceneUpload::prepare(scene)?;
                    Ok((crew, instances, upload))
                });
            PreparedCrew {
                kit,
                cache,
                unit,
                model,
                sockets,
                built,
            }
        })
    }

    /// Takes back the kit and cache of a [`Self::prepare_job`] and keeps its figures for
    /// [`Self::upload_step`] (the boat's old figures are released then).
    pub fn begin_prepared(&mut self, prepared: PreparedCrew) {
        self.kit = prepared.kit;
        self.cache = prepared.cache;
        match prepared.built {
            Ok((crew, instances, upload)) => {
                self.pending = Some(PendingCrew {
                    unit: prepared.unit,
                    model: prepared.model,
                    sockets: prepared.sockets,
                    crew,
                    instances,
                    upload,
                });
            }
            Err(e) => tracing::warn!("crew of {}: {e:#}", prepared.model),
        }
    }

    /// Uploads the figures of [`Self::begin_prepared`] for about `budget` (at least one
    /// step); true once they are in (or nothing waits).
    pub fn upload_step(&mut self, renderer: &mut Renderer, budget: std::time::Duration) -> bool {
        let Some(mut p) = self.pending.take() else {
            return true;
        };
        match renderer.step_scene_upload(&mut p.upload, budget) {
            Ok((Some(scene), _)) => {
                self.release(renderer);
                p.instances.bind(&scene.meshes);
                self.boat = Some(BoatCrew {
                    unit: p.unit,
                    model: p.model,
                    sockets: p.sockets,
                    posed: scene.instances.clone(),
                    crew: p.crew,
                    timeline: CrewTimeline::default(),
                    instances: p.instances,
                    scene,
                });
                true
            }
            Ok((None, _)) => {
                self.pending = Some(p);
                false
            }
            Err(e) => {
                tracing::warn!("crew of {}: {e:#}", p.model);
                true
            }
        }
    }

    /// The figures of `model` at `sockets`, their instances and scene (the CPU half of a
    /// build; any thread).
    fn build_figures(
        vfs: &Vfs,
        kit: &mut CrewKit,
        cache: &mut AssetCache,
        model: &str,
        sockets: &CrewSockets,
    ) -> (CrewSet, CrewInstances, SceneDesc) {
        let label = crew::roster_label_of_model(model);
        let roster = label
            .map(|l| crew::read_roster(vfs, &crew::roster_path(l, 1)))
            .unwrap_or_default();
        cache.set_capacity(FEW_MODELS_CACHE_BYTES, FEW_MODELS_CACHE_BYTES);
        let mut crew = kit.crew_on(vfs, cache, &sockets.sockets, &roster, |_| true);
        // Built: the parsed files and decoded textures go (the figures hold theirs).
        *cache = cache.fork();
        crew.face_watch(&sockets.rest);
        let mut importer = SceneImporter::new();
        let instances = CrewInstances::add(&mut importer, &crew);
        tracing::info!(
            "crew of {model}: {} figures, crew assets {:.1} MB",
            crew.figures.len(),
            kit.bytes() as f64 / 1e6
        );
        (crew, instances, importer.finish())
    }

    fn build(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        boat: &UnitView,
        sockets: Arc<CrewSockets>,
    ) -> Result<BoatCrew> {
        let (crew, mut instances, desc) =
            Self::build_figures(vfs, &mut self.kit, &mut self.cache, &boat.model, &sockets);
        let scene = renderer.upload_scene(&desc)?;
        instances.bind(&scene.meshes);
        Ok(BoatCrew {
            unit: boat.id,
            model: boat.model.to_string(),
            sockets,
            posed: scene.instances.clone(),
            crew,
            timeline: CrewTimeline::default(),
            instances,
            scene,
        })
    }

    /// The player's boat's crew for one frame: builds the figures when the boat changes,
    /// then poses and appends them to `out` (nothing without a player boat).
    pub fn draw_player(
        &mut self,
        renderer: &mut Renderer,
        vfs: &Vfs,
        world: &World,
        at: PlayerFrame,
        frame: &ViewFrame,
        out: &mut Vec<DrawInstance>,
    ) {
        let PlayerFrame {
            snap,
            poses,
            guns,
            time,
        } = at;
        let Some(p) = &snap.player else {
            self.release(renderer);
            return;
        };
        let (Some(boat), Some(pose)) = (snap.unit(p.id), poses.iter().find(|q| q.id == p.id))
        else {
            return;
        };
        self.prepare(renderer, vfs, world, Some(boat));
        self.storm = p.bridge_storm;
        let input = CrewInput {
            boat,
            pose,
            surfaced: p.surfaced,
            crew: p.crew.as_ref(),
            guns: Some(guns),
            time,
        };
        self.draw(renderer, world, &input, frame, out);
    }

    /// Records the frame for the player's bridge watch and gun crews ([`Self::record`])
    /// while no view shows the world (a room, a full-screen page): no posing or mesh
    /// writes; [`Self::draw_player`] brings them up to the game's time when seen again.
    pub fn record_player(
        &mut self,
        snap: &Snapshot,
        poses: &[UnitPose],
        guns: &GunAims,
        time: f64,
    ) {
        let Some(p) = &snap.player else { return };
        let (Some(boat), Some(pose)) = (snap.unit(p.id), poses.iter().find(|q| q.id == p.id))
        else {
            return;
        };
        self.storm = p.bridge_storm;
        self.record(&CrewInput {
            boat,
            pose,
            surfaced: p.surfaced,
            crew: p.crew.as_ref(),
            guns: Some(guns),
            time,
        });
    }

    /// Frees the uploaded figures.
    pub fn release(&mut self, renderer: &mut Renderer) {
        if let Some(b) = self.boat.take() {
            renderer.release_scene(b.scene);
        }
    }

    /// Records this frame's game for the figures (every frame, drawn or not): the cues, who
    /// should be at his seat and which bridge set stands the watch (the storm set while the
    /// player's bridge is in a storm, `CrewSet::set_storm`), at the input's game time.
    /// Cheap: no animation; the figures are brought up to the game's time when they are
    /// drawn ([`Self::draw`]), so they show what the game has them doing whatever the
    /// camera did before.
    pub fn record(&mut self, input: &CrewInput<'_>) {
        let Some(b) = self.boat.as_mut() else { return };
        if b.unit != input.boat.id {
            return;
        }
        // As many figures per compartment as it has men (in socket order); the bridge
        // watch walks to and from its seats, gun crews turn with their gun and appear.
        let manned = match input.crew {
            Some(c) => b.crew.manned(&CrewCues {
                men: cues::men(c),
                ..CrewCues::default()
            }),
            None => b.crew.manned(&self.cues),
        };
        b.crew.set_storm(self.storm, input.time);
        b.timeline.record(input.time, &self.cues, &manned);
        // Events are recorded once.
        self.cues.orders.clear();
        self.cues.shock = None;
        self.cues.collision = false;
        self.cues.outcome = None;
    }

    /// Records the frame ([`Self::record`]); when the figures are seen (surfaced, the boat
    /// not hidden, within [`CREW_RANGE`]) brings them up to the game's time, writes their
    /// bodies and faces and appends the visible ones to `out`. Figures not seen do no
    /// animation work. The camera decides which figures are drawn (and the player's own
    /// place) and gives the viewer attention ([`attend`]), never part of the recorded cues.
    pub fn draw(
        &mut self,
        renderer: &mut Renderer,
        world: &World,
        input: &CrewInput<'_>,
        frame: &ViewFrame,
        out: &mut Vec<DrawInstance>,
    ) {
        self.record(input);
        let time = input.time;
        let Some(b) = self.boat.as_mut() else { return };
        if b.unit != input.boat.id || !input.surfaced || frame.hidden == Some(b.unit) {
            return;
        }
        let at = input.pose.position - frame.origin;
        let camera = frame.camera.position.as_dvec3();
        if camera.distance(at) > CREW_RANGE {
            return;
        }
        let guns = MountClocks {
            rigs: world.gun_rigs(input.boat),
            lays: input.guns.and_then(|g| g.of(input.boat.id)),
            reloads: input.guns.and_then(|g| g.reloads_of(input.boat.id)),
            time,
        };
        let rigs = guns.rigs;
        let names = &b.sockets.sockets;
        let name = |f: &CrewFigure| names.get(f.socket).map(|s| s.name.as_str());
        bring_up(
            &mut b.crew,
            &mut b.timeline,
            &b.sockets.rest,
            time,
            &self.cues,
            |f| mount_turn(&guns, name(f), f).1,
        );
        let transform = pose_transform(input.pose, frame.origin);
        let eye = frame.camera.position;
        let rest = &b.sockets.rest;
        // A figure's socket now (boat → world, walking and the gun's turn).
        let socket = |f: &CrewFigure| -> Option<Mat4> {
            boat_socket(rest, f, mount_turn(&guns, None, f).0).map(|m| transform * m)
        };
        let view = (!self.attention_off).then(|| (frame.camera.position, frame.camera.forward()));
        attend(&mut b.crew, time, view, socket);
        // At a gun station: the mount looked from (the rig standing nearest the camera).
        let at_gun = matches!(frame.mode, ViewMode::DeckGun | ViewMode::Flak);
        let own_mount = at_gun
            .then(|| {
                rigs.iter()
                    .enumerate()
                    .map(|(i, r)| (i, transform.transform_point3(r.pivot()).distance(eye)))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(i, _)| i)
            })
            .flatten();
        let forward = frame.camera.forward();
        // The eye in boat space, for the men in its way at the bridge stations.
        let boat_eye = transform.inverse().transform_point3(eye);
        let place = |f: &CrewFigure| {
            if !f.walk.shown() {
                return None;
            }
            let world = socket(f)?;
            if world.w_axis.truncate().distance(eye) < OWN_PLACE {
                return None;
            }
            if let Some(post) = rest.get(f.socket)
                && in_the_eyes_way(frame.mode, frame.optic, boat_eye, post.w_axis.truncate())
            {
                return None;
            }
            if at_gun {
                if own_mount.is_some_and(|m| rigs.get(m).is_some_and(|r| r.carries(f.node))) {
                    return None;
                }
                let to = world.transform_point3(crew::figure_centre(f)) - eye;
                if to.length() < GUN_VIEW_CLEAR && to.dot(forward) > 0.0 {
                    return None;
                }
            }
            Some(world)
        };
        b.instances.update(&b.crew, place, &mut b.posed);
        b.instances.flush(&b.crew, renderer);
        out.extend_from_slice(&b.posed);
    }
}

/// Brings outdoor figures (sockets `rest`, boat space) up to game time `time` from their
/// recorded cues (`timeline`: walks, graphs, clips; a gun crew's clip at `value`, its gun's
/// lay) and poses them there (`cues`: this frame's, for the faces). Takes nothing of the
/// view: the camera never feeds the recorded crew (`instructions/code-conventions.md`); the
/// viewer attention comes after, outside the timeline ([`attend`]).
fn bring_up(
    crew: &mut CrewSet,
    timeline: &mut CrewTimeline,
    rest: &[Mat4],
    time: f64,
    cues: &CrewCues,
    value: impl Fn(&CrewFigure) -> Option<f32>,
) {
    let seat = |f: &CrewFigure| -> Option<Vec3> {
        (f.driver.is_none())
            .then(|| rest.get(f.socket).map(|m| m.w_axis.truncate()))
            .flatten()
    };
    timeline.catch_up(crew, time, seat, None, value);
    timeline.pose(crew, time, cues);
}

/// The viewer attention of the drawn figures at game time `time` (after they were posed):
/// `view` the drawn view's eye and direction (world space; `None`: the setting "crew look at
/// you" off), `socket` a figure's socket in the world. Presentation only: the crew's
/// recorded cues ([`CrewTimeline`]) never see it (`CrewSet::attend`).
fn attend(
    crew: &mut CrewSet,
    time: f64,
    view: Option<(Vec3, Vec3)>,
    socket: impl Fn(&CrewFigure) -> Option<Mat4>,
) {
    crew.attend(time, |f| {
        let (eye, forward) = view?;
        crew::eyes::Viewer::in_socket(socket(f)?, eye, forward)
    });
}

/// A boat's gun rigs with their lays and reload clips, at the figures' time (seconds of
/// simulation time).
struct MountClocks<'a> {
    rigs: &'a [GunRig],
    lays: Option<&'a [Lay]>,
    reloads: Option<&'a [ReloadClip]>,
    time: f64,
}

/// The gun turn carrying a figure's socket (named `socket`), and the controlling value of
/// its clip: bearing for a clip over a full turn, else elevation, kicked up by
/// [`CREW_KICK_DEGREES`] × the share of the barrel's recoil still to run after a round
/// (degrees); the loader's reload clip (`…_fire`): seconds since the gun's last reload
/// ended when the gun's `anm_reload` names his socket (the clip plays once from its start),
/// else none (the clip stays at its end: a gun whose data names no reload clip has none).
fn mount_turn(guns: &MountClocks<'_>, socket: Option<&str>, f: &CrewFigure) -> (Mat4, Option<f32>) {
    let Some(lays) = guns.lays else {
        return (Mat4::IDENTITY, None);
    };
    for (mount, (rig, lay)) in guns.rigs.iter().zip(lays).enumerate() {
        if rig.carries(f.node) {
            if f.fire {
                let reload = guns.reloads.and_then(|r| r.get(mount));
                let since = reload
                    .zip(socket)
                    .and_then(|(r, s)| r.seconds(s, guns.time));
                return (rig.transforms(*lay).0, since);
            }
            let value = f.driver.map(|d| {
                if d.max.max(d.min) > 90.0 {
                    compass_degrees(lay.train) as f32
                } else {
                    let kick = CREW_KICK_DEGREES * lay.recoil.share;
                    (lay.elevation.to_degrees() + kick) as f32
                }
            });
            return (rig.transforms(*lay).0, value);
        }
    }
    (Mat4::IDENTITY, None)
}

/// A figure's socket in boat space: its rest socket turned with its gun (`turn`) and moved
/// along its walk.
fn boat_socket(rest: &[Mat4], f: &CrewFigure, turn: Mat4) -> Option<Mat4> {
    let r = *rest.get(f.socket)?;
    let p = r.w_axis.truncate();
    Some(Mat4::from_translation(f.position(p) - p) * turn * r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::guns::Recoil;
    use opensh_assets::anim::Driver;
    use opensh_assets::crew::sample;
    use opensh_assets::{ModelNode, Turret};

    /// The loader's clip starts at the end of the gun's reload, on the socket the gun
    /// names only; a gunner's elevation clip jolts up with the round's recoil.
    #[test]
    fn the_loader_clip_starts_at_the_reload_end_and_gunners_jolt_with_the_round() {
        let node = |name: &str, parent: Option<usize>| ModelNode {
            name: name.into(),
            parent,
            local: Mat4::IDENTITY,
        };
        let model = Model {
            nodes: vec![
                node("cfg#M01", None),
                node("Gun_Rotation", Some(0)),
                node("Gun_Body", Some(1)),
                node("DMY_Loader", Some(1)),
            ],
            turrets: vec![Turret {
                name: "Deck".into(),
                root: 0,
                train: 1,
                barrel: Some(2),
                traverse: (0.0, 360.0),
                traverse_speed: 10.0,
                elevation: (-10.0, 30.0),
                elevation_speed: 10.0,
                muzzles: Vec::new(),
                fire: 2,
                muzzle_offsets: Vec::new(),
                wreck: None,
            }],
            ..Model::default()
        };
        let rigs = GunRig::of(&model, &[]);
        let mut loader = sample::figure(Some(Driver { min: 0.0, max: 1.0 }), true);
        loader.node = 3;
        let reloads = [ReloadClip {
            node: Some("dmy_loader".into()),
            at: Some(10.0),
        }];
        let lays = [Lay::default()];
        let at = |time: f64| MountClocks {
            rigs: &rigs,
            lays: Some(&lays),
            reloads: Some(&reloads),
            time,
        };
        let value = |time: f64, socket: &str| mount_turn(&at(time), Some(socket), &loader).1;
        assert_eq!(value(9.0, "DMY_Loader"), None, "before the reload ends");
        assert_eq!(value(10.0, "DMY_Loader"), Some(0.0));
        assert_eq!(value(11.5, "DMY_Loader"), Some(1.5));
        assert_eq!(
            value(11.5, "DMY_Other"),
            None,
            "the gun names another socket"
        );
        // A gunner's elevation clip: laid at 10°, half the recoil still to run.
        let mut gunner = sample::figure(
            Some(Driver {
                min: -10.0,
                max: 30.0,
            }),
            false,
        );
        gunner.node = 3;
        let lays = [Lay {
            elevation: 10f64.to_radians(),
            recoil: Recoil {
                share: 0.5,
                back: 0.2,
            },
            ..Lay::default()
        }];
        let guns = MountClocks {
            lays: Some(&lays),
            ..at(0.0)
        };
        let v = mount_turn(&guns, None, &gunner).1.expect("a value");
        assert!(
            (v - (10.0 + 0.5 * CREW_KICK_DEGREES as f32)).abs() < 1e-4,
            "{v}"
        );
    }

    /// The bridge watch is a function of the game, never of the camera: crews recording
    /// the same game, one drawn every frame, one drawn now and then (the camera far off
    /// or the boat hidden in between) and one drawn only at the end, show every man in the
    /// same clip and pose at the same boat-space place at the end, while men come up
    /// through the hatch and an order interrupts. Not drawn, they do no animation work.
    #[test]
    fn deck_crew_state_does_not_follow_the_camera() {
        let rest = [
            Mat4::from_translation(Vec3::new(0.5, 0.0, 1.0)),
            Mat4::from_translation(Vec3::new(-0.5, 0.0, 2.0)),
        ];
        let set = || CrewSet {
            figures: (0..2)
                .map(|k| {
                    let mut f = sample::figure(None, false);
                    (f.socket, f.node) = (k, k);
                    f
                })
                .collect(),
        };
        let mut crews: [(CrewSet, CrewTimeline); 3] =
            std::array::from_fn(|_| (set(), CrewTimeline::default()));
        const FRAMES: u32 = 150;
        for i in 0..FRAMES {
            let time = 50.0 + f64::from(i) / 30.0;
            let manned = if i < 30 { [true, false] } else { [true, true] };
            let mut cues = CrewCues {
                life: true,
                ..CrewCues::default()
            };
            if i == 140 {
                cues.orders.push(crew::CrewOrder {
                    name: "CrashDive".into(),
                    group: "AnyManeuver",
                    value: None,
                });
            }
            for (k, (c, timeline)) in crews.iter_mut().enumerate() {
                timeline.record(time, &cues, &manned);
                let drawn = k == 0 || (k == 1 && i % 7 == 0) || i + 1 == FRAMES;
                if drawn {
                    bring_up(c, timeline, &rest, time, &cues, |_| None);
                }
                if k == 2 && i + 2 == FRAMES {
                    assert_eq!(timeline.work(), crew::CrewWork::default());
                }
            }
        }
        type Man = (Option<String>, bool, Vec<Mat4>, Option<Mat4>);
        let state = |c: &CrewSet| -> Vec<Man> {
            c.figures
                .iter()
                .map(|f| {
                    (
                        f.playing().map(str::to_string),
                        f.walk.shown(),
                        f.part_transforms().collect(),
                        boat_socket(&rest, f, Mat4::IDENTITY),
                    )
                })
                .collect()
        };
        let seen = state(&crews[0].0);
        assert_eq!(
            seen[0].0.as_deref(),
            Some("dive"),
            "the order reached the men"
        );
        assert!(seen[1].1, "the second man came up");
        assert_eq!(state(&crews[1].0), seen);
        assert_eq!(state(&crews[2].0), seen);
    }

    /// The viewer attention never reaches the recorded cues: a bridge crew looked at every
    /// frame and one with the setting off record the same timeline, and the men looked at
    /// turn their eyes to the view within their limits.
    #[test]
    fn attention_is_not_recorded_and_the_setting_turns_it_off() {
        let rest = [Mat4::from_translation(Vec3::new(0.5, 0.0, 1.0))];
        let set = || CrewSet {
            figures: vec![sample::figure(None, false)],
        };
        let mut on = (set(), CrewTimeline::default());
        let mut off = (set(), CrewTimeline::default());
        let world = Mat4::from_translation(Vec3::new(10.0, 2.0, -5.0));
        let socket = |f: &CrewFigure| boat_socket(&rest, f, Mat4::IDENTITY).map(|m| world * m);
        let eye = world.transform_point3(Vec3::new(0.5, -4.5, 1.0));
        let view = (
            eye,
            (world.transform_point3(Vec3::new(0.5, 0.0, 1.0)) - eye).normalize(),
        );
        for i in 0..60 {
            let time = 20.0 + f64::from(i) / 30.0;
            let cues = CrewCues::default();
            for (crew, timeline, v) in [
                (&mut on.0, &mut on.1, Some(view)),
                (&mut off.0, &mut off.1, None),
            ] {
                timeline.record(time, &cues, &[true]);
                bring_up(crew, timeline, &rest, time, &cues, |_| None);
                attend(crew, time, v, socket);
            }
        }
        assert!(on.0.figures[0].runner.attention.looked_at, "looked at");
        assert!(!off.0.figures[0].runner.attention.looked_at);
        assert_eq!(format!("{:?}", on.1), format!("{:?}", off.1));
    }
}
