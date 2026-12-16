use super::*;

/// Share of the data's clear-weather cloud layer at cloud cover `cover` (0 … 1): all of it
/// in clear weather, none from half cover (the broken deck's weather type, mission
/// `Clouds` 1, cover 0.5). *Our reading*: the data has one cloud texture per weather type
/// (`CloudTextures`), the colour tables' weather types 0, 1, 2 follow the cover.
pub fn thin_cloud_share(cover: f32) -> f32 {
    (1.0 - 2.0 * cover.clamp(0.0, 1.0)).clamp(0.0, 1.0)
}

/// Largest edge of the cloud layers' texture array ([`cloud_layers`]): the largest of the
/// data's cloud textures (GWX's overcast is 2048²).
const CLOUD_LAYER_MAX_EDGE: u32 = 2048;

/// The data's cloud textures for the shaders (`weather.wgsl` `cloud_layer_tex`): one
/// square layer per weather type, as stored (sRGB colour, alpha the opacity), resampled to
/// the largest one's size; a missing texture is a clear layer. Returns the edge and the
/// layers' pixels.
pub fn cloud_layers(layers: &[Option<&TextureData>; 3]) -> (u32, Vec<Vec<u8>>) {
    let usable = |t: &&TextureData| {
        t.width > 0 && t.height > 0 && t.pixels.len() >= (t.width * t.height * 4) as usize
    };
    let edge = layers
        .iter()
        .flatten()
        .filter(|t| usable(t))
        .map(|t| t.width.max(t.height))
        .max()
        .unwrap_or(1)
        .next_power_of_two()
        .min(CLOUD_LAYER_MAX_EDGE);
    let pixels = layers
        .iter()
        .map(|l| match l.filter(usable) {
            Some(t) => crate::terrain::resample(t, edge, edge),
            None => vec![0; (edge * edge * 4) as usize],
        })
        .collect();
    (edge, pixels)
}

/// The mean opacity (alpha) of a cloud texture; `None` when it has none anywhere (stock's
/// clear-weather `Senin.tga` is fully clear: no layer is drawn).
pub fn thin_cloud_mean(map: &TextureData) -> Option<f32> {
    let n = map.pixels.len() / 4;
    let sum: u64 = map.pixels.chunks_exact(4).map(|p| u64::from(p[3])).sum();
    (sum > 0 && n > 0).then(|| sum as f32 / (n as f32 * 255.0))
}

/// The deck's light `light` (linear) in the hue of the data's cloud colour `clouds_srgb`
/// (the tables' `CloudsColor` by sun height and weather type), its luminance kept: white
/// by day leaves it as it is, the tables' pink at sunset (stock 175, 124, 122 at 2°) and
/// blue-grey at night tint it. Each channel at most [`CLOUD_HUE_MAX`] times the luminance.
/// *Data* hue; the original's sunset cloud streaks are 190, 150, 150 (observed,
/// `notes/observed/presentation/environment.md`).
pub fn cloud_hue(light: Vec3, clouds_srgb: Vec3) -> Vec3 {
    let Some(hue) = unit_hue(clouds_srgb) else {
        return light;
    };
    let tinted = light * Vec3::ONE.lerp(hue, CLOUD_HUE);
    let l = luminance(tinted);
    if l <= 1e-12 {
        return light;
    }
    let out = tinted * (luminance(light) / l);
    out.min(Vec3::splat(CLOUD_HUE_MAX * luminance(light)))
}

/// Share of the cloud colour's hue the deck takes ([`cloud_hue`]). *Data*: all of it.
const CLOUD_HUE: f32 = 1.0;

/// Largest channel of [`cloud_hue`] per unit luminance.
const CLOUD_HUE_MAX: f32 = 2.0;

/// Size of the procedural cloud map (texels per edge).
const PROCEDURAL_SIZE: u32 = 256;

/// The cloud map the shaders read (`weather.wgsl`): RGBA8, linear, tiling.
/// R: broken-cloud density, equalised so that thresholding at 1 − cover covers that share
/// of the sky; G: overcast brightness detail (0 … 1); B: low-frequency variation (sampled
/// at a quarter of the scale, equalised); A: R² (its mips give the density's variance
/// inside a texel, for soft-edged blurred reflections of the deck).
///
/// `broken` is the data's partial-cloud texture (density in its alpha, Likely) and
/// `overcast` the overcast one (detail in its brightness); either may be `None` for the
/// procedural stand-in. Sizes may differ; the result has the larger one.
pub fn cloud_map(broken: Option<&TextureData>, overcast: Option<&TextureData>) -> TextureData {
    let size = [broken, overcast]
        .iter()
        .flatten()
        .map(|t| t.width.max(t.height))
        .max()
        .unwrap_or(PROCEDURAL_SIZE)
        .clamp(16, 2048)
        .next_power_of_two();
    let n = (size * size) as usize;
    let sample = |t: &TextureData, x: u32, y: u32, channel: usize| -> u8 {
        let tx = (x as u64 * t.width as u64 / size as u64) as usize;
        let ty = (y as u64 * t.height as u64 / size as u64) as usize;
        t.pixels
            .get((ty * t.width as usize + tx) * 4 + channel)
            .copied()
            .unwrap_or(0)
    };
    let usable = |t: &&TextureData| {
        t.width > 0 && t.height > 0 && t.pixels.len() >= (t.width * t.height * 4) as usize
    };
    let red = || {
        let mut r: Vec<f32> = match broken.filter(usable) {
            Some(t) => (0..n)
                .map(|i| f32::from(sample(t, i as u32 % size, i as u32 / size, 3)))
                .collect(),
            None => fbm(size, 0x51ed, 3, 0.55),
        };
        equalize(&mut r);
        r
    };
    let green = || {
        let mut g: Vec<f32> = match overcast.filter(usable) {
            Some(t) => (0..n)
                .map(|i| {
                    let (x, y) = (i as u32 % size, i as u32 / size);
                    let rgb = [0, 1, 2].map(|c| f32::from(sample(t, x, y, c)));
                    luminance_rgb(rgb)
                })
                .collect(),
            None => fbm(size, 0x0c3a, 2, 0.6),
        };
        normalize_percentiles(&mut g);
        g
    };
    let blue = || {
        let mut b = fbm(size, 0x7b17, 1, 0.5);
        equalize(&mut b);
        b
    };
    // The channels are independent: three threads (the data's 2048² maps take a while).
    let (r, g, b) = std::thread::scope(|s| {
        let g = s.spawn(green);
        let b = s.spawn(blue);
        let r = red();
        let join = |h: std::thread::ScopedJoinHandle<'_, Vec<f32>>| {
            h.join().unwrap_or_else(|p| std::panic::resume_unwind(p))
        };
        (r, join(g), join(b))
    });
    let mut pixels = Vec::with_capacity(n * 4);
    for i in 0..n {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        // A: R², so the mips hold the mean square and the shader the density's spread
        // inside a texel (`wx_cloud_level_filtered`).
        pixels.extend_from_slice(&[q(r[i]), q(g[i]), q(b[i]), q(r[i] * r[i])]);
    }
    TextureData {
        label: "cloud map".into(),
        width: size,
        height: size,
        pixels,
        color_space: ColorSpace::Linear,
    }
}
