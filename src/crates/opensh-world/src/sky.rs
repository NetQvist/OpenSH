//! The sky from the data (`notes/formats/env.md`, "Sky dome" and "Sky scene"): the sky
//! picture by sun height, the sun's size and texture, the haze band over the horizon and
//! the cloud layers.
//!
//! - [`SkyScene`]: the sky scene (`data/scene.dat`): `EnvSim.Sky[]` (sun height → the sun's
//!   relative size and the sky picture's tile), `EnvSim.SkyObjRadius`, `EnvSim.Horizon` (the
//!   sun halo's fade), `EnvData.Camera` (the far distance), the `Sun` node's quad and
//!   texture, the `fog` node's haze band (its mesh and texture) and the `Clouds` controller.
//! - [`SkyDome`]: a region's sky dome (`data/Env/SkyColors_{Atl,Med,Arct}.dat`): the
//!   picture atlas (square fisheye tiles, zenith in the middle) and the dome mesh's mapping
//!   from elevation to the radius in a tile.
//!
//! Every value comes from the files; where the data leaves a reading open (which tile
//! grid, which way the picture turns) the choice is documented on the item.

use opensh_formats::controllers::Value;
use opensh_formats::scene::{Mesh, Scene};
use opensh_formats::tga;
use opensh_vfs::Vfs;

use crate::WorldError;
use crate::environment::{SKY_SCENE_PATH, find_tree};
use crate::regions::SeaRegion;

/// Virtual path of a region's sky dome (`Env.cfg` `[SkyColors]`; land and unknown ids use
/// the default sea type 0).
pub fn sky_dome_path(region: SeaRegion) -> &'static str {
    match region {
        SeaRegion::Mediterranean => "data/Env/SkyColors_Med.dat",
        SeaRegion::Arctic => "data/Env/SkyColors_Arct.dat",
        _ => "data/Env/SkyColors_Atl.dat",
    }
}

/// A decoded picture: `width × height × 4` bytes, R G B A, top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Pixels.
    pub rgba: Vec<u8>,
}

impl From<tga::Image> for RgbaImage {
    fn from(i: tga::Image) -> Self {
        Self {
            width: i.width,
            height: i.height,
            rgba: i.rgba,
        }
    }
}

/// One `EnvSim.Sky[]` entry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyKey {
    /// `SunAltitudeAngle` (degrees).
    pub sun_altitude_deg: f32,
    /// `SunRelativeSize`: the sun quad's scale.
    pub sun_relative_size: f32,
    /// `SkyTextureIndex`: the sky picture's tile; `None` for −1 (no picture at this key:
    /// the neighbouring keys' pictures blend across it).
    pub texture: Option<u32>,
}

/// The `Clouds` controller of the sky scene.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CloudLayers {
    /// `Wind.CurrentWeather`: the cloud texture in use at the start (index into
    /// [`Self::textures`]).
    pub current: i32,
    /// `Wind.ChangeToWeather`: the cloud texture the sky changes to.
    pub change_to: i32,
    /// `Wind.CloudsTransitionTextureName`: the mask the change wipes through (a file in
    /// `data/Misc`).
    pub transition_texture: String,
    /// `Wind.CloudsTilingFactor`: repeats of the cloud texture across the cloud dome's
    /// mapping.
    pub tiling: f32,
    /// `Wind.SunLightScale` (meaning Unknown).
    pub sun_light_scale: f32,
    /// `CloudTextures`: one texture per weather type (files in `data/Misc`).
    pub textures: Vec<String>,
    /// `SceneParameters[]` per weather type: `CloudsReflection`, `GlobalFresnel`,
    /// `GlobalReflectionIntensity`.
    pub scene_parameters: Vec<[f32; 3]>,
    /// The cloud dome mesh's texture scale: UV units per model unit of the planar mapping
    /// (`Clouds` node; 0 without the mesh).
    pub uv_per_unit: f32,
    /// The cloud dome mesh's mapping by direction ([`CloudDome`]); `None` without the mesh.
    pub dome: Option<CloudDome>,
}

/// How the cloud dome mesh (`Clouds` node) maps its texture, by view direction: the UV's
/// distance from the middle by elevation (one value per ring of the mesh, growing steeply
/// towards the rim: the texture is drawn out into flat streaks near the horizon) and the
/// UV's axes over the horizontal direction (a mirror with a small turn).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CloudDome {
    /// (elevation in degrees, the UV's distance from the middle), ascending elevation; one
    /// texture repeat is a distance of 1 before `CloudsTilingFactor`.
    pub rings: Vec<(f32, f32)>,
    /// The UV's direction for a unit horizontal direction (x, z): `u = a·x + b·z`,
    /// `v = c·x + d·z` as `[a, b, c, d]`.
    pub axes: [f32; 4],
    /// (elevation in degrees, the mesh's mean distance from its origin there, model
    /// units), ascending elevation: the same rings as [`Self::rings`].
    pub distances: Vec<(f32, f32)>,
}

impl CloudLayers {
    /// The length (model units) one repeat of the cloud texture covers:
    /// 1 / ([`Self::uv_per_unit`] × [`Self::tiling`]); `None` without the mesh or tiling.
    pub fn repeat_units(&self) -> Option<f32> {
        let s = self.uv_per_unit * self.tiling;
        (s > 0.0 && s.is_finite()).then(|| 1.0 / s)
    }

    /// The cloud texture of a weather type (clamped to the list), if any.
    pub fn texture(&self, weather: usize) -> Option<&str> {
        let n = self.textures.len();
        (n > 0).then(|| self.textures[weather.min(n - 1)].as_str())
    }
}

/// The data's sky scene (`data/scene.dat`).
#[derive(Debug, Clone, PartialEq)]
pub struct SkyScene {
    /// `EnvSim.Sky[]`, ascending sun altitude.
    pub keys: Vec<SkyKey>,
    /// `EnvSim.SkyObjRadius.SunRadius` (model units): where the sun quad stands.
    pub sun_radius: f32,
    /// `EnvSim.SkyObjRadius.MoonRadius` (model units).
    pub moon_radius: f32,
    /// `EnvSim.Horizon.SunHaloStartFade` and `SunHaloEndFade` (sun altitude, degrees): the
    /// halo fades out between them.
    pub halo_fade_deg: (f32, f32),
    /// `EnvSim.Horizon.SunHaloReflectionStartFade` and `SunHaloReflectionFade` (degrees).
    pub halo_reflection_fade_deg: (f32, f32),
    /// `EnvData.Camera` (three floats; the second Likely the far distance in model units:
    /// the sky objects stand just inside it).
    pub camera: [f32; 3],
    /// Half the edge of the `Sun` node's quad (model units).
    pub sun_quad_half: f32,
    /// The `Sun` material's texture (its alpha is the disc).
    pub sun_texture: Option<RgbaImage>,
    /// Half the edge of the `Moon` node's quad (model units).
    pub moon_quad_half: f32,
    /// The `Moon` material's texture: a 4 × 4 atlas of the moon's phases (its alpha is the
    /// disc).
    pub moon_texture: Option<RgbaImage>,
    /// The `fog` node's haze band over the horizon: (elevation in degrees, opacity of its
    /// texture there), ascending elevation.
    pub horizon_band: Vec<(f32, f32)>,
    /// The `Clouds` controller and the cloud dome's mapping.
    pub clouds: CloudLayers,
    /// `EnvSim.FogDistances[]` `CloudsRelativeZMin` / `…ZMax`, in file order (one entry per
    /// fog level 0 … 3, Likely): the clouds' fog start and end relative to the far distance
    /// ([`Self::camera`]`[1]`; our reading, `notes/formats/sky-scene.md`, "Fog distances").
    pub cloud_fog: Vec<(f32, f32)>,
}

impl SkyScene {
    /// Loads the sky scene.
    pub fn load(vfs: &Vfs) -> Result<Self, WorldError> {
        let bytes = vfs.read(SKY_SCENE_PATH)?;
        let scene = Scene::parse(&bytes).map_err(|e| WorldError::format(SKY_SCENE_PATH, e))?;
        let sim = find_tree(vfs, SKY_SCENE_PATH, "EnvSim")?;
        let data = find_tree(vfs, SKY_SCENE_PATH, "EnvData").ok();
        let clouds = find_tree(vfs, SKY_SCENE_PATH, "Clouds").ok();
        let f = |p: &str| sim.get(p).and_then(Value::as_f32);
        let mut keys: Vec<SkyKey> = sim
            .get("Sky")
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(|k| {
                let index = k.path("SkyTextureIndex").and_then(Value::as_i32)?;
                Some(SkyKey {
                    sun_altitude_deg: k.path("SunAltitudeAngle").and_then(Value::as_f32)?,
                    sun_relative_size: k.path("SunRelativeSize").and_then(Value::as_f32)?,
                    texture: u32::try_from(index).ok(),
                })
            })
            .collect();
        // OAE lists −6° before −4°: the keys are a curve over the altitude.
        keys.sort_by(|a, b| a.sun_altitude_deg.total_cmp(&b.sun_altitude_deg));
        if keys.is_empty() {
            return Err(WorldError::Inconsistent(format!(
                "{SKY_SCENE_PATH}: `EnvSim.Sky` has no keys"
            )));
        }
        let camera = data
            .as_ref()
            .and_then(|d| d.get("Camera"))
            .and_then(Value::as_vec3)
            .unwrap_or([0.0; 3]);
        let mesh_of = |name: &str| -> Option<(&Mesh, Option<RgbaImage>)> {
            let node = scene.nodes.iter().find(|n| {
                scene
                    .names
                    .get(&n.id)
                    .is_some_and(|s| s.eq_ignore_ascii_case(name))
                    && !n.mesh.is_none()
            })?;
            let mesh = scene.meshes.iter().find(|m| m.id == node.mesh)?;
            let texture = node.materials.first().and_then(|id| {
                let m = scene.materials.iter().find(|m| m.id == *id)?;
                let bytes = m.texture.as_ref()?.embedded.as_ref()?;
                tga::decode(bytes).ok().map(RgbaImage::from)
            });
            Some((mesh, texture))
        };
        let (sun_quad_half, sun_texture) = mesh_of("Sun").map_or((0.0, None), |(m, t)| {
            let half = m
                .positions
                .iter()
                .map(|p| p[0].abs().max(p[1].abs()))
                .fold(0.0, f32::max);
            (half, t)
        });
        let (moon_quad_half, moon_texture) = mesh_of("Moon").map_or((0.0, None), |(m, t)| {
            let half = m
                .positions
                .iter()
                .map(|p| p[0].abs().max(p[1].abs()))
                .fold(0.0, f32::max);
            (half, t)
        });
        let horizon_band = mesh_of("fog")
            .and_then(|(m, t)| horizon_band(m, t.as_ref()?))
            .unwrap_or_default();
        let cloud_fog = sim
            .get("FogDistances")
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(|d| {
                let g = |p: &str| d.path(p).and_then(Value::as_f32);
                Some((g("CloudsRelativeZMin")?, g("CloudsRelativeZMax")?))
            })
            .collect();
        let mut layers = clouds.map(|c| cloud_layers(&c)).unwrap_or_default();
        layers.uv_per_unit = mesh_of("Clouds").map_or(0.0, |(m, _)| planar_uv_scale(m));
        layers.dome = mesh_of("Clouds").and_then(|(m, _)| cloud_dome(m));
        Ok(SkyScene {
            keys,
            sun_radius: f("SkyObjRadius.SunRadius").unwrap_or(0.0),
            moon_radius: f("SkyObjRadius.MoonRadius").unwrap_or(0.0),
            halo_fade_deg: (
                sim.get("Horizon.SunHaloStartFade")
                    .and_then(Value::as_number)
                    .map_or(0.0, |x| x as f32),
                f("Horizon.SunHaloEndFade").unwrap_or(0.0),
            ),
            halo_reflection_fade_deg: (
                f("Horizon.SunHaloReflectionStartFade").unwrap_or(0.0),
                f("Horizon.SunHaloReflectionFade").unwrap_or(0.0),
            ),
            camera,
            sun_quad_half,
            sun_texture,
            moon_quad_half,
            moon_texture,
            horizon_band,
            clouds: layers,
            cloud_fog,
        })
    }

    /// The sun's relative size at a sun altitude (degrees): linear between the keys,
    /// the end keys' values beyond them.
    pub fn sun_relative_size(&self, sun_altitude_deg: f32) -> f32 {
        let pts: Vec<(f32, f32)> = self
            .keys
            .iter()
            .map(|k| (k.sun_altitude_deg, k.sun_relative_size))
            .collect();
        piecewise(&pts, sun_altitude_deg)
    }

    /// The sun quad's angular half-size (radians) at a sun altitude: the quad's half edge ×
    /// the relative size, seen from the centre at [`Self::sun_radius`]; `None` without a
    /// quad or radius.
    pub fn sun_half_angle(&self, sun_altitude_deg: f32) -> Option<f32> {
        (self.sun_quad_half > 0.0 && self.sun_radius > 0.0).then(|| {
            (self.sun_quad_half * self.sun_relative_size(sun_altitude_deg) / self.sun_radius).atan()
        })
    }

    /// The moon quad's angular half-size (radians), seen from the centre at
    /// [`Self::moon_radius`]; `None` without a quad or radius.
    pub fn moon_half_angle(&self) -> Option<f32> {
        (self.moon_quad_half > 0.0 && self.moon_radius > 0.0)
            .then(|| (self.moon_quad_half / self.moon_radius).atan())
    }

    /// The two sky picture tiles around a sun altitude and the blend between them
    /// (0 = the first): the keys with a picture, linear in the altitude, the end keys'
    /// tile beyond them. Keys without a picture (−1) are passed over. `None` if no key
    /// has a picture.
    pub fn sky_tiles(&self, sun_altitude_deg: f32) -> Option<(u32, u32, f32)> {
        let pics: Vec<(f32, u32)> = self
            .keys
            .iter()
            .filter_map(|k| Some((k.sun_altitude_deg, k.texture?)))
            .collect();
        let first = *pics.first()?;
        let last = *pics.last()?;
        if sun_altitude_deg <= first.0 {
            return Some((first.1, first.1, 0.0));
        }
        if sun_altitude_deg >= last.0 {
            return Some((last.1, last.1, 0.0));
        }
        pics.windows(2).find_map(|w| {
            let (a, b) = (w[0], w[1]);
            (sun_altitude_deg >= a.0 && sun_altitude_deg <= b.0).then(|| {
                let span = (b.0 - a.0).max(1e-6);
                (a.1, b.1, (sun_altitude_deg - a.0) / span)
            })
        })
    }

    /// The halo's strength 0..1 at a sun altitude (degrees): 1 at or above
    /// `SunHaloStartFade`, 0 at or below `SunHaloEndFade`, linear between.
    pub fn halo_strength(&self, sun_altitude_deg: f32) -> f32 {
        fade(self.halo_fade_deg, sun_altitude_deg)
    }

    /// The haze band's opacity at an elevation (degrees) over the horizon: the band's
    /// curve, its lowest value below it and 0 above it.
    pub fn band_alpha(&self, elevation_deg: f32) -> f32 {
        if self.horizon_band.is_empty() {
            return 0.0;
        }
        let top = self.horizon_band.last().map_or(0.0, |p| p.0);
        if elevation_deg > top {
            return 0.0;
        }
        piecewise(&self.horizon_band, elevation_deg)
    }

    /// The highest elevation (degrees) the haze band reaches (0 without one).
    pub fn band_top_deg(&self) -> f32 {
        self.horizon_band.last().map_or(0.0, |p| p.0)
    }
}

/// 1 at or above `start`, 0 at or below `end`, linear between (a fade over the sun's
/// altitude; equal ends: a step).
fn fade((start, end): (f32, f32), x: f32) -> f32 {
    if start <= end {
        return if x >= start { 1.0 } else { 0.0 };
    }
    ((x - end) / (start - end)).clamp(0.0, 1.0)
}

/// Linear interpolation through `(x, y)` points sorted by `x`, clamped at the ends.
pub(crate) fn piecewise(pts: &[(f32, f32)], x: f32) -> f32 {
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
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if x >= a.0 && x <= b.0 {
            let t = (x - a.0) / (b.0 - a.0).max(1e-9);
            return a.1 + (b.1 - a.1) * t;
        }
    }
    last.1
}

fn cloud_layers(t: &opensh_formats::controllers::PropertyTree) -> CloudLayers {
    let textures = t
        .get("CloudTextures")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    let scene_parameters = t
        .get("SceneParameters")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .map(|p| {
            let g = |n: &str| p.path(n).and_then(Value::as_f32).unwrap_or(0.0);
            [
                g("CloudsReflection"),
                g("GlobalFresnel"),
                g("GlobalReflectionIntensity"),
            ]
        })
        .collect();
    CloudLayers {
        current: t
            .get("Wind.CurrentWeather")
            .and_then(Value::as_i32)
            .unwrap_or(0),
        change_to: t
            .get("Wind.ChangeToWeather")
            .and_then(Value::as_i32)
            .unwrap_or(0),
        transition_texture: t
            .get("Wind.CloudsTransitionTextureName")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        tiling: t
            .get("Wind.CloudsTilingFactor")
            .and_then(Value::as_f32)
            .unwrap_or(1.0),
        sun_light_scale: t
            .get("Wind.SunLightScale")
            .and_then(Value::as_f32)
            .unwrap_or(0.0),
        textures,
        scene_parameters,
        uv_per_unit: 0.0,
        dome: None,
    }
}

/// The cloud dome's mapping by direction ([`CloudDome`]) from its mesh: per ring of
/// vertices (their elevation to 0.1°) the mean UV distance from the middle, and the least
/// squares fit of the UV's direction over the horizontal direction. `None` for a mesh
/// with too few vertices off the axis.
fn cloud_dome(m: &Mesh) -> Option<CloudDome> {
    // (elevation key, UV distance sum, distance sum, count).
    let mut rings: Vec<(i32, f32, f32, u32)> = Vec::new();
    // Sums for the fit t = M s (s the unit horizontal direction, t the UV's unit direction).
    let (mut ts, mut ss) = ([0.0f64; 4], [0.0f64; 4]);
    for f in &m.faces {
        for k in 0..3 {
            let (Some(p), Some(uv)) = (
                m.positions.get(usize::from(f.positions[k])),
                m.uvs.get(usize::from(f.uvs[k])),
            ) else {
                continue;
            };
            let h = p[0].hypot(p[2]);
            let r = uv[0].hypot(uv[1]);
            let d = h.hypot(p[1]);
            let key = (p[1].atan2(h).to_degrees() * 10.0).round() as i32;
            match rings.iter_mut().find(|e| e.0 == key) {
                Some(e) => {
                    e.1 += r;
                    e.2 += d;
                    e.3 += 1;
                }
                None => rings.push((key, r, d, 1)),
            }
            if h > 1e-3 && r > 1e-4 {
                let s = [f64::from(p[0] / h), f64::from(p[2] / h)];
                let t = [f64::from(uv[0] / r), f64::from(uv[1] / r)];
                ts[0] += t[0] * s[0];
                ts[1] += t[0] * s[1];
                ts[2] += t[1] * s[0];
                ts[3] += t[1] * s[1];
                ss[0] += s[0] * s[0];
                ss[1] += s[0] * s[1];
                ss[3] += s[1] * s[1];
            }
        }
    }
    ss[2] = ss[1];
    let det = ss[0] * ss[3] - ss[1] * ss[2];
    if rings.len() < 2 || det.abs() < 1e-9 {
        return None;
    }
    // M = (Σ t sᵀ) (Σ s sᵀ)⁻¹.
    let inv = [ss[3] / det, -ss[1] / det, -ss[2] / det, ss[0] / det];
    let axes = [
        (ts[0] * inv[0] + ts[1] * inv[2]) as f32,
        (ts[0] * inv[1] + ts[1] * inv[3]) as f32,
        (ts[2] * inv[0] + ts[3] * inv[2]) as f32,
        (ts[2] * inv[1] + ts[3] * inv[3]) as f32,
    ];
    rings.sort_by_key(|e| e.0);
    Some(CloudDome {
        rings: rings
            .iter()
            .map(|&(k, sum, _, n)| (k as f32 / 10.0, sum / n as f32))
            .collect(),
        axes,
        distances: rings
            .iter()
            .map(|&(k, _, sum, n)| (k as f32 / 10.0, sum / n as f32))
            .collect(),
    })
}

/// UV units per model unit of a planar (top-down) mapping: the least-squares slope of the
/// UVs over the horizontal position, averaged over both axes.
fn planar_uv_scale(m: &Mesh) -> f32 {
    let mut pairs = Vec::new();
    for f in &m.faces {
        for k in 0..3 {
            let p = m.positions.get(usize::from(f.positions[k]));
            let uv = m.uvs.get(usize::from(f.uvs[k]));
            if let (Some(p), Some(uv)) = (p, uv) {
                pairs.push((*p, *uv));
            }
        }
    }
    if pairs.len() < 3 {
        return 0.0;
    }
    // Slope of the UV radius over the horizontal radius from the middle (rotation-free).
    let n = pairs.len() as f32;
    let mean = pairs.iter().fold([0.0f32; 4], |a, (p, uv)| {
        [a[0] + p[0], a[1] + p[2], a[2] + uv[0], a[3] + uv[1]]
    });
    let mean = mean.map(|v| v / n);
    let (mut num, mut den) = (0.0f32, 0.0f32);
    for (p, uv) in &pairs {
        let r = ((p[0] - mean[0]).powi(2) + (p[2] - mean[1]).powi(2)).sqrt();
        let s = ((uv[0] - mean[2]).powi(2) + (uv[1] - mean[3]).powi(2)).sqrt();
        num += r * s;
        den += r * r;
    }
    if den > 0.0 { num / den } else { 0.0 }
}

/// The haze band of the `fog` mesh: for each vertex above the horizon on the outer ring,
/// its elevation and the opacity of the band's texture at its `v` (the row's mean alpha),
/// merged per distinct `v` and sorted by elevation.
fn horizon_band(m: &Mesh, texture: &RgbaImage) -> Option<Vec<(f32, f32)>> {
    let radius = |p: &[f32; 3]| (p[0] * p[0] + p[2] * p[2]).sqrt();
    let outer = m.positions.iter().map(radius).fold(0.0, f32::max);
    if outer <= 0.0 || texture.width == 0 || texture.height == 0 {
        return None;
    }
    let row_alpha = |v: f32| {
        let h = texture.height as usize;
        let w = texture.width as usize;
        let y = ((v.clamp(0.0, 1.0) * (h - 1) as f32).round() as usize).min(h - 1);
        let sum: u32 = (0..w)
            .map(|x| u32::from(texture.rgba[(y * w + x) * 4 + 3]))
            .sum();
        sum as f32 / (w as f32 * 255.0)
    };
    // Per distinct v: the mean elevation of its outer-ring vertices.
    let mut by_v: Vec<(f32, f32, u32)> = Vec::new();
    for f in &m.faces {
        for k in 0..3 {
            let (Some(p), Some(uv)) = (
                m.positions.get(usize::from(f.positions[k])),
                m.uvs.get(usize::from(f.uvs[k])),
            ) else {
                continue;
            };
            let r = radius(p);
            if r < 0.9 * outer {
                continue;
            }
            let el = p[1].atan2(r).to_degrees();
            match by_v.iter_mut().find(|e| (e.0 - uv[1]).abs() < 1e-3) {
                Some(e) => {
                    e.1 += el;
                    e.2 += 1;
                }
                None => by_v.push((uv[1], el, 1)),
            }
        }
    }
    let mut band: Vec<(f32, f32)> = by_v
        .iter()
        .map(|(v, el, n)| ((el / *n as f32).max(0.0), row_alpha(*v)))
        .collect();
    band.sort_by(|a, b| a.0.total_cmp(&b.0));
    (band.len() >= 2).then_some(band)
}

/// A region's sky dome: the picture atlas and the dome's fisheye mapping.
#[derive(Debug, Clone, PartialEq)]
pub struct SkyDome {
    /// The dome material's colour texture: a grid of square fisheye tiles, zenith in each
    /// tile's middle and the horizon near its rim (alpha: the picture's opacity over what
    /// lies behind it, e.g. the stars).
    pub picture: RgbaImage,
    /// Tile columns and rows of [`Self::picture`]: the smallest grid of square tiles that
    /// holds `max_tile + 1` tiles (our inference: stock and GWX use 6 of 8, OAE 8).
    pub columns: u32,
    /// Tile rows.
    pub rows: u32,
    /// The dome's mapping: (elevation in degrees, distance from the tile's middle in tile
    /// units 0..0.5), ascending elevation.
    pub rings: Vec<(f32, f32)>,
    /// +1 if the picture's angle (from `+u`, `v` down) grows with the dome's azimuth
    /// `atan2(z, x)`, −1 if it falls (stock: −1).
    pub azimuth_sign: f32,
    /// The dome material's `specular` map (`reflex_*`): the same tile grid and mapping as
    /// [`Self::picture`], darker and bluer: the sky as the sea reflects it (Likely,
    /// `notes/formats/env.md`); `None` when the material has none or it does not decode.
    pub reflection: Option<RgbaImage>,
}

impl SkyDome {
    /// Loads a region's sky dome; `max_tile` is the highest tile any `EnvSim.Sky[]` key
    /// names ([`SkyScene::keys`]).
    pub fn load(vfs: &Vfs, region: SeaRegion, max_tile: u32) -> Result<Self, WorldError> {
        let path = sky_dome_path(region);
        let bytes = vfs.read(path)?;
        let scene = Scene::parse(&bytes).map_err(|e| WorldError::format(path, e))?;
        let node = scene
            .nodes
            .iter()
            .find(|n| !n.mesh.is_none())
            .ok_or_else(|| WorldError::Inconsistent(format!("{path}: no dome mesh")))?;
        let mesh = scene
            .meshes
            .iter()
            .find(|m| m.id == node.mesh)
            .ok_or_else(|| WorldError::Inconsistent(format!("{path}: dome mesh missing")))?;
        let material = node
            .materials
            .first()
            .and_then(|id| scene.materials.iter().find(|m| m.id == *id));
        let picture = material
            .and_then(|m| m.texture.as_ref()?.embedded.as_ref())
            .ok_or_else(|| WorldError::Inconsistent(format!("{path}: no sky picture")))?;
        // The sea's reflection of the sky: the material's `specular` map, kept only when it
        // has the picture's size (the same tiles).
        let reflection = material
            .and_then(|m| {
                scene
                    .texture_maps_of(m.id)
                    .find(|t| t.kind.eq_ignore_ascii_case("specular"))
            })
            .and_then(|t| t.texture.embedded.as_ref())
            .and_then(|b| {
                tga::decode(b)
                    .inspect_err(|e| tracing::warn!("{path}: sky reflection map: {e}"))
                    .ok()
            })
            .map(RgbaImage::from);
        let picture: RgbaImage = tga::decode(picture)
            .map_err(|e| WorldError::format(path, e))?
            .into();
        let (columns, rows) = tile_grid(picture.width, picture.height, max_tile + 1);
        let reflection =
            reflection.filter(|r| r.width == picture.width && r.height == picture.height);
        let (rings, azimuth_sign) = dome_mapping(mesh);
        if rings.len() < 2 {
            return Err(WorldError::Inconsistent(format!(
                "{path}: the dome has no rings"
            )));
        }
        Ok(SkyDome {
            picture,
            columns,
            rows,
            rings,
            azimuth_sign,
            reflection,
        })
    }

    /// The distance from a tile's middle (tile units) at an elevation (degrees).
    pub fn ring_radius(&self, elevation_deg: f32) -> f32 {
        piecewise(&self.rings, elevation_deg)
    }

    /// The picture's sRGB colour and alpha (0..1) of tile `tile` at a direction given by
    /// its elevation (degrees) and its azimuth from the sun (radians; 0 = towards the
    /// sun): nearest texel (for tests and CPU look-ups).
    pub fn sample(&self, tile: u32, elevation_deg: f32, azimuth_from_sun: f32) -> [f32; 4] {
        self.sample_image(&self.picture, tile, elevation_deg, azimuth_from_sun)
    }

    /// As [`Self::sample`] on the reflection map ([`Self::reflection`]), if any.
    pub fn sample_reflection(
        &self,
        tile: u32,
        elevation_deg: f32,
        azimuth_from_sun: f32,
    ) -> Option<[f32; 4]> {
        let r = self.reflection.as_ref()?;
        Some(self.sample_image(r, tile, elevation_deg, azimuth_from_sun))
    }

    fn sample_image(
        &self,
        image: &RgbaImage,
        tile: u32,
        elevation_deg: f32,
        azimuth_from_sun: f32,
    ) -> [f32; 4] {
        let r = self.ring_radius(elevation_deg);
        let a = azimuth_from_sun * self.azimuth_sign;
        let (u, v) = (0.5 + r * a.cos(), 0.5 + r * a.sin());
        let col = tile % self.columns.max(1);
        let row = tile / self.columns.max(1);
        let tw = image.width / self.columns.max(1);
        let th = image.height / self.rows.max(1);
        let x = (col * tw + ((u * tw as f32) as u32).min(tw - 1)).min(image.width - 1);
        let y = (row * th + ((v * th as f32) as u32).min(th - 1)).min(image.height - 1);
        let i = ((y * image.width + x) * 4) as usize;
        let p = &image.rgba[i..i + 4];
        [p[0], p[1], p[2], p[3]].map(|c| f32::from(c) / 255.0)
    }
}

/// The smallest grid of square tiles in a `width × height` picture with at least `tiles`
/// tiles (columns, rows); one tile if the picture cannot hold them.
fn tile_grid(width: u32, height: u32, tiles: u32) -> (u32, u32) {
    for rows in 1..=height.max(1) {
        if !height.is_multiple_of(rows) {
            continue;
        }
        let edge = height / rows;
        if edge == 0 || !width.is_multiple_of(edge) {
            continue;
        }
        let columns = width / edge;
        if columns * rows >= tiles {
            return (columns, rows);
        }
    }
    (1, 1)
}

/// The dome's rings (elevation in degrees, distance of the UV from (0.5, 0.5)), merged per
/// distinct distance and sorted by elevation, and the sign of the UV angle against the
/// azimuth.
fn dome_mapping(m: &Mesh) -> (Vec<(f32, f32)>, f32) {
    let mut rings: Vec<(f32, f32, u32)> = Vec::new();
    let (mut same, mut opposite) = (0.0f32, 0.0f32);
    for f in &m.faces {
        for k in 0..3 {
            let (Some(p), Some(uv)) = (
                m.positions.get(usize::from(f.positions[k])),
                m.uvs.get(usize::from(f.uvs[k])),
            ) else {
                continue;
            };
            let len = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            if len <= 0.0 {
                continue;
            }
            let el = (p[1] / len).clamp(-1.0, 1.0).asin().to_degrees();
            let (du, dv) = (uv[0] - 0.5, uv[1] - 0.5);
            let r = (du * du + dv * dv).sqrt();
            match rings.iter_mut().find(|e| (e.0 - r).abs() < 1e-3) {
                Some(e) => {
                    e.1 += el;
                    e.2 += 1;
                }
                None => rings.push((r, el, 1)),
            }
            if r > 0.05 {
                let az = p[2].atan2(p[0]);
                let ang = dv.atan2(du);
                same += (ang - az).cos();
                opposite += (ang + az).cos();
            }
        }
    }
    let mut out: Vec<(f32, f32)> = rings
        .iter()
        .map(|(r, el, n)| (el / *n as f32, *r))
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    (out, if same >= opposite { 1.0 } else { -1.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(keys: &[(f32, f32, i32)]) -> SkyScene {
        SkyScene {
            keys: keys
                .iter()
                .map(|&(a, s, t)| SkyKey {
                    sun_altitude_deg: a,
                    sun_relative_size: s,
                    texture: u32::try_from(t).ok(),
                })
                .collect(),
            sun_radius: 975.0,
            moon_radius: 970.0,
            halo_fade_deg: (0.0, -1.0),
            halo_reflection_fade_deg: (1.0, -1.0),
            camera: [0.08, 1000.0, 0.8],
            sun_quad_half: 40.0,
            sun_texture: None,
            moon_quad_half: 23.4,
            moon_texture: None,
            horizon_band: vec![(0.06, 1.0), (0.61, 0.43), (2.7, 0.0)],
            clouds: CloudLayers::default(),
            cloud_fog: Vec::new(),
        }
    }

    #[test]
    fn tiles_skip_keys_without_a_picture() {
        let s = scene(&[
            (-15.0, 1.0, 0),
            (4.0, 1.0, 3),
            (45.0, 0.6, 4),
            (75.0, 0.6, -1),
            (90.0, 0.6, 5),
        ]);
        assert_eq!(s.sky_tiles(-30.0), Some((0, 0, 0.0)));
        let (a, b, t) = s.sky_tiles(67.5).unwrap();
        assert_eq!((a, b), (4, 5));
        assert!((t - 0.5).abs() < 1e-5);
        assert_eq!(s.sky_tiles(95.0), Some((5, 5, 0.0)));
    }

    #[test]
    fn sun_size_follows_the_keys() {
        let s = scene(&[
            (-2.0, 0.7, 2),
            (4.0, 1.0, 3),
            (15.0, 0.8, 4),
            (30.0, 0.6, 4),
        ]);
        assert!((s.sun_relative_size(9.5) - 0.9).abs() < 1e-5);
        assert!((s.sun_relative_size(60.0) - 0.6).abs() < 1e-6);
        let a = s.sun_half_angle(30.0).unwrap();
        assert!((a - (40.0f32 * 0.6 / 975.0).atan()).abs() < 1e-6);
    }

    #[test]
    fn halo_fades_below_the_horizon() {
        let s = scene(&[(0.0, 1.0, 0)]);
        assert_eq!(s.halo_strength(5.0), 1.0);
        assert!((s.halo_strength(-0.5) - 0.5).abs() < 1e-6);
        assert_eq!(s.halo_strength(-2.0), 0.0);
    }

    #[test]
    fn band_is_opaque_at_the_horizon_and_gone_above() {
        let s = scene(&[(0.0, 1.0, 0)]);
        assert_eq!(s.band_alpha(0.0), 1.0);
        assert!(s.band_alpha(1.0) < 0.43 && s.band_alpha(1.0) > 0.0);
        assert_eq!(s.band_alpha(3.0), 0.0);
    }

    #[test]
    fn grid_holds_every_tile() {
        assert_eq!(tile_grid(512, 256, 6), (4, 2));
        assert_eq!(tile_grid(512, 256, 8), (4, 2));
        assert_eq!(tile_grid(512, 256, 2), (2, 1));
    }
}
