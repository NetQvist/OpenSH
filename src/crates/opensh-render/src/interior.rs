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
//!   [`InteriorView::record`], the hull's place by [`InteriorView::record_motion`] and
//!   blasts by [`InteriorView::record_blast`], shown or not, and the crew and the hanging
//!   items brought up
//!   to the game's time only when the room is drawn, `opensh_assets::crew::CrewTimeline`;
//!   never from the camera; bodies and faces written by [`InteriorView::flush_crew`];
//!   hidden from their own station's camera, the only thing the camera decides about
//!   them).
//!
//! Like `import`, this is the only place besides `import` that knows asset types.

use glam::{Mat4, Quat, Vec3};
use opensh_assets::crew::{CrewCues, CrewFigure, CrewSet, CrewTimeline, CrewWork};
use opensh_assets::interior::{Eye, HullAttitude, Interior, InteriorPose, InteriorState};
use opensh_core::color::luminance_rgb;

use crate::camera::Camera;
use crate::import::{CrewInstances, ModelInstances, SceneImporter};
use crate::renderer::DrawInstance;
use crate::scene::{Background, Lighting, SceneDesc};
use crate::sinking::MAX_SHIP_LIGHTS;

mod flood;
pub use flood::{Drip, MAX_DRIPS, RoomFlood, RoomWater};
mod halos;
pub use halos::*;
mod prepare;
mod room;
use room::*;
mod view;

#[cfg(test)]
mod tests;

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
    /// Flood water in the room (`None`: dry; [`InteriorInput::flood`]).
    pub water: Option<RoomWater>,
}

/// The renderer's copy of an [`InteriorFrame`].
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct InteriorMode {
    pub lamps: Vec<InteriorLamp>,
    pub glow: Vec3,
    pub fog: Option<InteriorFog>,
    pub fill: f32,
    pub exposure: Option<f32>,
    pub water: Option<RoomWater>,
}

impl InteriorMode {
    pub fn from_frame(f: &InteriorFrame<'_>) -> Self {
        InteriorMode {
            lamps: f.lamps.to_vec(),
            glow: f.glow,
            fog: f.fog,
            fill: f.fill,
            exposure: f.exposure,
            water: f.water,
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
    /// The camera's pendulums' swing on top of the hull's part (pitch, roll in radians,
    /// about the room's axes, in the hull's sense: positive pitch = up, positive roll = to
    /// starboard; `opensh_present::station_eye::SwayState`). Zero = none.
    pub swing: [f32; 2],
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
            swing: [0.0; 2],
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
    /// The flooding of the room's compartment (default: dry); its water is drawn and its
    /// lamps flicker as the water reaches them (`documentation/rendering/interiors.md`,
    /// "Flood water").
    pub flood: RoomFlood,
    /// The viewer attention (the view setting "crew look at you"): the crew's eyes turn to
    /// the camera and a man it looks at takes his graph's `Camera` branches
    /// (`opensh_assets::crew::CrewSet::attend`; presentation only, never a recorded cue).
    pub crew_attention: bool,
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
    /// Flood water (world space of the frame).
    pub water: Option<RoomWater>,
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
            water: self.water,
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
    /// The room's flood water: its shape and slosh.
    flood: flood::FloodState,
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

impl InteriorView {}
