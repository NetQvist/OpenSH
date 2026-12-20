//! Crew figures: assembled from the crew parts of the data, placed at the models' crew
//! sockets and animated with the station clips (`notes/content/presentation/interior-and-crew.md`;
//! morph layout `notes/formats/anm.md`, "Body morphs"; design `documentation/rendering/animation.md`,
//! "Crew figures").
//!
//! - **Parts** ([`CrewParts`]): one body (`data/Crew/Body/<BodyNN>/`), a head per set
//!   (`Head/OFF/…` officers, `Head/POS/…` everyone else), the headgear (`Helmet/OFF` peaked
//!   cap, `Helmet/POS` side cap), the headset (`HPhones`) and the binoculars of the library
//!   (`Library/Binocular01.dat` in the hand, `Library/HBinocular01.dat` hanging). The body's
//!   skin is chosen at run time from the `_D` textures of `<body>/OFF_TGA` or `POS_TGA`.
//! - **Look** ([`CrewLook`]): a roster member's `Type`, `HeadIdx`, `BodyIdx`, `BodyTgaIdx`,
//!   `HasHelmet` (`crew_config_<type>_<tier>.cfg`).
//! - **Sockets** ([`CrewSocket`]): `DMY_Soclu…` nodes of a model (rooms, conning towers,
//!   gun mounts), with the state graph (`StateMachineCtl.GraphName`) or the driving clip
//!   (`ExtAnimCtl`) the data gives them, read by [`crate::ModelBuilder`] into
//!   [`Model::crew_sockets`].
//! - **Animation**: a figure's pose is a vertex morph of the whole body (decoded here, see
//!   [`BodyMorph`]) plus node tracks for the head, headgear and binocular sockets. Clips are
//!   **baked** once per data set ([`BakedClip`]): the body at a fixed rate as ready meshes
//!   shared by every figure that plays the clip, so a figure only picks a frame and poses
//!   its few nodes each frame.
//! - **Reactions** ([`graph`]): a station's state graph is decoded and run per figure
//!   ([`graph::GraphRunner`]) from what happens on the boat ([`CrewCues`]: the boat's
//!   situation, orders, shocks, who is talking); a clip that starts from the current pose
//!   (the data's track flag) runs on from the figure's pose, any other cross-fades.
//!   Gun crews follow their gun through the socket's driver clip (the loader's `…_fire`
//!   clip from the last shot).
//! - **Faces** ([`face`]) and **lip-sync** ([`lips`]): expression and mouth morphs of the
//!   head, blinking, the mouth from the voice line's lip-sync keys.

pub mod eyes;
pub mod face;
mod figure;
pub mod graph;
mod kit;
pub mod lips;
mod morph;
mod parts;
pub mod ranks;
mod roster;
#[cfg(any(test, feature = "test-util"))]
pub mod sample;
mod stations;
#[cfg(test)]
mod tests;
mod timeline;
pub mod walk;

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use glam::{Mat4, Quat, Vec3};
use opensh_formats::controllers::{self, MorphFrames, Value};
use opensh_formats::ini::{Ini, Section};
use opensh_formats::scene::{Controller, Mesh};
use opensh_vfs::Vfs;

pub use face::{FaceRig, FaceState};
pub use figure::*;
pub use graph::{
    AttackOutcome, BoatState, CompartmentMood, CrewCues, CrewOrder, GraphRunner, Sighting,
    Speaking, StateGraph, Sweep, Watch,
};
pub use kit::*;
pub use lips::MouthPose;
pub use morph::*;
pub use parts::*;
pub use roster::*;
pub use stations::*;
pub use timeline::{CREW_CATCH_UP, CREW_TICK, CrewTimeline, CrewWork};
pub use walk::{Stride, WALK_CLIP, WALK_UPPER_CLIP, WALK_WAIST, Walk};

use crate::AssetError;
use crate::anim::{Clip, ClipBinding, Driver, Pose, Wrap, binding_key};
use crate::model::{AssetCache, MeshAsset, Model, ModelBuilder, build_mesh};

/// Folder of the crew parts.
pub const CREW_DIR: &str = "data/Crew";
/// Controller class naming a socket's state graph.
pub const STATE_CONTROLLER_CLASS: &str = "StateMachineCtl";
/// Rate (frames per second) at which body morphs are baked. *Our choice*: the data's morph
/// keys are 0.04–0.16 s apart; 12 per second keeps the slow idle motion smooth at a few
/// MB per clip.
pub const BAKE_RATE: f64 = 12.0;
/// Steps between two baked frames at which the body is blended (*our choice*: with
/// [`BAKE_RATE`] about 100 poses a second, so the body moves smoothly at any frame rate
/// while a figure's mesh is rewritten at most that often).
pub const BODY_BLEND_STEPS: u8 = 8;
/// Most baked frames per clip (*our choice*; caps the memory of long clips).
pub const MAX_BAKED_FRAMES: usize = 64;
/// The body's socket for the head.
pub const HEAD_SOCKET: &str = "01_DMY_Head";
/// The head's socket for headgear (cap, headset).
pub const HELMET_SOCKET: &str = "01_DMY_Helmet";
/// The body's socket for binoculars held to the eyes.
pub const BINOCULAR_SOCKET: &str = "DMY_Binocular01";
/// The body's socket for binoculars hanging on the chest.
pub const HANGING_BINOCULAR_SOCKET: &str = "DMY_HBinocular01";
/// Library models of the binoculars (held, hanging).
pub const BINOCULAR_FILES: [&str; 2] = [
    "data/Library/Binocular01.dat",
    "data/Library/HBinocular01.dat",
];
/// Cross-fade between two clips (seconds), for a clip whose tracks do not start from the
/// current pose (most crew clips do: they run from the figure's pose to their key 1 instead,
/// `crate::anim::TrackFlags`). *Our choice*: long enough to hide a jump between poses,
/// short against the clips (0.4–12 s).
pub const FADE_SECONDS: f64 = 0.25;
/// Half-width of the bridge watch's sweep (`StartRotate`; degrees). *Our guess*: each
/// lookout covers his quarter (the four face the bow, the beams and the stern).
pub const SWEEP_HALF_DEGREES: f32 = 45.0;
/// Turn rate back to the socket's heading (`RotateToRest`; degrees per second, *our
/// choice*).
pub const REST_TURN_DEGREES: f32 = 30.0;
/// Most voice lines a figure keeps until they are taken ([`CrewFigure::take_said`]).
const MAX_SAID: usize = 4;
/// Turn rate to a sighted contact (`RotateToTarget`; degrees per second). *Fitted to the
/// observer's account* (2026-12-13): a deliberate swing over a second or two, much faster
/// than the scan (`StartRotate 6`), not a snap.
pub const TARGET_TURN_DEGREES: f32 = 45.0;
/// Half-width of a lookout's sector (degrees): how far he turns to a contact from the way
/// his socket faces (*our reading* of the observer's account: the four lookouts each watch
/// their quarter; a contact outside it turns him to its edge).
pub const LOOKOUT_SECTOR_HALF_DEGREES: f32 = 45.0;
/// How much slower a worn-out man plays his clips (fraction of the pace lost at full
/// fatigue; *guess*, the observer 2026-12-13: the men show their fatigue).
pub const TIRED_PACE: f64 = 0.2;
