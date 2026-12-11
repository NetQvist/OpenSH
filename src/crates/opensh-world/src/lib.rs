//! The world from the original data (layer 2): terrain database, coastlines, sea regions.
//! Design: `documentation/world.md`; coordinates: ADR 0014 and `opensh_core::coords`.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`terrain`] | [`TerrainDatabase`] (BFI/BFD via the VFS), decoded [`TerrainCell`]s, [`CellCache`] |
//! | [`relief`] | relief byte → metres (provisional mapping, confidence Low) |
//! | [`coast`] | coastline polylines from a land mask (marching squares) |
//! | [`regions`] | sea-region map (Atlantic / Mediterranean / Arctic) |
//! | [`overview`] | low-resolution whole-world relief rasters (`Map1`/`Map2`) |
//!
//! Everything here is `Send + Sync` or single-owner and free of global state, so terrain
//! can be decoded on worker threads (ADR 0010).

pub mod coast;
pub mod overview;
pub mod regions;
pub mod relief;
pub mod terrain;

use std::path::PathBuf;

use opensh_formats::FormatError;
use opensh_vfs::VfsError;

pub use coast::Coastline;
pub use opensh_formats::bfd::CellId;
pub use overview::ReliefOverview;
pub use regions::{SeaRegion, SeaRegions};
pub use terrain::{CellCache, TerrainCell, TerrainDatabase};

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
    fn format(what: impl Into<String>, source: FormatError) -> Self {
        WorldError::Format {
            what: what.into(),
            source,
        }
    }
}
