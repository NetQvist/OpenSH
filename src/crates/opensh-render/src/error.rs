//! Renderer errors.

use thiserror::Error;

use crate::ocean::OceanInputError;
use crate::scene::SceneError;

/// Errors from GPU setup, uploads and rendering.
#[derive(Debug, Error)]
pub enum RenderError {
    /// No GPU adapter matched (and fallback found none either). Tests treat this as "skip".
    #[error("no GPU adapter available ({0})")]
    NoAdapter(String),
    /// The device request failed.
    #[error("GPU device request failed: {0}")]
    RequestDevice(#[from] wgpu::RequestDeviceError),
    /// Invalid CPU-side input.
    #[error(transparent)]
    Scene(#[from] SceneError),
    /// Invalid ocean input.
    #[error(transparent)]
    Ocean(#[from] OceanInputError),
    /// A handle refers to a removed resource.
    #[error("stale or unknown handle {0}")]
    StaleHandle(String),
    /// Zero or oversized output size.
    #[error("invalid output size {width}x{height}")]
    InvalidSize {
        /// Width in pixels.
        width: u32,
        /// Height in pixels.
        height: u32,
    },
    /// Surface creation or configuration failed.
    #[error("window surface: {0}")]
    Surface(String),
    /// Reading the rendered image back failed.
    #[error("readback failed: {0}")]
    Readback(String),
    /// The GPU device was lost (driver reset, GPU removed): nothing more is drawn, and the
    /// program shuts down with the reason (`documentation/rendering/gpu.md`, "Errors and
    /// device loss").
    #[error("GPU {0}")]
    DeviceLost(String),
}
