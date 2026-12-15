//! The data's sky for the renderer (`documentation/rendering/sky.md`, "Sky from the
//! data"): the sky picture of the sea region's dome and its reflection picture for the sea
//! (`reflex_*`), the sun texture and size curve and the
//! haze band of the sky scene, the sun halo from `data/Misc`, and each frame's look from
//! the colour tables by sun height and weather type.

use anyhow::{Context, Result};
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_render::{SkyImages, SkyLook};
use opensh_vfs::Vfs;
use opensh_world::{EnvColorSet, RgbaImage, SeaRegion, SkyDome, SkyScene};

use crate::textures::load_tga;

/// The sun halo texture. No data file names it (the sky scene's `Sun` node carries only the
/// disc); it lies beside the cloud textures the sky scene names in `data/Misc`.
pub const SUN_HALO: &str = "data/Misc/sunhalo.tga";

/// The folder of the cloud and transition textures the sky scene's `Clouds` controller
/// names by file name.
pub const MISC_FOLDER: &str = "data/Misc";

/// The data's sky of one sea region: the sky scene and the pictures for the renderer.
#[derive(Debug, Clone)]
pub struct DataSky {
    /// The sky scene's tables.
    pub scene: SkyScene,
    /// The pictures (taken by the first [`Self::take_images`]).
    images: Option<SkyImages>,
}

impl DataSky {
    /// Loads the sky scene, the region's dome and the halo.
    pub fn load(vfs: &Vfs, region: SeaRegion) -> Result<Self> {
        let scene = SkyScene::load(vfs).context("sky scene")?;
        let max_tile = scene
            .keys
            .iter()
            .filter_map(|k| k.texture)
            .max()
            .context("the sky scene names no sky picture")?;
        let dome = SkyDome::load(vfs, region, max_tile).context("sky dome")?;
        let images = SkyImages {
            picture: texture("sky picture", &dome.picture),
            columns: dome.columns,
            rows: dome.rows,
            rings: dome.rings.clone(),
            azimuth_sign: dome.azimuth_sign,
            band: scene.horizon_band.clone(),
            sun: scene.sun_texture.as_ref().map(|t| texture("sun", t)),
            halo: load_tga(vfs, SUN_HALO, ColorSpace::Srgb, "sun halo"),
            reflection: dome
                .reflection
                .as_ref()
                .map(|r| texture("sky reflection", r)),
        };
        Ok(Self {
            scene,
            images: Some(images),
        })
    }

    /// The length (m) one repeat of the cloud texture covers on the data's cloud dome
    /// (`CloudsTilingFactor` over the dome's planar mapping, a model unit 10 m).
    pub fn cloud_tile_m(&self) -> Option<f32> {
        self.scene
            .clouds
            .repeat_units()
            .map(|u| u * opensh_assets::frame::UNIT_METRES)
    }

    /// The pictures, once (the renderer keeps them).
    pub fn take_images(&mut self) -> Option<SkyImages> {
        self.images.take()
    }

    /// The look at a sun elevation (degrees) with the colour set `colors` (the region's
    /// colour table at that elevation and weather type); `None` if the scene names no
    /// picture.
    pub fn look(&self, sun_elevation_deg: f32, colors: &EnvColorSet) -> Option<SkyLook> {
        look(&self.scene, sun_elevation_deg, colors)
    }
}

/// The look from the sky scene and a colour set: the picture tiles and the sun's size by
/// the sun's altitude, the sun, halo and band colours from the table (`SunColor`,
/// `SunHaloColor`, `FogColor`), the halo faded by the sun's altitude.
pub fn look(scene: &SkyScene, sun_elevation_deg: f32, colors: &EnvColorSet) -> Option<SkyLook> {
    Some(SkyLook {
        tiles: scene.sky_tiles(sun_elevation_deg)?,
        sun_half_angle: scene.sun_half_angle(sun_elevation_deg).unwrap_or(0.0),
        sun_color: colors.sun,
        halo_color: colors.sun_halo,
        halo: scene.halo_strength(sun_elevation_deg),
        band_color: colors.fog,
    })
}

fn texture(label: &str, i: &RgbaImage) -> TextureData {
    TextureData {
        label: label.into(),
        width: i.width,
        height: i.height,
        pixels: i.rgba.clone(),
        color_space: ColorSpace::Srgb,
    }
}
