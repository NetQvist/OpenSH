//! The game's cameras: an external orbit around a unit, the bridge (with binoculars), the
//! attack and observation periscopes and the UZO. The optics' magnifications and fields come
//! from [`crate::periscope`].
//!
//! Every frame is rendered relative to an `f64` origin (ADR 0013): the orbit target or the
//! eye position. Unit positions are made relative to it in `f64` before converting to `f32`
//! (see [`crate::world`]), so precision does not depend on the distance from the mission
//! origin.

use std::f64::consts::TAU;

use glam::{DVec3, Quat, Vec3};
use opensh_render::Camera;
use opensh_render::camera::{DEFAULT_FOV_Y, Orbit};
use opensh_sim::UnitId;

use crate::interp::UnitPose;
use crate::periscope::{self, Optic};

/// Bridge eye height above the boat's reference point (at sea level when surfaced) in
/// metres (our estimate for a medium boat's conning tower).
pub const BRIDGE_EYE_HEIGHT: f64 = 5.0;
/// Eye above the model's UZO point (`world::HullShape::uzo`, already at the eyepieces)
/// in metres.
pub const UZO_EYE_ABOVE: f64 = 0.0;
/// Eye above the bridge watch mount point in metres (*our estimate*: a standing man).
pub const WATCH_EYE_ABOVE: f64 = 1.6;
/// Default periscope head height above the boat's reference point in metres (see
/// `session::periscope_eye_height`).
pub const PERISCOPE_HEIGHT: f64 = 7.0;
/// Far plane in metres (beyond the visible horizon of any eye height used here).
pub const FAR: f32 = 60_000.0;
/// Orbit: radians per pixel of mouse drag.
const DRAG_SPEED: f32 = 0.005;
/// First person: radians per pixel of mouse drag (divided by the zoom).
const LOOK_SPEED: f64 = 0.003;
/// Orbit distance limits (metres).
const ORBIT_DISTANCE: (f32, f32) = (5.0, 20_000.0);

/// Which camera is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    /// Orbit around the focused unit.
    External,
    /// On the bridge of the player's boat (zoomed: the binoculars).
    Bridge,
    /// Through the attack periscope of the player's boat.
    Periscope,
    /// Through the observation periscope.
    ObsPeriscope,
    /// Through the UZO on the bridge.
    Uzo,
}

impl ViewMode {
    /// Parses `external`, `bridge`, `periscope` (or `attack`), `observation` (or
    /// `obs-periscope`) or `uzo`.
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "external" => Some(Self::External),
            "bridge" => Some(Self::Bridge),
            "periscope" | "attack" => Some(Self::Periscope),
            "observation" | "obs-periscope" => Some(Self::ObsPeriscope),
            "uzo" => Some(Self::Uzo),
            _ => None,
        }
    }

    /// Name for the HUD.
    pub fn name(self) -> &'static str {
        match self {
            Self::External => "external",
            Self::Bridge => "bridge",
            Self::Periscope => "attack periscope",
            Self::ObsPeriscope => "observation periscope",
            Self::Uzo => "UZO",
        }
    }

    /// A first-person view from the player's boat.
    pub fn first_person(self) -> bool {
        self != Self::External
    }

    /// Looks through a periscope (eye at the periscope head, own boat hidden).
    pub fn periscope(self) -> bool {
        matches!(self, Self::Periscope | Self::ObsPeriscope)
    }
}

/// Camera state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// Active camera.
    pub mode: ViewMode,
    /// External orbit azimuth (radians, `Orbit` convention: 0 = camera south of the target
    /// looking north, positive moves it east).
    pub yaw: f32,
    /// External orbit elevation (radians, positive = above).
    pub pitch: f32,
    /// External orbit distance (metres).
    pub distance: f32,
    /// First-person view direction relative to the bow (compass sense, radians).
    pub look: f64,
    /// First-person view elevation (radians, positive = up).
    pub look_pitch: f64,
    /// High magnification on.
    pub zoomed: bool,
    /// Unit the external camera orbits; `None` = the player's boat.
    pub focus: Option<UnitId>,
    /// Periscope head height above the boat's reference point (metres).
    pub periscope_height: f64,
    /// Optic radius as a fraction of the screen height (`periscope::optic_radius` for the
    /// current screen; sets the optics' camera field of view).
    pub optic_radius: f64,
    /// UZO eye in the boat's model space (from the model's UZO mount), if known.
    pub uzo_eye: Option<DVec3>,
    /// Bridge eye in the boat's model space (from the watch mount), if known.
    pub bridge_eye: Option<DVec3>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            mode: ViewMode::External,
            yaw: 0.6,
            pitch: 0.25,
            distance: 160.0,
            look: 0.0,
            look_pitch: 0.0,
            zoomed: false,
            focus: None,
            periscope_height: PERISCOPE_HEIGHT,
            optic_radius: periscope::OPTIC_RADIUS,
            uzo_eye: None,
            bridge_eye: None,
        }
    }
}

/// A computed viewpoint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewFrame {
    /// Camera relative to `origin`.
    pub camera: Camera,
    /// The render origin (mission frame, metres).
    pub origin: DVec3,
    /// Compass bearing of the view direction (radians).
    pub bearing: f64,
    /// A unit not to draw (the player's boat seen from its own periscope).
    pub hidden: Option<UnitId>,
    /// The mode actually used (first-person modes fall back to external without a boat).
    pub mode: ViewMode,
}

/// The compass bearing of a direction in the engine frame (north = −Z, east = +X).
pub fn bearing_of(dir: Vec3) -> f64 {
    f64::from(dir.x).atan2(-f64::from(dir.z)).rem_euclid(TAU)
}

fn pose_of(poses: &[UnitPose], id: UnitId) -> Option<&UnitPose> {
    poses
        .get(id.index())
        .filter(|p| p.id == id)
        .or_else(|| poses.iter().find(|p| p.id == id))
}

impl View {
    /// The optic looked through, if any.
    pub fn optic(&self) -> Option<&'static Optic> {
        periscope::optic_of(self.mode, self.zoomed)
    }

    /// Magnification of the active camera.
    pub fn magnification(&self) -> f32 {
        self.optic().map_or(1.0, |o| o.magnification(self.zoomed))
    }

    /// Takes the bridge and UZO eye points from the player's boat model.
    pub fn set_eyes(&mut self, shape: &crate::world::HullShape) {
        self.uzo_eye = shape.uzo.map(|p| p.as_dvec3() + DVec3::Y * UZO_EYE_ABOVE);
        self.bridge_eye = shape
            .watch
            .map(|p| p.as_dvec3() + DVec3::Y * WATCH_EYE_ABOVE);
    }

    /// The viewpoint for the given poses.
    pub fn frame(&self, poses: &[UnitPose], player: Option<UnitId>) -> ViewFrame {
        let own = player.and_then(|p| pose_of(poses, p));
        match (self.mode, own) {
            (mode, Some(boat)) if mode.first_person() => {
                // Eye in the boat's model space: the periscope head above the reference
                // point, else the model's UZO / watch position, else a fixed height.
                let model_eye = match mode {
                    ViewMode::Uzo => self.uzo_eye.or(self.bridge_eye),
                    ViewMode::Bridge => self.bridge_eye,
                    _ => None,
                };
                let local = if mode.periscope() {
                    DVec3::Y * self.periscope_height
                } else {
                    model_eye.unwrap_or(DVec3::Y * BRIDGE_EYE_HEIGHT)
                };
                let eye = crate::world::pose_rotation(boat.heading, boat.pitch, boat.roll)
                    .as_dquat()
                    * local;
                // Mounts ride with the hull; a fixed height stays level.
                let eye = if model_eye.is_some() { eye } else { local };
                let fov_y = self.optic().map_or(DEFAULT_FOV_Y, |o| {
                    periscope::fov_y(o, o.magnification(self.zoomed), self.optic_radius)
                });
                let bearing = (boat.heading + self.look).rem_euclid(TAU);
                let rotation = Quat::from_rotation_y(-bearing as f32)
                    * Quat::from_rotation_x(self.look_pitch as f32);
                ViewFrame {
                    camera: Camera {
                        position: Vec3::ZERO,
                        rotation,
                        fov_y,
                        near: 0.2,
                        far: FAR,
                    },
                    origin: boat.position + eye,
                    bearing,
                    // Without the model's mount the UZO's eye would sit inside the tower.
                    hidden: (mode.periscope() || (mode == ViewMode::Uzo && model_eye.is_none()))
                        .then_some(boat.id),
                    mode: self.mode,
                }
            }
            _ => {
                let focus = self
                    .focus
                    .and_then(|f| pose_of(poses, f))
                    .or(own)
                    .or(poses.first());
                let origin = focus.map_or(DVec3::ZERO, |p| p.position + DVec3::Y * 2.0);
                let orbit = Orbit {
                    target: Vec3::ZERO,
                    yaw: self.yaw,
                    pitch: self.pitch,
                    distance: self.distance,
                    fov_y: DEFAULT_FOV_Y,
                };
                let eye = orbit.eye();
                let near = (self.distance * 0.002).max(0.1);
                ViewFrame {
                    camera: Camera::look_at(eye, Vec3::ZERO, DEFAULT_FOV_Y, near, FAR),
                    origin,
                    bearing: bearing_of(-eye),
                    hidden: None,
                    mode: ViewMode::External,
                }
            }
        }
    }

    /// Mouse drag by pixels: orbits, or turns the first-person view.
    pub fn drag(&mut self, dx: f32, dy: f32) {
        match self.mode {
            ViewMode::External => {
                let mut o = Orbit {
                    target: Vec3::ZERO,
                    yaw: self.yaw,
                    pitch: self.pitch,
                    distance: self.distance,
                    fov_y: DEFAULT_FOV_Y,
                };
                o.rotate(-dx * DRAG_SPEED, dy * DRAG_SPEED);
                self.yaw = o.yaw;
                self.pitch = o.pitch;
            }
            _ => {
                let k = LOOK_SPEED / f64::from(self.magnification());
                self.look = (self.look - f64::from(dx) * k).rem_euclid(TAU);
                self.look_pitch = (self.look_pitch + f64::from(dy) * k).clamp(-0.5, 0.8);
            }
        }
    }

    /// Mouse wheel by lines: orbit distance, or zoom in the first-person views.
    pub fn wheel(&mut self, lines: f32) {
        match self.mode {
            ViewMode::External => {
                self.distance =
                    (self.distance * 0.9f32.powf(lines)).clamp(ORBIT_DISTANCE.0, ORBIT_DISTANCE.1);
            }
            _ if lines > 0.0 => self.zoomed = true,
            _ if lines < 0.0 => self.zoomed = false,
            _ => {}
        }
    }

    /// Turns the first-person view to a true bearing, given the boat's heading.
    pub fn look_towards(&mut self, bearing: f64, heading: f64) {
        self.look = (bearing - heading).rem_euclid(TAU);
        self.look_pitch = 0.0;
    }
}

/// The unit after (`forward`) or before `current` among `ids`, wrapping.
pub fn cycle(ids: &[UnitId], current: Option<UnitId>, forward: bool) -> Option<UnitId> {
    if ids.is_empty() {
        return None;
    }
    let n = ids.len();
    let i = current.and_then(|c| ids.iter().position(|&id| id == c));
    let j = match (i, forward) {
        (Some(i), true) => (i + 1) % n,
        (Some(i), false) => (i + n - 1) % n,
        (None, true) => 0,
        (None, false) => n - 1,
    };
    Some(ids[j])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boat(heading: f64) -> UnitPose {
        UnitPose {
            id: UnitId(0),
            position: DVec3::new(1.0e6, -11.0, -2.0e6),
            heading,
            pitch: 0.0,
            roll: 0.0,
        }
    }

    #[test]
    fn periscope_looks_along_the_heading() {
        let view = View {
            mode: ViewMode::Periscope,
            ..View::default()
        };
        let f = view.frame(&[boat(90f64.to_radians())], Some(UnitId(0)));
        assert!((f.bearing - 90f64.to_radians()).abs() < 1e-9);
        assert_eq!(view.magnification(), 1.5);
        assert!(f.camera.fov_y < DEFAULT_FOV_Y * 1.1);
        let fwd = f.camera.forward();
        assert!((fwd - Vec3::X).length() < 1e-5, "{fwd}");
        assert_eq!(
            f.origin,
            DVec3::new(1.0e6, -11.0 + PERISCOPE_HEIGHT, -2.0e6)
        );
        assert_eq!(f.hidden, Some(UnitId(0)));
        assert!((bearing_of(fwd) - f.bearing).abs() < 1e-5);
    }

    #[test]
    fn external_orbits_the_focus_and_falls_back() {
        let view = View {
            mode: ViewMode::Bridge,
            ..View::default()
        };
        let f = view.frame(&[boat(0.0)], None);
        assert_eq!(f.mode, ViewMode::External);
        assert_eq!(f.origin, DVec3::new(1.0e6, -9.0, -2.0e6));
        assert!((bearing_of(f.camera.forward()) - f.bearing).abs() < 1e-5);
    }

    #[test]
    fn cycling_wraps() {
        let ids = [UnitId(0), UnitId(2), UnitId(5)];
        assert_eq!(cycle(&ids, Some(UnitId(5)), true), Some(UnitId(0)));
        assert_eq!(cycle(&ids, Some(UnitId(0)), false), Some(UnitId(5)));
        assert_eq!(cycle(&ids, None, true), Some(UnitId(0)));
        assert_eq!(cycle(&[], None, true), None);
    }
}
