//! The data's sky for the renderer (`documentation/rendering/sky.md`, "Sky from the
//! data"): the sky picture of the sea region's dome and its reflection picture for the sea
//! (`reflex_*`), the sun texture and size curve and the
//! haze band of the sky scene, the sun halo from `data/Misc`, and each frame's look from
//! the colour tables by sun height and weather type.

use anyhow::{Context, Result};
use glam::Vec3;
use opensh_core::color::{luminance, srgb_to_linear_rgb_clamped};
use opensh_render::scene::{ColorSpace, TextureData};
use opensh_render::{SkyImages, SkyLook};
use opensh_vfs::Vfs;
use opensh_world::{EnvColorSet, RgbaImage, SeaRegion, SkyDome, SkyScene};

use opensh_fxdata::textures::load_tga;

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
        // The cloud dome's mapping in texture repeats (its UVs × `CloudsTilingFactor`).
        let tiling = scene.clouds.tiling;
        let (cloud_rings, cloud_axes) = scene.clouds.dome.as_ref().map_or_else(
            || (Vec::new(), [1.0, 0.0, 0.0, 1.0]),
            |d| {
                let rings = d.rings.iter().map(|&(el, r)| (el, r * tiling)).collect();
                (rings, d.axes)
            },
        );
        // The cloud dome's distance over the far distance (the clouds' fog ends' scale).
        let far = scene.camera[1];
        let cloud_depth = match scene.clouds.dome.as_ref() {
            Some(d) if far > 0.0 => d.distances.iter().map(|&(el, r)| (el, r / far)).collect(),
            _ => Vec::new(),
        };
        let images = SkyImages {
            picture: texture("sky picture", &dome.picture),
            columns: dome.columns,
            rows: dome.rows,
            rings: dome.rings.clone(),
            azimuth_sign: dome.azimuth_sign,
            band: scene.horizon_band.clone(),
            sun: scene.sun_texture.as_ref().map(|t| texture("sun", t)),
            halo: load_tga(vfs, SUN_HALO, ColorSpace::Srgb, "sun halo"),
            moon: scene.moon_texture.as_ref().map(|t| texture("moon", t)),
            moon_half_angle: scene.moon_half_angle().unwrap_or(0.0),
            reflection: dome
                .reflection
                .as_ref()
                .map(|r| texture("sky reflection", r)),
            cloud_rings,
            cloud_axes,
            cloud_depth,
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
    /// colour table at that elevation and weather type) for the weather type
    /// `weather_type` (continuous 0 … 2, as `colors` was blended); `clear` is the table's
    /// clear-weather set at the same sun elevation (the glitter's reference); `fog_level`
    /// the weather's fog level, continuous 0 … 3 (`opensh_core::visibility::fog_level_of`).
    /// `None` if the scene names no picture.
    pub fn look(
        &self,
        sun_elevation_deg: f32,
        colors: &EnvColorSet,
        clear: &EnvColorSet,
        weather_type: f32,
        fog_level: f32,
    ) -> Option<SkyLook> {
        let mut l = look(&self.scene, sun_elevation_deg, colors, clear, weather_type)?;
        l.cloud_fog = cloud_fog_ends(&self.scene, fog_level);
        Some(l)
    }
}

/// The look from the sky scene and a colour set: the picture tiles and the sun's size by
/// the sun's altitude, the sun, halo, band and cloud colours from the table (`SunColor`,
/// `SunHaloColor`, `FogColor`, `CloudsColor`), the halo faded by the sun's altitude; the
/// weather type's cloud texture and its `CloudsReflection` (blended between the types);
/// the sun's glitter as the table's `SunReflectColor` against the clear weather's at the
/// same sun height (`clear`).
pub fn look(
    scene: &SkyScene,
    sun_elevation_deg: f32,
    colors: &EnvColorSet,
    clear: &EnvColorSet,
    weather_type: f32,
) -> Option<SkyLook> {
    let x = if weather_type.is_finite() {
        weather_type.clamp(0.0, 2.0)
    } else {
        0.0
    };
    let reflection = |i: usize| {
        let p = &scene.clouds.scene_parameters;
        p.get(i.min(p.len().saturating_sub(1)))
            .map_or(0.0, |v| v[0])
    };
    let lo = x.floor() as usize;
    let t = x - lo as f32;
    Some(SkyLook {
        tiles: scene.sky_tiles(sun_elevation_deg)?,
        sun_half_angle: scene.sun_half_angle(sun_elevation_deg).unwrap_or(0.0),
        sun_color: colors.sun,
        halo_color: colors.sun_halo,
        halo: scene.halo_strength(sun_elevation_deg),
        band_color: colors.fog,
        weather_type: x,
        clouds_color: colors.clouds,
        clouds_reflection: reflection(lo) + (reflection(lo + 1) - reflection(lo)) * t,
        sun_reflect: relative_reflect(colors.sun_reflect, clear.sun_reflect),
        cloud_fog: cloud_fog_ends(scene, 0.0),
    })
}

/// The clouds' fog start and end (relative to the far distance) at a continuous fog level
/// (0 … 3): the sky scene's `CloudsRelativeZMin/Max` of the two levels around it, blended;
/// `None` without them.
pub fn cloud_fog_ends(scene: &SkyScene, fog_level: f32) -> Option<(f32, f32)> {
    let f = &scene.cloud_fog;
    let last = f.len().checked_sub(1)?;
    let x = if fog_level.is_finite() {
        fog_level.clamp(0.0, last as f32)
    } else {
        0.0
    };
    let i = (x.floor() as usize).min(last);
    let j = (i + 1).min(last);
    let t = x - i as f32;
    Some((
        f[i].0 + (f[j].0 - f[i].0) * t,
        f[i].1 + (f[j].1 - f[i].1) * t,
    ))
}

/// A `SunReflectColor` (sRGB) as the glitter's strength: its linear luminance over the
/// reference `clear`'s (the clear weather at the same sun height), at most 1, grey (the
/// glint keeps the sun's colour; *our reading*); 0 when the reference is black (the data
/// gives no glitter in clear weather either).
pub fn relative_reflect(reflect: Vec3, clear: Vec3) -> Vec3 {
    let luma = |c: Vec3| luminance(srgb_to_linear_rgb_clamped(c));
    let l = luma(clear);
    if l <= 1e-6 {
        return Vec3::ZERO;
    }
    Vec3::splat((luma(reflect) / l).min(1.0))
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
