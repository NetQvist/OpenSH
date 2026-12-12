//! The game's cameras: an external orbit around a unit, the free camera (F12: flies
//! through the scene), the bridge (with binoculars), the deck and flak guns, the attack and
//! observation periscopes and the UZO. The optics' magnifications and fields come
//! from [`crate::periscope`]; the bridge and gun eyes and cameras from
//! [`crate::station_eye`].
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
use crate::station_eye::{self, StationCamera, StationEyes};

/// Bridge eye height above the boat's reference point (at sea level when surfaced) in
/// metres (our estimate for a medium boat's conning tower).
pub const BRIDGE_EYE_HEIGHT: f64 = 5.0;
/// Eye above the model's UZO point (`world::HullShape::uzo`, already at the eyepieces)
/// in metres.
pub const UZO_EYE_ABOVE: f64 = 0.0;
/// Eye above the bridge watch mount point in metres (*our estimate*: a standing man).
pub const WATCH_EYE_ABOVE: f64 = 1.6;
/// Default periscope head height above the boat's reference point in metres, until the
/// simulation's head is known (`session::periscope_camera_height`).
pub const PERISCOPE_HEIGHT: f64 = 7.0;
/// Far plane in metres (beyond the visible horizon of any eye height used here).
pub const FAR: f32 = 60_000.0;
/// Orbit: radians per pixel of mouse drag.
const DRAG_SPEED: f32 = 0.005;
/// First person: radians per pixel of mouse drag (divided by the zoom).
const LOOK_SPEED: f64 = 0.003;
/// Orbit distance limits (metres).
const ORBIT_DISTANCE: (f32, f32) = (5.0, 20_000.0);
/// Free camera height limits (metres above sea level): the original's manual gives 50 m
/// above and 300 m below the sea (`notes/manual/player-interface.md`).
pub const FREE_HEIGHT: (f64, f64) = (-300.0, 50.0);
/// Free camera speed (m/s; Shift ×5, Ctrl ×0.2). *Our choice*.
pub const FREE_SPEED: f64 = 15.0;
/// Free camera turn rate (radians per second). *Our choice*.
pub const FREE_TURN: f64 = 0.9;
/// Free camera: metres per wheel line (forward). *Our choice*.
const FREE_WHEEL_STEP: f64 = 10.0;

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
    /// At the deck gun (F10): behind the breech, its sight when zoomed.
    DeckGun,
    /// At a flak gun (F11; which one: [`View::flak_index`]).
    Flak,
    /// The free camera: flies through the scene (arrows, Home/End, mouse look).
    Free,
}

impl ViewMode {
    /// Parses `external`, `bridge`, `periscope` (or `attack`), `observation` (or
    /// `obs-periscope`), `uzo`, `deck-gun`, `flak` or `free`.
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "external" => Some(Self::External),
            "bridge" => Some(Self::Bridge),
            "periscope" | "attack" => Some(Self::Periscope),
            "observation" | "obs-periscope" => Some(Self::ObsPeriscope),
            "uzo" => Some(Self::Uzo),
            "deck-gun" | "deckgun" => Some(Self::DeckGun),
            "flak" | "flak-gun" => Some(Self::Flak),
            "free" | "free-camera" => Some(Self::Free),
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
            Self::DeckGun => "deck gun",
            Self::Flak => "flak gun",
            Self::Free => "free camera",
        }
    }

    /// A first-person view from the player's boat.
    pub fn first_person(self) -> bool {
        !matches!(self, Self::External | Self::Free)
    }

    /// Looks through a periscope (eye at the periscope head; the own boat is drawn).
    pub fn periscope(self) -> bool {
        matches!(self, Self::Periscope | Self::ObsPeriscope)
    }

    /// At a gun (deck gun or flak).
    pub fn gun(self) -> bool {
        matches!(self, Self::DeckGun | Self::Flak)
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
    /// The head of the periscope looked through in the boat's model space (its drawn head,
    /// `World::mast_head`), if the model has that mast; else the camera stands
    /// [`View::periscope_height`] straight above the reference point.
    pub periscope_eye: Option<DVec3>,
    /// Optic radius as a fraction of the screen height (`periscope::optic_radius` for the
    /// current screen; sets the optics' camera field of view).
    pub optic_radius: f64,
    /// UZO eye in the boat's model space (from the model's UZO mount), if known.
    pub uzo_eye: Option<DVec3>,
    /// Bridge eye in the boat's model space (the tower's conning-deck camera dummy, else
    /// above the watch mount), if known.
    pub bridge_eye: Option<DVec3>,
    /// The bridge and gun eyes of the player's boat model.
    pub stations: StationEyes,
    /// Zoom step at a gun (index into its camera's zoom levels; above 0 at the deck gun:
    /// its sight).
    pub gun_zoom: usize,
    /// The flak gun looked from (index into [`StationEyes::flak_eyes`], wrapping).
    pub flak_index: usize,
    /// Free camera eye (mission frame, metres).
    pub free_eye: DVec3,
    /// Free camera view direction (compass bearing, radians).
    pub free_yaw: f64,
    /// Free camera elevation (radians, positive = up).
    pub free_pitch: f64,
}

/// Free camera movement held this frame (each −1, 0 or 1) and the speed factor.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FreeMove {
    /// Forward (+) / back (−).
    pub forward: f64,
    /// Right (+) / left (−) sideways.
    pub strafe: f64,
    /// Up (+) / down (−).
    pub rise: f64,
    /// Turn right (+) / left (−).
    pub turn: f64,
    /// Look up (+) / down (−).
    pub tilt: f64,
    /// Speed factor (Shift 5, Ctrl 0.2, else 1).
    pub speed: f64,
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
            periscope_eye: None,
            optic_radius: periscope::OPTIC_RADIUS,
            uzo_eye: None,
            bridge_eye: None,
            stations: StationEyes::default(),
            gun_zoom: 0,
            flak_index: 0,
            free_eye: DVec3::new(0.0, 10.0, 0.0),
            free_yaw: 0.0,
            free_pitch: 0.0,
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
        if let Some(c) = self.gun_camera() {
            return c.zoom(self.gun_zoom);
        }
        self.optic().map_or(1.0, |o| o.magnification(self.zoomed))
    }

    /// The library camera of a gun view (the deck gun's sight when zoomed), if at a gun.
    pub fn gun_camera(&self) -> Option<&'static StationCamera> {
        let c = station_eye::cameras();
        match self.mode {
            ViewMode::DeckGun if self.deck_sight() => Some(&c.deck_sight),
            ViewMode::DeckGun => Some(&c.deck_gun),
            ViewMode::Flak if self.flak().is_some_and(|f| f.heavy) => Some(&c.heavy_flak),
            ViewMode::Flak => Some(&c.flak),
            _ => None,
        }
    }

    /// Looking through the deck gun's sight: zoomed past the first level (*our reading*:
    /// the deck gun page's frame belongs to the sight camera, and the observed open view at
    /// 1× showed no frame; the zoom steps of the sight then follow).
    pub fn deck_sight(&self) -> bool {
        self.mode == ViewMode::DeckGun && self.gun_zoom > 0
    }

    /// The flak gun looked from, if the boat has one.
    pub fn flak(&self) -> Option<&station_eye::FlakEye> {
        self.stations.flak_at(self.flak_index)
    }

    /// The camera of the bridge view (not zoomed: the binoculars are an optic).
    fn bridge_camera(&self) -> Option<&'static StationCamera> {
        (self.mode == ViewMode::Bridge && !self.zoomed).then(|| &station_eye::cameras().bridge)
    }

    /// The zoom levels of the active gun camera (1 when none).
    pub fn gun_zoom_steps(&self) -> usize {
        match self.mode {
            ViewMode::DeckGun => {
                let c = station_eye::cameras();
                // The open view's level, then the sight's levels above the first.
                1 + c.deck_sight.zoom_levels.len().saturating_sub(1)
            }
            _ => self.gun_camera().map_or(1, |c| c.zoom_levels.len().max(1)),
        }
    }

    /// Next zoom step of a gun (wrapping; Tab).
    pub fn cycle_gun_zoom(&mut self) {
        self.gun_zoom = (self.gun_zoom + 1) % self.gun_zoom_steps().max(1);
    }

    /// Takes the bridge, gun and UZO eye points from the player's boat model.
    pub fn set_eyes(&mut self, shape: &crate::world::HullShape) {
        self.uzo_eye = shape.uzo.map(|p| p.as_dvec3() + DVec3::Y * UZO_EYE_ABOVE);
        self.stations = shape.stations;
        self.bridge_eye = shape
            .stations
            .bridge
            .map(|e| e.position.as_dvec3())
            .or_else(|| {
                shape
                    .watch
                    .map(|p| p.as_dvec3() + DVec3::Y * WATCH_EYE_ABOVE)
            });
    }

    /// Enters a gun station: the gun's rest direction, the first zoom step; `flak` picks the
    /// flak gun (`None`: keep the current one).
    pub fn enter_gun(&mut self, mode: ViewMode, flak: Option<usize>) {
        if self.mode != mode {
            self.look = 0.0;
            self.look_pitch = 0.0;
            self.gun_zoom = 0;
        }
        if let Some(i) = flak {
            if i != self.flak_index {
                self.look = 0.0;
                self.look_pitch = 0.0;
            }
            self.flak_index = i;
        }
        self.mode = mode;
        self.zoomed = false;
    }

    /// Switches to the free camera, starting where the current camera is and looking the
    /// same way (from a first-person view: behind and above the boat as the orbit would).
    pub fn enter_free(&mut self, poses: &[UnitPose], player: Option<UnitId>) {
        if self.mode == ViewMode::Free {
            return;
        }
        let mut from = *self;
        if from.mode.first_person() {
            from.mode = ViewMode::External;
        }
        let f = from.frame(poses, player);
        let fwd = f.camera.forward();
        self.free_eye = f.origin + f.camera.position.as_dvec3();
        self.free_eye.y = self.free_eye.y.clamp(FREE_HEIGHT.0, FREE_HEIGHT.1);
        self.free_yaw = bearing_of(fwd);
        self.free_pitch = f64::from(fwd.y.clamp(-1.0, 1.0)).asin();
        self.mode = ViewMode::Free;
        self.zoomed = false;
    }

    /// Moves the free camera by `m` over `seconds` (wall time).
    pub fn fly(&mut self, m: FreeMove, seconds: f64) {
        if self.mode != ViewMode::Free || !(seconds.is_finite() && seconds > 0.0) {
            return;
        }
        let speed = FREE_SPEED * if m.speed > 0.0 { m.speed } else { 1.0 };
        self.free_yaw = (self.free_yaw + m.turn * FREE_TURN * seconds).rem_euclid(TAU);
        self.free_pitch = (self.free_pitch + m.tilt * FREE_TURN * seconds).clamp(-1.5, 1.5);
        let (s, c) = self.free_yaw.sin_cos();
        // North = −Z, east = +X.
        let ahead = DVec3::new(s, 0.0, -c);
        let right = DVec3::new(c, 0.0, s);
        self.free_eye +=
            (ahead * m.forward + right * m.strafe + DVec3::Y * m.rise) * speed * seconds;
        self.free_eye.y = self.free_eye.y.clamp(FREE_HEIGHT.0, FREE_HEIGHT.1);
    }

    /// The viewpoint for the given poses.
    pub fn frame(&self, poses: &[UnitPose], player: Option<UnitId>) -> ViewFrame {
        let own = player.and_then(|p| pose_of(poses, p));
        if self.mode == ViewMode::Free {
            let rotation = Quat::from_rotation_y(-self.free_yaw as f32)
                * Quat::from_rotation_x(self.free_pitch as f32);
            return ViewFrame {
                camera: Camera {
                    position: Vec3::ZERO,
                    rotation,
                    fov_y: DEFAULT_FOV_Y,
                    near: 0.2,
                    far: FAR,
                },
                origin: self.free_eye,
                bearing: self.free_yaw,
                hidden: None,
                mode: ViewMode::Free,
            };
        }
        match (self.mode, own) {
            (mode, Some(boat)) if mode.first_person() => {
                // Eye in the boat's model space: the drawn head of the periscope looked
                // through, the model's UZO / watch position, a gun's sight; else a fixed
                // height above the reference point.
                let deck = if self.deck_sight() {
                    self.stations.deck_sight.or(self.stations.deck_gun)
                } else {
                    self.stations.deck_gun
                };
                let gun_eye = match mode {
                    ViewMode::DeckGun => deck,
                    ViewMode::Flak => self.flak().map(|f| f.eye),
                    _ => None,
                };
                let model_eye = match mode {
                    // At the scope's head, which rides with the hull.
                    _ if mode.periscope() => self.periscope_eye,
                    ViewMode::Uzo => self.uzo_eye.or(self.bridge_eye),
                    ViewMode::Bridge => self.bridge_eye,
                    // Without the gun in the model: from the bridge.
                    ViewMode::DeckGun | ViewMode::Flak => {
                        gun_eye.map(|e| e.position.as_dvec3()).or(self.bridge_eye)
                    }
                    _ => None,
                };
                // A gun looks along its rest direction plus the turn.
                let rest = gun_eye.map_or(0.0, |e| e.yaw);
                let local = model_eye.unwrap_or(if mode.periscope() {
                    DVec3::Y * self.periscope_height
                } else {
                    DVec3::Y * BRIDGE_EYE_HEIGHT
                });
                let eye = crate::world::pose_rotation(boat.heading, boat.pitch, boat.roll)
                    .as_dquat()
                    * local;
                // Mounts ride with the hull; a fixed height stays level.
                let eye = if model_eye.is_some() { eye } else { local };
                let station_cam = self.gun_camera().or(self.bridge_camera());
                let fov_y = match (self.optic(), station_cam) {
                    (Some(o), _) => {
                        periscope::fov_y(o, o.magnification(self.zoomed), self.optic_radius)
                    }
                    (None, Some(c)) => c.fov_y(self.magnification()),
                    (None, None) => DEFAULT_FOV_Y,
                };
                let near = station_cam.map_or(0.2, |c| c.near.clamp(0.05, 1.0));
                let bearing = (boat.heading + rest + self.look).rem_euclid(TAU);
                let rotation = Quat::from_rotation_y(-bearing as f32)
                    * Quat::from_rotation_x(self.look_pitch as f32);
                ViewFrame {
                    camera: Camera {
                        position: Vec3::ZERO,
                        rotation,
                        fov_y,
                        near,
                        far: FAR,
                    },
                    origin: boat.position + eye,
                    bearing,
                    // The own boat stays in every optic (the periscope sees its deck, bow
                    // and wake); only without the model's mount would the UZO's eye sit
                    // inside the tower.
                    hidden: (mode == ViewMode::Uzo && model_eye.is_none()).then_some(boat.id),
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
            ViewMode::Free => {
                self.free_yaw = (self.free_yaw - f64::from(dx) * LOOK_SPEED).rem_euclid(TAU);
                self.free_pitch = (self.free_pitch + f64::from(dy) * LOOK_SPEED).clamp(-1.5, 1.5);
            }
            _ => {
                let k = LOOK_SPEED / f64::from(self.magnification());
                self.look = (self.look - f64::from(dx) * k).rem_euclid(TAU);
                let pitch = self.look_pitch + f64::from(dy) * k;
                // The data's elevation limits at the bridge and the guns.
                self.look_pitch = match self.gun_camera().or(self.bridge_camera()) {
                    Some(c) => c.clamp_pitch(pitch),
                    None => pitch.clamp(-0.5, 0.8),
                };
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
            ViewMode::Free => self.fly(
                FreeMove {
                    forward: f64::from(lines),
                    speed: FREE_WHEEL_STEP / FREE_SPEED,
                    ..FreeMove::default()
                },
                1.0,
            ),
            ViewMode::DeckGun | ViewMode::Flak => {
                let top = self.gun_zoom_steps().saturating_sub(1);
                if lines > 0.0 {
                    self.gun_zoom = (self.gun_zoom + 1).min(top);
                } else if lines < 0.0 {
                    self.gun_zoom = self.gun_zoom.saturating_sub(1);
                }
            }
            _ if lines > 0.0 => self.zoomed = true,
            _ if lines < 0.0 => self.zoomed = false,
            _ => {}
        }
    }

    /// Turns the first-person view to a true bearing, given the boat's heading.
    pub fn look_towards(&mut self, bearing: f64, heading: f64) {
        let rest = match self.mode {
            ViewMode::DeckGun => self.stations.deck_gun.map_or(0.0, |e| e.yaw),
            ViewMode::Flak => self.flak().map_or(0.0, |f| f.eye.yaw),
            _ => 0.0,
        };
        self.look = (bearing - heading - rest).rem_euclid(TAU);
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
        // The own boat is drawn through the periscope (its deck, bow and wake).
        assert_eq!(f.hidden, None);
        assert!((bearing_of(fwd) - f.bearing).abs() < 1e-5);
    }

    #[test]
    fn own_boat_drawn_in_the_optics_and_on_the_bridge() {
        let poses = [boat(0.0)];
        for mode in [
            ViewMode::Periscope,
            ViewMode::ObsPeriscope,
            ViewMode::Bridge,
            ViewMode::External,
        ] {
            let view = View {
                mode,
                ..View::default()
            };
            assert_eq!(view.frame(&poses, Some(UnitId(0))).hidden, None, "{mode:?}");
        }
        // The UZO without the model's mount would look from inside the tower.
        let uzo = View {
            mode: ViewMode::Uzo,
            ..View::default()
        };
        assert_eq!(uzo.frame(&poses, Some(UnitId(0))).hidden, Some(UnitId(0)));
    }

    #[test]
    fn periscope_eye_at_the_scopes_drawn_head_riding_with_the_hull() {
        // The attack scope's head 1.4 m forward of the reference point, 10.5 m up; the
        // boat heading east: the eye stands 1.4 m east of it.
        let view = View {
            mode: ViewMode::Periscope,
            periscope_height: 3.0,
            periscope_eye: Some(DVec3::new(0.0, 10.5, -1.4)),
            ..View::default()
        };
        let b = boat(std::f64::consts::FRAC_PI_2);
        let f = view.frame(&[b], Some(UnitId(0)));
        let d = f.origin - b.position;
        assert!((d - DVec3::new(1.4, 10.5, 0.0)).length() < 1e-5, "{d}");
        // Its own boat stays drawn (the deck, bow and wake are seen).
        assert_eq!(f.hidden, None);
        // Without the model's mast: straight above the reference point.
        let level = View {
            periscope_eye: None,
            ..view
        };
        let d = level.frame(&[b], Some(UnitId(0))).origin - b.position;
        assert!((d - DVec3::new(0.0, 3.0, 0.0)).length() < 1e-9, "{d}");
    }

    #[test]
    fn periscope_eye_at_the_head_height() {
        // A head 0.5 m under the water: the camera is under the sea level too.
        let view = View {
            mode: ViewMode::Periscope,
            periscope_height: 10.5,
            ..View::default()
        };
        let f = view.frame(&[boat(0.0)], Some(UnitId(0)));
        assert!((f.origin.y - (-0.5)).abs() < 1e-9, "{}", f.origin.y);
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
    fn free_camera_starts_at_the_orbit_eye_and_flies() {
        let mut view = View {
            mode: ViewMode::Periscope,
            ..View::default()
        };
        let poses = [boat(0.0)];
        let orbit = View::default().frame(&poses, Some(UnitId(0)));
        view.enter_free(&poses, Some(UnitId(0)));
        assert_eq!(view.mode, ViewMode::Free);
        let f = view.frame(&poses, Some(UnitId(0)));
        let eye = orbit.origin + orbit.camera.position.as_dvec3();
        assert!((f.origin - eye).length() < 1e-3, "{} {}", f.origin, eye);
        assert!((f.camera.forward() - orbit.camera.forward()).length() < 1e-3);
        assert!(!ViewMode::Free.first_person());
        // Face east, fly 2 s forward at Shift speed: +X by 150 m.
        view.free_yaw = std::f64::consts::FRAC_PI_2;
        let before = view.free_eye;
        view.fly(
            FreeMove {
                forward: 1.0,
                speed: 5.0,
                ..FreeMove::default()
            },
            2.0,
        );
        let d = view.free_eye - before;
        assert!((d.x - 150.0).abs() < 1e-6 && d.z.abs() < 1e-6, "{d}");
        // Height limits.
        view.fly(
            FreeMove {
                rise: -1.0,
                speed: 5.0,
                ..FreeMove::default()
            },
            100.0,
        );
        assert_eq!(view.free_eye.y, FREE_HEIGHT.0);
        view.fly(
            FreeMove {
                rise: 1.0,
                speed: 5.0,
                ..FreeMove::default()
            },
            100.0,
        );
        assert_eq!(view.free_eye.y, FREE_HEIGHT.1);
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
