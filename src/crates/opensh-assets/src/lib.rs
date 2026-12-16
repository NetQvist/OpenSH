//! Engine-ready assets from the original data (layer 2, ADR 0006).
//!
//! This is the single place where the original's conventions are converted to the engine's
//! (ADR 0011): coordinate frame and units ([`frame`]), meshes with normals and UV sets
//! ([`model`]), texture lookup and decoding ([`textures`]), unit assembly with mounted
//! equipment ([`mod@unit`]), submarine interiors ([`interior`]), crew figures ([`crew`]), control surfaces and their hinges ([`surfaces`]), and keyframe animation clips and poses ([`anim`]). Output types are engine-neutral; the renderer consumes them through
//! its own scene description.
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod aerials;
pub mod anim;
pub mod cargo;
pub mod caustics;
pub mod crew;
pub mod deck_crew;
pub mod doors;
pub mod dsd;
pub mod fittings;
pub mod frame;
pub mod interior;
pub mod language;
pub mod library_scan;
pub mod lru;
pub mod masts;
pub mod model;
pub mod morph;
pub mod particle_gen;
pub mod pennants;
pub mod shared;
pub mod statetex;
pub mod surfaces;
pub mod texanim;
pub mod textures;
pub mod tower_crew;
pub mod unit;

pub use anim::{Clip, ClipBinding, Pose};
pub use crew::{CrewFigure, CrewKit, CrewLook, CrewSet, CrewSocket, FigureModel, Station};
pub use doors::{
    DoorLeaf, DoorPart, TorpedoSystem, TubeDoor, TubeDoorNames, door_part_of_name,
    shade_shutters_as_hull, torpedo_system, tube_doors,
};
pub use interior::{
    Clickable, Dial, DialMotion, DialRole, Eye, HullAttitude, Interior, InteriorPose,
    InteriorState, MaterialSwitch, Room, SwitchDrive,
};
pub use model::{
    AlphaMode, AssetCache, Extensible, FEW_MODELS_CACHE_BYTES, Focusable, Funnel, MaterialAsset,
    MeshAsset, Model, ModelBuilder, ModelNode, MountPoint, Part, Submesh, Turret,
};
pub use surfaces::{
    ControlSurface, PlaneFold, SurfaceKind, SurfaceNames, control_surfaces, surface_names,
};
pub use texanim::TextureAnimation;
pub use textures::{TextureAsset, TextureLibrary};
pub use unit::{UnitOptions, load_unit};

/// Errors while building assets.
#[derive(Debug, thiserror::Error)]
pub enum AssetError {
    /// A file could not be read.
    #[error(transparent)]
    Vfs(#[from] opensh_vfs::VfsError),
    /// A file could not be parsed.
    #[error("{path}: {source}")]
    Format {
        /// Virtual path.
        path: String,
        /// Parser error.
        #[source]
        source: opensh_formats::FormatError,
    },
}
