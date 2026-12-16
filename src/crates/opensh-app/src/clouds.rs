//! The data's cloud textures for the renderer's cloud deck (`documentation/rendering/weather.md`,
//! "Weather and night"): the sky scene's `Clouds` controller's `CloudTextures` in
//! `data/Misc`, one per weather type: the clear-weather layer (type 0, drawn by its alpha:
//! OAE's wisps, GWX's light clouds, nothing in stock), partial cloud (type 1, density in
//! alpha) and overcast (type 2). Under the data's sky the weather type's texture is drawn
//! on the cloud dome as stored (`documentation/rendering/weather.md`, "Clouds from the data");
//! the deck's map is derived from types 1 and 2 for the model sky and the volumetric
//! clouds. Without them the renderer keeps its procedural map and no layer.

use anyhow::Result;
use opensh_render::Renderer;
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_vfs::Vfs;

use opensh_fxdata::textures::load_tga;

/// The data's cloud texture paths for weather types 0 (clear), 1 (broken) and 2
/// (overcast): the sky scene's `CloudTextures` in [`crate::sky_data::MISC_FOLDER`]; `None`
/// each (logged) when the scene or the entry is missing.
pub fn texture_paths(vfs: &Vfs) -> [Option<String>; 3] {
    let scene = opensh_world::SkyScene::load(vfs)
        .inspect_err(|e| tracing::warn!("cloud textures: {e}"))
        .ok();
    let path = |w: usize| {
        let c = &scene.as_ref()?.clouds;
        (c.textures.len() > w)
            .then(|| format!("{}/{}", crate::sky_data::MISC_FOLDER, c.textures[w]))
    };
    [path(0), path(1), path(2)]
}

/// The data's cloud layers for the renderer, built without it ([`load_map`]).
#[derive(Debug, Clone, Default)]
pub struct CloudMaps {
    /// The deck's map of the broken and overcast textures
    /// (`opensh_render::weather::cloud_map`); `None` when both are missing.
    pub deck: Option<TextureData>,
    /// The cloud textures of weather types 0, 1, 2 (`CloudTextures`), as read; `None`
    /// each when missing.
    pub layers: [Option<TextureData>; 3],
}

impl CloudMaps {
    /// Hands the layers to `renderer` (`Renderer::set_cloud_map`,
    /// `Renderer::set_cloud_layers`); returns whether the deck's map was set.
    pub fn apply(&self, renderer: &mut Renderer) -> Result<bool> {
        renderer.set_cloud_layers(&self.layers.each_ref().map(Option::as_ref))?;
        let Some(map) = &self.deck else {
            return Ok(false);
        };
        renderer.set_cloud_map(map)?;
        Ok(true)
    }
}

/// Loads the layers and hands them to `renderer` ([`CloudMaps::apply`]). Returns whether
/// the deck's map was set.
pub fn apply(vfs: &Vfs, renderer: &mut Renderer) -> Result<bool> {
    load_map(vfs).apply(renderer)
}

/// The data's cloud layers, built without the renderer so a worker thread can do it while
/// the renderer starts.
pub fn load_map(vfs: &Vfs) -> CloudMaps {
    let layers = texture_paths(vfs).map(|p| load_texture(vfs, p.as_deref()?));
    let [_, broken, overcast] = &layers;
    let deck = (broken.is_some() || overcast.is_some())
        .then(|| opensh_render::weather::cloud_map(broken.as_ref(), overcast.as_ref()));
    CloudMaps { deck, layers }
}

/// A TGA from the data as an sRGB texture; `None` (with a log line) if missing or bad.
pub fn load_texture(vfs: &Vfs, path: &str) -> Option<TextureData> {
    load_tga(vfs, path, ColorSpace::Srgb, "cloud texture")
}
