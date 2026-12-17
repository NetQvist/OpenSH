//! The world from the original data (layer 2): terrain database, coastlines, sea regions.
//! Design: `documentation/world.md`; coordinates: ADR 0014 and `opensh_core::coords`.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`terrain`] | [`TerrainDatabase`] (BFI/BFD via the VFS), decoded [`TerrainCell`]s, [`CellCache`] |
//! | [`relief`] | relief byte → metres (provisional mapping, confidence Low) |
//! | [`coast`] | coastline polylines from a land mask (marching squares) |
//! | [`regions`] | sea-region map (Atlantic / Mediterranean / Arctic) |
//! | [`environment`] | environment colours by sun altitude and weather, sea constants |
//! | [`sky`] | the sky picture, sun size and texture, haze band and cloud layers |
//! | [`storm`] | rain, lightning and lens droplets from the data |
//! | [`overview`] | low-resolution whole-world relief rasters (`Map1`/`Map2`) |
//! | [`tiles`] | terrain tiles for rendering: LOD quadtree selection, tile meshes with the waterline |
//! | [`streamer`] | [`TerrainStreamer`]: tiles built on worker threads, draw list with fallbacks |
//! | [`landcover`] | terrain types (`TerrainTypes.raw`) and their seasonal ground textures (`Terrain.cfg`) |
//! | [`forests`] | vegetation patches (`Terrain/Forests`) and their stamping onto the land |
//! | [`locations`] | ports and settlements (`Locations.cfg`) |
//!
//! Everything here is `Send + Sync` or single-owner and free of global state, so terrain
//! can be decoded on worker threads (ADR 0010).
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod coast;
pub mod environment;
pub mod forests;
pub mod landcover;
pub mod locations;
pub mod overview;
pub mod regions;
pub mod relief;
pub mod sky;
pub mod storm;
pub mod streamer;
pub mod terrain;
pub mod tiles;

use std::path::PathBuf;

use opensh_formats::FormatError;
use opensh_vfs::VfsError;

pub use coast::Coastline;
pub use environment::{
    EnvColorSet, EnvColors, FogDistance, SeaConstants, SeaFoam, UnderwaterConstants, WaveBand,
};
pub use forests::{ForestPatch, ForestRules, ForestSet, PlacedTree, TileCopy, TileSite};
pub use landcover::{LandCover, TerrainTexturing};
pub use locations::{Location, Locations};
pub use opensh_formats::bfd::CellId;
pub use overview::{LandBits, ReliefOverview};
pub use regions::{SeaRegion, SeaRegions};
pub use sky::{CloudDome, CloudLayers, RgbaImage, SkyDome, SkyKey, SkyScene};
pub use storm::{DropletData, LightningData, LightningEffect, RainData, Strike};
pub use streamer::{StreamEvents, StreamStats, TerrainStreamer};
pub use terrain::{CellCache, TerrainCell, TerrainDatabase};
pub use tiles::{LodSettings, TileKey, TileMesh};

/// Errors from loading world data.
#[derive(Debug, thiserror::Error)]
pub enum WorldError {
    /// A file is missing or unreadable through the VFS.
    #[error(transparent)]
    Vfs(#[from] VfsError),
    /// Reading a real file failed.
    #[error("I/O error on {path}: {source}")]
    Io {
        /// The real file.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: std::io::Error,
    },
    /// The data is malformed.
    #[error("{what}: {source}")]
    Format {
        /// Which file or entry.
        what: String,
        /// The parser error.
        #[source]
        source: FormatError,
    },
    /// The data is well-formed but inconsistent (e.g. sizes that do not add up).
    #[error("{0}")]
    Inconsistent(String),
    /// The archive has no entries for this cell.
    #[error("terrain cell {0} is not in the archive")]
    MissingCell(String),
}

impl WorldError {
    pub(crate) fn format(what: impl Into<String>, source: FormatError) -> Self {
        WorldError::Format {
            what: what.into(),
            source,
        }
    }
}
