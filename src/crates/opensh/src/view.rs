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
use opensh_sim::sensors::periscope::Scope;

use std::sync::Arc;

use crate::periscope::{self, Optic, OpticSet};
use crate::station_eye::{self, StationCamera, StationCameras, StationEyes};
use opensh_gamesound::audio::Ears;
use opensh_gamesound::sound_map::{self, Vantage};
use opensh_sim::pose::UnitPose;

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
/// Share of the hull's wave pitch and roll that tilts a first-person view (bridge, UZO,
/// guns, periscopes): the horizon rocks with the boat, a little less than the hull
/// (the watch keeps his head level, in part). *Guess*; no observation of the original's
/// bridge view in a seaway yet.
pub const HULL_TILT_SHARE: f64 = 0.6;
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
/// Free camera height limits (metres above sea level): the original's manual gives 50 m
/// above and 300 m below the sea (`notes/manual/player-interface.md`).
pub const FREE_HEIGHT: (f64, f64) = (-300.0, 50.0);
/// Free camera: acceleration of the forward / back movement while the key is held
/// (m/s², so the distance is `78 t²`; Shift ×5, Ctrl ×0.2). Fitted to the observer's account
/// (2026-12-13, `notes/observed/presentation/external-cameras.md`): 0.2 s still over the fore deck, 0.6 s
/// just short of the stem, 0.7 s about a boat's width ahead of it (3 / 28 / 38 m).
pub const FREE_ACCEL: f64 = 156.0;
/// Free camera: top speed of the held movement (m/s). *Our choice* (the account has no
/// limit; the ramp reaches it after about one second).
pub const FREE_MAX_SPEED: f64 = 150.0;
/// Free camera turn rate (radians per second): 55 °/s, fitted to the observer's account
/// (180° in about 3.3 s, 2.75 s fell short).
pub const FREE_TURN: f64 = 0.96;
/// Free camera: metres per wheel line, along the view direction (looking down and
/// scrolling back moves back and up; the observer, 2026-12-13). *Our choice* of size.
const FREE_WHEEL_STEP: f64 = 10.0;
/// Free camera start: metres ahead of the boat's reference point (about amidships),
/// looking forward along the boat. Fitted to the original's first frame
/// (`notes/observed/presentation/external-cameras.md`): level view, the fore casing running
/// down to the bottom of the view and the stem about 10-15° below the horizon.
pub const FREE_START_AHEAD: f64 = 0.0;
/// Free camera start height above the sea (metres): above the deck, clear of the hull as
/// it rides the waves (at 3 m it sat inside the hull in a seaway; the observer, 2026-12-13).
pub const FREE_START_HEIGHT: f64 = 8.0;
/// Free camera: height of one End / Home step (metres): from the start, one step is near
/// the water, two the waterline, three under it. Fitted to the account.
pub const FREE_STEP_HEIGHT: f64 = 1.5;
/// Free camera: seconds of End / Home held per step (the first step comes after one interval).
/// Fitted to the account ("about one per 0.1 s of key").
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
    /// The ship camera (F12, then `,`): fixed on the player's boat, moving with it;
    /// a drag swings it round and over the boat, Home moves it away.
    Ship,
    /// The remote camera (the data's `Remote_camera`): rides behind one of the player's
    /// weapons in flight (`crate::remote_cam`); its shot is [`View::remote_shot`].
    Remote,
}

impl ViewMode {
    /// Parses `external`, `bridge`, `periscope` (or `attack`), `observation` (or
    /// `obs-periscope`), `uzo`, `deck-gun`, `flak`, `free` or `ship`.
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
            "ship" | "ship-camera" => Some(Self::Ship),
            "remote" | "remote-camera" => Some(Self::Remote),
            _ => None,
        }
    }

    /// The line naming the view on the HUD (the data's camera names, the orbit and the free
    /// camera both `EXTERNAL VIEW` as in [`View::title_string`]; OpenSH's own for the remote
    /// camera).
    pub fn text_id(self) -> u32 {
        use crate::text_ids as t;
        match self {
            Self::External => t::EXTERNAL_VIEW,
            Self::Bridge => t::BRIDGE_VIEW,
            Self::Periscope => t::ATTACK_PERISCOPE_VIEW,
            Self::ObsPeriscope => t::OBS_PERISCOPE_VIEW,
            Self::Uzo => t::UZO_VIEW,
            Self::DeckGun => t::DECK_GUN_VIEW,
            Self::Flak => t::FLAK_VIEW,
            Self::Free => t::EXTERNAL_VIEW,
            Self::Ship => t::SHIP_CAMERA_VIEW,
            Self::Remote => t::REMOTE_CAMERA,
        }
    }

    /// A first-person view from the player's boat.
    pub fn first_person(self) -> bool {
        !matches!(
            self,
            Self::External | Self::Free | Self::Ship | Self::Remote
        )
    }

    /// Looks through a periscope (eye at the periscope head; the own boat is drawn).
    pub fn periscope(self) -> bool {
        matches!(self, Self::Periscope | Self::ObsPeriscope)
    }

    /// The periscope this view looks through, if it is one.
    pub fn scope(self) -> Option<Scope> {
        match self {
            Self::Periscope => Some(Scope::Attack),
            Self::ObsPeriscope => Some(Scope::Observation),
            _ => None,
        }
    }

    /// At a gun (deck gun or flak).
    pub fn gun(self) -> bool {
        matches!(self, Self::DeckGun | Self::Flak)
    }

    /// Where this camera hears from: inside the hull at a periscope or when a station
    /// screen covers the view (`station_open`: maps, crew screen, recognition manual, the
    /// 2D pages such as the briefing, or one of the boat's rooms), on deck at the bridge,
    /// UZO and guns, else outside.
    pub fn vantage(self, station_open: bool) -> Vantage {
        if station_open || self.periscope() {
            Vantage::Station
        } else if matches!(
            self,
            Self::External | Self::Free | Self::Ship | Self::Remote
        ) {
            Vantage::Outside
        } else {
            Vantage::Deck
        }
    }
}

/// Where an optic was left: its train relative to the bow, its elevation and its power.
/// Each periscope keeps its own ([`View::scope_aims`]): the two are separate instruments,
/// so switching between them shows each where it was last left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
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
    /// [`SHIP_START_YAW`] the starboard beam).
    pub ship_yaw: f32,
    /// The ship camera holds its compass bearing instead of riding with the ship's heading
    /// (the data's `Cam_tight_toggle`; then [`Self::ship_yaw`] is a bearing in the orbit's
    /// convention).
    pub ship_loose: bool,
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
    /// Speed factor (the data's `_fast` movement commands 5, else 1; `keymap::KeyMap::free_move`).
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
            ship_focus: None,
            ship_pitch: SHIP_START_PITCH,
            ship_distance: SHIP_DISTANCE,
            ship_fit_pending: true,
            ship_zoom: 0,
            outside_fov: DEFAULT_FOV_Y,
            stabilize: true,
            remote_shot: None,
            optics: Arc::new(OpticSet::default()),
            cameras: Arc::new(station_eye::STOCK_CAMERAS),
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
    poses
        .get(id.index())
        .filter(|p| p.id == id)
        .or_else(|| poses.iter().find(|p| p.id == id))
}

impl View {
    /// Switches the active camera to `mode`. Leaving a periscope keeps its aim
    /// ([`View::scope_aims`]); entering one takes up its own aim, so each periscope turns,
    /// tilts and zooms on its own. The other first-person views go on from the last aim.
    pub fn set_mode(&mut self, mode: ViewMode) {
        if mode == self.mode {
            return;
        }
        if mode == ViewMode::Ship {
            self.ship_fit_pending = true;
        }
        if let Some(s) = self.mode.scope() {
            self.scope_aims[s.index()] = self.aim();
        }
        if let Some(s) = mode.scope() {
            let a = self.scope_aims[s.index()];
            self.look = a.look;
            self.look_pitch = a.look_pitch;
            self.zoomed = a.zoomed;
        }
        self.mode = mode;
    }

    /// The active view's aim.
    pub fn aim(&self) -> Aim {
        Aim {
            look: self.look,
            look_pitch: self.look_pitch,
            zoomed: self.zoomed,
        }
    }

    /// Where periscope `scope` points: the live aim while it is looked through, else where
    /// it was left. The drawn mast turns with it (`world::masts`), whatever the camera.
    pub fn scope_aim(&self, scope: Scope) -> Aim {
        if self.mode.scope() == Some(scope) {
            self.aim()
        } else {
            self.scope_aims[scope.index()]
        }
    }

    /// The optic looked through, if any.
    pub fn optic(&self) -> Option<&Optic> {
        periscope::optic_of(&self.optics, self.mode, self.zoomed)
    }

    /// An aiming view: an optic (periscope, UZO, binoculars) or a gun's sight, the views
    /// "No stabilize view" lets rock with the hull.
    pub fn aiming(&self) -> bool {
        self.optic().is_some() || self.gun_camera().is_some()
    }

    /// Magnification of the active camera.
    pub fn magnification(&self) -> f32 {
        if let Some(c) = self.gun_camera() {
            return c.zoom(self.gun_zoom);
        }
        self.optic().map_or(1.0, |o| o.magnification(self.zoomed))
    }

    /// The library camera of a gun view (the deck gun's sight when zoomed), if at a gun.
    pub fn gun_camera(&self) -> Option<&StationCamera> {
        let c = &*self.cameras;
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
    fn bridge_camera(&self) -> Option<&StationCamera> {
        (self.mode == ViewMode::Bridge && !self.zoomed).then(|| &self.cameras.bridge)
    }

    /// The zoom levels of the active gun camera (1 when none).
    pub fn gun_zoom_steps(&self) -> usize {
        match self.mode {
            ViewMode::DeckGun => {
                let c = &self.cameras;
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

    /// The ship camera's zoom (its library camera's level at [`View::ship_zoom`]).
    pub fn ship_magnification(&self) -> f32 {
        self.cameras.ship.zoom(self.ship_zoom)
    }

    /// The ship camera's vertical field: the outside cameras' field narrowed by its zoom.
    fn ship_fov(&self) -> f32 {
        let z = self.ship_magnification().max(1.0);
        2.0 * ((self.outside_fov * 0.5).tan() / z).atan()
    }

    /// One zoom step in (`delta` > 0) or out of the active camera, held at its first and
    /// last level (the data's `Cam_zoom_in` / `Cam_zoom_out`, the wheel's
    /// `Cam_wheel_zoom`): a gun's levels, the ship camera's, an optic's low / high power
    /// (on the bridge: the binoculars). The external and free cameras have no zoom levels
    /// in the data.
    pub fn zoom_step(&mut self, delta: i32) {
        let step = |at: usize, levels: usize| {
            let top = levels.max(1) - 1;
            match delta.signum() {
                1 => (at + 1).min(top),
                -1 => at.saturating_sub(1).min(top),
                _ => at.min(top),
            }
        };
        match self.mode {
            ViewMode::External | ViewMode::Free => {}
            ViewMode::Ship => {
                let n = self.cameras.ship.zoom_levels.len();
                self.ship_zoom = step(self.ship_zoom, n);
            }
            ViewMode::DeckGun | ViewMode::Flak => {
                self.gun_zoom = step(self.gun_zoom, self.gun_zoom_steps());
            }
            _ if delta > 0 => self.zoomed = true,
            _ if delta < 0 => self.zoomed = false,
            _ => {}
        }
    }

    /// The next zoom step of the active camera, back to the first after the last (the
    /// data's `Cam_zoom_cycle`, Tab).
    pub fn cycle_zoom(&mut self) {
        match self.mode {
            ViewMode::Ship => {
                let n = self.cameras.ship.zoom_levels.len().max(1);
                self.ship_zoom = (self.ship_zoom + 1) % n;
            }
            ViewMode::DeckGun | ViewMode::Flak => self.cycle_gun_zoom(),
            _ => self.zoomed = !self.zoomed,
        }
    }

    /// Turns the view to look along the boat's heading (the data's `View_to_heading`):
    /// a first-person view straight over the bow, the ship camera from astern, the
    /// external and free cameras along `heading` (compass, radians).
    pub fn look_ahead(&mut self, heading: f64) {
        match self.mode {
            ViewMode::Ship if self.ship_loose => self.ship_yaw = -(heading as f32),
            ViewMode::Ship => self.ship_yaw = 0.0,
            // The orbit's yaw 0 stands south of the target looking north; positive moves
            // the camera east (see [`View::yaw`]): it looks along `heading` at `-heading`.
            ViewMode::External => self.yaw = (-heading) as f32,
            ViewMode::Free => self.free_yaw = heading.rem_euclid(TAU),
            _ => self.look_towards(heading, heading),
        }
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
        let changed = self.mode != mode;
        self.set_mode(mode);
        if changed {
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
        self.zoomed = false;
    }

    /// Switches to the free camera (F12): above the player's boat, looking forward
    /// along it past the bow (the original's first frame); without a boat, where the
    /// current camera is ([`View::enter_free_here`]). It then keeps its place in the water.
    pub fn enter_free(&mut self, poses: &[UnitPose], player: Option<UnitId>) {
        if self.mode == ViewMode::Free {
            return;
        }
        let Some(boat) = player.and_then(|p| pose_of(poses, p)) else {
            self.enter_free_here(poses, player);
            return;
        };
        let (s, c) = boat.heading.sin_cos();
        self.free_eye = DVec3::new(
            boat.position.x + s * FREE_START_AHEAD,
            FREE_START_HEIGHT,
            boat.position.z - c * FREE_START_AHEAD,
        );
        self.free_yaw = boat.heading.rem_euclid(TAU);
        self.free_pitch = 0.0;
        self.start_free();
    }

    /// Switches to the free camera, starting where the current camera is and looking the
    /// same way (from a first-person view: behind and above the boat as the orbit would).
    pub fn enter_free_here(&mut self, poses: &[UnitPose], player: Option<UnitId>) {
        if self.mode == ViewMode::Free {
            return;
        }
        let mut from = self.clone();
        if from.mode.first_person() || from.mode == ViewMode::Ship {
            from.mode = ViewMode::External;
        }
        let f = from.frame(poses, player);
        let fwd = f.camera.forward();
        self.free_eye = f.origin + f.camera.position.as_dvec3();
        self.free_eye.y = self.free_eye.y.clamp(FREE_HEIGHT.0, FREE_HEIGHT.1);
        self.free_yaw = bearing_of(fwd);
        self.free_pitch = f64::from(fwd.y.clamp(-1.0, 1.0)).asin();
        self.start_free();
    }

    fn start_free(&mut self) {
        self.set_mode(ViewMode::Free);
        self.zoomed = false;
        self.free_fwd = (0.0, 0.0);
        self.free_rise = (0.0, 0.0, 0);
    }

    /// Switches to the ship camera (F12, then `,`) on the player's boat: its starboard
    /// side, bow to the right, a little above the water, riding with it (observed,
    /// `notes/observed/presentation/external-cameras.md`). Without a boat the frame falls
    /// back to the external orbit.
    pub fn enter_ship(&mut self) {
        self.set_mode(ViewMode::Ship);
        self.zoomed = false;
        self.ship_zoom = 0;
        self.ship_on(None);
    }

    /// Puts the ship camera on `ship` (`None`: the player's boat) at the start view.
    pub fn ship_on(&mut self, ship: Option<UnitId>) {
        self.ship_focus = ship;
        self.ship_loose = false;
        self.ship_yaw = SHIP_START_YAW;
        self.ship_pitch = SHIP_START_PITCH;
        self.ship_distance = SHIP_DISTANCE;
        self.ship_fit_pending = true;
    }

    /// Sets the ship camera's start distance from the ridden ship's length
    /// ([`SHIP_DISTANCE_LENGTHS`]) once after [`Self::ship_on`]; call before
    /// [`Self::frame`] with the latest snapshot.
    pub fn fit_ship_distance(&mut self, snap: &opensh_sim::Snapshot) {
        if !self.ship_fit_pending || self.mode != ViewMode::Ship {
            return;
        }
        let id = self.ship_focus.or(snap.player.as_ref().map(|p| p.id));
        let length = id
            .and_then(|id| snap.units.get(id.index()))
            .map_or(0.0, |u| u.length as f32);
        if length > 0.0 {
            self.ship_distance =
                (length * SHIP_DISTANCE_LENGTHS).clamp(ORBIT_DISTANCE.0, ORBIT_DISTANCE.1);
        }
        self.ship_fit_pending = false;
    }

    /// The ship camera between riding with the ship (tight) and holding its compass
    /// bearing (the data's `Cam_tight_toggle`, *our reading*); `heading`: the ridden ship's
    /// (radians), so the picture stays where it is at the switch.
    pub fn toggle_ship_tight(&mut self, heading: f64) {
        let h = heading as f32;
        self.ship_yaw = if self.ship_loose {
            self.ship_yaw + h
        } else {
            self.ship_yaw - h
        };
        self.ship_loose = !self.ship_loose;
    }

    /// Moves the free camera by `m` over `seconds` (wall time). The forward / back key
    /// accelerates with the time held ([`free_ramp_distance`]), along the view direction
    /// (observed: `notes/observed/presentation/external-cameras.md`);
    /// Home / End move the height smoothly ([`FREE_STEP_HEIGHT`] per [`FREE_STEP_SECONDS`]). A key
    /// released (a call with no movement) resets its ramp.
    #[expect(clippy::float_cmp, reason = "the held direction is exactly ±1")]
    pub fn fly(&mut self, m: FreeMove, seconds: f64) {
        if self.mode != ViewMode::Free || !(seconds.is_finite() && seconds > 0.0) {
            return;
        }
        let speed = if m.speed > 0.0 { m.speed } else { 1.0 };
        self.free_yaw = (self.free_yaw + m.turn * FREE_TURN * seconds).rem_euclid(TAU);
        self.free_pitch = (self.free_pitch + m.tilt * FREE_TURN * seconds).clamp(-1.5, 1.5);
        let (s, c) = self.free_yaw.sin_cos();
        // North = −Z, east = +X.
        let right = DVec3::new(c, 0.0, s);
        let (sp, cp) = self.free_pitch.sin_cos();
        let view = DVec3::new(s * cp, sp, -c * cp);
        // Forward / back: the ramp of the time held in one direction.
        if m.forward == 0.0 {
            self.free_fwd = (0.0, 0.0);
        } else {
            let dir = m.forward.signum();
            let held = if self.free_fwd.0 == dir {
                self.free_fwd.1
            } else {
                0.0
            };
            let d = free_ramp_distance(held + seconds) - free_ramp_distance(held);
            self.free_eye += view * dir * d * speed;
            self.free_fwd = (dir, held + seconds);
        }
        self.free_eye += right * m.strafe * FREE_MAX_SPEED * 0.1 * speed * seconds;
        // Home / End: a smooth climb or descent at the account's average rate (about one
        // "step" of [`FREE_STEP_HEIGHT`] per [`FREE_STEP_SECONDS`]; the observer, 2026-12-13:
        // smooth, not stepped).
        if m.rise == 0.0 {
            self.free_rise = (0.0, 0.0, 0);
        } else {
            let dir = m.rise.signum();
            self.free_eye.y += dir * FREE_STEP_HEIGHT / FREE_STEP_SECONDS * seconds;
        }
        self.free_eye.y = self.free_eye.y.clamp(FREE_HEIGHT.0, FREE_HEIGHT.1);
    }

    /// Home (`+1`) moves the ship camera away from the boat, End (`−1`) back (*our choice*)
    /// for `seconds`.
    pub fn ship_move(&mut self, away: f64, seconds: f64) {
        if self.mode == ViewMode::Ship && seconds.is_finite() && seconds > 0.0 {
            let d = self.ship_distance + away as f32 * SHIP_ZOOM_SPEED * seconds as f32;
            self.ship_distance = d.clamp(ORBIT_DISTANCE.0, ORBIT_DISTANCE.1);
        }
    }

    /// The menu string of the camera's title label, for the cameras that have their own
    /// (`EXTERNAL VIEW`, `SHIP CAMERA`).
    pub fn title_string(&self) -> Option<u32> {
        match self.mode {
            ViewMode::Free => Some(FREE_TITLE),
            ViewMode::Ship => Some(SHIP_TITLE),
            _ => None,
        }
    }

    /// The listener at this camera over a snapshot's own poses (headless runs: no
    /// interpolation); `station_open` as in [`ViewFrame::ears`].
    pub fn snapshot_ears(&self, snap: &opensh_sim::Snapshot, station_open: bool) -> Ears {
        let poses: Vec<UnitPose> = snap.units.iter().map(UnitPose::of).collect();
        self.frame(&poses, snap.player.as_ref().map(|p| p.id))
            .ears(station_open)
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
                    fov_y: self.outside_fov,
                    near: 0.2,
                    far: FAR,
                },
                origin: self.free_eye,
                bearing: self.free_yaw,
                hidden: None,
                mode: ViewMode::Free,
            };
        }
        if self.mode == ViewMode::Remote
            && let Some((eye, target)) = self.remote_shot
        {
            let dir = (target - eye).as_vec3();
            return ViewFrame {
                camera: Camera::look_at(Vec3::ZERO, dir, self.outside_fov, 0.1, FAR),
                origin: eye,
                bearing: bearing_of(dir),
                hidden: None,
                mode: ViewMode::Remote,
            };
        }
        let ridden = match self.mode {
            ViewMode::Ship => self.ship_focus.and_then(|id| pose_of(poses, id)).or(own),
            _ => own,
        };
        match (self.mode, ridden) {
            (ViewMode::Ship, Some(boat)) => {
                // Orbit round the ship, the azimuth counted from its heading: it rides
                // with the hull. The orbit's yaw turns the other way from a compass
                // bearing (0 south of the target, a quarter turn east of it).
                let orbit = Orbit {
                    target: Vec3::ZERO,
                    yaw: if self.ship_loose {
                        self.ship_yaw
                    } else {
                        self.ship_yaw - boat.heading as f32
                    },
                    pitch: self.ship_pitch,
                    distance: self.ship_distance,
                    fov_y: self.ship_fov(),
                };
                let eye = orbit.eye();
                ViewFrame {
                    camera: Camera::look_at(
                        eye,
                        Vec3::ZERO,
                        self.ship_fov(),
                        (self.ship_distance * 0.002).max(0.1),
                        FAR,
                    ),
                    origin: boat.position + DVec3::Y * 2.0,
                    bearing: bearing_of(-eye),
                    hidden: None,
                    mode: ViewMode::Ship,
                }
            }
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
                let eye = opensh_sim::pose::pose_rotation(boat.heading, boat.pitch, boat.roll)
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
                // The horizon rocks with the hull: the hull's tilt (its pose without the
                // heading, a share of it) turns the whole view.
                // Stabilised aiming views keep the horizon level (`View::stabilize`).
                let share = if self.stabilize && self.aiming() {
                    0.0
                } else {
                    HULL_TILT_SHARE
                };
                let tilt = opensh_sim::pose::pose_rotation(
                    boat.heading,
                    boat.pitch * share,
                    boat.roll * share,
                ) * opensh_sim::pose::pose_rotation(boat.heading, 0.0, 0.0).inverse();
                let rotation = tilt
                    * Quat::from_rotation_y(-bearing as f32)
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
                let mut origin = focus.map_or(DVec3::ZERO, |p| p.position + DVec3::Y * 2.0);
                // Another unit (a ship) going down: the camera stays at the surface over
                // the place, with her debris, oil and smoke, instead of following the hull
                // into the dark (`SUNK_FOCUS_HEIGHT`; the own boat is followed under water).
                if self.focus.is_some_and(|f| Some(f) != player) {
                    origin.y = origin.y.max(SUNK_FOCUS_HEIGHT);
                }
                let orbit = Orbit {
                    target: Vec3::ZERO,
                    yaw: self.yaw,
                    pitch: self.pitch,
                    distance: self.distance,
                    fov_y: self.outside_fov,
                };
                let eye = orbit.eye();
                let near = (self.distance * 0.002).max(0.1);
                ViewFrame {
                    camera: Camera::look_at(eye, Vec3::ZERO, self.outside_fov, near, FAR),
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
                o.drag(dx, dy, DRAG_SPEED);
                self.yaw = o.yaw;
                self.pitch = o.pitch;
            }
            ViewMode::Ship => {
                // As the external orbit, never inverted: up lowers the eye so the view
                // tilts up, down swings it over the boat looking down.
                let mut o = Orbit {
                    target: Vec3::ZERO,
                    yaw: self.ship_yaw,
                    pitch: self.ship_pitch,
                    distance: self.ship_distance,
                    fov_y: DEFAULT_FOV_Y,
                };
                o.drag(dx, dy, DRAG_SPEED);
                self.ship_yaw = o.yaw;
                self.ship_pitch = o.pitch;
            }
            // The remote camera keeps its shot on the weapon.
            ViewMode::Remote => {}
            ViewMode::Free => {
                // Held left button: the view follows the mouse, not inverted (the observer,
                // 2026-12-13): left turns left, up looks up.
                let (yaw, pitch) = drag_turn(dx, dy, LOOK_SPEED);
                self.free_yaw = (self.free_yaw + yaw).rem_euclid(TAU);
                self.free_pitch = (self.free_pitch + pitch).clamp(-1.5, 1.5);
            }
            _ => {
                let k = LOOK_SPEED / f64::from(self.magnification());
                let (yaw, pitch) = drag_turn(dx, dy, k);
                self.look = (self.look + yaw).rem_euclid(TAU);
                let pitch = self.look_pitch + pitch;
                // The data's elevation limits at the bridge and the guns.
                self.look_pitch = match self.gun_camera().or(self.bridge_camera()) {
                    Some(c) => c.clamp_pitch(pitch),
                    None => pitch.clamp(-0.5, 0.8),
                };
            }
        }
    }

    /// Turns a first-person view by `yaw` (radians, + right) and `pitch` (+ up) of the
    /// unmagnified field, divided by the magnification (the picture moves alike at every
    /// power), within the view's elevation limits (the held arrow keys at an optic,
    /// `KeyMap::optic_turn`).
    pub fn turn_optic(&mut self, yaw: f64, pitch: f64) {
        let k = 1.0 / f64::from(self.magnification());
        self.look = (self.look + yaw * k).rem_euclid(TAU);
        let p = self.look_pitch + pitch * k;
        self.look_pitch = match self.gun_camera().or(self.bridge_camera()) {
            Some(c) => c.clamp_pitch(p),
            None => p.clamp(-0.5, 0.8),
        };
    }

    /// Mouse wheel by lines: orbit distance, or zoom in the first-person views.
    pub fn wheel(&mut self, lines: f32) {
        match self.mode {
            ViewMode::External => {
                self.distance =
                    (self.distance * 0.9f32.powf(lines)).clamp(ORBIT_DISTANCE.0, ORBIT_DISTANCE.1);
            }
            ViewMode::Free => {
                let (s, c) = self.free_yaw.sin_cos();
                let (sp, cp) = self.free_pitch.sin_cos();
                let view = DVec3::new(s * cp, sp, -c * cp);
                self.free_eye += view * f64::from(lines) * FREE_WHEEL_STEP;
                self.free_eye.y = self.free_eye.y.clamp(FREE_HEIGHT.0, FREE_HEIGHT.1);
            }
            // The data's `Cam_wheel_zoom`: the zoom levels; the ship camera has none in
            // stock, where the wheel does nothing (the observer's account), the packs' four.
            _ if lines > 0.0 => self.zoom_step(1),
            _ if lines < 0.0 => self.zoom_step(-1),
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

/// A mouse drag of `dx`, `dy` pixels (screen: right and down positive) as a turn of a
/// first-person view or a laid gun: yaw (+ right) and pitch (+ up) at `k` radians per
/// pixel. Never inverted: dragging left turns the view left, up turns it up (the
/// observer's rule, 2026-12-14; `instructions/code-conventions.md`).
pub fn drag_turn(dx: f32, dy: f32, k: f64) -> (f64, f64) {
    (f64::from(dx) * k, -f64::from(dy) * k)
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

    #[test]
    fn each_periscope_keeps_its_own_aim() {
        let mut v = View::default();
        v.set_mode(ViewMode::Periscope);
        v.turn_optic(0.8, 0.1);
        v.zoom_step(1);
        let attack = v.aim();
        assert!(attack.look > 0.0 && attack.zoomed);
        // The observation periscope has not moved.
        v.set_mode(ViewMode::ObsPeriscope);
        assert_eq!(v.aim(), Aim::default());
        assert_eq!(v.scope_aim(Scope::Attack), attack);
        v.turn_optic(-0.3, 0.0);
        let obs = v.aim();
        // Through another view and back: each scope where it was left.
        v.set_mode(ViewMode::Bridge);
        v.set_mode(ViewMode::Periscope);
        assert_eq!(v.aim(), attack);
        assert_eq!(v.scope_aim(Scope::Observation), obs);
        v.enter_gun(ViewMode::DeckGun, None);
        v.set_mode(ViewMode::ObsPeriscope);
        assert_eq!(v.aim(), obs);
        assert_eq!(v.scope_aim(Scope::Attack), attack);
    }

    #[test]
    fn zoom_steps_hold_at_the_ends_and_tab_wraps() {
        let mut v = View {
            mode: ViewMode::Periscope,
            ..View::default()
        };
        v.zoom_step(1);
        assert!(v.zoomed);
        v.zoom_step(1);
        assert!(v.zoomed);
        v.zoom_step(-1);
        assert!(!v.zoomed);
        v.mode = ViewMode::DeckGun;
        let top = v.gun_zoom_steps() - 1;
        for _ in 0..5 {
            v.zoom_step(1);
        }
        assert_eq!(v.gun_zoom, top);
        v.cycle_zoom();
        assert_eq!(v.gun_zoom, 0);
        // The stock ship camera has one level: nothing changes.
        v.mode = ViewMode::Ship;
        v.zoom_step(1);
        v.cycle_zoom();
        assert_eq!(v.ship_zoom, 0);
        assert_eq!(v.ship_magnification(), 1.0);
    }

    #[test]
    fn view_to_heading_looks_over_the_bow() {
        let heading = 1.0;
        let mut v = View {
            mode: ViewMode::Uzo,
            look: 2.5,
            ..View::default()
        };
        v.look_ahead(heading);
        assert!(v.look.abs() < 1e-9);
        v.mode = ViewMode::External;
        v.look_ahead(heading);
        let f = v.frame(&[boat(heading)], Some(UnitId(0)));
        assert!((f.bearing - heading).abs() < 1e-3, "{}", f.bearing);
        v.mode = ViewMode::Ship;
        v.look_ahead(heading);
        let f = v.frame(&[boat(heading)], Some(UnitId(0)));
        assert!((f.bearing - heading).abs() < 1e-3, "{}", f.bearing);
    }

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
    fn the_horizon_rocks_with_the_hull() {
        let view = View {
            mode: ViewMode::Bridge,
            ..View::default()
        };
        let mut b = boat(0.0);
        let level = view.frame(&[b], Some(UnitId(0))).camera.rotation;
        b.roll = 0.2;
        let rolled = view.frame(&[b], Some(UnitId(0))).camera.rotation;
        // Looking ahead, the view's up turns about the line of sight by the share of the
        // roll; the bearing stays.
        let (up0, up1) = (level * Vec3::Y, rolled * Vec3::Y);
        let angle = up0.angle_between(up1);
        assert!(
            (f64::from(angle) - 0.2 * HULL_TILT_SHARE).abs() < 1e-3,
            "{angle}"
        );
        let (f0, f1) = (level * Vec3::NEG_Z, rolled * Vec3::NEG_Z);
        assert!(f0.angle_between(f1) < 1e-3);
    }

    #[test]
    fn stabilised_aiming_views_hold_the_horizon() {
        let mut view = View {
            mode: ViewMode::Uzo,
            ..View::default()
        };
        let mut b = boat(0.0);
        let level = view.frame(&[b], Some(UnitId(0))).camera.rotation;
        b.roll = 0.2;
        let up = |v: &View| v.frame(&[b], Some(UnitId(0))).camera.rotation * Vec3::Y;
        assert!((level * Vec3::Y).angle_between(up(&view)) < 1e-4);
        // "No stabilize view": the optic rocks with the hull as the bridge does.
        view.stabilize = false;
        let angle = (level * Vec3::Y).angle_between(up(&view));
        assert!(
            (f64::from(angle) - 0.2 * HULL_TILT_SHARE).abs() < 1e-3,
            "{angle}"
        );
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
    fn the_camera_on_a_sunk_ship_stays_at_the_surface() {
        let view = View {
            mode: ViewMode::External,
            focus: Some(UnitId(1)),
            ..View::default()
        };
        let own = boat(0.0);
        let wreck = UnitPose {
            id: UnitId(1),
            position: DVec3::new(500.0, -140.0, 0.0),
            ..boat(0.0)
        };
        let f = view.frame(&[own, wreck], Some(UnitId(0)));
        assert_eq!(f.origin, DVec3::new(500.0, SUNK_FOCUS_HEIGHT, 0.0));
        // The own boat dived is followed down.
        let mine = View {
            focus: Some(UnitId(0)),
            ..view
        };
        let f = mine.frame(&[own, wreck], Some(UnitId(0)));
        assert!((f.origin.y - (own.position.y + 2.0)).abs() < 1e-9);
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

    fn hold(view: &mut View, m: FreeMove, seconds: f64) {
        // Frames of 10 ms.
        let n = (seconds / 0.01).round() as usize;
        for _ in 0..n {
            view.fly(m, 0.01);
        }
    }

    fn free_at_start(heading: f64) -> (View, UnitPose) {
        let b = UnitPose {
            position: DVec3::new(1000.0, -11.0, -2000.0),
            ..boat(heading)
        };
        let mut view = View::default();
        view.enter_free(&[b], Some(UnitId(0)));
        (view, b)
    }

    #[test]
    fn free_camera_starts_above_the_boat_looking_forward() {
        let (view, b) = free_at_start(90f64.to_radians());
        assert_eq!(view.mode, ViewMode::Free);
        assert!((view.free_eye.x - (b.position.x + FREE_START_AHEAD)).abs() < 1e-9);
        assert!((view.free_eye.z - b.position.z).abs() < 1e-9);
        assert_eq!(view.free_eye.y, FREE_START_HEIGHT);
        assert!((view.free_yaw - 90f64.to_radians()).abs() < 1e-9);
        assert_eq!(view.free_pitch, 0.0);
        assert!(!ViewMode::Free.first_person() && !ViewMode::Ship.first_person());
        // Without a boat: where the orbit camera is.
        let mut v = View {
            mode: ViewMode::Periscope,
            ..View::default()
        };
        let poses = [boat(0.0)];
        let orbit = View::default().frame(&poses, None);
        v.enter_free(&poses, None);
        let f = v.frame(&poses, None);
        assert!(
            (f.origin + f.camera.position.as_dvec3()
                - (orbit.origin + orbit.camera.position.as_dvec3()))
            .length()
                < 1e-3
        );
    }

    #[test]
    fn free_camera_stays_put_while_the_boat_moves_and_the_ship_camera_follows() {
        let (free, b) = free_at_start(0.0);
        let mut ship = View::default();
        ship.enter_ship();
        let moved = UnitPose {
            position: b.position + DVec3::new(0.0, 0.0, -500.0),
            ..b
        };
        let f0 = free.frame(&[b], Some(UnitId(0)));
        let f1 = free.frame(&[moved], Some(UnitId(0)));
        assert_eq!(f0.origin, f1.origin);
        assert_eq!(f0.camera, f1.camera);
        let s0 = ship.frame(&[b], Some(UnitId(0)));
        let s1 = ship.frame(&[moved], Some(UnitId(0)));
        assert_eq!(s1.mode, ViewMode::Ship);
        let d = (s1.origin + s1.camera.position.as_dvec3())
            - (s0.origin + s0.camera.position.as_dvec3());
        assert!((d - DVec3::new(0.0, 0.0, -500.0)).length() < 1e-3, "{d}");
        // Turning the boat swings the ship camera round with it.
        let turned = UnitPose {
            heading: std::f64::consts::PI,
            ..b
        };
        let s2 = ship.frame(&[turned], Some(UnitId(0)));
        let (fa, fb) = (s2.camera.forward(), s0.camera.forward());
        assert!(
            (fa.x + fb.x).abs() < 1e-3 && (fa.z + fb.z).abs() < 1e-3 && (fa.y - fb.y).abs() < 1e-3
        );
        // Without a boat the ship camera falls back to the orbit.
        assert_eq!(ship.frame(&[b], None).mode, ViewMode::External);
    }

    #[test]
    fn ship_camera_starts_on_the_starboard_beam_of_the_ship_it_rides() {
        let (_, b) = free_at_start(0.0);
        let east = UnitPose {
            heading: std::f64::consts::FRAC_PI_2,
            ..b
        };
        let other = UnitPose {
            id: UnitId(1),
            position: b.position + DVec3::new(800.0, 0.0, 0.0),
            heading: 0.0,
            ..b
        };
        let mut ship = View::default();
        ship.enter_ship();
        // The boat heads east: its starboard side faces south (+z); the camera looks north
        // at it, so the bow (east) lies to the right.
        let f = ship.frame(&[east, other], Some(UnitId(0)));
        let eye = f.origin + f.camera.position.as_dvec3() - east.position;
        assert!(eye.z > 80.0 && eye.x.abs() < 1.0 && eye.y > 0.0, "{eye}");
        let right = f.camera.forward().cross(Vec3::Y);
        assert!(right.x > 0.9, "bow to the right: {right}");
        // `,` puts it on another ship, again on its starboard beam (heading north: east).
        ship.ship_on(Some(UnitId(1)));
        let f = ship.frame(&[east, other], Some(UnitId(0)));
        let eye = f.origin + f.camera.position.as_dvec3() - other.position;
        assert!(eye.x > 80.0 && eye.z.abs() < 1.0, "{eye}");
    }

    #[test]
    fn forward_ramp_hits_the_owners_marks() {
        let fwd = FreeMove {
            forward: 1.0,
            ..FreeMove::default()
        };
        // Stem about 30-35 m ahead of the start: 0.2 s still over the deck, 0.6 s just short
        // of the stem, 0.7 s a boat's width past it.
        let ahead = |t: f64| {
            let (mut v, _) = free_at_start(0.0);
            let z0 = v.free_eye.z;
            hold(&mut v, fwd, t);
            z0 - v.free_eye.z
        };
        let (a, b, c) = (ahead(0.2), ahead(0.6), ahead(0.7));
        assert!((1.0..8.0).contains(&a), "{a}");
        assert!((24.0..33.0).contains(&b), "{b}");
        assert!((35.0..45.0).contains(&c), "{c}");
        // Faster than proportional.
        assert!(c - b > b - a || c - b > 2.0 * a);
        // Back for 0.25 s: about the tower (a few metres behind the start).
        let (mut v, _) = free_at_start(0.0);
        let z0 = v.free_eye.z;
        hold(
            &mut v,
            FreeMove {
                forward: -1.0,
                ..FreeMove::default()
            },
            0.25,
        );
        assert!((3.0..8.0).contains(&(v.free_eye.z - z0)));
        // Releasing the key resets the ramp.
        v.fly(FreeMove::default(), 0.01);
        assert_eq!(v.free_fwd, (0.0, 0.0));
    }

    #[test]
    fn free_camera_turns_half_a_circle_in_3_3_seconds() {
        let right = FreeMove {
            turn: 1.0,
            ..FreeMove::default()
        };
        let turned = |t: f64| {
            let (mut v, _) = free_at_start(0.0);
            hold(&mut v, right, t);
            v.free_yaw.to_degrees()
        };
        assert!((turned(3.3) - 180.0).abs() < 5.0, "{}", turned(3.3));
        assert!(turned(2.75) < 160.0 && turned(2.75) > 140.0);
        // Left is the other way; the position does not change.
        let (mut v, _) = free_at_start(0.0);
        let eye = v.free_eye;
        hold(
            &mut v,
            FreeMove {
                turn: -1.0,
                ..FreeMove::default()
            },
            1.0,
        );
        assert!(v.free_yaw > std::f64::consts::PI && v.free_eye == eye);
    }

    #[test]
    fn end_lowers_the_free_camera_1_5_m_per_0_1_s() {
        let end = FreeMove {
            rise: -1.0,
            ..FreeMove::default()
        };
        let (mut v, _) = free_at_start(0.0);
        assert_eq!(v.free_eye.y, FREE_START_HEIGHT);
        // 1.5 m per 0.1 s of key, smoothly: under the water from the start height.
        let mut heights = vec![v.free_eye.y];
        for _ in 0..6 {
            hold(&mut v, end, 0.1);
            heights.push(v.free_eye.y);
        }
        for w in heights.windows(2) {
            assert!((w[0] - w[1] - FREE_STEP_HEIGHT).abs() < 1e-9, "{heights:?}");
        }
        assert!(heights[6] < 0.0, "{heights:?}");
        // Home raises it again; the height limits hold.
        hold(
            &mut v,
            FreeMove {
                rise: 1.0,
                ..FreeMove::default()
            },
            100.0,
        );
        assert_eq!(v.free_eye.y, FREE_HEIGHT.1);
        hold(&mut v, end, 100.0);
        assert_eq!(v.free_eye.y, FREE_HEIGHT.0);
    }

    #[test]
    fn drag_turns_the_free_view_and_swings_the_ship_camera() {
        let (mut v, _) = free_at_start(0.5);
        let yaw = v.free_yaw;
        // Right and up: turns right (the bearing grows) and looks up.
        v.drag(30.0, -40.0);
        assert!(
            (v.free_yaw - yaw).rem_euclid(TAU) > 0.0 && (v.free_yaw - yaw).rem_euclid(TAU) < 1.0
        );
        assert!(v.free_pitch > 0.0);
        // The wheel moves along the view: looking down, scrolling back climbs and backs.
        v.free_pitch = -0.5;
        v.free_eye.y = 20.0;
        let before = v.free_eye;
        v.wheel(-1.0);
        assert!(v.free_eye.y > before.y, "backs up the view line");
        v.wheel(2.0);
        assert!(v.free_eye.y < before.y, "forward goes down the view line");
        v.wheel(3.0);
        let mut ship = View::default();
        ship.enter_ship();
        let (d, y) = (ship.ship_distance, ship.ship_yaw);
        ship.wheel(5.0);
        assert_eq!(ship.ship_distance, d);
        // A short downward drag gives a high view looking down about 45 degrees (from the
        // start's 21).
        ship.drag(0.0, 100.0);
        assert!((ship.ship_pitch.to_degrees() - 45.0).abs() < 15.0 && ship.ship_yaw == y);
        // Home moves it away.
        ship.ship_move(1.0, 1.0);
        assert!(ship.ship_distance > d);
    }

    /// The compass bearing and the elevation the view looks along.
    fn look_of(v: &View) -> (f64, f64) {
        let f = v.frame(&[boat(0.0)], Some(UnitId(0)));
        let fwd = f.camera.forward();
        (bearing_of(fwd), f64::from(fwd.y.clamp(-1.0, 1.0)).asin())
    }

    #[test]
    fn every_drag_turns_the_view_the_way_the_mouse_moves() {
        let (mut free, _) = free_at_start(0.0);
        free.free_yaw = 1.0;
        let mut views = vec![free];
        for mode in [
            ViewMode::External,
            ViewMode::Ship,
            ViewMode::Bridge,
            ViewMode::Periscope,
            ViewMode::ObsPeriscope,
            ViewMode::Uzo,
            ViewMode::DeckGun,
            ViewMode::Flak,
        ] {
            let mut v = View::default();
            match mode {
                ViewMode::Ship => v.enter_ship(),
                ViewMode::DeckGun | ViewMode::Flak => v.enter_gun(mode, Some(0)),
                _ => v.set_mode(mode),
            }
            views.push(v);
        }
        // The binoculars and a zoomed periscope too.
        let mut zoomed = views[4].clone();
        zoomed.zoomed = true;
        views.push(zoomed);
        for v in views {
            let (b0, p0) = look_of(&v);
            let turn = |dx: f32, dy: f32| {
                let mut w = v.clone();
                w.drag(dx, dy);
                let (b, p) = look_of(&w);
                // Signed bearing change in (−π, π].
                let db = (b - b0 + std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI;
                (db, p - p0)
            };
            let mode = v.mode;
            assert!(turn(-10.0, 0.0).0 < 0.0, "{mode:?}: left drag turns left");
            assert!(turn(10.0, 0.0).0 > 0.0, "{mode:?}: right drag turns right");
            assert!(turn(0.0, -10.0).1 > 0.0, "{mode:?}: up drag looks up");
            assert!(turn(0.0, 10.0).1 < 0.0, "{mode:?}: down drag looks down");
        }
        // The mouse turns an optic the same way as the arrow keys (+ right, + up).
        let (yaw, pitch) = drag_turn(-5.0, -5.0, 0.01);
        assert!(yaw < 0.0 && pitch > 0.0);
    }

    #[test]
    fn camera_labels() {
        let free = View {
            mode: ViewMode::Free,
            ..View::default()
        };
        let ship = View {
            mode: ViewMode::Ship,
            ..View::default()
        };
        assert_eq!(free.title_string(), Some(3701));
        assert_eq!(ship.title_string(), Some(3714));
        assert_eq!(View::default().title_string(), None);
        assert_eq!(ViewMode::parse("ship"), Some(ViewMode::Ship));
        assert_eq!(ViewMode::Ship.text_id(), crate::text_ids::SHIP_CAMERA_VIEW);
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
