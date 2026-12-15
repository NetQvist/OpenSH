//! Submarine interiors on screen (`documentation/rendering/interiors.md`, "Interiors").
//!
//! Two layers:
//! - Renderer input ([`InteriorFrame`], set with [`crate::Renderer::set_interior`]): while set,
//!   frames are drawn as an interior: no sun, sky, sea, terrain, weather or outdoor effects;
//!   the room's lamps light it as point lights, glows take the room's light colour and a
//!   room fog darkens the far end.
//! - The adapter from an `opensh-assets` [`Interior`] ([`InteriorView`]): builds the room's
//!   scene once, then per frame poses the gauges and hanging items from an
//!   [`InteriorState`], tilts the room with the hull, turns glows to the camera and returns
//!   the camera, lighting and lamps of the frame. [`InteriorCamera`] is the look-around
//!   from the room's fixed eye points. Crew figures stand at the room's sockets
//!   ([`InteriorView::with_crew`]; the game's cues and the hull recorded every frame by
//!   [`InteriorView::record`], shown or not, and the crew and the hanging items brought up
//!   to the game's time only when the room is drawn, `opensh_assets::crew::CrewTimeline`;
//!   never from the camera; bodies and faces written by [`InteriorView::flush_crew`];
//!   hidden from their own station's camera, the only thing the camera decides about
//!   them).
//!
//! Like `import`, this is the only place besides `import` that knows asset types.

use glam::{Mat4, Quat, Vec3};
use opensh_assets::crew::{CrewCues, CrewFigure, CrewSet, CrewTimeline, CrewWork};
use opensh_assets::interior::{Eye, HullAttitude, Interior, InteriorPose, InteriorState};

use crate::camera::Camera;
use crate::import::{CrewInstances, ModelInstances, SceneImporter};
use crate::renderer::DrawInstance;
use crate::scene::{Background, Lighting, SceneDesc};
use crate::sinking::MAX_SHIP_LIGHTS;

/// Most lamps lighting a frame (the nearest are kept); shared with the fires' light list.
pub const MAX_INTERIOR_LAMPS: usize = MAX_SHIP_LIGHTS;

/// A point light of a room.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InteriorLamp {
    /// World position (m).
    pub position: Vec3,
    /// Radiant intensity (linear RGB, relative units; irradiance = intensity / d², d ≥ 1 m).
    pub intensity: Vec3,
}

/// The room fog: linear in the distance from the camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InteriorFog {
    /// Fog colour (linear RGB, as lit).
    pub color: Vec3,
    /// Distance where the fog starts (m).
    pub near: f32,
    /// Distance where it reaches `max` (m).
    pub far: f32,
    /// Largest share of the fog colour (0..1).
    pub max: f32,
}

/// Interior input of the renderer for the following frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InteriorFrame<'a> {
    /// Lamps (the nearest [`MAX_INTERIOR_LAMPS`] to the camera are used).
    pub lamps: &'a [InteriorLamp],
    /// Multiplies materials' emissive colour (glows take the room's light colour).
    pub glow: Vec3,
    /// Room fog.
    pub fog: Option<InteriorFog>,
    /// Ambient light that the baked light maps do not shape, as a share of the frame's
    /// ambient (lifts the corners the maps leave black; [`InteriorLook::fill`]).
    pub fill: f32,
    /// Fixed exposure while indoors (replaces the auto-exposure; `None` keeps it).
    pub exposure: Option<f32>,
}

/// The renderer's copy of an [`InteriorFrame`].
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct InteriorMode {
    pub lamps: Vec<InteriorLamp>,
    pub glow: Vec3,
    pub fog: Option<InteriorFog>,
    pub fill: f32,
    pub exposure: Option<f32>,
}

impl InteriorMode {
    pub fn from_frame(f: &InteriorFrame<'_>) -> Self {
        InteriorMode {
            lamps: f.lamps.to_vec(),
            glow: f.glow,
            fog: f.fog,
            fill: f.fill,
            exposure: f.exposure,
        }
    }

    /// The lamps nearest to `eye`, at most [`MAX_INTERIOR_LAMPS`].
    pub fn nearest_lamps(&self, eye: Vec3) -> Vec<InteriorLamp> {
        let mut lamps = self.lamps.clone();
        lamps.sort_by(|a, b| {
            a.position
                .distance_squared(eye)
                .total_cmp(&b.position.distance_squared(eye))
        });
        lamps.truncate(MAX_INTERIOR_LAMPS);
        lamps
    }
}

/// Look-around at a room's fixed eye points: which eye, where the player looks, zoom; or
/// the room's free camera ([`Self::free`]), which moves through the room.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InteriorCamera {
    /// Index into [`Interior::eyes`].
    pub eye: usize,
    /// Turn from the eye's rest direction about the room's up axis, radians (positive = to
    /// the left). The free camera: from the room's −Z.
    pub yaw: f32,
    /// Look up (positive) or down from the rest direction, radians. The free camera: from
    /// level.
    pub pitch: f32,
    /// The free camera's eye in room space (`None`: at the eye point).
    pub position: Option<Vec3>,
    /// Zoom factor (1 = the eye's field of view, the widest).
    pub zoom: f32,
    /// How much of the hull's roll and pitch the view follows (0 = the head stays level and
    /// the room tilts on screen; 1 = the head moves with the room).
    pub hull_follow: f32,
}

impl InteriorCamera {
    /// Narrowest zoom (*our choice*; the data gives the interior cameras no zoom levels):
    /// a gauge across the room comes up readable, short of the periscope's and the
    /// binoculars' magnifications (the observer, 2026-12-13).
    pub const MAX_ZOOM: f32 = 3.0;
    /// Widest zoom: the eye's own field, the whole room (the default view is the widest).
    pub const MIN_ZOOM: f32 = 1.0;
    /// The steps `Cam_zoom_cycle` (Tab) goes through (*our choice*).
    pub const ZOOM_STEPS: [f32; 3] = [1.0, 1.75, 3.0];
    /// Pitch limit when the eye has none, degrees.
    pub const DEFAULT_PITCH_LIMIT: f32 = 89.0;

    /// At eye `eye`, looking along its rest direction.
    pub fn new(eye: usize) -> Self {
        InteriorCamera {
            eye,
            yaw: 0.0,
            pitch: 0.0,
            position: None,
            zoom: 1.0,
            hull_follow: 0.3,
        }
    }

    /// The free camera at `position` (room space) looking along `forward`; `eye` is the
    /// eye point it started at (its hidden crew are shown again).
    pub fn free(eye: usize, position: Vec3, forward: Vec3) -> Self {
        let f = forward.try_normalize().unwrap_or(Vec3::NEG_Z);
        let limit = Self::DEFAULT_PITCH_LIMIT.to_radians();
        InteriorCamera {
            yaw: (-f.x).atan2(-f.z),
            pitch: f.y.clamp(-1.0, 1.0).asin().clamp(-limit, limit),
            position: Some(position),
            ..Self::new(eye)
        }
    }

    /// Whether this is the free camera.
    pub fn is_free(&self) -> bool {
        self.position.is_some()
    }

    /// The free camera's view direction, right and up in room space (`None` at an eye
    /// point).
    pub fn free_axes(&self) -> Option<(Vec3, Vec3, Vec3)> {
        self.position?;
        let r = Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch);
        Some((r * Vec3::NEG_Z, r * Vec3::X, Vec3::Y))
    }
    /// Moves to another eye, looking along its rest direction (zoom kept).
    pub fn switch_to(&mut self, eye: usize) {
        self.eye = eye;
        self.yaw = 0.0;
        self.pitch = 0.0;
        self.position = None;
    }

    /// Turns the view by `d_yaw` (positive left) and `d_pitch` (positive up) radians, within
    /// the eye's limits (mouse look: pass pixels times a sensitivity).
    pub fn look(&mut self, d_yaw: f32, d_pitch: f32, eye: &Eye) {
        self.set_look(self.yaw + d_yaw, self.pitch + d_pitch, eye);
    }

    /// Sets the view direction, clamped to the eye's limits (the free camera: all round,
    /// up and down to [`Self::DEFAULT_PITCH_LIMIT`]).
    pub fn set_look(&mut self, yaw: f32, pitch: f32, eye: &Eye) {
        let limit = Self::DEFAULT_PITCH_LIMIT;
        let p = if self.is_free() {
            glam::Vec2::new(-limit, limit)
        } else {
            eye.pitch_limits
                .unwrap_or(glam::Vec2::new(-limit, limit))
                .clamp(glam::Vec2::splat(-limit), glam::Vec2::splat(limit))
        };
        self.pitch = pitch.clamp(p.x.to_radians(), p.y.to_radians());
        let yaw_limits = if self.is_free() { None } else { eye.yaw_limits };
        self.yaw = match yaw_limits {
            Some(y) => yaw.clamp(y.x.to_radians(), y.y.to_radians()),
            None => {
                (yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI
            }
        };
    }

    /// The next of [`Self::ZOOM_STEPS`] above the current zoom, back to the widest after
    /// the last (`Cam_zoom_cycle`, Tab).
    pub fn cycle_zoom(&mut self) {
        self.zoom = Self::ZOOM_STEPS
            .into_iter()
            .find(|&z| z > self.zoom + 1e-3)
            .unwrap_or(Self::ZOOM_STEPS[0]);
    }

    /// The next of [`Self::ZOOM_STEPS`] above (`step` > 0) or below the current zoom, held
    /// at the first and last (`Cam_zoom_in` / `Cam_zoom_out`).
    pub fn step_zoom(&mut self, step: i32) {
        let next = match step.signum() {
            1 => Self::ZOOM_STEPS.into_iter().find(|&z| z > self.zoom + 1e-3),
            -1 => Self::ZOOM_STEPS
                .into_iter()
                .rev()
                .find(|&z| z < self.zoom - 1e-3),
            _ => None,
        };
        if let Some(z) = next {
            self.zoom = z;
        }
    }

    /// Multiplies the zoom by `factor` (mouse wheel), within the limits.
    pub fn zoom_by(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.0 {
            self.zoom = (self.zoom * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        }
    }
}

/// Tunables of the interior look (our choices; the data has the colours, not the levels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InteriorLook {
    /// Ambient light = room colour × this (the baked light maps carry the lamps' light).
    pub ambient: f32,
    /// Share of the ambient that reaches a surface whatever its light map says (added to
    /// the light map's level): the dark corners keep their texture instead of going black.
    pub fill: f32,
    /// Lamp radiant intensity = room colour × this.
    pub lamp: f32,
    /// Glow colour = room colour (normalised) × this.
    pub glow: f32,
    /// Edge of a lamp's glow sprite in metres where the data gives it no glow (*our
    /// choice*, sized to the glows seen round the original's lamps).
    pub halo_size: f32,
    /// Largest fog share.
    pub fog_max: f32,
    /// Fog colour = the data's colour × this, tinted and dimmed with the room light (night,
    /// flicker) relative to the day light. The inverse of the fixed exposure shows the fog
    /// colour on screen as stored.
    pub fog_level: f32,
    /// Near plane in metres (smaller than the data's 0.1 so close instruments stay whole).
    pub near: f32,
    /// Far plane in metres.
    pub far: f32,
    /// Auto-exposure compensation for interiors, EV (the rooms are dim; the outdoor default
    /// would light them like day); used only without a fixed [`Self::exposure`].
    pub exposure_compensation_ev: f32,
    /// Fixed exposure indoors (`None`: the auto-exposure). With the ambient at about 1 a
    /// light-mapped wall then shows its texture × its light map as stored, as the
    /// original's rooms look (no adaptation: a dim corner stays dim, the night room dark red).
    pub exposure: Option<f32>,
}

impl Default for InteriorLook {
    fn default() -> Self {
        InteriorLook {
            ambient: 2.2,
            fill: 0.01,
            lamp: 0.35,
            glow: 1.0,
            halo_size: 0.45,
            fog_max: 1.0,
            fog_level: 1.0 / INTERIOR_EXPOSURE,
            near: 0.05,
            far: 150.0,
            exposure_compensation_ev: -1.0,
            exposure: Some(INTERIOR_EXPOSURE),
        }
    }
}

/// One frame's input to [`InteriorView::prepare`].
#[derive(Debug, Clone, Copy)]
pub struct InteriorInput<'a> {
    /// Gauge values.
    pub state: &'a InteriorState,
    /// The hull's roll and pitch.
    pub hull: HullAttitude,
    /// Eye and look direction.
    pub camera: &'a InteriorCamera,
    /// Night lighting (the room's night colour: red in stock).
    pub night: bool,
    /// Game time (seconds): the crew and the hanging items are shown as the game has them
    /// then.
    pub time: f64,
    /// Light level multiplier (1 = normal; see `Interior::flicker_level` for damage
    /// flicker).
    pub light_level: f32,
}

/// What a frame of the interior needs besides its instances.
#[derive(Debug, Clone, PartialEq)]
pub struct PreparedInterior {
    /// The view.
    pub camera: Camera,
    /// Lighting for the [`crate::FrameDesc`] (no sun; ambient from the room colour).
    pub lighting: Lighting,
    /// Lamps in world space.
    pub lamps: Vec<InteriorLamp>,
    /// Glow colour.
    pub glow: Vec3,
    /// Room fog.
    pub fog: Option<InteriorFog>,
    /// Unshaped ambient share ([`InteriorLook::fill`]).
    pub fill: f32,
    /// Fixed exposure ([`InteriorLook::exposure`]).
    pub exposure: Option<f32>,
    /// Suggested auto-exposure compensation (EV) while indoors
    /// ([`InteriorLook::exposure_compensation_ev`]).
    pub exposure_compensation_ev: f32,
}

impl PreparedInterior {
    /// The renderer input for [`crate::Renderer::set_interior`].
    pub fn frame(&self) -> InteriorFrame<'_> {
        InteriorFrame {
            lamps: &self.lamps,
            glow: self.glow,
            fog: self.fog,
            fill: self.fill,
            exposure: self.exposure,
        }
    }
}

/// A room ready to draw: its scene (upload once), the pose and the per-frame update.
#[derive(Debug)]
pub struct InteriorView {
    interior: Interior,
    pose: InteriorPose,
    instances: ModelInstances,
    /// Billboard parts and the local normal of their quad.
    billboards: Vec<(usize, Vec3)>,
    /// Look tunables.
    pub look: InteriorLook,
    /// Crew figures at the room's sockets ([`InteriorView::with_crew`]).
    crew: CrewSet,
    crew_instances: CrewInstances,
    /// The game's cues for the crew, recorded every frame ([`InteriorView::record`]).
    timeline: CrewTimeline,
    /// The latest cues (the faces: who speaks, moods).
    crew_cues: CrewCues,
    /// The lamps' glow sprites.
    halos: Vec<HaloSprite>,
    /// The instances of the switched parts (`Interior::switches`: indicator bulbs, gauge
    /// glass).
    switched: Vec<SwitchedInstance>,
}

/// An instance of a part whose material follows a state of the boat.
#[derive(Debug, Clone)]
struct SwitchedInstance {
    /// Index into the instances.
    instance: usize,
    /// Index into `Interior::switches`.
    switch: usize,
    /// Per state, the scene material drawn.
    materials: Vec<usize>,
    /// The same, uploaded ([`InteriorView::bind`]); empty before.
    handles: Vec<crate::MaterialHandle>,
}

impl InteriorView {
    /// The view and the room's scene (upload it with [`crate::Renderer::upload_scene`] and
    /// pass the uploaded instances to [`InteriorView::prepare`]).
    pub fn new(interior: Interior) -> (Self, SceneDesc) {
        Self::with_crew(interior, CrewSet::default())
    }

    /// Like [`InteriorView::new`], with crew figures standing at the room's sockets
    /// (`opensh_assets::crew::CrewKit::crew_for` on the room's model). After the upload,
    /// pass the uploaded scene to [`InteriorView::bind`]. A figure is hidden from the
    /// cameras the room's `HideObj` lists give its socket (the player's own station).
    pub fn with_crew(mut interior: Interior, crew: CrewSet) -> (Self, SceneDesc) {
        // The room's repeated pieces (equal meshes of their own in the data) are drawn
        // instanced.
        let mut importer = SceneImporter::sharing_geometry();
        // The room's materials come first: scene material `i` is the model's material `i`.
        let instances = importer.add_model(&interior.model, Mat4::IDENTITY);
        let first_crew_material = importer.material_count();
        let crew_instances = CrewInstances::add(&mut importer, &crew);
        let billboards = interior
            .billboards
            .iter()
            .filter_map(|&p| {
                let mesh = &interior.model.parts.get(p)?.mesh;
                let n = mesh.normals.iter().copied().sum::<Vec3>().try_normalize()?;
                Some((p, n))
            })
            .collect();
        let pose = InteriorPose::new(&interior);
        let interior_light = room_light_level(&interior.model);
        let mut scene = importer.finish();
        light_crew_like_room(&mut scene, first_crew_material, &interior_light);
        let halos = add_halos(&mut scene, &interior.lamps);
        let switched = switched_instances(&interior, &instances, &scene);
        // The room's images went into `scene` (for the GPU); nothing reads the decoded
        // copies afterwards, so the room does not keep them (`documentation/architecture.md`,
        // "Memory").
        for m in &mut interior.model.materials {
            m.base_texture = None;
            m.light_map = None;
        }
        (
            InteriorView {
                interior,
                pose,
                instances,
                billboards,
                look: InteriorLook::default(),
                crew,
                crew_instances,
                timeline: CrewTimeline::default(),
                crew_cues: CrewCues::default(),
                halos,
                switched,
            },
            scene,
        )
    }

    /// The room.
    pub fn interior(&self) -> &Interior {
        &self.interior
    }

    /// The crew figures.
    pub fn crew(&self) -> &CrewSet {
        &self.crew
    }

    /// Takes the uploaded scene's handles: the meshes of the crew's bodies and faces, the
    /// materials of the switched parts' states (call once after the upload).
    pub fn bind(&mut self, uploaded: &crate::UploadedScene) {
        self.crew_instances.bind(&uploaded.meshes);
        for s in &mut self.switched {
            s.handles = s
                .materials
                .iter()
                .filter_map(|&m| uploaded.materials.get(m).copied())
                .collect();
            if s.handles.len() != s.materials.len() {
                s.handles.clear();
            }
        }
    }

    /// Records the game at game time `time`, every frame whether the room is shown or
    /// not: what the crew reacts to (the boat's state, orders, shocks, who speaks, the
    /// living men; events are recorded once) and the hull's attitude. Cheap: no animation;
    /// [`InteriorView::prepare`] brings the room up to the game's time when it is drawn.
    pub fn record(&mut self, time: f64, cues: &CrewCues, hull: HullAttitude) {
        self.pose.record_hull(time, hull);
        if !self.crew.figures.is_empty() {
            let wanted = self.crew.manned(cues);
            self.timeline.record(time, cues, &wanted);
            self.crew_cues = cues.clone();
        }
    }

    /// Animation work done so far: the crew's ticks and poses, the pendulum steps.
    pub fn work(&self) -> (CrewWork, u64) {
        (self.timeline.work(), self.pose.pendulum_steps())
    }

    /// Writes the crew's posed bodies and faces into their meshes (after `prepare`, before
    /// the frame is drawn). Returns the number of meshes written.
    pub fn flush_crew(&mut self, renderer: &mut crate::Renderer) -> usize {
        self.crew_instances.flush(&self.crew, renderer)
    }

    /// Draws the switched parts (bulbs, gauge glass) with their state's material.
    fn switch_materials(&self, state: &InteriorState, instances: &mut [DrawInstance]) {
        for s in &self.switched {
            let (Some(switch), Some(d)) = (
                self.interior.switches.get(s.switch),
                instances.get_mut(s.instance),
            ) else {
                continue;
            };
            if let Some(&h) = s.handles.get(switch.state(state)) {
                d.material = h;
            }
        }
    }

    /// Takes the voice lines the crew's graphs said (`PlayPhrase`: the planesman's cheer),
    /// with their stations.
    pub fn take_crew_phrases(&mut self) -> Vec<(opensh_assets::crew::Station, String)> {
        self.crew.take_phrases()
    }

    /// The eye of a camera, falling back to the first.
    fn eye(&self, camera: &InteriorCamera) -> Option<&Eye> {
        self.interior
            .eyes
            .get(camera.eye)
            .or(self.interior.eyes.first())
    }

    /// Room → world: the hull's tilt about the room's origin. A fixed pivot, not the eye:
    /// the room and its crew stand where the hull puts them wherever the camera is (the
    /// eye rides along, [`Self::camera`]).
    fn room_to_world(hull: HullAttitude) -> Mat4 {
        Mat4::from_quat(hull.rotation())
    }

    /// The camera for an eye and look direction, the hull tilted by `hull`.
    pub fn camera(&self, camera: &InteriorCamera, hull: HullAttitude) -> Camera {
        let (mut position, mut base, mut fov_y) = match self.eye(camera) {
            Some(e) => (e.position(), e.rotation(), e.fov_y()),
            None => (Vec3::ZERO, Quat::IDENTITY, 60f32.to_radians()),
        };
        if let Some(p) = camera.position {
            position = p;
            base = Quat::IDENTITY;
            if let Some(f) = &self.interior.free_camera {
                fov_y = f.fov_y();
            }
        }
        let look = Quat::from_rotation_y(camera.yaw) * base * Quat::from_rotation_x(camera.pitch);
        let follow = Quat::IDENTITY.slerp(hull.rotation(), camera.hull_follow.clamp(0.0, 1.0));
        let zoom = camera
            .zoom
            .clamp(InteriorCamera::MIN_ZOOM, InteriorCamera::MAX_ZOOM);
        Camera {
            position: Self::room_to_world(hull).transform_point3(position),
            rotation: (follow * look).normalize(),
            fov_y: 2.0 * ((fov_y * 0.5).tan() / zoom).atan(),
            near: self.look.near,
            far: self.look.far,
        }
    }

    /// Poses the room for a frame and writes its instances (the uploaded scene's, in
    /// scene order); returns the camera, lighting, lamps and fog of the frame.
    pub fn prepare(
        &mut self,
        input: &InteriorInput<'_>,
        instances: &mut [DrawInstance],
    ) -> PreparedInterior {
        self.pose.record_hull(input.time, input.hull);
        self.pose.update(&self.interior, input.state, input.time);
        self.catch_up_crew(input.time);
        let world = Self::room_to_world(input.hull);
        let camera = self.camera(input.camera, input.hull);
        self.instances.world = world;
        self.instances
            .update(self.pose.part_transforms(&self.interior.model), instances);
        self.place_crew(input.camera, world, instances);
        self.switch_materials(input.state, instances);
        // Glows turn their face to the eye.
        let parts = self.pose.world();
        for &(p, normal) in &self.billboards {
            let (Some(range), Some(part)) = (
                self.instances.parts.get(p),
                self.interior.model.parts.get(p),
            ) else {
                continue;
            };
            let w = world * parts.get(part.node).copied().unwrap_or(part.transform);
            let at = w.w_axis.truncate();
            let (Some(n), Some(to_eye)) = (
                w.transform_vector3(normal).try_normalize(),
                (camera.position - at).try_normalize(),
            ) else {
                continue;
            };
            let turned = Mat4::from_translation(at)
                * Mat4::from_quat(Quat::from_rotation_arc(n, to_eye))
                * Mat4::from_translation(-at)
                * w;
            for i in range.clone() {
                if let Some(d) = instances.get_mut(i) {
                    d.transform = turned;
                }
            }
        }
        self.place_halos(world, &camera, input, instances);
        self.lighting(input, world, camera)
    }

    /// Turns each lamp's glow to the eye, a little in front of the lamp (so the cage and
    /// glass do not cut it), sized by [`InteriorLook::halo_size`]; hidden when the room's
    /// light is out.
    fn place_halos(
        &self,
        world: Mat4,
        camera: &Camera,
        input: &InteriorInput<'_>,
        instances: &mut [DrawInstance],
    ) {
        let level = if input.light_level.is_finite() {
            input.light_level.clamp(0.0, 2.0)
        } else {
            1.0
        };
        for h in &self.halos {
            let width = h.width.unwrap_or(self.look.halo_size);
            let size = width * level.sqrt();
            let (Some(d), Some(l)) = (
                instances.get_mut(h.instance),
                self.interior.lamps.get(h.lamp),
            ) else {
                continue;
            };
            let at = world.transform_point3(l.position);
            let Some(to_eye) = (camera.position - at).try_normalize() else {
                continue;
            };
            // The smaller sprites a centimetre nearer each, so they sort over the larger.
            let toward = (camera.position - at).length().min(0.5) * 0.4 + 0.01 * h.rank as f32;
            d.transform = Mat4::from_scale_rotation_translation(
                Vec3::splat(size.max(0.0)),
                Quat::from_rotation_arc(Vec3::Z, to_eye),
                at + to_eye * toward,
            );
        }
    }

    /// Brings the crew up to game time `time` from the recorded cues and poses it there
    /// (only for a room drawn).
    fn catch_up_crew(&mut self, time: f64) {
        if self.crew.figures.is_empty() {
            return;
        }
        let nodes = self.pose.world();
        let seat = |f: &CrewFigure| nodes.get(f.node).map(|m| m.w_axis.truncate());
        self.timeline
            .catch_up(&mut self.crew, time, seat, None, |_| None);
        self.timeline.pose(&mut self.crew, time, &self.crew_cues);
    }

    /// Places the crew figures, posed by [`Self::catch_up_crew`], at their sockets (room →
    /// `world`), hiding those whose socket the eye's camera hides. Pure rendering: the
    /// camera decides only which figures are drawn, never a pose or a place.
    fn place_crew(&mut self, camera: &InteriorCamera, world: Mat4, instances: &mut [DrawInstance]) {
        if self.crew.figures.is_empty() {
            return;
        }
        let nodes = self.pose.world();
        let seat = |f: &CrewFigure| nodes.get(f.node).copied().unwrap_or(Mat4::IDENTITY);
        // The free camera is no one's seat: nobody is hidden from it.
        let camera = (!camera.is_free())
            .then(|| self.eye(camera).map(|e| e.camera))
            .flatten();
        let hidden = &self.interior.hidden;
        let place = |f: &CrewFigure| {
            let hide = !f.walk.shown()
                || hidden
                    .iter()
                    .any(|(n, cams)| *n == f.node && camera.is_some_and(|c| cams.contains(&c)));
            let at_seat = seat(f);
            let p = at_seat.w_axis.truncate();
            (!hide).then(|| world * Mat4::from_translation(f.position(p) - p) * at_seat)
        };
        self.crew_instances.update(&self.crew, place, instances);
    }

    fn lighting(&self, input: &InteriorInput<'_>, world: Mat4, camera: Camera) -> PreparedInterior {
        let light = &self.interior.light;
        let level = if input.light_level.is_finite() {
            input.light_level.max(0.0)
        } else {
            1.0
        };
        let colour = if input.night { light.night } else { light.day } * light.intensity * level;
        let ambient = colour * self.look.ambient;
        let lamps = self
            .interior
            .lamps
            .iter()
            .map(|l| InteriorLamp {
                position: world.transform_point3(l.position),
                intensity: colour * self.look.lamp,
            })
            .collect();
        let peak = colour.max_element();
        let glow = if peak > 0.0 {
            colour / peak * self.look.glow * level.min(2.0)
        } else {
            Vec3::ZERO
        };
        let fog = self.interior.fog.map(|f| InteriorFog {
            color: f.color * colour / light.day.max_element().max(1e-3) * self.look.fog_level,
            near: f.near_m.max(0.0),
            far: f.far_m,
            max: self.look.fog_max,
        });
        PreparedInterior {
            camera,
            lighting: Lighting {
                direction_to_sun: Vec3::Y,
                sun_color: Vec3::ZERO,
                sky_color: ambient,
                ground_color: ambient * 0.8,
                background: Background::Color(fog.map_or(Vec3::ZERO, |f| f.color * 0.5)),
                ambient_fill: 0.0,
                object_sun: 1.0,
                exposure: 1.0,
            },
            lamps,
            glow,
            fog,
            fill: self.look.fill,
            exposure: self.look.exposure,
            exposure_compensation_ev: self.look.exposure_compensation_ev,
        }
    }
}

/// The room's baked light level: the mean linear colour of the lit texels of its light
/// maps (each map once); white without light maps.
fn room_light_level(model: &opensh_assets::Model) -> Vec3 {
    let mut seen = Vec::new();
    let (mut sum, mut n) = (Vec3::ZERO, 0u32);
    for map in model.materials.iter().filter_map(|m| m.light_map.as_ref()) {
        if seen.iter().any(|s| std::sync::Arc::ptr_eq(s, map)) {
            continue;
        }
        seen.push(map.clone());
        for px in map.rgba.chunks_exact(4) {
            if px[..3].iter().any(|&c| c > 4) {
                sum += Vec3::new(px[0] as f32, px[1] as f32, px[2] as f32)
                    .map(|c| opensh_assets::model::srgb_to_linear(c / 255.0));
                n += 1;
            }
        }
    }
    if n == 0 { Vec3::ONE } else { sum / n as f32 }
}

/// The crew has no light maps: their materials (from `first` on) are scaled to the room's
/// baked light level so the men are lit like the walls round them, not by the full
/// ambient (`documentation/rendering/interiors.md`, "Light").
/// The instances of the room's switched parts and, per state, the scene material each draws
/// with (its own where the state leaves it).
fn switched_instances(
    interior: &Interior,
    instances: &ModelInstances,
    scene: &SceneDesc,
) -> Vec<SwitchedInstance> {
    let mut out = Vec::new();
    for (k, sw) in interior.switches.iter().enumerate() {
        let Some(range) = instances.parts.get(sw.part) else {
            continue;
        };
        for i in range.clone() {
            let Some(base) = scene.instances.get(i).map(|d| d.material) else {
                continue;
            };
            let materials = sw
                .states
                .iter()
                .map(|pairs| {
                    pairs
                        .iter()
                        .find(|(b, _)| *b == base)
                        .map_or(base, |&(_, v)| v)
                })
                .collect();
            out.push(SwitchedInstance {
                instance: i,
                switch: k,
                materials,
                handles: Vec::new(),
            });
        }
    }
    out
}

fn light_crew_like_room(scene: &mut SceneDesc, first: usize, level: &Vec3) {
    // Grey (the maps' warm tint would turn the uniforms brown), and four times the mean:
    // the men stand in the lit middle of the room (matched to the original's crew,
    // `notes/observed/presentation/interior-look.md`).
    let grey = CREW_LIGHT * level.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    for m in scene.materials.iter_mut().skip(first) {
        if m.light_map.is_none() && m.emissive == Vec3::ZERO {
            let a = m.base_color_factor.w;
            m.base_color_factor = (m.base_color_factor.truncate() * grey).extend(a);
        }
    }
}

/// The fixed indoor exposure: the stock command room's walls, gauges and dark corners then
/// reach the screen at the levels of the original's (observer's screenshots, three views;
/// `notes/observed/presentation/interior-look.md`).
const INTERIOR_EXPOSURE: f32 = 0.85;

/// The crew's light as a multiple of the room's mean baked light level (*our choice*).
const CREW_LIGHT: f32 = 4.0;

/// Edge of the procedural glow texture in pixels.
const HALO_TEXELS: u32 = 64;
/// The procedural glow's warm tint (an incandescent bulb, about 2700 K; *our choice* for
/// lamps the data gives no glow) and brightness relative to the room light.
const HALO_EMISSIVE: Vec3 = Vec3::new(3.0, 2.2, 1.3);
/// Brightness of the data's glow sprites relative to the room light, per unit of their
/// colour × opacity (*our fit* to the observer's command room by day and by night: the data
/// adds display colours; the sprites are blended by their texture, not added).
pub const HALO_DATA_GAIN: f32 = 1.0;

/// One glow sprite of a lamp ([`add_halos`]).
#[derive(Debug, Clone, Copy, PartialEq)]
struct HaloSprite {
    /// The quad's instance.
    instance: usize,
    /// The lamp (index into `Interior::lamps`).
    lamp: usize,
    /// Width (m) from the data; `None`: [`InteriorLook::halo_size`].
    width: Option<f32>,
    /// Its place among the lamp's sprites, largest first (drawn over the larger ones).
    rank: usize,
}

/// The sprite texture of a data glow: white, its coverage the texture's brightness (decoded
/// to linear) × alpha (the data adds these sprites; drawn blended, the dark texels cover
/// nothing).
fn glow_texture_data(t: &opensh_assets::TextureAsset) -> crate::scene::TextureData {
    let pixels = t
        .rgba
        .chunks_exact(4)
        .flat_map(|p| {
            let lum =
                (0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]))
                    / 255.0;
            let a = opensh_assets::model::srgb_to_linear(lum) * f32::from(p[3]) / 255.0;
            [255, 255, 255, (a * 255.0).round().clamp(0.0, 255.0) as u8]
        })
        .collect();
    crate::scene::TextureData {
        label: format!("lamp glow {}", t.name),
        width: t.width,
        height: t.height,
        pixels,
        color_space: crate::scene::ColorSpace::Linear,
    }
}

/// Adds the lamps' glow sprites (unit quads facing +Z, blended and self-lit): each lamp's
/// data sprites (`Halo_*` nodes' `ParticleGenerator` bitmaps, `Lamp::glow`: their texture,
/// width and colour), or one procedural soft glow where the data gives none
/// (`notes/formats/interior.md`, "Light").
fn add_halos(scene: &mut SceneDesc, lamps: &[opensh_assets::interior::Lamp]) -> Vec<HaloSprite> {
    use crate::scene::{AlphaMode, ColorSpace, MaterialDesc, MeshData, TextureData, TextureRef};
    if lamps.is_empty() {
        return Vec::new();
    }
    let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];
    let mesh = scene.add_mesh(MeshData {
        label: "lamp glow".into(),
        positions: corners.iter().map(|&(x, y)| Vec3::new(x, y, 0.0)).collect(),
        normals: vec![Vec3::Z; 4],
        uv0: corners
            .iter()
            .map(|&(x, y)| glam::Vec2::new(x + 0.5, 0.5 - y))
            .collect(),
        uv1: None,
        indices: vec![0, 1, 2, 0, 2, 3],
    });
    let glow_material = |scene: &mut SceneDesc, texture: usize, emissive: Vec3, label: &str| {
        scene.add_material(MaterialDesc {
            label: label.into(),
            base_color_texture: Some(TextureRef::clamp(texture)),
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            roughness: 1.0,
            emissive,
            ..MaterialDesc::default()
        })
    };
    // The procedural glow, made only when a lamp needs it.
    let mut procedural = None;
    // Data textures (by their asset) and materials (by texture and colour), made once.
    let mut textures: Vec<(*const opensh_assets::TextureAsset, usize)> = Vec::new();
    let mut materials: Vec<((usize, [u32; 3]), usize)> = Vec::new();
    let mut out = Vec::new();
    for (lamp, l) in lamps.iter().enumerate() {
        let data: Vec<_> = l.glow.iter().filter(|s| s.texture.is_some()).collect();
        if data.is_empty() {
            let material = *procedural.get_or_insert_with(|| {
                let n = HALO_TEXELS;
                let mut pixels = Vec::with_capacity((n * n * 4) as usize);
                for y in 0..n {
                    for x in 0..n {
                        let u = (x as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                        let v = (y as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                        let r = (u * u + v * v).sqrt();
                        // A bright core and a wide soft skirt, zero at the quad's edge.
                        let fall = (1.0 - r).clamp(0.0, 1.0);
                        let a = 0.55 * fall.powi(4) + 0.25 * fall.powi(2) * (1.0 - r * r).max(0.0);
                        pixels.extend_from_slice(&[
                            255,
                            255,
                            255,
                            (a.clamp(0.0, 1.0) * 255.0).round() as u8,
                        ]);
                    }
                }
                let texture = scene.add_texture(TextureData {
                    label: "lamp glow".into(),
                    width: n,
                    height: n,
                    pixels,
                    color_space: ColorSpace::Srgb,
                });
                glow_material(scene, texture, HALO_EMISSIVE, "lamp glow")
            });
            let instance = scene.instances.len();
            scene.add_instance(mesh, material, Mat4::from_scale(Vec3::ZERO));
            out.push(HaloSprite {
                instance,
                lamp,
                width: None,
                rank: 0,
            });
            continue;
        }
        for (rank, s) in data.into_iter().enumerate() {
            let Some(asset) = &s.texture else { continue };
            let key = std::sync::Arc::as_ptr(asset);
            let texture = match textures.iter().find(|(k, _)| *k == key) {
                Some(&(_, t)) => t,
                None => {
                    let t = scene.add_texture(glow_texture_data(asset));
                    textures.push((key, t));
                    t
                }
            };
            let emissive = s.colour * HALO_DATA_GAIN;
            let mkey = (texture, emissive.to_array().map(f32::to_bits));
            let material = match materials.iter().find(|(k, _)| *k == mkey) {
                Some(&(_, m)) => m,
                None => {
                    let m = glow_material(scene, texture, emissive, "lamp glow (data)");
                    materials.push((mkey, m));
                    m
                }
            };
            let instance = scene.instances.len();
            scene.add_instance(mesh, material, Mat4::from_scale(Vec3::ZERO));
            out.push(HaloSprite {
                instance,
                lamp,
                width: Some(s.size_m),
                rank,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;

    #[test]
    fn zoom_steps_in_and_out_hold_at_the_ends() {
        let mut c = InteriorCamera::new(0);
        c.step_zoom(-1);
        assert_eq!(c.zoom, InteriorCamera::ZOOM_STEPS[0]);
        c.step_zoom(1);
        c.step_zoom(1);
        c.step_zoom(1);
        assert_eq!(c.zoom, InteriorCamera::MAX_ZOOM);
        c.zoom = 2.0;
        c.step_zoom(-1);
        assert_eq!(c.zoom, 1.75);
    }

    fn eye(yaw: Option<Vec2>, pitch: Option<Vec2>) -> Eye {
        Eye {
            camera: 3,
            name: "InteriorFore".into(),
            node: 0,
            transform: Mat4::from_translation(Vec3::new(0.0, 1.6, 0.0)),
            mount: Mat4::from_translation(Vec3::new(0.0, 1.6, 0.0)),
            fov_deg: 75.0,
            clip: Vec2::new(0.1, 20.0),
            free: false,
            yaw_limits: yaw,
            pitch_limits: pitch,
            links: Vec::new(),
        }
    }

    /// A room with two men (one at a seat the eye's camera hides, `HideObj`; both play an
    /// idle loop that an order interrupts) and a hanging item.
    fn crewed_room() -> (InteriorView, Vec<DrawInstance>) {
        use opensh_assets::crew::sample;
        use opensh_assets::interior::{Pendulum, Room, RoomLight};
        use opensh_assets::{Model, ModelNode};
        let node = |name: &str, at: Vec3| ModelNode {
            name: name.into(),
            parent: Some(0),
            local: Mat4::from_translation(at),
        };
        let model = Model {
            nodes: vec![
                ModelNode {
                    name: "root".into(),
                    parent: None,
                    local: Mat4::IDENTITY,
                },
                node("DMY_Soclu1", Vec3::new(0.5, 0.0, -1.0)),
                node("DMY_Soclu2", Vec3::new(-1.5, 0.0, -3.0)),
                node("lamp", Vec3::new(0.0, 2.0, -2.0)),
            ],
            ..Model::default()
        };
        let interior = Interior {
            boat: "7".into(),
            room: Room::Command,
            model,
            origin: Vec3::ZERO,
            eyes: vec![eye(None, None)],
            dials: Vec::new(),
            pendulums: vec![Pendulum {
                node: 3,
                length_m: 0.4,
            }],
            lamps: Vec::new(),
            billboards: Vec::new(),
            light: RoomLight::default(),
            fog: None,
            flicker: Vec::new(),
            hidden: vec![(1, vec![3])],
            free_camera: None,
            clickables: Vec::new(),
            fittings: Vec::new(),
            switches: Vec::new(),
        };
        let figures = (1..=2)
            .map(|n| {
                let mut f = sample::figure(None, false);
                (f.socket, f.node) = (n - 1, n);
                f
            })
            .collect();
        let (view, scene) = InteriorView::with_crew(interior, CrewSet { figures });
        let mut meshes = crate::handle::Slots::<crate::MeshKind, ()>::default();
        let mut materials = crate::handle::Slots::<crate::MaterialKind, ()>::default();
        let instances = scene
            .instances
            .iter()
            .map(|_| DrawInstance {
                mesh: meshes.insert(()),
                material: materials.insert(()),
                transform: Mat4::IDENTITY,
            })
            .collect();
        (view, instances)
    }

    /// A bulb part draws with the material of its state once bound: its own before, the
    /// state's colour after, the first colour for an unset variable.
    #[test]
    fn switched_parts_draw_their_state() {
        use opensh_assets::model::{MaterialAsset, MeshAsset, Model, ModelNode, Part, Submesh};
        use opensh_assets::{MaterialSwitch, SwitchDrive};
        let mesh = std::sync::Arc::new(MeshAsset {
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y],
            normals: vec![Vec3::Z; 3],
            uv0: vec![Vec2::ZERO; 3],
            uv1: None,
            indices: vec![0, 1, 2],
            submeshes: vec![Submesh {
                material: 0,
                first_index: 0,
                index_count: 3,
            }],
            bounds: (Vec3::ZERO, Vec3::ONE),
        });
        let model = Model {
            nodes: vec![ModelNode {
                name: "Bec_torp1".into(),
                parent: None,
                local: Mat4::IDENTITY,
            }],
            parts: vec![Part {
                name: "Bec_torp1".into(),
                node: 0,
                transform: Mat4::IDENTITY,
                mesh,
            }],
            materials: vec![MaterialAsset::fallback(); 4],
            ..Model::default()
        };
        let interior = Interior {
            boat: "7".into(),
            room: opensh_assets::Room::Command,
            model,
            origin: Vec3::ZERO,
            eyes: vec![eye(None, None)],
            dials: Vec::new(),
            pendulums: Vec::new(),
            lamps: Vec::new(),
            billboards: Vec::new(),
            light: opensh_assets::interior::RoomLight::default(),
            fog: None,
            flicker: Vec::new(),
            hidden: Vec::new(),
            free_camera: None,
            clickables: Vec::new(),
            fittings: Vec::new(),
            switches: vec![MaterialSwitch {
                part: 0,
                drive: SwitchDrive::Lamp(2),
                states: vec![vec![(0, 1)], vec![(0, 2)], vec![(0, 3)]],
            }],
        };
        let (mut view, scene) = InteriorView::new(interior);
        let mut meshes = crate::handle::Slots::<crate::MeshKind, ()>::default();
        let mut slots = crate::handle::Slots::<crate::MaterialKind, ()>::default();
        let materials: Vec<_> = scene.materials.iter().map(|_| slots.insert(())).collect();
        let mut instances: Vec<DrawInstance> = scene
            .instances
            .iter()
            .map(|d| DrawInstance {
                mesh: meshes.insert(()),
                material: materials[d.material],
                transform: Mat4::IDENTITY,
            })
            .collect();
        assert_eq!(instances.len(), 1);
        let mut state = InteriorState::default();
        // Not bound yet: left alone.
        view.switch_materials(&state, &mut instances);
        assert_eq!(instances[0].material, materials[0]);
        view.bind(&crate::UploadedScene {
            meshes: Vec::new(),
            textures: Vec::new(),
            materials: materials.clone(),
            instances: instances.clone(),
            lighting: scene.lighting,
            bounds: crate::bounds::Aabb::EMPTY,
        });
        view.switch_materials(&state, &mut instances);
        assert_eq!(instances[0].material, materials[1]);
        state.lamps.insert(2, 2);
        view.switch_materials(&state, &mut instances);
        assert_eq!(instances[0].material, materials[3]);
        state.lamps.insert(2, 1);
        view.switch_materials(&state, &mut instances);
        assert_eq!(instances[0].material, materials[2]);
    }

    /// Frame `i` of a run: game time, the cues (the alarm from 4 s, an order at 6.4 s) and
    /// the hull rolling.
    fn game_at(i: usize) -> (f64, CrewCues, HullAttitude) {
        let time = 100.0 + i as f64 / 60.0;
        let mut cues = CrewCues::default();
        if i == 386 {
            cues.orders.push(opensh_assets::crew::CrewOrder {
                name: "CrashDive".into(),
                group: "AnyManeuver",
                value: None,
            });
        }
        if i >= 240 {
            cues.state = opensh_assets::crew::BoatState::Prey;
        }
        let hull = HullAttitude {
            roll: 0.15 * (time as f32 * 0.7).sin(),
            pitch: -0.05,
        };
        (time, cues, hull)
    }

    /// Runs a room for `frames` frames of the game; `shown(i)` gives the camera that draws
    /// frame `i` (`None`: the room is not shown). Returns the room and its instances.
    fn run_room(
        frames: usize,
        shown: &dyn Fn(usize) -> Option<InteriorCamera>,
    ) -> (InteriorView, Vec<DrawInstance>) {
        let (mut view, mut instances) = crewed_room();
        let state = InteriorState::default();
        for i in 0..frames {
            let (time, cues, hull) = game_at(i);
            view.record(time, &cues, hull);
            if let Some(c) = shown(i) {
                let input = InteriorInput {
                    state: &state,
                    hull,
                    camera: &c,
                    night: false,
                    time,
                    light_level: 1.0,
                };
                view.prepare(&input, &mut instances);
            }
        }
        (view, instances)
    }

    /// The crew and the hanging items are a function of the game, never of the camera:
    /// at the same game time a room shows every man in the same clip and pose at the same
    /// place, and the hanging item at the same swing, whether it was drawn all along (from
    /// a camera at rest, turned and zoomed, looking around every frame, or the free
    /// camera), entered and left before, or never drawn until then. The camera only hides
    /// the man at its own seat.
    #[test]
    fn crew_poses_and_places_do_not_follow_the_camera() {
        const FRAMES: usize = 400;
        let at_rest = |_| Some(InteriorCamera::new(0));
        let turned = |_| {
            let mut c = InteriorCamera::new(0);
            (c.yaw, c.pitch, c.zoom) = (0.7, -0.3, 3.0);
            Some(c)
        };
        let looking = |i: usize| {
            let mut c = InteriorCamera::new(0);
            c.yaw = (i as f32 * 0.1).sin();
            Some(c)
        };
        let free = |_| {
            Some(InteriorCamera::free(
                0,
                Vec3::new(0.5, 1.5, 0.3),
                Vec3::NEG_Z,
            ))
        };
        let in_and_out = |i: usize| (i < 100 || i + 1 == FRAMES).then(|| InteriorCamera::new(0));
        let never = |i: usize| (i + 1 == FRAMES).then(|| InteriorCamera::new(0));
        let runs: Vec<(InteriorView, Vec<DrawInstance>)> = [
            &at_rest as &dyn Fn(usize) -> Option<InteriorCamera>,
            &turned,
            &looking,
            &free,
            &in_and_out,
            &never,
        ]
        .iter()
        .map(|shown| run_room(FRAMES, *shown))
        .collect();
        type Shown = (Vec<(Option<String>, Vec<Mat4>)>, Mat4);
        let shown_state = |v: &InteriorView| -> Shown {
            let men = v
                .crew()
                .figures
                .iter()
                .map(|f| {
                    (
                        f.playing().map(str::to_string),
                        f.part_transforms().collect(),
                    )
                })
                .collect();
            (men, v.pose.world()[3])
        };
        let (first, placed) = &runs[0];
        let poses = shown_state(first);
        assert_eq!(
            poses.0[0].0.as_deref(),
            Some("dive"),
            "the order reached the men"
        );
        assert!(
            first.crew().figures[0].fading().is_some(),
            "a cross-fade is shown"
        );
        assert!(
            !poses
                .1
                .abs_diff_eq(Mat4::from_translation(Vec3::new(0.0, 2.0, -2.0)), 1e-3)
        );
        let shown = |m: &Mat4| m.x_axis.length() > 1e-6;
        for (k, (v, i)) in runs.iter().enumerate().skip(1) {
            assert_eq!(
                shown_state(v),
                poses,
                "run {k}: the men's clips and poses, the swing"
            );
            for (a, b) in placed.iter().zip(i) {
                if shown(&a.transform) && shown(&b.transform) {
                    assert!(
                        a.transform.abs_diff_eq(b.transform, 1e-5),
                        "run {k}: a man or the hanging item moved with the camera"
                    );
                }
            }
        }
        // Only the eye's own seat is hidden, and only from the eye: the free camera shows
        // both men.
        let hidden = |i: &[DrawInstance]| i.iter().filter(|d| !shown(&d.transform)).count();
        assert!(hidden(placed) > hidden(&runs[3].1));
    }

    /// A room not shown does no animation work: no crew ticks or poses, no pendulum steps;
    /// shown once, it catches up.
    #[test]
    fn a_room_not_shown_does_no_animation_work() {
        let (view, _) = run_room(300, &|_| None);
        let (crew, steps) = view.work();
        assert_eq!((crew.ticks, crew.poses, steps), (0, 0, 0));
        let (view, _) = run_room(300, &|i| (i == 299).then(|| InteriorCamera::new(0)));
        let (crew, steps) = view.work();
        assert_eq!(crew.poses, 1);
        assert!(crew.ticks >= 49 && steps > 0, "{crew:?} {steps}");
    }

    #[test]
    fn the_free_camera_looks_all_round_and_flies_along_the_view() {
        let limited = eye(Some(Vec2::new(-30.0, 30.0)), Some(Vec2::new(-10.0, 10.0)));
        let mut c = InteriorCamera::free(0, Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
        assert!(c.is_free());
        // Looking along +X: yaw −90° (positive yaw turns left from −Z).
        assert!((c.yaw + std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        let (fwd, right, up) = c.free_axes().unwrap();
        assert!((fwd - Vec3::X).length() < 1e-5 && (right - Vec3::Z).length() < 1e-5);
        assert_eq!(up, Vec3::Y);
        // The eye's limits do not hold for the free camera.
        c.look(2.0, 1.0, &limited);
        assert!((c.pitch - 1.0).abs() < 1e-6);
        c.switch_to(0);
        assert!(!c.is_free() && c.free_axes().is_none());
    }

    #[test]
    fn look_is_limited_by_the_eye() {
        let e = eye(Some(Vec2::new(-30.0, 30.0)), Some(Vec2::new(-20.0, 10.0)));
        let mut c = InteriorCamera::new(0);
        c.look(1.0, 1.0, &e);
        assert!((c.yaw - 30f32.to_radians()).abs() < 1e-6);
        assert!((c.pitch - 10f32.to_radians()).abs() < 1e-6);
        // No yaw limit: wraps around.
        let free = eye(None, None);
        c.set_look(4.0, -2.0, &free);
        assert!(c.yaw.abs() <= std::f32::consts::PI);
        assert!((c.pitch + 89f32.to_radians()).abs() < 1e-6);
        c.zoom_by(10.0);
        assert_eq!(c.zoom, InteriorCamera::MAX_ZOOM);
        c.cycle_zoom();
        assert_eq!(c.zoom, 1.0);
        c.cycle_zoom();
        assert_eq!(c.zoom, InteriorCamera::ZOOM_STEPS[1]);
        c.zoom_by(0.1);
        assert_eq!(c.zoom, InteriorCamera::MIN_ZOOM);
    }

    #[test]
    fn crew_lit_like_room_but_not_maps_or_glows() {
        use crate::scene::{MaterialDesc, TextureRef};
        let mut scene = SceneDesc::default();
        let room = scene.add_material(MaterialDesc::default());
        let man = scene.add_material(MaterialDesc::default());
        let glow = scene.add_material(MaterialDesc {
            emissive: Vec3::ONE,
            ..MaterialDesc::default()
        });
        let mapped = scene.add_material(MaterialDesc {
            light_map: Some(TextureRef::clamp(0)),
            ..MaterialDesc::default()
        });
        light_crew_like_room(&mut scene, man, &Vec3::splat(0.1));
        let f = |i: usize| scene.materials[i].base_color_factor;
        assert_eq!(f(room), glam::Vec4::ONE);
        assert!((f(man).x - 0.1 * CREW_LIGHT).abs() < 1e-5 && f(man).w == 1.0);
        assert_eq!(f(glow), glam::Vec4::ONE);
        assert_eq!(f(mapped), glam::Vec4::ONE);
    }

    fn lamp(glow: Vec<opensh_assets::interior::GlowSprite>) -> opensh_assets::interior::Lamp {
        opensh_assets::interior::Lamp {
            node: 0,
            position: Vec3::ZERO,
            glow,
        }
    }

    #[test]
    fn halos_one_hidden_instance_per_lamp_without_data() {
        let mut scene = SceneDesc::default();
        assert!(add_halos(&mut scene, &[]).is_empty());
        let halos = add_halos(
            &mut scene,
            &[lamp(Vec::new()), lamp(Vec::new()), lamp(Vec::new())],
        );
        assert_eq!(halos.len(), 3);
        assert!(halos.iter().all(|h| h.width.is_none() && h.rank == 0));
        assert_eq!(scene.instances.len(), 3);
        assert_eq!(scene.materials.len(), 1);
    }

    #[test]
    fn halos_from_the_data_share_texture_and_materials() {
        use opensh_assets::interior::GlowSprite;
        // A 2×2 texture: one bright texel, three dark.
        let texture = std::sync::Arc::new(opensh_assets::TextureAsset {
            name: "int_halo.tga".into(),
            width: 2,
            height: 2,
            rgba: vec![255, 255, 255, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255],
        });
        let sprite = |size_m: f32, colour: Vec3| GlowSprite {
            texture: Some(texture.clone()),
            size_m,
            colour,
            additive: true,
        };
        let glow = vec![
            sprite(1.5, Vec3::new(0.6, 0.3, 0.2)),
            sprite(0.1, Vec3::ONE),
        ];
        let mut scene = SceneDesc::default();
        let halos = add_halos(
            &mut scene,
            &[lamp(glow.clone()), lamp(glow), lamp(Vec::new())],
        );
        // Two sprites for each data lamp, one procedural glow for the other.
        assert_eq!(halos.len(), 5);
        assert_eq!(
            halos.iter().map(|h| h.width).collect::<Vec<_>>(),
            [Some(1.5), Some(0.1), Some(1.5), Some(0.1), None]
        );
        assert_eq!(
            halos.iter().map(|h| h.rank).collect::<Vec<_>>(),
            [0, 1, 0, 1, 0]
        );
        // One data texture (white, coverage = brightness) and the procedural one; one
        // material per colour plus the procedural.
        assert_eq!(scene.textures.len(), 2);
        assert_eq!(scene.materials.len(), 3);
        let t = &scene.textures[0];
        assert_eq!(&t.pixels[..8], &[255, 255, 255, 255, 255, 255, 255, 0]);
        assert_eq!(
            scene.materials[0].emissive,
            Vec3::new(0.6, 0.3, 0.2) * HALO_DATA_GAIN
        );
    }

    #[test]
    fn nearest_lamps_kept() {
        let lamp = |x: f32| InteriorLamp {
            position: Vec3::new(x, 0.0, 0.0),
            intensity: Vec3::ONE,
        };
        let mode = InteriorMode {
            lamps: (0..12).rev().map(|i| lamp(i as f32)).collect(),
            ..Default::default()
        };
        let kept = mode.nearest_lamps(Vec3::ZERO);
        assert_eq!(kept.len(), MAX_INTERIOR_LAMPS);
        assert_eq!(kept[0].position.x, 0.0);
        assert!(kept.iter().all(|l| l.position.x < 8.0));
    }
}
