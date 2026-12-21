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
//!   patterns,
//! - [`RoomReactions`]: the room's damage effect graphs and `$Gen` generators.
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

mod build;
#[cfg(test)]
use build::material_switches;
mod collide;
mod library;
mod pose;
#[cfg(test)]
mod tests;

pub use collide::RoomCollider;
pub use pose::*;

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

/// Most `$Gen` generators a room collects (*reference*; the stock command rooms have
/// 20 to 22).
pub const MAX_ROOM_GENERATORS: usize = 30;

/// A room's damage effect generator: a node named `$Gen…` with the particle generators on
/// it or on its children (steam `$Gen_Aburi`, fuse sparks `$Gen_Sigurante`, flange spray
/// `$Gen_Flansha_01..03`, glass shards `$Gen_GL_Cioburi..`). Off until the room's graphs
/// start it ([`RoomReactions`]).
#[derive(Debug, Clone, PartialEq)]
pub struct RoomGenerator {
    /// The node's name (`$Gen_Aburi`).
    pub name: String,
    /// Its node (index into [`Model::nodes`]), if the model kept it.
    pub node: Option<usize>,
    /// Where it sits (room space, as [`Lamp::position`]).
    pub position: Vec3,
    /// Its emitters: the node's own `ParticleGenerator` and its children's, with their
    /// nodes and room-space positions.
    pub emitters: Vec<RoomEmitter>,
}

/// One particle generator of a [`RoomGenerator`].
#[derive(Debug, Clone, PartialEq)]
pub struct RoomEmitter {
    /// Its node's name (`$Abur`, `$Flansha03_00`).
    pub name: String,
    /// Where it sits (room space).
    pub position: Vec3,
    /// The generator's record.
    pub generator: crate::particle_gen::ParticleGen,
}

/// What a room does when the boat is damaged (`notes/formats/sim/generic.md`,
/// `StateMachineWrapper` and `InteriorEffectsManager`): its effect graphs, its `$Gen`
/// generators and their random-pick categories. Run by `opensh_present::room_effects`.
#[derive(Debug, Clone, Default)]
pub struct RoomReactions {
    /// The room's effect graphs (`StateMachineWrapper.GraphName`, found among the library's
    /// state graphs), in file order.
    pub graphs: Vec<std::sync::Arc<crate::crew::StateGraph>>,
    /// The `$Gen` generators, in node order, at most [`MAX_ROOM_GENERATORS`].
    pub generators: Vec<RoomGenerator>,
    /// The effect categories (`InteriorEffectsManager.Categories[].Objects`) as indices into
    /// [`Self::generators`] (objects that are no collected generator are left out).
    pub categories: Vec<Vec<usize>>,
    /// `InteriorEffectsManager.TotalToPlay` (0 in every set: the default applies).
    pub total_to_play: u32,
}

impl RoomReactions {
    /// The generator named `name` (case-insensitive).
    pub fn generator(&self, name: &str) -> Option<usize> {
        let name = name.trim();
        self.generators
            .iter()
            .position(|g| g.name.eq_ignore_ascii_case(name))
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
    /// What the room does when the boat is damaged: effect graphs and `$Gen` generators
    /// (empty for a room without them: the stock conning towers and radio rooms).
    pub reactions: RoomReactions,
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
    /// The room's props: nodes whose own state graphs play from the crew's cue stream
    /// (the telegraph handles, the gramophone, the sound man's periscope well, the trim
    /// handle; [`crate::fittings::PropRig`]), posed by the room's [`InteriorPose`].
    pub props: Vec<crate::fittings::PropRig>,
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
        build::load(vfs, cache, boat, room)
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
