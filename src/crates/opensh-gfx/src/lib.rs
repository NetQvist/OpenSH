//! Renderer-neutral graphics types shared by the renderer and the crates that feed it
//! without needing the GPU (the 2D interface, the maps): CPU images, the mip-chain code,
//! generational handles, the 2D interface layer's commands and the backend that draws them
//! ([`ui2d::UiBackend`]), and the display options the menus edit. Plain CPU code: no wgpu,
//! no window. `opensh-render` re-exports everything here at its old paths.
//!
//! | Module | Content |
//! |--------|---------|
//! | [`image`] | [`RgbaImage`] (RGBA8 picture, e.g. a screenshot) and [`ColorSpace`] |
//! | [`mipmap`] | CPU mip-chain generation (sRGB-correct) |
//! | [`handle`] | Generational resource handles and their slot store |
//! | [`ui2d`] | 2D interface layer input ([`ui2d::UiFrame`], [`ui2d::UiCommand`]) and [`ui2d::UiBackend`] |
//! | [`options`] | Display options: [`options::UiFilter`], [`options::Reflections`], [`options::Upscaling`], [`options::CloudQuality`] |
#![cfg_attr(test, allow(clippy::float_cmp))]

pub mod handle;
pub mod image;
pub mod mipmap;
pub mod options;
pub mod ui2d;

pub use image::{ColorSpace, RgbaImage};
