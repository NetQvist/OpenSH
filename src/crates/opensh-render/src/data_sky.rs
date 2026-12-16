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

use crate::scene::TextureData;

/// The disc's radiance over the horizon's for the data's sun colour (white): the original's
/// disc is clipped white with a glow (observed in screenshots of the original,
/// `notes/observed/presentation/environment.md`, "Time of day and sun"). *Our choice*: bright
/// enough to clip and to feed the bloom.
pub const SUN_DISC_GAIN: f32 = 12.0;

/// The halo sprite's half-size in sun quads (the data's halo texture has no size).
/// *Fit to the observation*: in the original the disc is about 80 px across and the halo
/// 400–600 px at 1920 px (`notes/observed/presentation/environment.md`); the disc fills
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
    /// x: tan of the sun quad's half-angle (0 = no sun texture), y: halo strength × the
    /// deck's sun transmittance (1 under the data's cloud layer, whose own opacity towards
    /// the sun the glare pass applies), z: radiance per linear unit of the data's colours,
    /// w: the halo's half-size (tan).
    pub sun: [f32; 4],
    /// rgb: the sun disc's radiance (linear); w: the atlas's layer count ([`atlas`]).
    pub sun_color: [f32; 4],
    /// rgb: the band's radiance (linear); w: the atlas layer of the sun texture.
    pub band_color: [f32; 4],
    /// rgb: the halo's colour as stored (sRGB `0..1`: the glare pass adds it to the sky's
    /// display colour, `glare.wgsl`); w: the atlas layer of the sea's reflection picture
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
        self.has_sun = self.layers.sun > 0;
        self.has_halo = i.halo.is_some();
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
        let tan_half = look.sun_half_angle.clamp(0.0, 0.5).tan();
        u.sun = [
            if self.has_sun { tan_half } else { 0.0 },
            if self.has_halo {
                look.halo.clamp(0.0, 1.0) * sun_through_deck.clamp(0.0, 1.0)
            } else {
                0.0
            },
            k,
            (look.sun_half_angle * HALO_SIZE).clamp(0.0, 1.2).tan(),
        ];
        let layers = self.layers;
        u.sun_color = (srgb_to_linear(look.sun_color) * k * SUN_DISC_GAIN)
            .extend(layers.count as f32)
            .to_array();
        u.band_color = (srgb_to_linear(look.band_color) * k)
            .extend(layers.sun as f32)
            .to_array();
        u.halo_color = look
            .halo_color
            .clamp(Vec3::ZERO, Vec3::ONE)
            .extend(layers.reflection as f32)
            .to_array();
        for (i, c) in self.rings.chunks(4).enumerate() {
            u.rings[i] = [c[0], c[1], c[2], c[3]];
        }
        for (i, c) in self.band.chunks(4).enumerate() {
            u.band[i] = [c[0], c[1], c[2], c[3]];
        }
        u.clouds = srgb_to_linear(look.clouds_color)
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
        u
    }
}

impl DataSkyState {
    /// Whether the data's cloud dome is known (its ring table is set and the look drawn).
    pub fn has_cloud_dome(&self) -> bool {
        self.grid.is_some() && self.look.is_some() && self.cloud_rings.iter().any(|r| *r > 0.0)
    }

    /// The exposure that shows the haze band (the tables' `FogColor`) as stored, drawn at
    /// the horizon luminance `horizon` ([`horizon_scale`]): the data's colours are display
    /// colours, so the frame is exposed to put them on the screen as they are
    /// (`documentation/rendering/lighting.md`, "Exposure"). `None` without pictures or look.
    pub fn display_exposure(&self, horizon: f32) -> Option<f32> {
        let look = self.look?;
        self.grid?;
        let display = luma(srgb_to_linear(look.band_color));
        crate::exposure::display_exposure(
            display,
            horizon_scale(horizon, look.band_color) * display,
        )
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
}

impl Default for AtlasLayers {
    fn default() -> Self {
        Self {
            count: 1,
            reflection: 0,
            sun: 0,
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
        let at = layers.sun as usize * w * h * 4;
        let (src_w, src_h) = (sun.width as usize, sun.height as usize);
        let texel = |x: usize, y: usize, c: usize| f32::from(sun.pixels[(y * src_w + x) * 4 + c]);
        for y in 0..th {
            for x in 0..tw {
                let fx = ((x as f32 + 0.5) / tw as f32 * src_w as f32 - 0.5)
                    .clamp(0.0, (src_w - 1) as f32);
                let fy = ((y as f32 + 0.5) / th as f32 * src_h as f32 - 0.5)
                    .clamp(0.0, (src_h - 1) as f32);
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
    TextureData {
        label: "data sky atlas".into(),
        width: p.width,
        height: p.height * layers.count,
        pixels,
        color_space: p.color_space,
    }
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
    let l = luma(srgb_to_linear(band_srgb)).max(BAND_LUMA_FLOOR);
    (horizon.max(0.0) / l).min(1.0e6)
}

/// Least luminance (linear) of the band colour in [`horizon_scale`]. *Fit*: the night
/// tables' fog colour (0, 2, 9, about 6·10⁻⁴) drawn at the night haze's brightness made the
/// night sky blue and three times the original's (observed 4, 5, 6 above the horizon and
/// 0, 2, 9 at it); the twilight colours (from about 0.03) are not touched.
const BAND_LUMA_FLOOR: f32 = 2.0e-3;

fn luma(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// sRGB `0..1` to linear, per channel.
pub fn srgb_to_linear(c: Vec3) -> Vec3 {
    let f = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    Vec3::new(f(c.x), f(c.y), f(c.z))
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::ColorSpace;

    fn images() -> SkyImages {
        SkyImages {
            picture: TextureData {
                label: "sky".into(),
                width: 8,
                height: 4,
                pixels: vec![255; 8 * 4 * 4],
                color_space: ColorSpace::Srgb,
            },
            columns: 4,
            rows: 2,
            rings: vec![(-6.0, 0.48), (0.0, 0.467), (90.0, 0.0)],
            azimuth_sign: -1.0,
            band: vec![(0.06, 1.0), (0.64, 0.43), (2.6, 0.0)],
            sun: None,
            halo: None,
            reflection: None,
            cloud_rings: vec![(-6.0, 0.98), (0.0, 0.9), (90.0, 0.0)],
            cloud_axes: [1.0, 0.0, 0.0, -1.0],
            cloud_depth: vec![(-6.0, 0.95), (90.0, 0.9)],
        }
    }

    fn look() -> SkyLook {
        SkyLook {
            tiles: (4, 5, 0.25),
            sun_half_angle: 0.02,
            sun_color: Vec3::ONE,
            halo_color: Vec3::splat(0.8),
            halo: 1.0,
            band_color: Vec3::new(0.65, 0.69, 0.73),
            weather_type: 0.0,
            clouds_color: Vec3::ONE,
            clouds_reflection: 0.9,
            sun_reflect: Vec3::ONE,
            cloud_fog: None,
        }
    }

    #[test]
    fn cloud_fog_follows_the_dome_through_the_data_ends() {
        let mut s = DataSkyState::default();
        s.set_images(Some(&images()));
        s.look = Some(look());
        // Without the data's ends the layer keeps the weather's fog.
        assert_eq!(s.uniforms(1.0, 1.0).sun_reflect[3], 0.0);
        // Stock's ends (0.86, 0.872) lie before the whole dome: all fog.
        s.look = Some(SkyLook {
            cloud_fog: Some((0.86, 0.872)),
            ..look()
        });
        let u = s.uniforms(1.0, 1.0);
        assert_eq!(u.sun_reflect[3], 1.0);
        assert!(u.cloud_fog.iter().flatten().all(|&f| f == 1.0));
        // Ends inside the dome's range: fogged towards the rim (farther), clear overhead.
        s.look = Some(SkyLook {
            cloud_fog: Some((0.91, 0.95)),
            ..look()
        });
        let u = s.uniforms(1.0, 1.0);
        let top = u.cloud_fog[RING_SAMPLES / 4 - 1][3];
        let rim = u.cloud_fog[0][0];
        assert!(top == 0.0 && rim > 0.5, "{top} {rim}");
        assert_eq!(cloud_fog_share(0.5, (2.0, 2.1)), 0.0);
        assert_eq!(cloud_fog_share(0.5, (0.4, 0.4)), 1.0);
    }

    #[test]
    fn band_shows_at_the_horizon_brightness() {
        let mut s = DataSkyState::default();
        s.set_images(Some(&images()));
        s.look = Some(look());
        let u = s.uniforms(2.0, 1.0);
        assert_eq!(u.tiles, [4.0, 5.0, 0.25, 1.0]);
        let band = Vec3::from_slice(&u.band_color[..3]);
        assert!((luma(band) - 2.0).abs() < 1e-3);
        // Rings: the zenith in the middle, the horizon near the rim.
        assert!(u.rings[RING_SAMPLES / 4 - 1][3] < 1e-6);
        assert!(u.rings[0][0] > 0.46);
        assert_eq!(u.band[0][0], 1.0);
        assert_eq!(u.band[1][3], 0.0);
        // No sun or halo texture: neither is drawn.
        assert_eq!((u.sun[0], u.sun[1]), (0.0, 0.0));
    }

    /// The band's stored colour comes out on the screen at every hour: the exposure puts
    /// the band's drawn radiance through the tone curve back to its display luminance
    /// (the bands of the daylight comparison's fixed hours: clear noon, 21:00 dusk,
    /// overcast 19:00 and the night).
    #[test]
    fn display_exposure_shows_the_band_as_stored() {
        let mut s = DataSkyState::default();
        assert_eq!(s.display_exposure(1.0), None);
        s.set_images(Some(&images()));
        for (band, horizon) in [
            ([208u8, 226, 239], 3.0e3),
            ([49, 62, 82], 4.0),
            ([86, 93, 105], 60.0),
            ([4, 5, 6], 1.0e-3),
        ] {
            s.look = Some(SkyLook {
                band_color: Vec3::from_array(band.map(|c| f32::from(c) / 255.0)),
                ..look()
            });
            let x = s.display_exposure(horizon).unwrap();
            let u = s.uniforms(horizon, 1.0);
            let drawn = luma(Vec3::from_slice(&u.band_color[..3]));
            let shown = crate::exposure::tone_curve(x * drawn);
            let stored = luma(srgb_to_linear(s.look.unwrap().band_color));
            assert!((shown - stored).abs() < 2e-3 * stored.max(0.05), "{band:?}");
        }
        s.set_images(None);
        assert_eq!(s.display_exposure(1.0), None);
    }

    #[test]
    fn off_without_look_or_pictures() {
        let mut s = DataSkyState::default();
        assert_eq!(s.uniforms(1.0, 1.0).tiles[3], 0.0);
        s.look = Some(look());
        assert_eq!(s.uniforms(1.0, 1.0).tiles[3], 0.0);
        s.set_images(Some(&images()));
        assert_eq!(s.uniforms(1.0, 1.0).tiles[3], 1.0);
        s.set_images(None);
        assert_eq!(s.uniforms(1.0, 1.0).tiles[3], 0.0);
    }

    #[test]
    fn atlas_stacks_picture_reflection_and_sun() {
        let mut i = images();
        let blank = |w, h, v: u8| TextureData {
            label: String::new(),
            width: w,
            height: h,
            pixels: vec![v; (w * h * 4) as usize],
            color_space: ColorSpace::Srgb,
        };
        assert_eq!(AtlasLayers::of(&i), AtlasLayers::default());
        assert_eq!(atlas(&i).height, 4);
        // A reflection of another size is not used.
        i.reflection = Some(blank(4, 4, 9));
        assert_eq!(AtlasLayers::of(&i).reflection, 0);
        i.reflection = Some(blank(8, 4, 9));
        i.sun = Some(blank(2, 2, 200));
        let l = AtlasLayers::of(&i);
        assert_eq!((l.count, l.reflection, l.sun), (3, 1, 2));
        let a = atlas(&i);
        assert_eq!((a.width, a.height), (8, 12));
        assert_eq!(a.pixels[0], 255);
        assert_eq!(a.pixels[8 * 4 * 4], 9);
        // The sun fills the first tile (2 × 2 of the 4 × 2 grid) of the last layer.
        let sun = 8 * 8 * 4;
        assert_eq!(a.pixels[sun], 200);
        assert_eq!(a.pixels[sun + 4], 200);
        assert_eq!(a.pixels[sun + 2 * 4], 0);
        let mut s = DataSkyState::default();
        s.set_images(Some(&i));
        s.look = Some(look());
        let u = s.uniforms(1.0, 1.0);
        assert_eq!(
            (u.sun_color[3], u.band_color[3], u.halo_color[3]),
            (3.0, 2.0, 1.0)
        );
    }

    #[test]
    fn night_band_colour_does_not_blow_up_the_scale() {
        let k = horizon_scale(1e-3, Vec3::new(0.0, 2.0 / 255.0, 9.0 / 255.0));
        assert!(k <= 1e-3 / BAND_LUMA_FLOOR + 1e-6);
    }
}
