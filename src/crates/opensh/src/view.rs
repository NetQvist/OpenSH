//! The game's cameras: an external orbit around a unit, the free camera (F12: flies
//! through the scene), the bridge (with binoculars), the deck and flak guns, the attack and
//! observation periscopes and the UZO. The optics' magnifications and fields come
//! from [`opensh_hud::periscope`]; the bridge and gun eyes and cameras from
//! [`crate::station_eye`]. A first-person view rides with the hull and swings and jolts by
//! its camera's pendulums ([`View::advance_sway`]); a near blast fades the screen
//! ([`View::screen_fade`]).
//!
//! Every frame is rendered relative to an `f64` origin: the orbit target or the
//! eye position. Unit positions are made relative to it in `f64` before converting to `f32`
//! (see [`crate::world`]), so precision does not depend on the distance from the mission
//! origin.

use std::f64::consts::TAU;

use glam::{DVec3, Quat, Vec3};
use opensh_render::Camera;
use opensh_render::camera::{DEFAULT_FOV_Y, Orbit};
use opensh_sim::UnitId;
use opensh_sim::sensors::periscope::Scope;

use std::sync::Arc;

use crate::station_eye::{self, StationCamera, StationCameras, StationEyes, SwayState};
use opensh_gamesound::audio::Ears;
use opensh_gamesound::sound_map;
use opensh_hud::periscope::{self, Optic, OpticSet};
use opensh_sim::pose::UnitPose;

mod camera;
mod frame;
pub use frame::camera_jolts;
mod input;
mod state;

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
/// A near blast's screen fade ([`View::screen_fade`]): the picture darkens toward black over
/// this many seconds (the first of the two stages, *reference*; the time a *guess*).
pub const FADE_DOWN: f64 = 0.15;
/// The fade's second stage: the picture clears again over this many seconds (*guess*).
pub const FADE_BACK: f64 = 1.5;
/// The fade's depth for a blast at the boat (0 clear .. 1 black), scaled by the blast's
/// closeness (`opensh_gamesound::concussion::NearBlast::closeness`). *Guess.*
pub const FADE_DEPTH: f64 = 0.8;
/// Lowest point (m above the sea level) the external camera orbits when it looks at
/// another unit than the own boat: a sinking ship's camera stays over the place she went
/// down (*our choice*; the original's camera on a sunk ship is not observed).
pub const SUNK_FOCUS_HEIGHT: f64 = 2.0;
/// Far plane in metres (beyond the visible horizon of any eye height used here).
pub const FAR: f32 = 60_000.0;
/// Orbit: radians per pixel of mouse drag.
const DRAG_SPEED: f32 = 0.005;
/// First person: radians per pixel of mouse drag (divided by the zoom).
const LOOK_SPEED: f64 = 0.003;
/// Orbit distance limits (metres).
const ORBIT_DISTANCE: (f32, f32) = (5.0, 20_000.0);
/// Free camera: the lowest it goes (metres; 300 m below the sea, *our choice*). The highest
/// and the pitch limit are its `FreeMove` caps (`station_eye::FreeCamera`, [`View::free_caps`]).
pub const FREE_DEPTH: f64 = -300.0;
/// Free camera: acceleration of the forward / back movement while the key is held
/// (m/s², so the distance is `78 t²`; Shift ×5, Ctrl ×0.2). Tuned: 0.2 s still over the fore
/// deck, 0.6 s just short of the stem, 0.7 s about a boat's width ahead of it (3 / 28 / 38 m).
pub const FREE_ACCEL: f64 = 156.0;
/// Free camera: top speed of the held movement (m/s). *Our choice* (the ramp reaches it after
/// about one second).
pub const FREE_MAX_SPEED: f64 = 150.0;
/// Free camera turn rate (radians per second): 55 °/s, tuned
/// (180° in about 3.3 s, 2.75 s fell short).
pub const FREE_TURN: f64 = 0.96;
/// Free camera: metres per wheel line, along the view direction (looking down and
/// scrolling back moves back and up). *Our choice* of size.
const FREE_WHEEL_STEP: f64 = 10.0;
/// Free camera start: metres ahead of the boat's reference point (about amidships),
/// looking forward along the boat. Tuned: level view, the fore casing running
/// down to the bottom of the view and the stem about 10-15° below the horizon.
pub const FREE_START_AHEAD: f64 = 0.0;
/// Free camera start height above the sea (metres): above the deck, clear of the hull as
/// it rides the waves (at 3 m it sat inside the hull in a seaway).
pub const FREE_START_HEIGHT: f64 = 8.0;
/// Free camera: height of one End / Home step (metres): from the start, one step is near
/// the water, two the waterline, three under it. Tuned.
pub const FREE_STEP_HEIGHT: f64 = 1.5;
/// Free camera: seconds of End / Home held per step (the first step comes after one interval).
/// Tuned (about one per 0.1 s of key).
pub const FREE_STEP_SECONDS: f64 = 0.1;
/// Ship camera: distance from the boat at the start (metres) before the ship's length is
/// known ([`View::fit_ship_distance`]). *Our choice*.
pub const SHIP_DISTANCE: f32 = 90.0;
/// Ship camera: distance at the start in lengths of the ridden ship: every stock boat
/// fills about 63 % of the picture's width, the Type IIA as the Type XXI (the ship camera
/// screenshots of the eight stock boats, the observer, 2026-12-15; fitted at our field of
/// view: a Type VIIC 644 of 1024 px at 86 m).
pub const SHIP_DISTANCE_LENGTHS: f32 = 1.28;
/// The ship camera's start azimuth from astern: the starboard beam, so the ship shows its
/// starboard side with the bow to the right (observed, `camera/notes.md`).
pub const SHIP_START_YAW: f32 = std::f32::consts::FRAC_PI_2;
/// The ship camera's start elevation (radians): looking down on the boat, the horizon
/// about 70 px below the top of a 1024 × 768 picture (observed 57-76 px on the eight stock
/// boats, the observer, 2026-12-15; fitted at our field of view).
pub const SHIP_START_PITCH: f32 = 0.37;
/// Ship camera: Home / End speed (metres per second, away / closer). Home is the observer's
/// account; End as the way back is *our choice*.
const SHIP_ZOOM_SPEED: f32 = 30.0;
/// Ship camera: how fast the keyed turn rate follows the keys (per second): each step the rate
/// moves `min(1, SHIP_TURN_RESPONSE × dt)` of the way to the keys' rate (*reference*; about
/// 0.1 s to settle).
pub const SHIP_TURN_RESPONSE: f64 = 10.0;
/// Ship camera: the keyed turn rate at full input (radians per second) where its chain has no
/// `SphericalMove` rate (`station_eye::StationCamera::turn_rate`; every set's is 120°/s, so
/// this is that, *data*).
pub const SHIP_TURN_FALLBACK: f64 = 120.0 * std::f64::consts::PI / 180.0;
/// The menu string of the free camera's title (`EXTERNAL VIEW`), as the station's.
pub const FREE_TITLE: u32 = 3701;
/// The menu string of the ship camera's title (`SHIP CAMERA`).
pub const SHIP_TITLE: u32 = 3714;

/// Distance covered after holding the free camera's forward key for `t` seconds (metres
/// at speed factor 1): constant acceleration up to [`FREE_MAX_SPEED`].
pub fn free_ramp_distance(t: f64) -> f64 {
    let t = t.max(0.0);
    let tc = FREE_MAX_SPEED / FREE_ACCEL;
    if t <= tc {
        0.5 * FREE_ACCEL * t * t
    } else {
        0.5 * FREE_ACCEL * tc * tc + FREE_MAX_SPEED * (t - tc)
    }
}

pub use opensh_player::view::ViewMode;

/// One step of a keyed turn rate towards the keys' rate `input` over `dt` seconds:
/// `rate + (input − rate) × min(1, SHIP_TURN_RESPONSE × dt)` (*reference*), so the turn
/// starts and stops over about a tenth of a second at any frame rate.
pub fn approach_rate(rate: f64, input: f64, dt: f64) -> f64 {
    if !(dt.is_finite() && dt > 0.0) {
        return rate;
    }
    rate + (input - rate) * (SHIP_TURN_RESPONSE * dt).min(1.0)
}

/// Where an optic was left: its train relative to the bow, its elevation and its power.
/// Each periscope keeps its own ([`View::scope_aims`]): the two are separate instruments,
/// so switching between them shows each where it was last left.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Aim {
    /// Direction relative to the bow (compass sense, radians).
    pub look: f64,
    /// Elevation (radians, positive = up).
    pub look_pitch: f64,
    /// High magnification on.
    pub zoomed: bool,
}

/// Camera state.
#[derive(Debug, Clone, PartialEq)]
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
    /// Where each periscope was left (by [`Scope::index`]). The active view's aim is
    /// [`View::look`], [`View::look_pitch`] and [`View::zoomed`]; at a periscope its own
    /// entry here is stale until the view leaves it ([`View::set_mode`]; read a scope's
    /// aim with [`View::scope_aim`]).
    pub scope_aims: [Aim; 2],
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
    /// Free camera: direction (−1, 0, 1) and seconds the forward / back key has been held.
    pub free_fwd: (f64, f64),
    /// Free camera: direction and seconds Home / End has been held, and the steps taken.
    pub free_rise: (f64, f64, u32),
    /// Ship camera azimuth relative to the ship's heading (radians, 0 = astern,
    /// [`SHIP_START_YAW`] the starboard beam): always counted from the bow.
    pub ship_yaw: f32,
    /// The ship camera's view is built on the ridden ship's tilted up, the horizon rolling
    /// and pitching with her; else on the true vertical, a level horizon (the camera's
    /// `Tight` off or on; the data's `Cam_tight_toggle` flips it, [`View::toggle_ship_tight`]).
    pub ship_loose: bool,
    /// The ship camera's keyed turn rates (yaw, pitch; radians per second), following the
    /// keys ([`approach_rate`]).
    pub ship_rate: (f64, f64),
    /// The unit a `Targetable` camera's azimuth locks onto (`None`: no lock;
    /// `station_eye::TurnLimits::azimuth`). The ship camera's chain is `Targetable` in no set.
    pub look_target: Option<UnitId>,
    /// The ship the ship camera rides (`,` steps through the ships); `None`: the player's
    /// boat.
    pub ship_focus: Option<UnitId>,
    /// Ship camera elevation (radians, positive = above).
    pub ship_pitch: f32,
    /// Ship camera distance from the boat (metres).
    pub ship_distance: f32,
    /// The ship camera's start distance waits for the ridden ship's length
    /// ([`Self::fit_ship_distance`]).
    pub ship_fit_pending: bool,
    /// The ship camera circles the ridden ship's place on the surface, not her sunk hull
    /// (the boat-lost results page, `crate::loss`).
    pub ship_surface: bool,
    /// Ship camera zoom step (index into its library camera's zoom levels,
    /// `station_eye::StationCameras::ship`).
    pub ship_zoom: usize,
    /// Vertical field of view of the outside cameras (external, ship, free; radians): the
    /// Graphics page's setting. The optics and stations keep the data's.
    pub outside_fov: f32,
    /// The aiming views (periscopes, UZO, binoculars, gun sights) hold the horizon steady
    /// against the hull's wave motion; off with the realism option "No stabilize view"
    /// ("Disabling camera stabilization will make aiming and observing targets difficult
    /// in rough seas", its text, data).
    pub stabilize: bool,
    /// The remote camera's shot this frame (eye, look-at point; mission frame), set from
    /// `crate::remote_cam::RemoteCam::shot` before the frame; `None`: the external orbit.
    pub remote_shot: Option<(DVec3, DVec3)>,
    /// The data set's optics (`crate::profile::SetRules::optics`; stock until the game sets
    /// its data's).
    pub optics: Arc<OpticSet>,
    /// The data set's surfaced station cameras (`crate::profile::SetRules::cameras`; stock
    /// until the game sets its data's).
    pub cameras: Arc<StationCameras>,
    /// The first-person camera's pendulums in motion ([`View::advance_sway`]).
    pub sway: SwayState,
    /// The view [`View::sway`] swings for (another view starts it again at rest).
    pub sway_mode: Option<ViewMode>,
    /// The near blasts seen (simulation seconds, closeness), for [`View::screen_fade`].
    pub near_blasts: Vec<(f64, f64)>,
    /// Shown game time of the mission's first shown frame, where the start fade begins
    /// ([`View::mark_shown`]; `None`: not shown yet, no start fade).
    pub shown_from: Option<f64>,
}

pub use opensh_player::view::FreeMove;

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
            scope_aims: [Aim::default(); 2],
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
            free_fwd: (0.0, 0.0),
            free_rise: (0.0, 0.0, 0),
            ship_yaw: SHIP_START_YAW,
            ship_loose: false,
            ship_rate: (0.0, 0.0),
            look_target: None,
            ship_focus: None,
            ship_pitch: SHIP_START_PITCH,
            ship_distance: SHIP_DISTANCE,
            ship_fit_pending: true,
            ship_surface: false,
            ship_zoom: 0,
            outside_fov: DEFAULT_FOV_Y,
            stabilize: true,
            remote_shot: None,
            optics: Arc::new(OpticSet::default()),
            cameras: Arc::new(station_eye::STOCK_CAMERAS),
            sway: SwayState::default(),
            sway_mode: None,
            near_blasts: Vec::new(),
            shown_from: None,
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
    /// Looking through an optic (a periscope, the UZO, the bridge binoculars).
    pub optic: bool,
}

impl ViewFrame {
    /// The listener at this camera; `station_open` when a station screen covers the view
    /// (maps, crew screen, recognition manual).
    pub fn ears(&self, station_open: bool) -> Ears {
        let position = self.origin + self.camera.position.as_dvec3();
        Ears {
            position,
            forward: self.camera.forward(),
            up: self.camera.rotation * Vec3::Y,
            listening: sound_map::listening(self.mode.vantage(station_open), position.y),
        }
    }
}

/// The compass bearing of a direction in the engine frame (north = −Z, east = +X).
pub fn bearing_of(dir: Vec3) -> f64 {
    opensh_core::angle::bearing_of(dir.as_dvec3())
}

fn pose_of(poses: &[UnitPose], id: UnitId) -> Option<&UnitPose> {
    opensh_sim::pose::pose_in(poses, id)
}

/// A mouse drag of `dx`, `dy` pixels (screen: right and down positive) as a turn of a
/// first-person view or a laid gun: yaw (+ right) and pitch (+ up) at `k` radians per
/// pixel. Never inverted: dragging left turns the view left, up turns it up (the
/// observer's rule, 2026-12-14; `instructions/code-conventions.md`).
pub fn drag_turn(dx: f32, dy: f32, k: f64) -> (f64, f64) {
    (f64::from(dx) * k, -f64::from(dy) * k)
}

/// The units the player's own sensors hold now, in id order without repeats: the watch's
/// and periscopes' contacts (`Snapshot::contacts`), the hydrophone's
/// (`PlayerView::sound_contacts`) and the radar's (`PlayerView::radar`). Units known only
/// by radio are not among them.
pub fn own_sensor_contacts(snap: &opensh_sim::Snapshot) -> Vec<UnitId> {
    let mut ids: Vec<UnitId> = snap.contacts.iter().map(|c| c.target).collect();
    if let Some(p) = &snap.player {
        ids.extend(p.sound_contacts.iter().map(|c| c.target));
        if let Some(r) = &p.radar {
            ids.extend(r.contacts.iter().map(|c| c.target));
        }
    }
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// The units the external and ship cameras' next / previous keys step through, in id
/// order: the player's own boat (`player`), always, and each other unit that `pick`
/// accepts and the player's own sensors hold (`held`, [`own_sensor_contacts`]). An
/// undetected unit, or one known only by radio, is never in it; a sinking ship stays in
/// it while she is held. With no contacts it is the boat alone. Without a player boat
/// (no own sensors: a scenario with none) every unit `pick` accepts is in it.
pub fn held_units(
    units: &[opensh_sim::snapshot::UnitView],
    player: Option<UnitId>,
    held: &[UnitId],
    pick: impl Fn(&opensh_sim::snapshot::UnitView) -> bool,
) -> Vec<UnitId> {
    units
        .iter()
        .filter(|u| Some(u.id) == player || (pick(u) && (player.is_none() || held.contains(&u.id))))
        .map(|u| u.id)
        .collect()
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
mod tests;
