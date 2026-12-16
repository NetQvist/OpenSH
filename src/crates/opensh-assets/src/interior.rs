//! Submarine interiors: the rooms the player looks around in (`notes/formats/interior.md`,
//! `notes/content/presentation/interior-and-crew.md`, `documentation/rendering/interiors.md` "Interiors").
//!
//! A room is three files of one stem in `data/Interior/<boat folder>/`: the `.dat` model
//! (geometry with baked light maps, the ambient light node, camera and crew dummies), the
//! `.sim` (gauge needles and other moving parts: `Dial`, hanging food: `obj_Pendulum`) and the
//! `.cam` (which camera of `data/Library/Cameras.dat` sits on which dummy, and what is hidden
//! from which camera). [`Interior::load`] reads them into a [`Model`] in the engine frame,
//! re-based near the origin, with:
//! - [`Eye`]s: the fixed eye points with their field of view and look limits,
//! - [`Dial`]s: animated needles and sliders, driven by an [`InteriorState`],
//! - [`Pendulum`]s: hanging items that swing with the hull,
//! - the room light (day and night colours), the room fog, lamp positions and flicker
//!   patterns.
//! - the room's [`FreeCamera`] (how the free camera moves) and, built on demand, a
//!   [`RoomCollider`] that keeps a moving eye inside the room.
//! - [`Clickable`]s: the room's clickable objects (`.cam` `Focusable3DObj`) with their
//!   bounds, pick meshes included.
//!
//! [`InteriorPose`] turns a state and the hull's attitude into node transforms each frame.

use std::collections::{HashMap, VecDeque};

use glam::{Mat4, Quat, Vec2, Vec3};
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, PropertyTree, Value};
use opensh_formats::scene::{NodeKind, Scene};
use opensh_vfs::Vfs;

mod collide;

pub use collide::RoomCollider;

use crate::anim::Pose;
use crate::model::{AlphaMode, AssetCache, Focusable, Model, ModelBuilder};
use crate::{AssetError, frame};
use opensh_core::bounds::Aabb;
use opensh_core::color::{srgb_to_linear, srgb_u8_to_linear};

/// The main view of each room, by camera index: the command room looking forward (3; the
/// original's command room key shows this view: observed by an agent playing the original
/// stock game, 2026-12-12), the conning tower (15) and the radio room (8).
pub const MAIN_CAMERAS: [i32; 3] = [3, 15, 8];

/// Folder of the interiors.
pub const INTERIOR_DIR: &str = "data/Interior";
/// The camera library: one dummy per camera index with its parameters (`interior.md`).
pub const CAMERA_LIBRARY: &str = "data/Library/Cameras.dat";
/// Folder (and file stem) prefix of a boat's interior: `<prefix><type>/<prefix><type>_CR.dat`.
const FOLDER_PREFIX: &str = "NSS_Uboat";
/// A room `.dat` smaller than this is a mod's empty stand-in (`notes/content/presentation/interior-and-crew.md`).
const MIN_ROOM_BYTES: u64 = 1024;

/// A room of a boat's interior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Room {
    /// The control room (`_CR`): gauges, telegraphs, chart table, periscope well.
    Command,
    /// The conning tower (`_CT`): attack periscope and torpedo computer.
    ConningTower,
    /// The radio and sonar room (`_RR`); in type 2 and in the mods' types 7 and 9 it is part
    /// of the command room model.
    Radio,
}

impl Room {
    /// Every room, in file-suffix order.
    pub const ALL: [Room; 3] = [Room::Command, Room::ConningTower, Room::Radio];

    /// The name of the room's free camera dummy in the camera library, without its
    /// `_Dummy_Cam_` prefix: the camera is found by this name and its `CamUserData.Camera`
    /// index read from the library.
    pub fn free_camera_name(self) -> &'static str {
        match self {
            Room::Command => "FreeCommandRoom",
            Room::ConningTower => "FreeConningTower",
            Room::Radio => "FreeRadioRoom",
        }
    }

    /// The library index of the room's free camera when the library has no dummy named
    /// [`Self::free_camera_name`] (stock: `_Dummy_Cam_FreeCommandRoom` 0,
    /// `_Dummy_Cam_FreeConningTower` 20, `_Dummy_Cam_FreeRadioRoom` 19; the keyboard file's
    /// `Command_room_free_camera`, `Conning_tower_free_camera`, `Radio_room_free_camera`).
    pub fn free_camera_index(self) -> i32 {
        match self {
            Room::Command => 0,
            Room::ConningTower => 20,
            Room::Radio => 19,
        }
    }

    /// The two-letter file suffix.
    pub fn suffix(self) -> &'static str {
        match self {
            Room::Command => "CR",
            Room::ConningTower => "CT",
            Room::Radio => "RR",
        }
    }

    /// Parses `cr`/`ct`/`rr` or `command`/`conning`/`radio` (case-insensitive).
    pub fn parse(s: &str) -> Option<Room> {
        match s.to_ascii_lowercase().as_str() {
            "cr" | "command" | "control" => Some(Room::Command),
            "ct" | "conning" | "tower" => Some(Room::ConningTower),
            "rr" | "radio" | "sonar" => Some(Room::Radio),
            _ => None,
        }
    }
}

/// The boat types that have an interior folder (`"2"`, `"7"`, `"9"`, `"21"` in every set),
/// sorted by number.
pub fn boat_types(vfs: &Vfs) -> Vec<String> {
    let prefix = FOLDER_PREFIX.to_ascii_lowercase();
    let mut types: Vec<String> = vfs
        .files_in(INTERIOR_DIR)
        .iter()
        .filter_map(|e| {
            let folder = e.path.split('/').nth(2)?;
            let lower = folder.to_ascii_lowercase();
            lower
                .strip_prefix(&prefix)
                .map(|t| folder[folder.len() - t.len()..].to_string())
        })
        .collect();
    types.sort_by_key(|t| (t.parse::<u32>().unwrap_or(u32::MAX), t.clone()));
    types.dedup();
    types
}

/// Virtual path of a room file (`ext` without the dot).
pub fn room_path(boat: &str, room: Room, ext: &str) -> String {
    format!(
        "{INTERIOR_DIR}/{FOLDER_PREFIX}{boat}/{FOLDER_PREFIX}{boat}_{}.{ext}",
        room.suffix()
    )
}

/// The rooms of a boat that have a model and cameras. Mods leave empty stand-in files, and
/// GWX keeps a type-7 radio room model whose `.cam` is empty (its cameras moved into the
/// command room).
pub fn rooms_of(vfs: &Vfs, boat: &str) -> Vec<Room> {
    let size = |r, ext| vfs.entry(&room_path(boat, r, ext)).map_or(0, |e| e.size);
    Room::ALL
        .into_iter()
        .filter(|&r| size(r, "dat") >= MIN_ROOM_BYTES && size(r, "cam") > 0)
        .collect()
}

/// What a dial shows, from its `Dial.Type` (`notes/formats/interior.md`, "Dials"; roles from
/// the node names and commands, Likely).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DialRole {
    /// Depth in metres (type 0).
    Depth,
    /// Speed (type 1; the data's range is 0 to about 10 for every boat, unit Unknown; fed
    /// with knots).
    Speed,
    /// Port shaft revolutions per minute (type 2).
    RpmPort,
    /// Starboard shaft revolutions per minute (type 3).
    RpmStarboard,
    /// Rudder angle in degrees, positive to starboard (type 5).
    Rudder,
    /// Bow planes angle in degrees (type 6).
    BowPlanes,
    /// Stern planes angle in degrees (type 7).
    SternPlanes,
    /// Clock hour hand, hours 0..24 (type 8).
    ClockHours,
    /// Clock minute hand, minutes 0..60 (type 9).
    ClockMinutes,
    /// Course in degrees (type 12).
    Course,
    /// Fuel 0..1 (type 34).
    Fuel,
    /// Compressed air (type 35; 0..200, bar Likely).
    CompressedAir,
    /// Battery charge 0..1 (type 36).
    BatteryCharge,
    /// Battery 1 and 2 state 0..1 (types 37, 38).
    Battery(u8),
    /// CO2 level 0..1 (type 39).
    Co2,
    /// Port and starboard engine telegraphs (types 43, 44): the data's steps 0..10.
    Telegraph(u8),
    /// Echo sounder: depth under the keel in metres, coarse and fine dials (types 45, 46).
    EchoSounder(u8),
    /// Torpedo tube switches 1..5 (types 48..52), 0 or 1.
    TubeSwitch(u8),
    /// Any other type (torpedo computer dials, level columns): use
    /// [`InteriorState::by_type`] or [`InteriorState::by_name`].
    Other(i32),
}

impl DialRole {
    /// The role of a `Dial.Type` value.
    pub fn from_type(t: i32) -> DialRole {
        match t {
            0 => DialRole::Depth,
            1 => DialRole::Speed,
            2 => DialRole::RpmPort,
            3 => DialRole::RpmStarboard,
            5 => DialRole::Rudder,
            6 => DialRole::BowPlanes,
            7 => DialRole::SternPlanes,
            8 => DialRole::ClockHours,
            9 => DialRole::ClockMinutes,
            12 => DialRole::Course,
            34 => DialRole::Fuel,
            35 => DialRole::CompressedAir,
            36 => DialRole::BatteryCharge,
            37 => DialRole::Battery(1),
            38 => DialRole::Battery(2),
            39 => DialRole::Co2,
            43 => DialRole::Telegraph(0),
            44 => DialRole::Telegraph(1),
            45 => DialRole::EchoSounder(0),
            46 => DialRole::EchoSounder(1),
            48..=52 => DialRole::TubeSwitch((t - 47) as u8),
            other => DialRole::Other(other),
        }
    }
}

/// How a dial's node moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialMotion {
    /// Turns about the node's local X axis (`Display` 0); positive display angles turn
    /// clockwise as seen from the face (Likely).
    Rotate,
    /// Slides along the node's local Z axis (original frame; `Display` 1), display values
    /// in metres here.
    Slide,
}

/// A moving gauge part (`Dial` controller of the room's `.sim`).
#[derive(Debug, Clone, PartialEq)]
pub struct Dial {
    /// The node it moves (index into [`Model::nodes`]).
    pub node: usize,
    /// Node name.
    pub name: String,
    /// `Dial.Type`.
    pub kind: i32,
    /// What it shows.
    pub role: DialRole,
    /// Rotation or slide.
    pub motion: DialMotion,
    /// Display range: degrees ([`DialMotion::Rotate`]) or metres ([`DialMotion::Slide`]).
    pub display: Vec2,
    /// The real quantity's range that maps onto `display` (may run backwards).
    pub real: Vec2,
    /// `Dial.LogFactor`: non-zero for a logarithmic scale (the range dial; exact law
    /// Unknown, OpenSH uses a plain logarithmic map).
    pub log_factor: f32,
    /// Command the dial sends when dragged (empty for read-only instruments).
    pub command: String,
    /// Bounds of the node's geometry (room space, like [`Clickable::bounds`]) for a dial
    /// with a command (the hand wheels and knobs the player turns); `None` otherwise.
    pub bounds: Option<Aabb>,
}

impl Dial {
    /// The display value (degrees or metres) for a real value. Dials whose display range
    /// spans a full turn or more (clocks, compass cards) wrap; others clamp to the range.
    pub fn display_for(&self, value: f32) -> f32 {
        let (r0, r1) = (self.real.x, self.real.y);
        let span = r1 - r0;
        if span == 0.0 || !value.is_finite() {
            return self.display.x;
        }
        let wraps =
            self.motion == DialMotion::Rotate && (self.display.y - self.display.x).abs() >= 359.0;
        let mut t = if self.log_factor > 0.0 && r0 > 0.0 && r1 > 0.0 {
            (value.max(r0.min(r1)).ln() - r0.ln()) / (r1.ln() - r0.ln())
        } else {
            (value - r0) / span
        };
        if wraps {
            t = t.rem_euclid(1.0);
        } else {
            t = t.clamp(0.0, 1.0);
        }
        self.display.x + t * (self.display.y - self.display.x)
    }

    /// The node's local transform showing `value`, from its rest local transform.
    pub fn local_for(&self, rest: Mat4, value: f32) -> Mat4 {
        let d = self.display_for(value);
        match self.motion {
            // Engine local X is the original local X (the Z mirror leaves it); the face looks
            // along +X, so clockwise seen from the face is a negative right-handed turn.
            DialMotion::Rotate => rest * Mat4::from_rotation_x(-d.to_radians()),
            DialMotion::Slide => rest * Mat4::from_translation(Vec3::new(0.0, 0.0, -d)),
        }
    }
}

/// Values for the room's dials. Unset named fields read 0. `by_type` overrides the named
/// fields for a `Dial.Type`, `by_name` (lower-case node name) overrides everything.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InteriorState {
    /// Depth of the keel in metres.
    pub depth_m: f32,
    /// Speed through the water in knots.
    pub speed_kn: f32,
    /// Shaft revolutions per minute, port and starboard (negative astern).
    pub rpm: [f32; 2],
    /// Rudder angle in degrees, positive to starboard.
    pub rudder_deg: f32,
    /// Bow and stern planes angles in degrees.
    pub planes_deg: [f32; 2],
    /// Course in degrees.
    pub course_deg: f32,
    /// Engine telegraphs, port and starboard, in the data's steps 0..10 (the order of the
    /// steps is not known from the data; the game maps its orders).
    pub telegraph: [f32; 2],
    /// Battery charge 0..1 (also drives both battery dials).
    pub battery: f32,
    /// Compressed air 0..1 of full: the dial shows it on its own real range (`RealVal`,
    /// the full air at its larger end: stock and OAE 200, GWX 205).
    pub compressed_air: f32,
    /// CO2 level 0..1.
    pub co2: f32,
    /// Fuel 0..1.
    pub fuel: f32,
    /// Water under the keel in metres.
    pub under_keel_m: f32,
    /// Local time of day in hours (0..24).
    pub clock_hours: f32,
    /// Torpedo tube switches 1..5 (0 or 1).
    pub tube_switches: [f32; 5],
    /// Raw values per `Dial.Type`.
    pub by_type: HashMap<i32, f32>,
    /// Raw values per dial node name (lower case).
    pub by_name: HashMap<String, f32>,
    /// Raw values per dial command ([`Dial::command`], lower case, `_` for spaces: the
    /// hydrophone's `rotate_hydrophone`, `sonar_rotate`, `change_hydrophone_volume`).
    pub by_command: HashMap<String, f32>,
    /// The hatches: open, and the simulation seconds since they last opened or closed
    /// (the room's hatch clips play over that time; [`Interior::fittings`]); `None`: shut
    /// as modelled.
    pub hatches: Option<(bool, f64)>,
    /// The indicator bulbs' states by the data's `SelfColor.Variable`
    /// ([`crate::statetex::lamp_variable`]): the index of the colour shown. A variable not
    /// set shows its first colour.
    pub lamps: HashMap<i32, usize>,
    /// The gauge glass is cracked (`TextureChanger`: the glass texture's other tile).
    pub glass_cracked: bool,
}

/// A dial command as [`InteriorState::by_command`] keys it: lower case, `_` for spaces.
pub fn command_key(command: &str) -> String {
    command.trim().to_ascii_lowercase().replace(' ', "_")
}

impl InteriorState {
    /// The value a dial shows, `None` for an [`DialRole::Other`] dial nobody set.
    pub fn value(&self, dial: &Dial) -> Option<f32> {
        if let Some(&v) = self.by_name.get(&dial.name.trim().to_lowercase()) {
            return Some(v);
        }
        if !dial.command.is_empty()
            && let Some(&v) = self.by_command.get(&command_key(&dial.command))
        {
            return Some(v);
        }
        if let Some(&v) = self.by_type.get(&dial.kind) {
            return Some(v);
        }
        Some(match dial.role {
            DialRole::Depth => self.depth_m,
            DialRole::Speed => self.speed_kn,
            DialRole::RpmPort => self.rpm[0],
            DialRole::RpmStarboard => self.rpm[1],
            DialRole::Rudder => self.rudder_deg,
            DialRole::BowPlanes => self.planes_deg[0],
            DialRole::SternPlanes => self.planes_deg[1],
            DialRole::ClockHours => self.clock_hours.rem_euclid(24.0),
            DialRole::ClockMinutes => self.clock_hours.rem_euclid(1.0) * 60.0,
            DialRole::Course => self.course_deg,
            DialRole::Fuel => self.fuel,
            DialRole::CompressedAir => self.compressed_air * dial.real.x.max(dial.real.y),
            DialRole::BatteryCharge | DialRole::Battery(_) => self.battery,
            DialRole::Co2 => self.co2,
            DialRole::Telegraph(i) => self.telegraph[usize::from(i).min(1)],
            DialRole::EchoSounder(_) => self.under_keel_m,
            DialRole::TubeSwitch(i) => self.tube_switches[usize::from(i).clamp(1, 5) - 1],
            DialRole::Other(_) => return None,
        })
    }
}

/// A fixed eye point of a room: a camera of the camera library placed on a dummy node of
/// the room (`.cam` `CamUserData`).
#[derive(Debug, Clone, PartialEq)]
pub struct Eye {
    /// Camera index (`CamUserData.Camera`).
    pub camera: i32,
    /// Camera name from the library dummy (`InteriorFore`, `HelmsmanView`, ...).
    pub name: String,
    /// The room node it sits on (index into [`Model::nodes`]).
    pub node: usize,
    /// Model-space eye transform at rest (the dummy chain of the library applied); the eye
    /// looks along its local −Z with +Y up.
    pub transform: Mat4,
    /// Model-space transform of the room's dummy the camera sits on (before the library
    /// chain): where another library camera on the same dummy would sit
    /// ([`FreeCamera::start`]).
    pub mount: Mat4,
    /// `CameraParams.AngularAngle` in degrees (75 for every stock interior camera): the
    /// vertical field of view, at every aspect ratio (Hor+: wider screens see more at the
    /// sides). Fitted to the original's command room at 4:3, where it gives 90° across
    /// (`notes/formats/interior.md`, "Cameras").
    pub fov_deg: f32,
    /// Near and far plane in metres (`ClipDistance`, `FarDistance`; unit Likely).
    pub clip: Vec2,
    /// A free-moving camera (`FreeMove`/`FreeMode`) rather than a fixed eye.
    pub free: bool,
    /// Yaw limits in degrees about the rest direction (positive = to the left); `None` =
    /// all round.
    pub yaw_limits: Option<Vec2>,
    /// Pitch limits in degrees (positive = up); `None` = ±89.
    pub pitch_limits: Option<Vec2>,
    /// Cameras this one leads to (`CameraPositioner.VirtualCameras`), as camera indices.
    pub links: Vec<i32>,
}

impl Eye {
    /// Eye position in model space.
    pub fn position(&self) -> Vec3 {
        self.transform.w_axis.truncate()
    }

    /// Eye orientation in model space.
    pub fn rotation(&self) -> Quat {
        let (_, r, _) = self.transform.to_scale_rotation_translation();
        r.normalize()
    }

    /// Vertical field of view in radians ([`Self::fov_deg`]).
    pub fn fov_y(&self) -> f32 {
        self.fov_deg.clamp(10.0, 150.0).to_radians()
    }
}

/// A room's free camera from the camera library (`FreeMove`, `CameraParams.FreeMode`):
/// how it moves and sees. No stock or mod room places the command room's one (camera 0) on
/// a dummy; the game starts it at an eye point (`notes/formats/interior.md`, "Cameras").
#[derive(Debug, Clone, PartialEq)]
pub struct FreeCamera {
    /// Camera index.
    pub camera: i32,
    /// The library dummy chain (identity for the stock free cameras: they look along the
    /// room dummy's −Z).
    pub chain: Mat4,
    /// `CameraParams.AngularAngle`: the vertical field of view in degrees (as [`Eye::fov_deg`]).
    pub fov_deg: f32,
    /// `FreeMove.MoveSpeed` (stock 0.1, GWX 0.05; unit Unknown: OpenSH scales it).
    pub move_speed: f32,
    /// `FreeMove.MoveRun`: the speed factor of the fast keys (Likely; stock 2, OAE 3).
    pub move_run: f32,
    /// `FreeMove.RotationSpeed`: degrees per second of the turn keys (Likely; stock 120,
    /// the mods 40).
    pub rotation_speed_deg: f32,
    /// `FreeMove.RotationRun`: the factor of the fast turn keys (Likely).
    pub rotation_run: f32,
    /// `FreeMove.MaxAngle`: the look up / down limit in degrees (Likely; stock 90, the
    /// mods 105).
    pub max_angle_deg: f32,
}

impl FreeCamera {
    /// The free camera put on the dummy of `eye` (model space, looking along its −Z), as the
    /// rooms that place theirs do (the radio room's and conning tower's sit on the same
    /// dummy as the room's main camera).
    pub fn start(&self, eye: &Eye) -> Mat4 {
        eye.mount * self.chain
    }

    /// Vertical field of view in radians.
    pub fn fov_y(&self) -> f32 {
        self.fov_deg.clamp(10.0, 150.0).to_radians()
    }
}

/// A hanging item (`obj_Pendulum`): it keeps hanging along gravity while the hull rolls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pendulum {
    /// The node (index into [`Model::nodes`]); it hangs from its origin.
    pub node: usize,
    /// Distance from the pivot to the centre of the item, metres.
    pub length_m: f32,
}

/// A lamp of the room: where a light glow sits (`Halo_*` nodes with a particle glow).
#[derive(Debug, Clone, PartialEq)]
pub struct Lamp {
    /// Node index.
    pub node: usize,
    /// Model-space position at rest.
    pub position: Vec3,
    /// Its glow: the bitmaps of the node's `ParticleGenerator` (`notes/formats/interior.md`,
    /// "Lamps"), largest first; empty when the data gives none.
    pub glow: Vec<GlowSprite>,
}

/// One sprite of a lamp's glow, from a bitmap of its `Halo_*` node's `ParticleGenerator`
/// (one particle that never moves, turned to the eye).
#[derive(Debug, Clone, PartialEq)]
pub struct GlowSprite {
    /// The bitmap's texture (its material in the room or the material library).
    pub texture: Option<std::sync::Arc<crate::TextureAsset>>,
    /// Width (m): `Size` × the generator's `SizeScale` × a model unit (*Likely*).
    pub size_m: f32,
    /// Colour (linear RGB) × `Opacity` × `GlobalColorScale` × `OpacityScale`: what an
    /// additive sprite adds at its texture's full value.
    pub colour: Vec3,
    /// Added (`Blending` 1) rather than blended by its alpha.
    pub additive: bool,
}

impl GlowSprite {
    /// The sprites of a lamp's generator, largest first (textures resolved by the caller;
    /// bitmaps without a size or colour left out).
    pub fn of_generator(g: &crate::particle_gen::ParticleGen) -> Vec<(Self, Option<ObjectId>)> {
        let mut out: Vec<(Self, Option<ObjectId>)> = g
            .bitmaps
            .iter()
            .filter_map(|b| {
                let size_m = b.size * g.global.size * frame::UNIT_METRES;
                let [r, gr, bl] = b.first_colour().map(srgb_to_linear);
                let colour = Vec3::new(r, gr, bl) * b.opacity * b.colour_scale * g.global.opacity;
                (size_m.is_finite()
                    && size_m > 0.0
                    && colour.is_finite()
                    && colour.max_element() > 0.0)
                    .then(|| {
                        (
                            GlowSprite {
                                texture: None,
                                size_m,
                                colour,
                                additive: b.blending == crate::particle_gen::Blending::Additive,
                            },
                            b.material,
                        )
                    })
            })
            .collect();
        out.sort_by(|a, b| b.0.size_m.total_cmp(&a.0.size_m));
        out
    }
}

/// The room's light (`InteriorLight` on the ambient light node): colours are linear RGB.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomLight {
    /// Day light colour.
    pub day: Vec3,
    /// Night light colour (red in stock, grey in OAE).
    pub night: Vec3,
    /// The light node's intensity (1 in stock, 0.4 in OAE command rooms).
    pub intensity: f32,
}

impl Default for RoomLight {
    fn default() -> Self {
        let grey = Vec3::splat(srgb_to_linear(180.0 / 255.0));
        RoomLight {
            day: grey,
            night: grey,
            intensity: 1.0,
        }
    }
}

/// The room's fog (`FogParameters` on the room node); distances in metres (Likely).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoomFog {
    /// Fog starts here.
    pub near_m: f32,
    /// Fog is full here.
    pub far_m: f32,
    /// Linear RGB.
    pub color: Vec3,
}

/// A clickable object of a room (`.cam` `Focusable3DObj`, `notes/formats/cam.md`): what it
/// does and where it is, room space at rest.
#[derive(Debug, Clone, PartialEq)]
pub struct Clickable {
    /// The data's object: its node, command, tooltip and the cameras it is active in.
    pub focusable: Focusable,
    /// Bounds of the node's geometry, its invisible pick meshes included (`pick_…`, not
    /// drawn); `None` for a mesh-less node (the officers' crew sockets).
    pub bounds: Option<Aabb>,
    /// The node's origin.
    pub position: Vec3,
}

/// A loaded room.
#[derive(Debug, Clone)]
pub struct Interior {
    /// Boat type (`"7"`).
    pub boat: String,
    /// Which room.
    pub room: Room,
    /// The room model, engine frame, shifted by [`Interior::origin`].
    pub model: Model,
    /// The point (engine frame, metres, in the original's placement) moved to the origin:
    /// the first fixed eye. The rooms are modelled far from the original's origin.
    pub origin: Vec3,
    /// Fixed eye points, in `.cam` order.
    pub eyes: Vec<Eye>,
    /// Moving gauge parts.
    pub dials: Vec<Dial>,
    /// Hanging items.
    pub pendulums: Vec<Pendulum>,
    /// Lamps (light glows).
    pub lamps: Vec<Lamp>,
    /// Parts that turn to face the camera (`LookAt`; indices into [`Model::parts`]).
    pub billboards: Vec<usize>,
    /// Room light.
    pub light: RoomLight,
    /// Room fog.
    pub fog: Option<RoomFog>,
    /// Light flicker patterns (`LightEffect.Categories`): (level, seconds) steps.
    pub flicker: Vec<Vec<(f32, f32)>>,
    /// Nodes hidden from some cameras (`HideObj`): node index and camera indices (crew
    /// sockets of the station the player takes).
    pub hidden: Vec<(usize, Vec<i32>)>,
    /// The room's free camera from the library ([`Room::free_camera_name`]), if the
    /// library has it with its `FreeMove`.
    pub free_camera: Option<FreeCamera>,
    /// Clickable objects (`.cam` `Focusable3DObj`), in `.cam` order.
    pub clickables: Vec<Clickable>,
    /// Moving fittings of the room (the hatches; [`crate::fittings`]), posed by
    /// [`InteriorState::hatches`].
    pub fittings: Vec<crate::fittings::FittingRig>,
    /// Parts drawn with other materials by a state of the boat: the indicator bulbs
    /// (`SelfColor`) and the gauge glass (`TextureChanger`); [`MaterialSwitch`].
    pub switches: Vec<MaterialSwitch>,
}

/// What sets a [`MaterialSwitch`]'s state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchDrive {
    /// An indicator bulb: [`InteriorState::lamps`] for the data's `Variable`.
    Lamp(i32),
    /// Gauge glass: state 1 while [`InteriorState::glass_cracked`].
    Glass,
}

/// A part whose materials change with a state of the boat (`crate::statetex`). Each of the
/// part's materials has a variant per state; the part's mesh names the materials.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialSwitch {
    /// Index into [`Model::parts`].
    pub part: usize,
    /// What picks the state.
    pub drive: SwitchDrive,
    /// Per state, `(material, variant)`: each material of the part's mesh and the one it is
    /// drawn with in that state (indices into [`Model::materials`]).
    pub states: Vec<Vec<(usize, usize)>>,
}

impl MaterialSwitch {
    /// The state `state` picks (the last one past the end).
    pub fn state(&self, state: &InteriorState) -> usize {
        let s = match self.drive {
            SwitchDrive::Lamp(v) => state.lamps.get(&v).copied().unwrap_or(0),
            SwitchDrive::Glass => usize::from(state.glass_cracked),
        };
        s.min(self.states.len().saturating_sub(1))
    }
}

/// Glow of an indicator bulb: its `SelfColor` colour times this, times the base texture
/// (our choice, matched by eye in the headless stills: a lit bulb reads at the room's
/// default exposure).
pub const BULB_GLOW: f32 = 3.0;

impl Interior {
    /// Loads a room of a boat type through `cache`.
    pub fn load(
        vfs: &Vfs,
        cache: &mut AssetCache,
        boat: &str,
        room: Room,
    ) -> Result<Interior, AssetError> {
        let dat = room_path(boat, room, "dat");
        let scene = cache.scene(vfs, &dat)?;
        let mut builder = ModelBuilder::new(vfs, cache);
        // The room's many large textures read and decoded on all cores first (most of the
        // room's load time on one thread); the build then finds them decoded.
        let prefetched = builder.prefetch_textures(&dat)?;
        builder.add_file(&dat, Mat4::IDENTITY)?;
        drop(prefetched);
        let index: HashMap<ObjectId, usize> = scene
            .nodes
            .iter()
            .filter_map(|n| builder.node_from(&dat, n.id).map(|i| (n.id, i)))
            .collect();
        let node_of = |id: ObjectId| index.get(&id).copied();

        let world = Pose::new(builder.model()).world().to_vec();

        // Controllers of the room file itself: light, fog, flicker, billboards, lamps.
        let mut light = RoomLight::default();
        let mut light_seen = false;
        let mut fog = None;
        let mut flicker = Vec::new();
        let mut billboard_nodes = Vec::new();
        let mut lamps = Vec::new();
        for c in &scene.controllers {
            match c.class.as_str() {
                // The first one: mods merge the radio room, with its own light, into the
                // command room file.
                "InteriorLight" if !light_seen => {
                    light_seen = true;
                    if let Some(t) = tree_of(c) {
                        light.day = rgba_linear(t.get("DayLightColor")).unwrap_or(light.day);
                        light.night = rgba_linear(t.get("NightLightColor")).unwrap_or(light.night);
                    }
                    if let Some(node) = scene.node(c.target)
                        && let NodeKind::Light(l) = &node.kind
                        && l.intensity.is_finite()
                    {
                        light.intensity = l.intensity.max(0.0);
                    }
                }
                "FogParameters" => {
                    if let Some(t) = tree_of(c) {
                        let f = |k: &str| t.get(k).and_then(Value::as_f32);
                        if let (Some(near_m), Some(far_m), Some(color)) = (
                            f("NearDistance"),
                            f("FarDistance"),
                            rgba_linear(t.get("Color")),
                        ) && far_m > near_m
                            && fog.is_none()
                        {
                            fog = Some(RoomFog {
                                near_m,
                                far_m,
                                color,
                            });
                        }
                    }
                }
                "LightEffect" if flicker.is_empty() => {
                    if let Some(t) = tree_of(c) {
                        flicker = flicker_patterns(&t);
                    }
                }
                "LookAt" => {
                    if let Some(n) = node_of(c.target) {
                        billboard_nodes.push(n);
                    }
                }
                "ParticleGenerator" => {
                    let is_halo = scene
                        .name(c.target)
                        .is_some_and(|n| n.to_ascii_lowercase().starts_with("halo"));
                    if is_halo
                        && let Some(n) = node_of(c.target)
                        && !lamps.iter().any(|(l, _): &(Lamp, _)| l.node == n)
                    {
                        let sprites = crate::particle_gen::ParticleGen::of_controller(c)
                            .map(|g| GlowSprite::of_generator(&g))
                            .unwrap_or_default();
                        lamps.push((
                            Lamp {
                                node: n,
                                position: world[n].w_axis.truncate(),
                                glow: Vec::new(),
                            },
                            sprites,
                        ));
                    }
                }
                _ => {}
            }
        }

        // The lamps' glow textures: the bitmaps' materials in the room or the library.
        let mut lamps: Vec<Lamp> = lamps
            .into_iter()
            .map(|(mut lamp, sprites)| {
                lamp.glow = sprites
                    .into_iter()
                    .map(|(mut s, material)| {
                        s.texture = material
                            .and_then(|m| glow_texture(vfs, builder.cache(), &scene, &dat, m));
                        s
                    })
                    .collect();
                lamp
            })
            .collect();

        // Dials and pendulums (`.sim`).
        let mut dials = Vec::new();
        let mut pendulums = Vec::new();
        // Indicator bulbs and gauge glass (`crate::statetex`).
        let mut bulbs: Vec<(usize, crate::statetex::SelfColor)> = Vec::new();
        let mut glass: Vec<(usize, crate::statetex::TextureChange)> = Vec::new();
        if let Some(sim) = optional_scene(vfs, builder.cache(), &room_path(boat, room, "sim")) {
            for c in &sim.controllers {
                let Some(node) = node_of(c.target) else {
                    continue;
                };
                match c.class.as_str() {
                    "Dial" => {
                        if let Some(d) =
                            tree_of(c).and_then(|t| dial_of(&t, node, &scene, c.target))
                        {
                            dials.push(d);
                        }
                    }
                    "obj_Pendulum" => {
                        let length_m = scene
                            .node(c.target)
                            .and_then(|n| scene.mesh(n.mesh))
                            .map(|m| {
                                let low = m.positions.iter().map(|p| p[1]).fold(0.0f32, f32::min);
                                -low * frame::UNIT_METRES * 0.5
                            })
                            .unwrap_or(0.2)
                            .max(0.05);
                        pendulums.push(Pendulum { node, length_m });
                    }
                    crate::statetex::SELF_COLOR_CLASS => {
                        if let Some(b) = crate::statetex::SelfColor::from_controller(c) {
                            bulbs.push((node, b));
                        }
                    }
                    crate::statetex::TEXTURE_CHANGER_CLASS => {
                        if let Some(g) = crate::statetex::TextureChange::from_controller(c) {
                            glass.push((node, g));
                        }
                    }
                    _ => {}
                }
            }
        }

        // Eyes and hidden nodes (`.cam`), with the camera library.
        let library = CameraLibrary::load(vfs, builder.cache());
        let mut eyes = Vec::new();
        let mut hidden = Vec::new();
        let mut focusables = Vec::new();
        if let Some(cam) = optional_scene(vfs, builder.cache(), &room_path(boat, room, "cam")) {
            for c in &cam.controllers {
                let Some(node) = node_of(c.target) else {
                    continue;
                };
                let Some(t) = tree_of(c) else { continue };
                match c.class.as_str() {
                    "CamUserData" => {
                        if let Some(index) = t.get("Camera").and_then(Value::as_i32) {
                            eyes.push(library.eye(index, node, world[node]));
                        }
                    }
                    "HideObj" => {
                        let cams = int_list(t.get("CamerasList"));
                        hidden.push((node, cams));
                    }
                    "Focusable3DObj" => focusables.push(Focusable {
                        node,
                        command: t
                            .get("Command")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .trim()
                            .to_string(),
                        tooltip: t.get("Tooltip").and_then(Value::as_i32).unwrap_or(0),
                        param: t.get("Param").and_then(Value::as_i32).unwrap_or(0),
                        cameras: int_list(t.get("CamerasList")),
                    }),
                    _ => {}
                }
            }
        }

        let mut model = builder.finish();
        // Before the pick meshes go: they are what the clicks hit.
        let mut clickables: Vec<Clickable> = focusables
            .into_iter()
            .map(|f| Clickable {
                bounds: model
                    .subtree_bounds(f.node)
                    .map(|(lo, hi)| Aabb::new(lo, hi)),
                position: world[f.node].w_axis.truncate(),
                focusable: f,
            })
            .collect();
        for d in dials.iter_mut().filter(|d| !d.command.is_empty()) {
            d.bounds = model
                .subtree_bounds(d.node)
                .map(|(lo, hi)| Aabb::new(lo, hi));
        }
        model.parts.retain(|p| !is_helper(&p.name));
        let billboards: Vec<usize> = model
            .parts
            .iter()
            .enumerate()
            .filter(|(_, p)| billboard_nodes.contains(&p.node))
            .map(|(i, _)| i)
            .collect();
        mark_materials(&mut model, &billboards);
        let switches = material_switches(&mut model, &bulbs, &glass);
        // The first fixed eye (the room's main view; mods' merged rooms are long, so the
        // bounds centre can be far from it), else the centre of the geometry.
        let origin = eyes
            .iter()
            .find(|e| !e.free)
            .map(Eye::position)
            .or_else(|| model.bounds().map(|(lo, hi)| (lo + hi) * 0.5))
            .unwrap_or(Vec3::ZERO);
        rebase(&mut model, origin);
        let shift = Mat4::from_translation(-origin);
        for e in &mut eyes {
            e.transform = shift * e.transform;
            e.mount = shift * e.mount;
        }
        for l in &mut lamps {
            l.position -= origin;
        }
        for b in dials.iter_mut().filter_map(|d| d.bounds.as_mut()) {
            b.min -= origin;
            b.max -= origin;
        }
        for c in &mut clickables {
            c.position -= origin;
            if let Some(b) = &mut c.bounds {
                b.min -= origin;
                b.max -= origin;
            }
        }
        let free_index = library
            .index_named(room.free_camera_name())
            .unwrap_or_else(|| room.free_camera_index());
        let free_camera = library.free_camera(free_index);
        // The hatches the hatch order opens (`DD_Hatch` graphs, the packs only).
        let fittings = crate::fittings::fitting_rigs(vfs, cache, &model);
        Ok(Interior {
            boat: boat.to_string(),
            room,
            free_camera,
            fittings,
            switches,
            model,
            origin,
            eyes,
            dials,
            pendulums,
            lamps,
            billboards,
            light,
            fog,
            flicker,
            hidden,
            clickables,
        })
    }

    /// The first eye with this camera index.
    pub fn eye_by_camera(&self, camera: i32) -> Option<usize> {
        self.eyes.iter().position(|e| e.camera == camera)
    }

    /// The eye whose camera name is `name`, else the first whose name contains it
    /// (case-insensitive).
    pub fn eye_by_name(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        self.eyes
            .iter()
            .position(|e| e.name.to_lowercase() == name)
            .or_else(|| {
                self.eyes
                    .iter()
                    .position(|e| e.name.to_lowercase().contains(&name))
            })
    }

    /// The eye to start in: the room's main view (the forward command room camera, the
    /// conning tower or the radio room camera: [`MAIN_CAMERAS`]), else the first fixed one.
    pub fn default_eye(&self) -> Option<usize> {
        MAIN_CAMERAS
            .iter()
            .find_map(|&c| self.eye_by_camera(c))
            .or_else(|| self.eyes.iter().position(|e| !e.free))
            .or(if self.eyes.is_empty() { None } else { Some(0) })
    }

    /// The flicker level of pattern `category` at `t` seconds since it started (1.0 when
    /// there is no such pattern or it has finished; patterns do not loop).
    pub fn flicker_level(&self, category: usize, t: f32) -> f32 {
        let Some(steps) = self.flicker.get(category) else {
            return 1.0;
        };
        let mut at = 0.0;
        for &(level, duration) in steps {
            at += duration.max(0.0);
            if t < at {
                return level;
            }
        }
        1.0
    }
}

/// The hull's attitude, for tilting the room and swinging pendulums.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HullAttitude {
    /// Roll in radians, positive = heeling to starboard.
    pub roll: f32,
    /// Pitch in radians, positive = bow up.
    pub pitch: f32,
}

impl HullAttitude {
    /// The room-to-world rotation (engine frame: bow −Z, starboard +X).
    pub fn rotation(self) -> Quat {
        Quat::from_rotation_x(self.pitch) * Quat::from_rotation_z(-self.roll)
    }
}

/// Damping ratio of the hanging items (our choice: they swing a few times and settle).
const PENDULUM_DAMPING: f32 = 0.08;
/// The pendulums' step (s of game time): they run on a fixed lattice of game time.
const PENDULUM_STEP: f64 = 1.0 / 120.0;
/// Seconds of the hull's motion the hanging items remember (*our choice*: at the damping
/// above their swing from before has died down to under a thousandth): a room not shown
/// keeps the hull's attitude this long ([`InteriorPose::record_hull`]) and swings its
/// items over it when shown again.
pub const PENDULUM_MEMORY: f64 = 30.0;

/// Swing state of one pendulum: small rotation angles about the room's X and Z axes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Swing {
    angle: Vec2,
    rate: Vec2,
}

/// A room posed for one frame: dials set from an [`InteriorState`], pendulums swinging.
#[derive(Debug, Clone)]
pub struct InteriorPose {
    pose: Pose,
    rest_local: Vec<Mat4>,
    rest_world: Vec<Mat4>,
    swings: Vec<Swing>,
    /// The hull's attitude over the last [`PENDULUM_MEMORY`]: (game time, attitude).
    hull_log: VecDeque<(f64, HullAttitude)>,
    /// The last pendulum step run (index: time / [`PENDULUM_STEP`]).
    swung: Option<i64>,
    /// Pendulum steps run (each step of every item counts one; for checks that a room not
    /// shown does none).
    steps: u64,
}

impl InteriorPose {
    /// The room at rest.
    pub fn new(interior: &Interior) -> Self {
        let pose = Pose::new(&interior.model);
        InteriorPose {
            rest_local: interior.model.nodes.iter().map(|n| n.local).collect(),
            rest_world: pose.world().to_vec(),
            pose,
            swings: vec![Swing::default(); interior.pendulums.len()],
            hull_log: VecDeque::new(),
            swung: None,
            steps: 0,
        }
    }

    /// Records the hull's attitude at game time `time` (every frame, shown or not: a push).
    pub fn record_hull(&mut self, time: f64, hull: HullAttitude) {
        if !time.is_finite() {
            return;
        }
        match self.hull_log.back_mut() {
            Some(last) if last.0 >= time => {
                #[expect(clippy::float_cmp, reason = "the same sample time, not a near one")]
                let same = last.0 == time;
                if same {
                    last.1 = hull;
                }
            }
            _ => self.hull_log.push_back((time, hull)),
        }
        while self.hull_log.len() > 2
            && self
                .hull_log
                .get(1)
                .is_some_and(|(t, _)| *t < time - PENDULUM_MEMORY - 1.0)
        {
            self.hull_log.pop_front();
        }
    }

    /// The hull's attitude at `time` from the record (linear between records, the ends
    /// held).
    fn hull_at(&self, time: f64) -> HullAttitude {
        let i = self.hull_log.partition_point(|(t, _)| *t <= time);
        match (
            i.checked_sub(1).and_then(|j| self.hull_log.get(j)),
            self.hull_log.get(i),
        ) {
            (Some(&(ta, a)), Some(&(tb, b))) if tb > ta => {
                let w = ((time - ta) / (tb - ta)) as f32;
                HullAttitude {
                    roll: a.roll + (b.roll - a.roll) * w,
                    pitch: a.pitch + (b.pitch - a.pitch) * w,
                }
            }
            (Some(&(_, a)), _) => a,
            (None, Some(&(_, b))) => b,
            (None, None) => HullAttitude::default(),
        }
    }

    /// Pendulum steps run so far.
    pub fn pendulum_steps(&self) -> u64 {
        self.steps
    }

    /// Sets the dials from `state`, swings the pendulums up to game time `time` over the
    /// recorded hull motion ([`InteriorPose::record_hull`]: record before) on the fixed
    /// lattice of [`PENDULUM_STEP`] and composes the node transforms. The swing at a time
    /// is the same whether the room was shown all along or not: a room shown again after
    /// more than [`PENDULUM_MEMORY`] starts its items at rest that long ago.
    pub fn update(&mut self, interior: &Interior, state: &InteriorState, time: f64) {
        for d in &interior.dials {
            let Some(&rest) = self.rest_local.get(d.node) else {
                continue;
            };
            let local = match state.value(d) {
                Some(v) => d.local_for(rest, v),
                None => rest,
            };
            self.pose.set_local(d.node, local);
        }
        // Gravity in the room frame, and the swing that would hang along it.
        let hang = |hull: HullAttitude| {
            let down = hull.rotation().inverse() * Vec3::NEG_Y;
            let target = Quat::from_rotation_arc(Vec3::NEG_Y, down).to_scaled_axis();
            Vec2::new(target.x, target.z)
        };
        if time.is_finite() && !interior.pendulums.is_empty() {
            let lattice = |t: f64| (t / PENDULUM_STEP).floor() as i64;
            let target = lattice(time);
            let memory = (PENDULUM_MEMORY / PENDULUM_STEP) as i64;
            let first = self.hull_log.front().map_or(target, |(t, _)| lattice(*t));
            let mut k = match self.swung {
                Some(k) if target - k <= memory => k,
                // Shown for the first time, or again after long: at rest that long ago.
                _ => {
                    let k = (target - memory).max(first).min(target);
                    let rest = hang(self.hull_at(k as f64 * PENDULUM_STEP));
                    for s in &mut self.swings {
                        *s = Swing {
                            angle: rest,
                            rate: Vec2::ZERO,
                        };
                    }
                    k
                }
            };
            let h = PENDULUM_STEP as f32;
            while k < target {
                k += 1;
                let aim = hang(self.hull_at(k as f64 * PENDULUM_STEP));
                for (p, s) in interior.pendulums.iter().zip(&mut self.swings) {
                    let omega = (9.81 / p.length_m).sqrt();
                    let accel =
                        -omega * omega * (s.angle - aim) - 2.0 * PENDULUM_DAMPING * omega * s.rate;
                    s.rate += accel * h;
                    s.angle += s.rate * h;
                    self.steps += 1;
                }
            }
            self.swung = Some(target);
        }
        for (p, s) in interior.pendulums.iter().zip(&self.swings) {
            let (Some(&world), Some(&local)) =
                (self.rest_world.get(p.node), self.rest_local.get(p.node))
            else {
                continue;
            };
            let pivot = world.w_axis.truncate();
            let swing = Quat::from_scaled_axis(Vec3::new(s.angle.x, 0.0, s.angle.y));
            let moved = Mat4::from_translation(pivot)
                * Mat4::from_quat(swing)
                * Mat4::from_translation(-pivot)
                * world;
            // Parent at rest (pendulums hang from fixed room nodes).
            let parent = world * local.inverse();
            self.pose.set_local(p.node, parent.inverse() * moved);
        }
        let (open, since) = state.hatches.unwrap_or((false, f64::INFINITY));
        for rig in &interior.fittings {
            for n in rig.nodes() {
                if let Some(&rest) = self.rest_local.get(n) {
                    self.pose.set_local(n, rest);
                }
            }
            for (n, local) in rig.locals(open, since) {
                self.pose.set_local(n, local);
            }
        }
        self.pose.compose(&interior.model);
    }

    /// Model-space transform of every node.
    pub fn world(&self) -> &[Mat4] {
        self.pose.world()
    }

    /// Model-space transform of each part, in [`Model::parts`] order.
    pub fn part_transforms<'a>(&'a self, model: &'a Model) -> impl Iterator<Item = Mat4> + 'a {
        self.pose.part_transforms(model)
    }
}

/// The camera library (`Cameras.dat`): camera index → dummy chain and parameters.
#[derive(Debug, Default)]
struct CameraLibrary {
    cameras: HashMap<i32, LibraryCamera>,
}

#[derive(Debug, Clone, Default)]
struct LibraryCamera {
    name: String,
    chain: Mat4,
    fov_deg: Option<f32>,
    clip: Option<Vec2>,
    free: bool,
    yaw: Option<Vec2>,
    pitch: Option<Vec2>,
    links: Vec<i32>,
    /// `FreeMove`: move speed, run factor, rotation speed, rotation run factor, max angle.
    motion: Option<[f32; 5]>,
}

impl CameraLibrary {
    fn load(vfs: &Vfs, cache: &mut AssetCache) -> CameraLibrary {
        let Some(scene) = optional_scene(vfs, cache, CAMERA_LIBRARY) else {
            return CameraLibrary::default();
        };
        let mut index_of: HashMap<ObjectId, i32> = HashMap::new();
        for c in scene
            .controllers
            .iter()
            .filter(|c| c.class == "CamUserData")
        {
            if let Some(i) = tree_of(c).and_then(|t| t.get("Camera").and_then(Value::as_i32)) {
                index_of.entry(c.target).or_insert(i);
            }
        }
        let mut cameras = HashMap::new();
        for (&root, &index) in &index_of {
            cameras
                .entry(index)
                .or_insert_with(|| library_camera(&scene, root, &index_of));
        }
        CameraLibrary { cameras }
    }

    /// The free camera `camera`, if the library has it with a `FreeMove`.
    /// The index of the camera whose dummy is named `name` (without `_Dummy_Cam_`).
    fn index_named(&self, name: &str) -> Option<i32> {
        self.cameras
            .iter()
            .filter(|(_, c)| c.name.eq_ignore_ascii_case(name))
            .map(|(i, _)| *i)
            .min()
    }

    fn free_camera(&self, camera: i32) -> Option<FreeCamera> {
        let c = self.cameras.get(&camera)?;
        let [
            move_speed,
            move_run,
            rotation_speed_deg,
            rotation_run,
            max_angle_deg,
        ] = c.motion?;
        Some(FreeCamera {
            camera,
            chain: c.chain,
            fov_deg: c.fov_deg.unwrap_or(75.0),
            move_speed,
            move_run,
            rotation_speed_deg,
            rotation_run,
            max_angle_deg,
        })
    }

    fn eye(&self, camera: i32, node: usize, node_world: Mat4) -> Eye {
        let c = self.cameras.get(&camera).cloned().unwrap_or_default();
        Eye {
            camera,
            name: if c.name.is_empty() {
                format!("camera {camera}")
            } else {
                c.name
            },
            node,
            transform: node_world * c.chain,
            mount: node_world,
            fov_deg: c.fov_deg.unwrap_or(75.0),
            clip: c.clip.unwrap_or(Vec2::new(0.1, 20.0)),
            free: c.free,
            yaw_limits: c.yaw,
            pitch_limits: c.pitch,
            links: c.links,
        }
    }
}

/// A library camera: the dummy, its single-child chain and their controllers.
fn library_camera(
    scene: &Scene,
    root: ObjectId,
    index_of: &HashMap<ObjectId, i32>,
) -> LibraryCamera {
    let mut cam = LibraryCamera {
        name: scene
            .name(root)
            .unwrap_or("")
            .trim_start_matches('_')
            .trim_start_matches("Dummy_Cam_")
            .to_string(),
        chain: Mat4::IDENTITY,
        ..LibraryCamera::default()
    };
    let mut id = root;
    for _ in 0..8 {
        let Some(node) = scene.node(id) else { break };
        cam.chain *= frame::local_transform(node.translation, node.rotation);
        for c in scene.controllers_of(id) {
            let Some(t) = tree_of(c) else { continue };
            match c.class.as_str() {
                "CameraParams" => {
                    let f = |k: &str| t.get(k).and_then(Value::as_f32);
                    cam.fov_deg = cam.fov_deg.or(f("AngularAngle").filter(|a| *a > 1.0));
                    if let (Some(near), Some(far)) = (f("ClipDistance"), f("FarDistance"))
                        && near > 0.0
                        && far > near
                    {
                        cam.clip.get_or_insert(Vec2::new(near, far));
                    }
                    if t.get("FreeMode").and_then(Value::as_bool) == Some(true) {
                        cam.free = true;
                    }
                }
                "FreeMove" => {
                    cam.free = true;
                    let f = |k: &str, default: f32| t.number(k).map_or(default, |v| v as f32);
                    cam.motion.get_or_insert([
                        f("MoveSpeed", 0.1),
                        f("MoveRun", 2.0),
                        f("RotationSpeed", 120.0),
                        f("RotationRun", 2.0),
                        f("MaxAngle", 90.0),
                    ]);
                }
                "AxisRotation" => {
                    let range = range_of(&t, "Angles");
                    match t.get("Axe").and_then(Value::as_i32) {
                        Some(0) => cam.pitch = cam.pitch.or(range),
                        Some(1) => cam.yaw = cam.yaw.or(range),
                        _ => {}
                    }
                }
                "RestrictedRotation" => {
                    cam.yaw = cam.yaw.or(range_of(&t, "Azimunth"));
                    cam.pitch = cam.pitch.or(range_of(&t, "Elevation"));
                }
                "CameraPositioner" => {
                    if let Some(items) = t.get("VirtualCameras").and_then(Value::as_array) {
                        cam.links.extend(items.iter().filter_map(|v| {
                            v.get("Object")
                                .and_then(Value::as_id)
                                .and_then(|o| index_of.get(&o).copied())
                        }));
                    }
                }
                _ => {}
            }
        }
        let mut children = scene.children(id);
        match (children.next(), children.next()) {
            (Some(child), None) => id = child.id,
            _ => break,
        }
    }
    // A full turn means no limit.
    cam.yaw = cam.yaw.filter(|r| r.y - r.x < 359.0);
    cam
}

/// `Min`/`Max` of a struct property as degrees; `None` when both are 0 (no limit).
fn range_of(t: &PropertyTree, key: &str) -> Option<Vec2> {
    let v = t.get(key)?;
    let f = |k: &str| v.get(k).and_then(Value::as_f32);
    let (lo, hi) = (f("Min")?, f("Max")?);
    (lo != 0.0 || hi != 0.0).then_some(Vec2::new(lo.min(hi), lo.max(hi)))
}

fn dial_of(t: &PropertyTree, node: usize, scene: &Scene, id: ObjectId) -> Option<Dial> {
    let kind = t.get("Type").and_then(Value::as_i32)?;
    let pair = |k: &str| {
        t.get(k)
            .and_then(Value::as_vec2)
            .map(|[a, b]| Vec2::new(a, b))
    };
    let motion = match t.get("Display").and_then(Value::as_i32) {
        Some(1) => DialMotion::Slide,
        _ => DialMotion::Rotate,
    };
    let mut display = pair("DispVal")?;
    if motion == DialMotion::Slide {
        display *= frame::UNIT_METRES;
    }
    Some(Dial {
        node,
        name: scene.name(id).unwrap_or("").trim().to_string(),
        kind,
        role: DialRole::from_type(kind),
        motion,
        display,
        real: pair("RealVal")?,
        log_factor: t.get("LogFactor").and_then(Value::as_f32).unwrap_or(0.0),
        command: t
            .get("Command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string(),
        bounds: None,
    })
}

fn flicker_patterns(t: &PropertyTree) -> Vec<Vec<(f32, f32)>> {
    let Some(categories) = t.get("Categories").and_then(Value::as_array) else {
        return Vec::new();
    };
    categories
        .iter()
        .filter_map(Value::as_array)
        .map(|keys| {
            keys.iter()
                .filter_map(|k| {
                    Some((
                        k.get("Value").and_then(Value::as_f32)?,
                        k.get("Time").and_then(Value::as_f32)?,
                    ))
                })
                .collect()
        })
        .collect()
}

fn int_list(v: Option<&Value>) -> Vec<i32> {
    v.and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_i32).collect())
        .unwrap_or_default()
}

fn tree_of(c: &opensh_formats::scene::Controller) -> Option<PropertyTree> {
    match controllers::decode(c).ok()? {
        controllers::ControllerBody::Tree(t) => Some(t),
        _ => None,
    }
}

/// An `rgba` colour as linear RGB (the bytes read as sRGB).
fn rgba_linear(v: Option<&Value>) -> Option<Vec3> {
    let [r, g, b, _] = v?.as_rgba()?.components();
    Some(Vec3::new(
        srgb_u8_to_linear(r),
        srgb_u8_to_linear(g),
        srgb_u8_to_linear(b),
    ))
}

/// A scene file that may be missing or empty (mods): `None` instead of an error.
/// The texture of material `m` of a lamp's glow: the room file's own material, else the
/// material library's (`$mat_int_halo` in all three sets).
fn glow_texture(
    vfs: &Vfs,
    cache: &mut AssetCache,
    room: &Scene,
    room_path: &str,
    m: ObjectId,
) -> Option<std::sync::Arc<crate::TextureAsset>> {
    if let Some(t) = room.material(m).and_then(|m| m.texture.as_ref()) {
        return cache
            .textures
            .resolve(vfs, &t.name, room_path, t.embedded.as_deref());
    }
    let lib = cache
        .scene(vfs, crate::particle_gen::MATERIAL_LIBRARY)
        .ok()?;
    let t = lib.material(m)?.texture.as_ref()?;
    cache.textures.resolve(
        vfs,
        &t.name,
        crate::particle_gen::MATERIAL_LIBRARY,
        t.embedded.as_deref(),
    )
}

fn optional_scene(vfs: &Vfs, cache: &mut AssetCache, path: &str) -> Option<std::sync::Arc<Scene>> {
    if vfs.entry(path).is_none_or(|e| e.size == 0) {
        return None;
    }
    match cache.scene(vfs, path) {
        Ok(s) => Some(s),
        Err(e) => {
            tracing::warn!("{path}: {e}");
            None
        }
    }
}

/// Interior materials: glass and glows with an alpha texture and a blend field of 5 or 9
/// blend (`interior.md`, "Materials"); billboard glows and untextured lamp glass glow.
fn mark_materials(model: &mut Model, billboards: &[usize]) {
    let glow: Vec<usize> = billboards
        .iter()
        .filter_map(|&p| model.parts.get(p))
        .flat_map(|p| p.mesh.submeshes.iter().map(|s| s.material))
        .collect();
    for (i, m) in model.materials.iter_mut().enumerate() {
        let blend = (m.texture_flags >> 8) & 0xF;
        let has_alpha = m.texture_flags & 1 != 0;
        if m.base_texture.is_some() && has_alpha && matches!(blend, 5 | 9) {
            m.alpha = AlphaMode::Blend;
        }
        if glow.contains(&i) {
            m.emissive = Vec3::splat(GLOW_EMISSIVE);
        } else if m.base_texture.is_none() && m.name.to_ascii_lowercase().contains("lamp") {
            m.emissive = Vec3::splat(LAMP_GLASS_EMISSIVE);
        }
    }
}

/// The switched parts of the room: per part of a bulb's node a variant of each of its
/// materials per colour (glowing in it, untinted by the room light), per part of a glass
/// node an intact and a cracked one (the base texture moved by the controller's offset).
/// Variants are shared between parts of the same material and look.
fn material_switches(
    model: &mut Model,
    bulbs: &[(usize, crate::statetex::SelfColor)],
    glass: &[(usize, crate::statetex::TextureChange)],
) -> Vec<MaterialSwitch> {
    let mut made: Vec<(usize, [u32; 3], [u32; 2], usize)> = Vec::new();
    // A bulb's colour (black: off), or `None` (glass).
    let mut variant = |model: &mut Model, base: usize, glow: Option<Vec3>, offset: Vec2| -> usize {
        let key = (
            glow.unwrap_or(Vec3::NEG_ONE).to_array().map(f32::to_bits),
            offset.to_array().map(f32::to_bits),
        );
        if let Some(&(_, _, _, i)) = made
            .iter()
            .find(|(b, g, o, _)| *b == base && (*g, *o) == key)
        {
            return i;
        }
        let mut m = model.materials[base].clone();
        if let Some(glow) = glow {
            m.emissive = glow;
            m.emissive_untinted = true;
        }
        m.uv_offset = offset;
        model.materials.push(m);
        let i = model.materials.len() - 1;
        made.push((base, key.0, key.1, i));
        i
    };
    let materials_of = |model: &Model, part: usize| -> Vec<usize> {
        let mut v: Vec<usize> = model.parts[part]
            .mesh
            .submeshes
            .iter()
            .map(|s| s.material)
            .filter(|&m| m < model.materials.len())
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let parts_of = |model: &Model, node: usize| -> Vec<usize> {
        (0..model.parts.len())
            .filter(|&p| model.parts[p].node == node)
            .collect()
    };
    let mut switches = Vec::new();
    for (node, bulb) in bulbs {
        for part in parts_of(model, *node) {
            let bases = materials_of(model, part);
            let states = bulb
                .colors
                .iter()
                .map(|c| {
                    let glow = c.glow() * BULB_GLOW;
                    bases
                        .iter()
                        .map(|&b| (b, variant(model, b, Some(glow), Vec2::ZERO)))
                        .collect()
                })
                .collect();
            switches.push(MaterialSwitch {
                part,
                drive: SwitchDrive::Lamp(bulb.variable),
                states,
            });
        }
    }
    for (node, change) in glass {
        for part in parts_of(model, *node) {
            let bases = materials_of(model, part);
            let intact = bases.iter().map(|&b| (b, b)).collect();
            let cracked = bases
                .iter()
                .map(|&b| (b, variant(model, b, None, change.offset)))
                .collect();
            switches.push(MaterialSwitch {
                part,
                drive: SwitchDrive::Glass,
                states: vec![intact, cracked],
            });
        }
    }
    switches
}

/// Emissive strength of light glows (relative to the room light; our choice).
const GLOW_EMISSIVE: f32 = 2.0;
/// Emissive strength of lamp glass (our choice).
const LAMP_GLASS_EMISSIVE: f32 = 6.0;

/// Helper meshes of the mods' rooms that are not drawn: mouse pick volumes
/// (`Dummy_Pick_*`) and proxies (`Proxy_*`), untextured pure green in the data.
fn is_helper(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    n.contains("pick") || n.starts_with("proxy") || n.starts_with("dummy") || n.starts_with("dmy")
}

/// Moves every root, part and mount point by `-origin`.
fn rebase(model: &mut Model, origin: Vec3) {
    let shift = Mat4::from_translation(-origin);
    for n in model.nodes.iter_mut().filter(|n| n.parent.is_none()) {
        n.local = shift * n.local;
    }
    for p in &mut model.parts {
        p.transform = shift * p.transform;
    }
    for m in &mut model.mount_points {
        m.transform = shift * m.transform;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_air_dial_shows_full_air_at_its_own_real_end() {
        // A set whose air dial reads 0..205 (GWX) shows full air at 205, stock's at 200.
        let dial = |hi: f32| Dial {
            node: 0,
            name: "air".into(),
            kind: 35,
            role: DialRole::CompressedAir,
            motion: DialMotion::Rotate,
            display: Vec2::new(0.0, 270.0),
            real: Vec2::new(0.0, hi),
            log_factor: 0.0,
            command: String::new(),
            bounds: None,
        };
        let state = InteriorState {
            compressed_air: 0.5,
            ..InteriorState::default()
        };
        assert_eq!(state.value(&dial(200.0)), Some(100.0));
        assert_eq!(state.value(&dial(205.0)), Some(102.5));
    }

    #[test]
    fn eye_angle_is_the_vertical_field() {
        let eye = Eye {
            camera: 3,
            name: "InteriorFore".into(),
            node: 0,
            transform: Mat4::IDENTITY,
            mount: Mat4::IDENTITY,
            fov_deg: 75.0,
            clip: Vec2::new(0.1, 20.0),
            free: false,
            yaw_limits: None,
            pitch_limits: None,
            links: Vec::new(),
        };
        assert!((eye.fov_y().to_degrees() - 75.0).abs() < 1e-4);
        // About 90° across at 4:3 (Hor+: more at wider screens).
        let across = 2.0 * ((eye.fov_y() * 0.5).tan() * 4.0 / 3.0).atan();
        assert!((across.to_degrees() - 91.0).abs() < 1.0);
    }

    fn dial(motion: DialMotion, display: [f32; 2], real: [f32; 2]) -> Dial {
        Dial {
            node: 0,
            name: "ac_test".into(),
            kind: 0,
            role: DialRole::Depth,
            motion,
            display: Vec2::from(display),
            real: Vec2::from(real),
            log_factor: 0.0,
            command: String::new(),
            bounds: None,
        }
    }

    #[test]
    fn dial_maps_and_clamps() {
        let d = dial(DialMotion::Rotate, [-130.0, 130.0], [0.0, 25.0]);
        assert_eq!(d.display_for(0.0), -130.0);
        assert_eq!(d.display_for(25.0), 130.0);
        assert!((d.display_for(12.5)).abs() < 1e-4);
        assert_eq!(d.display_for(100.0), 130.0, "clamped");
        // A backwards real range (rudder 35..-35).
        let r = dial(DialMotion::Rotate, [-95.0, 95.0], [35.0, -35.0]);
        assert_eq!(r.display_for(35.0), -95.0);
        assert_eq!(r.display_for(-35.0), 95.0);
    }

    #[test]
    fn full_turn_dials_wrap() {
        let minutes = dial(DialMotion::Rotate, [0.0, 360.0], [0.0, 60.0]);
        assert!((minutes.display_for(75.0) - 90.0).abs() < 1e-3);
        let hours = dial(DialMotion::Rotate, [0.0, 720.0], [0.0, 24.0]);
        assert!((hours.display_for(18.0) - 540.0).abs() < 1e-3);
    }

    #[test]
    fn rotate_is_clockwise_from_the_face_and_slide_moves_along_z() {
        let d = dial(DialMotion::Rotate, [0.0, 90.0], [0.0, 1.0]);
        // Seen from +X with +Y up, engine −Z (the needle at rest, original +Z) is to the
        // right; a clockwise quarter turn takes it down to −Y.
        let tip = d
            .local_for(Mat4::IDENTITY, 1.0)
            .transform_vector3(Vec3::NEG_Z);
        assert!((tip - Vec3::NEG_Y).length() < 1e-5, "{tip}");
        let s = dial(DialMotion::Slide, [0.0, -0.78], [-30.0, 30.0]);
        let p = s
            .local_for(Mat4::IDENTITY, 30.0)
            .transform_point3(Vec3::ZERO);
        assert!((p - Vec3::new(0.0, 0.0, 0.78)).length() < 1e-5);
    }

    #[test]
    fn state_values_by_role_type_and_name() {
        let mut s = InteriorState {
            depth_m: 4.0,
            clock_hours: 10.25,
            ..Default::default()
        };
        let mut d = dial(DialMotion::Rotate, [0.0, 360.0], [0.0, 60.0]);
        assert_eq!(s.value(&d), Some(4.0));
        d.role = DialRole::ClockMinutes;
        assert_eq!(s.value(&d), Some(15.0));
        d.role = DialRole::Other(26);
        d.kind = 26;
        assert_eq!(s.value(&d), None);
        s.by_type.insert(26, 3000.0);
        assert_eq!(s.value(&d), Some(3000.0));
        s.by_name.insert("ac_test".into(), 1.0);
        assert_eq!(s.value(&d), Some(1.0));
    }

    #[test]
    fn roles_and_rooms() {
        assert_eq!(DialRole::from_type(0), DialRole::Depth);
        assert_eq!(DialRole::from_type(44), DialRole::Telegraph(1));
        assert_eq!(DialRole::from_type(50), DialRole::TubeSwitch(3));
        assert_eq!(DialRole::from_type(26), DialRole::Other(26));
        assert_eq!(Room::parse("RR"), Some(Room::Radio));
        assert_eq!(
            room_path("7", Room::Command, "dat"),
            format!("data/Interior/{FOLDER_PREFIX}7/{FOLDER_PREFIX}7_CR.dat")
        );
    }

    #[test]
    fn hull_attitude_signs() {
        let starboard_down = HullAttitude {
            roll: 0.2,
            pitch: 0.0,
        }
        .rotation()
            * Vec3::X;
        assert!(starboard_down.y < 0.0);
        let bow_up = HullAttitude {
            roll: 0.0,
            pitch: 0.2,
        }
        .rotation()
            * Vec3::NEG_Z;
        assert!(bow_up.y > 0.0);
    }

    fn empty() -> Interior {
        Interior {
            boat: "7".into(),
            room: Room::Command,
            model: Model::default(),
            origin: Vec3::ZERO,
            eyes: Vec::new(),
            dials: Vec::new(),
            pendulums: Vec::new(),
            lamps: Vec::new(),
            billboards: Vec::new(),
            light: RoomLight::default(),
            fog: None,
            flicker: Vec::new(),
            hidden: Vec::new(),
            free_camera: None,
            clickables: Vec::new(),
            fittings: Vec::new(),
            switches: Vec::new(),
        }
    }

    /// A bulb part and a glass part sharing the wall's material: each gets variants per
    /// state (shared between parts of the same look), the wall's material stays as it is,
    /// and the state picks them.
    #[test]
    fn switched_parts_get_a_variant_per_state() {
        use crate::model::{MaterialAsset, MeshAsset, Part, Submesh};
        let mesh = std::sync::Arc::new(MeshAsset {
            submeshes: vec![Submesh {
                material: 0,
                first_index: 0,
                index_count: 3,
            }],
            ..MeshAsset::default()
        });
        let part = |node| Part {
            name: String::new(),
            node,
            transform: Mat4::IDENTITY,
            mesh: mesh.clone(),
        };
        let mut model = Model {
            materials: vec![MaterialAsset::fallback()],
            parts: vec![part(0), part(1), part(2), part(3)],
            ..Model::default()
        };
        let bulb = |n| {
            crate::statetex::SelfColor::from_controller(&crate::statetex::tests::bulb(1, n))
                .unwrap()
        };
        let change =
            crate::statetex::TextureChange::from_controller(&crate::statetex::tests::glass(1))
                .unwrap();
        let switches = material_switches(&mut model, &[(1, bulb(0)), (2, bulb(4))], &[(3, change)]);
        assert_eq!(switches.len(), 3);
        // Three colours, shared by both bulbs; one cracked glass.
        assert_eq!(model.materials.len(), 1 + 3 + 1);
        assert_eq!(model.materials[0], MaterialAsset::fallback());
        let (b0, b1, g) = (&switches[0], &switches[1], &switches[2]);
        assert_eq!((b0.part, b0.drive), (1, SwitchDrive::Lamp(0)));
        assert_eq!(b1.drive, SwitchDrive::Lamp(4));
        assert_eq!(b0.states, b1.states);
        let red = &model.materials[b0.states[1][0].1];
        assert_eq!(red.emissive, Vec3::X * BULB_GLOW);
        assert!(red.emissive_untinted);
        assert_eq!(g.states[0], vec![(0, 0)]);
        assert_eq!(
            model.materials[g.states[1][0].1].uv_offset,
            Vec2::splat(0.5)
        );

        let mut state = InteriorState::default();
        assert_eq!(
            (b0.state(&state), b1.state(&state), g.state(&state)),
            (0, 0, 0)
        );
        state.lamps.insert(0, 2);
        state.lamps.insert(4, 7);
        state.glass_cracked = true;
        assert_eq!(
            (b0.state(&state), b1.state(&state), g.state(&state)),
            (2, 2, 1)
        );
    }

    #[test]
    fn flicker_steps() {
        let i = Interior {
            flicker: vec![vec![(0.1, 0.5), (2.0, 0.5)]],
            ..empty()
        };
        assert_eq!(i.flicker_level(0, 0.2), 0.1);
        assert_eq!(i.flicker_level(0, 0.7), 2.0);
        assert_eq!(i.flicker_level(0, 5.0), 1.0);
        assert_eq!(i.flicker_level(3, 0.0), 1.0);
    }

    #[test]
    fn pendulum_settles_along_gravity() {
        let model = Model {
            nodes: vec![crate::model::ModelNode {
                name: "salam".into(),
                parent: None,
                local: Mat4::from_translation(Vec3::new(0.0, 2.0, 0.0)),
            }],
            ..Model::default()
        };
        let i = Interior {
            pendulums: vec![Pendulum {
                node: 0,
                length_m: 0.3,
            }],
            model,
            ..empty()
        };
        let mut pose = InteriorPose::new(&i);
        let hull = HullAttitude {
            roll: 0.3,
            pitch: 0.0,
        };
        // Upright, then heeled: the item swings over and settles.
        pose.record_hull(0.0, HullAttitude::default());
        pose.update(&i, &InteriorState::default(), 0.0);
        for k in 1..600 {
            let t = f64::from(k) / 60.0;
            pose.record_hull(t, hull);
            pose.update(&i, &InteriorState::default(), t);
        }
        // In the world (room tilted by the hull) the item hangs straight down.
        let hang = pose.world()[0].transform_vector3(Vec3::NEG_Y);
        let world_hang = hull.rotation() * hang;
        assert!((world_hang - Vec3::NEG_Y).length() < 0.02, "{world_hang}");
        // The pivot stays put.
        let pivot = pose.world()[0].w_axis.truncate();
        assert!((pivot - Vec3::new(0.0, 2.0, 0.0)).length() < 1e-4);
    }
}
