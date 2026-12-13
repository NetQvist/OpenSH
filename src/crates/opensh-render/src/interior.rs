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
//!   ([`InteriorView::with_crew`], their state graphs driven by [`InteriorView::set_crew_cues`],
//!   bodies and faces written by [`InteriorView::flush_crew`]; hidden from their own
//!   station's camera).
//!
//! Like `import`, this is the only place besides `import` that knows asset types.

use glam::{Mat4, Quat, Vec3};
use opensh_assets::crew::{CrewCues, CrewFigure, CrewSet};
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
}

/// The renderer's copy of an [`InteriorFrame`].
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct InteriorMode {
    pub lamps: Vec<InteriorLamp>,
    pub glow: Vec3,
    pub fog: Option<InteriorFog>,
}

impl InteriorMode {
    pub fn from_frame(f: &InteriorFrame<'_>) -> Self {
        InteriorMode {
            lamps: f.lamps.to_vec(),
            glow: f.glow,
            fog: f.fog,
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

/// Look-around at a room's fixed eye points: which eye, where the player looks, zoom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InteriorCamera {
    /// Index into [`Interior::eyes`].
    pub eye: usize,
    /// Turn from the eye's rest direction about the room's up axis, radians (positive = to
    /// the left).
    pub yaw: f32,
    /// Look up (positive) or down from the rest direction, radians.
    pub pitch: f32,
    /// Zoom factor (1 = the eye's field of view).
    pub zoom: f32,
    /// How much of the hull's roll and pitch the view follows (0 = the head stays level and
    /// the room tilts on screen; 1 = the head moves with the room).
    pub hull_follow: f32,
}

impl InteriorCamera {
    /// Narrowest zoom (our choice; the data has no zoom for interior cameras).
    pub const MAX_ZOOM: f32 = 3.0;
    /// Widest zoom.
    pub const MIN_ZOOM: f32 = 0.8;
    /// Pitch limit when the eye has none, degrees.
    pub const DEFAULT_PITCH_LIMIT: f32 = 89.0;

    /// At eye `eye`, looking along its rest direction.
    pub fn new(eye: usize) -> Self {
        InteriorCamera {
            eye,
            yaw: 0.0,
            pitch: 0.0,
            zoom: 1.0,
            hull_follow: 0.3,
        }
    }

    /// Moves to another eye, looking along its rest direction (zoom kept).
    pub fn switch_to(&mut self, eye: usize) {
        self.eye = eye;
        self.yaw = 0.0;
        self.pitch = 0.0;
    }

    /// Turns the view by `d_yaw` (positive left) and `d_pitch` (positive up) radians, within
    /// the eye's limits (mouse look: pass pixels times a sensitivity).
    pub fn look(&mut self, d_yaw: f32, d_pitch: f32, eye: &Eye) {
        self.set_look(self.yaw + d_yaw, self.pitch + d_pitch, eye);
    }

    /// Sets the view direction, clamped to the eye's limits.
    pub fn set_look(&mut self, yaw: f32, pitch: f32, eye: &Eye) {
        let limit = Self::DEFAULT_PITCH_LIMIT;
        let p = eye
            .pitch_limits
            .unwrap_or(glam::Vec2::new(-limit, limit))
            .clamp(glam::Vec2::splat(-limit), glam::Vec2::splat(limit));
        self.pitch = pitch.clamp(p.x.to_radians(), p.y.to_radians());
        self.yaw = match eye.yaw_limits {
            Some(y) => yaw.clamp(y.x.to_radians(), y.y.to_radians()),
            None => {
                (yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI
            }
        };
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
    /// Lamp radiant intensity = room colour × this.
    pub lamp: f32,
    /// Glow colour = room colour (normalised) × this.
    pub glow: f32,
    /// Largest fog share.
    pub fog_max: f32,
    /// Near plane in metres (smaller than the data's 0.1 so close instruments stay whole).
    pub near: f32,
    /// Far plane in metres.
    pub far: f32,
    /// Auto-exposure compensation for interiors, EV (the rooms are dim; the outdoor default
    /// would light them like day).
    pub exposure_compensation_ev: f32,
}

impl Default for InteriorLook {
    fn default() -> Self {
        InteriorLook {
            ambient: 2.2,
            lamp: 0.35,
            glow: 1.0,
            fog_max: 0.35,
            near: 0.05,
            far: 150.0,
            exposure_compensation_ev: -1.0,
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
    /// Seconds since the previous frame (pendulums).
    pub dt: f32,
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
    /// Running time of the crew's clips (seconds of `prepare`'s `dt`).
    crew_time: f64,
    /// What the crew reacts to ([`InteriorView::set_crew_cues`]).
    crew_cues: CrewCues,
}

impl InteriorView {
    /// The view and the room's scene (upload it with [`crate::Renderer::upload_scene`] and
    /// pass the uploaded instances to [`InteriorView::prepare`]).
    pub fn new(interior: Interior) -> (Self, SceneDesc) {
        Self::with_crew(interior, CrewSet::default())
    }

    /// Like [`InteriorView::new`], with crew figures standing at the room's sockets
    /// (`opensh_assets::crew::CrewKit::crew_for` on the room's model). After the upload,
    /// pass the uploaded scene to [`InteriorView::bind_crew`]. A figure is hidden from the
    /// cameras the room's `HideObj` lists give its socket (the player's own station).
    pub fn with_crew(interior: Interior, crew: CrewSet) -> (Self, SceneDesc) {
        let mut importer = SceneImporter::new();
        let instances = importer.add_model(&interior.model, Mat4::IDENTITY);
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
        (
            InteriorView {
                interior,
                pose,
                instances,
                billboards,
                look: InteriorLook::default(),
                crew,
                crew_instances,
                crew_time: 0.0,
                crew_cues: CrewCues::default(),
            },
            importer.finish(),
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

    /// Takes the uploaded scene's meshes for the crew's bodies and faces.
    pub fn bind_crew(&mut self, uploaded: &crate::UploadedScene) {
        self.crew_instances.bind(&uploaded.meshes);
    }

    /// Sets what the crew reacts to from the next `prepare` on (the boat's state, orders,
    /// shocks, who speaks; events in it are seen once).
    pub fn set_crew_cues(&mut self, cues: CrewCues) {
        self.crew_cues = cues;
    }

    /// Writes the crew's posed bodies and faces into their meshes (after `prepare`, before
    /// the frame is drawn). Returns the number of meshes written.
    pub fn flush_crew(&mut self, renderer: &mut crate::Renderer) -> usize {
        self.crew_instances.flush(&self.crew, renderer)
    }

    /// Takes the voice lines the crew's graphs said (`PlayPhrase`: the planesman's cheer),
    /// with their stations.
    pub fn take_crew_phrases(&mut self) -> Vec<(opensh_assets::crew::Station, String)> {
        self.crew.take_phrases()
    }

    /// Sets the crew's running time (seconds; `prepare` advances it by `dt`).
    pub fn set_crew_time(&mut self, seconds: f64) {
        self.crew_time = seconds;
    }

    /// The eye of a camera, falling back to the first.
    fn eye(&self, camera: &InteriorCamera) -> Option<&Eye> {
        self.interior
            .eyes
            .get(camera.eye)
            .or(self.interior.eyes.first())
    }

    /// Room → world: the hull's tilt about the eye.
    fn room_to_world(&self, camera: &InteriorCamera, hull: HullAttitude) -> Mat4 {
        let pivot = self.eye(camera).map_or(Vec3::ZERO, Eye::position);
        Mat4::from_translation(pivot)
            * Mat4::from_quat(hull.rotation())
            * Mat4::from_translation(-pivot)
    }

    /// The camera for an eye and look direction, the hull tilted by `hull`.
    pub fn camera(&self, camera: &InteriorCamera, hull: HullAttitude) -> Camera {
        let (position, base, fov_y) = match self.eye(camera) {
            Some(e) => (e.position(), e.rotation(), e.fov_y()),
            None => (Vec3::ZERO, Quat::IDENTITY, 60f32.to_radians()),
        };
        let look = Quat::from_rotation_y(camera.yaw) * base * Quat::from_rotation_x(camera.pitch);
        let follow = Quat::IDENTITY.slerp(hull.rotation(), camera.hull_follow.clamp(0.0, 1.0));
        let zoom = camera
            .zoom
            .clamp(InteriorCamera::MIN_ZOOM, InteriorCamera::MAX_ZOOM);
        Camera {
            position,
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
        self.pose
            .update(&self.interior, input.state, input.hull, input.dt);
        let world = self.room_to_world(input.camera, input.hull);
        let camera = self.camera(input.camera, input.hull);
        self.instances.world = world;
        self.instances
            .update(self.pose.part_transforms(&self.interior.model), instances);
        self.pose_crew(input, world, &camera, instances);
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
        self.lighting(input, world, camera)
    }

    /// Poses the crew figures at their sockets (room → `world`), hiding those whose socket
    /// the eye's camera hides.
    fn pose_crew(
        &mut self,
        input: &InteriorInput<'_>,
        world: Mat4,
        eye: &Camera,
        instances: &mut [DrawInstance],
    ) {
        if self.crew.figures.is_empty() {
            return;
        }
        if input.dt.is_finite() {
            self.crew_time += f64::from(input.dt.max(0.0));
        }
        // The men the crew page has in the room walk to and from their seats.
        let nodes = self.pose.world();
        let seat = |f: &CrewFigure| nodes.get(f.node).copied().unwrap_or(Mat4::IDENTITY);
        let manned = self.crew.manned(&self.crew_cues);
        self.crew.walk(
            f64::from(input.dt),
            &manned,
            |f| Some(seat(f).w_axis.truncate()),
            None,
        );
        // `Camera on`: the eye looks at the man from close by; his eyes follow it.
        for f in &mut self.crew.figures {
            let at_seat = seat(f);
            let p = at_seat.w_axis.truncate();
            let socket = world * Mat4::from_translation(f.walk.position(p) - p) * at_seat;
            let at = socket.transform_point3(opensh_assets::crew::figure_centre(f));
            f.runner.camera = f.walk.shown() && watched(eye, at);
            f.eye_target = Some(socket.inverse().transform_point3(eye.position));
        }
        self.crew.update(self.crew_time, &self.crew_cues, |_| None);
        // Orders, shocks and sightings are events: seen by one update only.
        self.crew_cues.orders.clear();
        self.crew_cues.shock = None;
        self.crew_cues.collision = false;
        self.crew_cues.contact = None;
        let camera = self.eye(input.camera).map(|e| e.camera);
        let hidden = &self.interior.hidden;
        let place = |f: &CrewFigure| {
            let hide = !f.walk.shown()
                || hidden
                    .iter()
                    .any(|(n, cams)| *n == f.node && camera.is_some_and(|c| cams.contains(&c)));
            let at_seat = seat(f);
            let p = at_seat.w_axis.truncate();
            (!hide).then(|| world * Mat4::from_translation(f.walk.position(p) - p) * at_seat)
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
            color: f.color * colour,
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
                exposure: 1.0,
            },
            lamps,
            glow,
            fog,
            exposure_compensation_ev: self.look.exposure_compensation_ev,
        }
    }
}

/// Distance within which a man notices the player's eye on him (metres; *guess*).
pub const CAMERA_NOTICE_RANGE: f32 = 3.5;
/// Half-angle of the eye's look that counts as on him (degrees; *guess*).
pub const CAMERA_NOTICE_DEGREES: f32 = 15.0;

/// Whether the eye `eye` looks at a man standing at `at` (`Camera on` of the crew's
/// graphs): close enough and near the centre of the view.
pub fn watched(eye: &Camera, at: Vec3) -> bool {
    let to = at - eye.position;
    let d = to.length();
    if !(1e-3..=CAMERA_NOTICE_RANGE).contains(&d) {
        return false;
    }
    eye.forward().dot(to / d) >= CAMERA_NOTICE_DEGREES.to_radians().cos()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;

    #[test]
    fn the_eye_on_a_man() {
        let eye = Camera::look_at(Vec3::ZERO, Vec3::NEG_Z, 1.0, 0.1, 100.0);
        assert!(watched(&eye, Vec3::new(0.0, 0.2, -2.0)));
        // Too far, beside the view, behind.
        assert!(!watched(&eye, Vec3::new(0.0, 0.0, -5.0)));
        assert!(!watched(&eye, Vec3::new(1.5, 0.0, -2.0)));
        assert!(!watched(&eye, Vec3::new(0.0, 0.0, 2.0)));
    }

    fn eye(yaw: Option<Vec2>, pitch: Option<Vec2>) -> Eye {
        Eye {
            camera: 3,
            name: "InteriorFore".into(),
            node: 0,
            transform: Mat4::from_translation(Vec3::new(0.0, 1.6, 0.0)),
            fov_deg: 75.0,
            clip: Vec2::new(0.1, 20.0),
            free: false,
            yaw_limits: yaw,
            pitch_limits: pitch,
            links: Vec::new(),
        }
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
