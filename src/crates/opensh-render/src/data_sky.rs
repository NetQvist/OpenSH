//! The sky from the data (`documentation/rendering/sky.md`, "Sky from the data"): the data
//! set's sky picture by sun height over the dome, the haze band over the horizon in the
//! tables' fog colour, the sun disc from its texture at the data's size by sun height, and
//! the sun halo, hidden when something stands in front of the sun (the glare pass).
//!
//! The game hands the pictures once ([`crate::Renderer::set_sky_images`]) and the look by
//! sun height and weather every frame ([`crate::Renderer::set_sky_look`]); without them the
//! atmosphere model draws the sky (`sky.md`, "Sky").
//!
//! Brightness: the data's colours are display colours. The picture is drawn relative to the
//! horizon: the band's colour (the tables' `FogColor`) at the brightness the frame's horizon
//! has (the clear sky just above it and the night and twilight glows, `weather.rs`), every
//! other colour of the picture in proportion. So the auto-exposure meters it like the sky
//! it replaces, and the picture keeps the data's colours relative to its horizon.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use opensh_core::color::{luminance, srgb_to_linear_rgb_clamped};

use crate::scene::TextureData;

#[cfg(test)]
mod tests;

/// The disc's radiance over the horizon's for the data's sun colour (white): the
/// disc is clipped white with a glow. *Our choice*: bright
/// enough to clip and to feed the bloom.
pub const SUN_DISC_GAIN: f32 = 12.0;

/// The halo sprite's half-size in sun quads (the data's halo texture has no size).
/// *Tuned*: the disc is about 80 px across and the halo
/// 400–600 px at 1920 px; the disc fills
/// 0.84 of the sun texture and the halo fades out at 0.81 of its texture's half-size.
pub const HALO_SIZE: f32 = 6.5;

/// Elevation range (degrees) of the dome's ring table in the uniforms.
pub const RING_RANGE_DEG: (f32, f32) = (-10.0, 90.0);
/// Samples of the ring table.
pub const RING_SAMPLES: usize = 32;
/// Samples of the haze band's curve (over 0 … its top).
pub const BAND_SAMPLES: usize = 8;

/// The data's sky pictures, uploaded once.
#[derive(Debug, Clone)]
pub struct SkyImages {
    /// The sky picture atlas (sRGB; alpha = the picture's opacity over the stars).
    pub picture: TextureData,
    /// Tile columns and rows of the atlas.
    pub columns: u32,
    /// Tile rows.
    pub rows: u32,
    /// The dome's mapping (elevation in degrees, distance from a tile's middle in tile
    /// units), ascending elevation.
    pub rings: Vec<(f32, f32)>,
    /// +1 if the picture's angle grows with the azimuth from the sun, −1 if it falls.
    pub azimuth_sign: f32,
    /// The haze band over the horizon: (elevation in degrees, opacity), ascending.
    pub band: Vec<(f32, f32)>,
    /// The sun texture (its alpha is the disc).
    pub sun: Option<TextureData>,
    /// The sun halo texture (additive brightness).
    pub halo: Option<TextureData>,
    /// The moon's picture: a 4 × 4 atlas of the moon's phases, new moon first
    /// ([`MOON_ATLAS_TILES`], [`moon_tile`]); its alpha is the disc.
    pub moon: Option<TextureData>,
    /// The moon quad's angular half-size (radians; from the data's quad and moon distance);
    /// 0 = no moon picture.
    pub moon_half_angle: f32,
    /// The sea's reflection of the sky (the dome's `reflex_*` map): the same tile grid and
    /// mapping as [`Self::picture`] and the same size; `None`: the sea reflects the
    /// atmosphere model's sky.
    pub reflection: Option<TextureData>,
    /// The cloud dome's mapping of the weather's cloud texture: (elevation in degrees, the
    /// texture repeats from the dome's middle to that elevation), ascending; empty: no
    /// cloud dome (the flat deck is drawn instead).
    pub cloud_rings: Vec<(f32, f32)>,
    /// The cloud texture's axes over the unit horizontal direction (x, z): `u = a·x + b·z`,
    /// `v = c·x + d·z` as `[a, b, c, d]`.
    pub cloud_axes: [f32; 4],
    /// The cloud dome's distance by elevation relative to the far distance: (elevation in
    /// degrees, distance / far), ascending; empty: not known (the layer is seen through
    /// the weather's fog instead).
    pub cloud_depth: Vec<(f32, f32)>,
}

/// The data's sky look for this frame (by sun height and weather).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyLook {
    /// The two picture tiles and the blend between them (0 = the first).
    pub tiles: (u32, u32, f32),
    /// The sun quad's angular half-size (radians).
    pub sun_half_angle: f32,
    /// The sun's colour (sRGB `0..1`, the tables' `SunColor`).
    pub sun_color: Vec3,
    /// The halo's colour (sRGB, the tables' `SunHaloColor`).
    pub halo_color: Vec3,
    /// The halo's strength 0..1 by sun height (the data's halo fade).
    pub halo: f32,
    /// The haze band's colour (sRGB, the tables' `FogColor`).
    pub band_color: Vec3,
    /// The colour tables' weather type, continuous 0 … 2: the cloud texture in force
    /// (`CloudTextures[floor]`) and the share of the next one.
    pub weather_type: f32,
    /// The clouds' colour (sRGB, the tables' `CloudsColor`): it multiplies the cloud
    /// texture's colour.
    pub clouds_color: Vec3,
    /// How much of the cloud layer the sea reflects (the sky scene's `CloudsReflection`
    /// of the weather type).
    pub clouds_reflection: f32,
    /// The sun's glitter on the sea (linear, per channel): the tables' `SunReflectColor`
    /// against the clear weather's at the same sun height (1 in clear weather; less, or
    /// none, in the other weather types' tables).
    pub sun_reflect: Vec3,
    /// The clouds' fog start and end relative to the far distance for the weather's fog
    /// level (the sky scene's `CloudsRelativeZMin` / `…ZMax`); `None`: not in the data.
    pub cloud_fog: Option<(f32, f32)>,
}

/// The data sky block of the frame uniforms (`frame.wgsl` `DataSky`), 35 × vec4.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct DataSkyUniforms {
    /// Tile a, tile b, blend, 1 = the data sky is drawn.
    pub tiles: [f32; 4],
    /// Columns, rows, azimuth sign, the band's top (degrees).
    pub grid: [f32; 4],
    /// x: tan of the bright core's radius (0 = no sun texture), y: halo strength × the
    /// deck's sun transmittance (1 under the data's cloud layer, whose own opacity towards
    /// the sun the glare pass applies), z: radiance per linear unit of the data's colours,
    /// w: the halo's half-size (tan).
    pub sun: [f32; 4],
    /// rgb: the sun disc's radiance (linear); w: the atlas's layer count ([`atlas`]).
    pub sun_color: [f32; 4],
    /// rgb: the band's radiance (linear); w: the atlas layer of the sun texture.
    pub band_color: [f32; 4],
    /// rgb: the halo's linear colour (`glare.wgsl`); w: the atlas layer of the sea's reflection picture
    /// (0 = none: the sea reflects the model's sky).
    pub halo_color: [f32; 4],
    /// The ring table: distance from a tile's middle at [`RING_SAMPLES`] elevations evenly
    /// over [`RING_RANGE_DEG`].
    pub rings: [[f32; 4]; RING_SAMPLES / 4],
    /// The band's opacity at [`BAND_SAMPLES`] elevations evenly over 0 … the band's top.
    pub band: [[f32; 4]; BAND_SAMPLES / 4],
    /// rgb: the clouds' colour (the tables' `CloudsColor`, linear display); w: how much
    /// of the cloud layer the sea reflects.
    pub clouds: [f32; 4],
    /// The cloud texture's axes over the unit horizontal direction ([`SkyImages::cloud_axes`]).
    pub cloud_axes: [f32; 4],
    /// The cloud dome's ring table: texture repeats from the middle at [`RING_SAMPLES`]
    /// elevations evenly over [`RING_RANGE_DEG`]; all zero: no cloud dome.
    pub cloud_rings: [[f32; 4]; RING_SAMPLES / 4],
    /// rgb: the sun's glitter on the sea ([`SkyLook::sun_reflect`]); w: 1 = the cloud
    /// layer's fog is the data's ([`Self::cloud_fog`]).
    pub sun_reflect: [f32; 4],
    /// The cloud layer's fog share (0 … 1, towards the band's colour) at [`RING_SAMPLES`]
    /// elevations evenly over [`RING_RANGE_DEG`] ([`cloud_fog_share`]).
    pub cloud_fog: [[f32; 4]; RING_SAMPLES / 4],
    /// The moon's picture: x tan of the quad's half-angle (0 = none, the model's disc is
    /// drawn), y the phase tile, z the opacity, w the atlas layer of the moon atlas.
    pub moon: [f32; 4],
}

/// The pictures' CPU side the uniforms need.
#[derive(Debug, Clone, Default)]
pub(crate) struct DataSkyState {
    /// Columns, rows, azimuth sign.
    pub grid: Option<(u32, u32, f32)>,
    pub rings: [f32; RING_SAMPLES],
    pub band: [f32; BAND_SAMPLES],
    pub band_top: f32,
    /// The cloud dome's ring table ([`DataSkyUniforms::cloud_rings`]) and axes.
    pub cloud_rings: [f32; RING_SAMPLES],
    pub cloud_axes: [f32; 4],
    /// The cloud dome's distance over the far distance at the ring samples; `None`: not
    /// known.
    pub cloud_depth: Option<[f32; RING_SAMPLES]>,
    pub has_sun: bool,
    pub has_halo: bool,
    /// Where the pictures sit in the uploaded atlas ([`atlas`]).
    pub layers: AtlasLayers,
    pub look: Option<SkyLook>,
    /// The moon quad's angular half-size (radians; 0 = no moon picture).
    pub moon_half_angle: f32,
    /// The moon's phase tile and its opacity this frame ([`Self::set_moon`]).
    pub moon_tile: f32,
    pub moon_opacity: f32,
}

impl DataSkyState {
    /// Keeps the tables of `images` (the textures are uploaded by the renderer).
    pub fn set_images(&mut self, images: Option<&SkyImages>) {
        let Some(i) = images else {
            *self = Self {
                look: self.look,
                ..Self::default()
            };
            return;
        };
        self.grid = Some((i.columns.max(1), i.rows.max(1), i.azimuth_sign.signum()));
        let (lo, hi) = RING_RANGE_DEG;
        for (k, r) in self.rings.iter_mut().enumerate() {
            let el = lo + (hi - lo) * k as f32 / (RING_SAMPLES - 1) as f32;
            *r = piecewise(&i.rings, el);
        }
        self.band_top = i.band.last().map_or(0.0, |p| p.0.max(0.0));
        for (k, a) in self.band.iter_mut().enumerate() {
            let el = self.band_top * k as f32 / (BAND_SAMPLES - 1) as f32;
            *a = piecewise(&i.band, el).clamp(0.0, 1.0);
        }
        for (k, r) in self.cloud_rings.iter_mut().enumerate() {
            let el = lo + (hi - lo) * k as f32 / (RING_SAMPLES - 1) as f32;
            *r = piecewise(&i.cloud_rings, el).max(0.0);
        }
        self.cloud_axes = i.cloud_axes;
        self.cloud_depth = (!i.cloud_depth.is_empty()).then(|| {
            std::array::from_fn(|k| {
                let el = lo + (hi - lo) * k as f32 / (RING_SAMPLES - 1) as f32;
                piecewise(&i.cloud_depth, el)
            })
        });
        self.layers = AtlasLayers::of(i);
        self.moon_half_angle = if self.layers.moon > 0 {
            i.moon_half_angle.clamp(0.0, 0.5)
        } else {
            0.0
        };
        self.has_sun = self.layers.sun > 0;
        self.has_halo = i.halo.is_some();
    }

    /// The moon's picture for this frame: the tile of its phase (`cycle` 0 = new, 0.5 =
    /// full) and its opacity by the sun's elevation (degrees).
    pub fn set_moon(&mut self, cycle: f32, sun_elevation_deg: f32) {
        self.moon_tile = moon_tile(cycle) as f32;
        self.moon_opacity = moon_opacity(sun_elevation_deg);
    }

    /// The uniform block for a horizon luminance `horizon` (linear radiance) and the
    /// deck's mean sun transmittance; all zero (off) without pictures or look.
    pub fn uniforms(&self, horizon: f32, sun_through_deck: f32) -> DataSkyUniforms {
        let mut u = DataSkyUniforms::zeroed();
        let (Some((columns, rows, sign)), Some(look)) = (self.grid, self.look) else {
            return u;
        };
        let k = horizon_scale(horizon, look.band_color);
        let (a, b, t) = look.tiles;
        u.tiles = [a as f32, b as f32, t.clamp(0.0, 1.0), 1.0];
        u.grid = [columns as f32, rows as f32, sign, self.band_top];
        // The data scales the whole bright spot. Compress its opaque part
        // towards the solar radius and leave the full spread to the glare.
        let angle = look.sun_half_angle.clamp(0.0, 0.5);
        let core = 0.84 * angle;
        let excess = (core - 0.00465).max(0.0);
        let radius = core.min(0.00465) + excess / (1.0 + excess / 0.007);
        u.sun = [
            if self.has_sun { radius.tan() } else { 0.0 },
            if self.has_halo && angle > 0.0 {
                look.halo.clamp(0.0, 1.0) * sun_through_deck.clamp(0.0, 1.0)
            } else {
                0.0
            },
            k,
            (angle * HALO_SIZE).hypot(0.16).min(1.2).tan(),
        ];
        let layers = self.layers;
        u.sun_color = (srgb_to_linear_rgb_clamped(look.sun_color) * k * SUN_DISC_GAIN)
            .extend(layers.count as f32)
            .to_array();
        u.band_color = (srgb_to_linear_rgb_clamped(look.band_color) * k)
            .extend(layers.sun as f32)
            .to_array();
        u.halo_color = srgb_to_linear_rgb_clamped(look.halo_color)
            .extend(layers.reflection as f32)
            .to_array();
        for (i, c) in self.rings.chunks(4).enumerate() {
            u.rings[i] = [c[0], c[1], c[2], c[3]];
        }
        for (i, c) in self.band.chunks(4).enumerate() {
            u.band[i] = [c[0], c[1], c[2], c[3]];
        }
        u.clouds = srgb_to_linear_rgb_clamped(look.clouds_color)
            .extend(look.clouds_reflection.clamp(0.0, 1.0))
            .to_array();
        u.cloud_axes = self.cloud_axes;
        let mut fog = [0.0; RING_SAMPLES];
        let data_fog = match (self.cloud_depth, look.cloud_fog) {
            (Some(depth), Some(ends)) => {
                for (f, d) in fog.iter_mut().zip(depth) {
                    *f = cloud_fog_share(d, ends);
                }
                1.0
            }
            _ => 0.0,
        };
        for (i, c) in fog.chunks(4).enumerate() {
            u.cloud_fog[i] = [c[0], c[1], c[2], c[3]];
        }
        u.sun_reflect = look.sun_reflect.max(Vec3::ZERO).extend(data_fog).to_array();
        for (i, c) in self.cloud_rings.chunks(4).enumerate() {
            u.cloud_rings[i] = [c[0], c[1], c[2], c[3]];
        }
        if layers.moon > 0 && self.moon_half_angle > 0.0 {
            u.moon = [
                self.moon_half_angle.tan(),
                self.moon_tile,
                self.moon_opacity,
                layers.moon as f32,
            ];
        }
        u
    }
}

impl DataSkyState {
    /// Whether the data's cloud dome is known (its ring table is set and the look drawn).
    pub fn has_cloud_dome(&self) -> bool {
        self.grid.is_some() && self.look.is_some() && self.cloud_rings.iter().any(|r| *r > 0.0)
    }

    /// Whether the data's sky is drawn: its pictures and the look are known.
    pub fn drawn(&self) -> bool {
        self.look.is_some() && self.grid.is_some()
    }

    /// Exposure from the haze band at horizon luminance `horizon` ([`horizon_scale`]).
    /// The stored display brightness is softened for bright overcast daylight
    /// (`documentation/rendering/lighting.md`, "Exposure"). `None` without pictures or look.
    pub fn display_exposure(&self, horizon: f32, overcast_daylight: f32) -> Option<f32> {
        let look = self.look?;
        self.grid?;
        let display = luminance(srgb_to_linear_rgb_clamped(look.band_color));
        // A very pale horizon would otherwise expose even a rain deck like
        // a sunlit sky. Compress above mid-grey, retaining the relative
        // radiance of sky, sea and objects. Display fit, in linear light.
        let excess = (display - 0.18).max(0.0);
        let shoulder = 0.13;
        let target =
            display - overcast_daylight.clamp(0.0, 1.0) * excess * excess / (excess + shoulder);
        crate::exposure::display_exposure(target, horizon_scale(horizon, look.band_color) * display)
    }
}

/// Where the data sky's pictures sit in the one texture the frame binds (the sky picture,
/// the sea's reflection picture and the sun disc share a binding): layers of the
/// picture's size stacked from the top, the picture first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AtlasLayers {
    /// Layers in the atlas.
    pub count: u32,
    /// The reflection picture's layer (0 = none).
    pub reflection: u32,
    /// The sun texture's layer (0 = none); it fills the layer's first tile.
    pub sun: u32,
    /// The moon atlas's layer (0 = none); it fills the whole layer.
    pub moon: u32,
}

impl Default for AtlasLayers {
    fn default() -> Self {
        Self {
            count: 1,
            reflection: 0,
            sun: 0,
            moon: 0,
        }
    }
}

impl AtlasLayers {
    /// The layers `images` need: the reflection only when it has the picture's size.
    pub fn of(images: &SkyImages) -> Self {
        let p = &images.picture;
        let reflection = images
            .reflection
            .as_ref()
            .is_some_and(|r| r.width == p.width && r.height == p.height && r.validate().is_ok());
        let mut l = Self::default();
        if reflection {
            l.reflection = l.count;
            l.count += 1;
        }
        if images.sun.as_ref().is_some_and(|s| s.validate().is_ok()) {
            l.sun = l.count;
            l.count += 1;
        }
        if images.moon.as_ref().is_some_and(|s| s.validate().is_ok()) {
            l.moon = l.count;
            l.count += 1;
        }
        l
    }
}

/// The atlas of [`AtlasLayers`]: the picture, then the reflection picture, then the sun
/// texture resampled (bilinear) into the first tile of its layer (the shader samples the
/// sun with the tiles' clamp).
pub(crate) fn atlas(images: &SkyImages) -> TextureData {
    let layers = AtlasLayers::of(images);
    let p = &images.picture;
    let (w, h) = (p.width as usize, p.height as usize);
    let mut pixels = vec![0u8; w * h * 4 * layers.count as usize];
    pixels[..w * h * 4].copy_from_slice(&p.pixels[..w * h * 4]);
    if layers.reflection > 0
        && let Some(r) = &images.reflection
    {
        let at = layers.reflection as usize * w * h * 4;
        pixels[at..at + w * h * 4].copy_from_slice(&r.pixels[..w * h * 4]);
    }
    if layers.sun > 0
        && let Some(sun) = &images.sun
    {
        let tw = (w / images.columns.max(1) as usize).max(1);
        let th = (h / images.rows.max(1) as usize).max(1);
        resample(
            &mut pixels,
            layers.sun as usize * w * h * 4,
            w,
            (tw, th),
            sun,
        );
    }
    if layers.moon > 0
        && let Some(moon) = &images.moon
    {
        resample(
            &mut pixels,
            layers.moon as usize * w * h * 4,
            w,
            (w, h),
            moon,
        );
    }
    TextureData {
        label: "data sky atlas".into(),
        width: p.width,
        height: p.height * layers.count,
        pixels,
        color_space: p.color_space,
    }
}

/// Resamples (bilinear) `src` into the top left `tw` × `th` pixels of the layer that starts
/// at byte `at` of `pixels` (rows `w` pixels wide).
fn resample(pixels: &mut [u8], at: usize, w: usize, (tw, th): (usize, usize), src: &TextureData) {
    let (src_w, src_h) = (src.width as usize, src.height as usize);
    let texel = |x: usize, y: usize, c: usize| f32::from(src.pixels[(y * src_w + x) * 4 + c]);
    for y in 0..th {
        for x in 0..tw {
            let fx =
                ((x as f32 + 0.5) / tw as f32 * src_w as f32 - 0.5).clamp(0.0, (src_w - 1) as f32);
            let fy =
                ((y as f32 + 0.5) / th as f32 * src_h as f32 - 0.5).clamp(0.0, (src_h - 1) as f32);
            let (x0, y0) = (fx as usize, fy as usize);
            let (x1, y1) = ((x0 + 1).min(src_w - 1), (y0 + 1).min(src_h - 1));
            let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
            for c in 0..4 {
                let top = texel(x0, y0, c) + (texel(x1, y0, c) - texel(x0, y0, c)) * tx;
                let bottom = texel(x0, y1, c) + (texel(x1, y1, c) - texel(x0, y1, c)) * tx;
                pixels[at + (y * w + x) * 4 + c] = (top + (bottom - top) * ty).round() as u8;
            }
        }
    }
}

/// Tiles per side of the moon atlas: 16 phases, new moon first, the full moon at the middle
/// (tile 8), the waning crescent last (as the data's picture is drawn).
pub const MOON_ATLAS_TILES: u32 = 4;
/// The sun's elevation (degrees) at and above which the moon picture is not shown
/// (`documentation/rendering/weather.md`; A?; none from 10 degrees above the horizon).
pub const MOON_FADE_START_DEG: f32 = 10.0;
/// The sun's elevation (degrees) at and below which the moon picture is fully opaque
/// (`documentation/rendering/weather.md`; A?; "full from 10 degrees below"; half at sunset). The
/// ramp between is linear (*our choice*: only the three points are given).
pub const MOON_FADE_END_DEG: f32 = -10.0;

/// The moon atlas tile for the moon's place `cycle` in its synodic cycle (0 and 1 = new,
/// 0.5 = full): the tiles run in the cycle's order, 16 to a cycle.
pub fn moon_tile(cycle: f32) -> u32 {
    let tiles = (MOON_ATLAS_TILES * MOON_ATLAS_TILES) as f32;
    let c = if cycle.is_finite() {
        cycle.rem_euclid(1.0)
    } else {
        0.5
    };
    ((c * tiles + 0.5).floor() as u32) % (MOON_ATLAS_TILES * MOON_ATLAS_TILES)
}

/// The moon picture's opacity 0..1 with the sun at `sun_elevation_deg`: none while the sun
/// is [`MOON_FADE_START_DEG`] or more above the horizon, half at the horizon, full from
/// [`MOON_FADE_END_DEG`] below it.
pub fn moon_opacity(sun_elevation_deg: f32) -> f32 {
    ((MOON_FADE_START_DEG - sun_elevation_deg) / (MOON_FADE_START_DEG - MOON_FADE_END_DEG))
        .clamp(0.0, 1.0)
}

/// The cloud layer's fog share at a point of the cloud dome `depth` (its distance over the
/// far distance) for the clouds' fog ends `(start, end)` (the same scale): none before the
/// start, all from the end, linear between. *Our reading* of the sky scene's
/// `CloudsRelativeZMin/Max` as a range fog on the dome (`notes/formats/sky-scene.md`, "Fog
/// distances"): stock's dome lies beyond every level's end (the layer is the fog's colour,
/// as the original's overcast sky is its `FogColor`), GWX's before every start (its streaks
/// unfogged even in heavy fog), OAE's fogs only in heavy fog.
pub fn cloud_fog_share(depth: f32, (start, end): (f32, f32)) -> f32 {
    if end <= start {
        return if depth >= start { 1.0 } else { 0.0 };
    }
    ((depth - start) / (end - start)).clamp(0.0, 1.0)
}

/// Radiance per linear unit of the data's colours: the band colour drawn at the horizon's
/// luminance `horizon` (the band colour's luminance floored so a near-black night colour
/// does not blow the scale up).
pub fn horizon_scale(horizon: f32, band_srgb: Vec3) -> f32 {
    let l = luminance(srgb_to_linear_rgb_clamped(band_srgb)).max(BAND_LUMA_FLOOR);
    (horizon.max(0.0) / l).min(1.0e6)
}

/// Least luminance (linear) of the band colour in [`horizon_scale`]. *Fit*: the night
/// tables' fog colour (0, 2, 9, about 6·10⁻⁴) drawn at the night haze's brightness made the
/// night sky blue and three times the original's (observed 4, 5, 6 above the horizon and
/// 0, 2, 9 at it); the twilight colours (from about 0.03) are not touched.
const BAND_LUMA_FLOOR: f32 = 2.0e-3;

/// Linear interpolation through `(x, y)` points sorted by `x`, clamped at the ends.
fn piecewise(pts: &[(f32, f32)], x: f32) -> f32 {
    let Some(first) = pts.first() else {
        return 0.0;
    };
    let last = pts[pts.len() - 1];
    if x <= first.0 {
        return first.1;
    }
    if x >= last.0 {
        return last.1;
    }
    pts.windows(2)
        .find(|w| x >= w[0].0 && x <= w[1].0)
        .map_or(last.1, |w| {
            let t = (x - w[0].0) / (w[1].0 - w[0].0).max(1e-9);
            w[0].1 + (w[1].1 - w[0].1) * t
        })
}
