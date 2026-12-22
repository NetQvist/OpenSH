//! Environment colours and sea constants from the data (`notes/formats/env.md`,
//! `notes/formats/controllers/dat-environment.md` classes `EnvColors`, `EnvData`, `EnvSim`).
//!
//! - [`EnvColors`]: per sea region (`data/Env/EnvColors_{Atl,Med,Arct}.dat`) three weather
//!   types, each a list of colour sets keyed by the sun's altitude (fog, water, ambient, sun,
//!   wake colours). [`EnvColors::sample`] blends the two sets around an altitude.
//! - [`SeaConstants`]: the global sea constants of the sky scene (`data/scene.dat`):
//!   `EnvData` (water colours, Fresnel and reflection constants) and `EnvSim`'s per-wind wave
//!   bands and sea foam.
//!
//! Colours are the files' bytes as sRGB `0..1` (`Rgba::components`, red first). What each
//! value controls in OpenSH is documented in `documentation/rendering/ocean/README.md`, "Ocean".

use glam::Vec3;
use opensh_formats::controllers::{self, PropertyTree, Value};
use opensh_formats::scene::Scene;
use opensh_vfs::Vfs;

use crate::WorldError;
use crate::regions::SeaRegion;

/// The environment's settings file (`[EnvColors]`: the colour table of each sea type).
pub const ENV_CFG_PATH: &str = "data/Env/Env.cfg";

/// Virtual path of the sky scene that holds `EnvData` and `EnvSim`.
pub const SKY_SCENE_PATH: &str = "data/scene.dat";

/// Virtual path of a region's colour table (`Env.cfg` `[EnvColors]`; land and unknown ids
/// use the default sea type 0).
pub fn env_colors_path(region: SeaRegion) -> &'static str {
    match region {
        SeaRegion::Mediterranean => "data/Env/EnvColors_Med.dat",
        SeaRegion::Arctic => "data/Env/EnvColors_Arct.dat",
        _ => "data/Env/EnvColors_Atl.dat",
    }
}

/// One colour set of a weather type at one sun altitude. Colours are sRGB `0..1`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvColorSet {
    /// The key: sun altitude in degrees.
    pub sun_altitude_deg: f32,
    /// `CloudsColor`.
    pub clouds: Vec3,
    /// `FogColor`: the distance haze; observed equal to the sky at the horizon.
    pub fog: Vec3,
    /// `UnderwaterFogColor`.
    pub underwater_fog: Vec3,
    /// `SunColor` (the disc).
    pub sun: Vec3,
    /// `SunHaloColor`.
    pub sun_halo: Vec3,
    /// `SunLightColor` (the light on objects).
    pub sun_light: Vec3,
    /// `SunReflectColor` (the sun's reflection on the sea).
    pub sun_reflect: Vec3,
    /// `AmbientLightColor`.
    pub ambient_light: Vec3,
    /// `WaterLightColor`: the lit water body.
    pub water_light: Vec3,
    /// `WaterDarkColor`: the water body in its darkest parts.
    pub water_dark: Vec3,
    /// `UnderwaterUpColor` colour and factor.
    pub underwater_up: (Vec3, f32),
    /// `UnderwaterDownColor` colour and factor.
    pub underwater_down: (Vec3, f32),
    /// `ShipWakeAboveWaterColor`.
    pub wake_above: Vec3,
    /// `ShipWakeUnderWaterColor`.
    pub wake_under: Vec3,
    /// `SunLightMultiplication` (meaning Unknown).
    pub sun_light_multiplication: f32,
}

impl EnvColorSet {
    /// Component-wise blend `a + (b − a)·t`.
    pub fn lerp(&self, b: &EnvColorSet, t: f32) -> EnvColorSet {
        let l = |x: Vec3, y: Vec3| x.lerp(y, t);
        let lf = |x: f32, y: f32| x + (y - x) * t;
        EnvColorSet {
            sun_altitude_deg: lf(self.sun_altitude_deg, b.sun_altitude_deg),
            clouds: l(self.clouds, b.clouds),
            fog: l(self.fog, b.fog),
            underwater_fog: l(self.underwater_fog, b.underwater_fog),
            sun: l(self.sun, b.sun),
            sun_halo: l(self.sun_halo, b.sun_halo),
            sun_light: l(self.sun_light, b.sun_light),
            sun_reflect: l(self.sun_reflect, b.sun_reflect),
            ambient_light: l(self.ambient_light, b.ambient_light),
            water_light: l(self.water_light, b.water_light),
            water_dark: l(self.water_dark, b.water_dark),
            underwater_up: (
                l(self.underwater_up.0, b.underwater_up.0),
                lf(self.underwater_up.1, b.underwater_up.1),
            ),
            underwater_down: (
                l(self.underwater_down.0, b.underwater_down.0),
                lf(self.underwater_down.1, b.underwater_down.1),
            ),
            wake_above: l(self.wake_above, b.wake_above),
            wake_under: l(self.wake_under, b.wake_under),
            sun_light_multiplication: lf(self.sun_light_multiplication, b.sun_light_multiplication),
        }
    }
}

/// A region's colour table: weather types × sun altitudes.
#[derive(Debug, Clone, PartialEq)]
pub struct EnvColors {
    /// Per weather type (3 in all known data), the sets in descending altitude (file order).
    pub weathers: Vec<Vec<EnvColorSet>>,
}

impl EnvColors {
    /// Loads a region's table.
    pub fn load(vfs: &Vfs, region: SeaRegion) -> Result<Self, WorldError> {
        Self::load_path(vfs, env_colors_path(region))
    }

    /// Loads the table a mission's `SeaType` names through `Env.cfg` `[EnvColors]`
    /// `SeaTypeNN` (two digits at least: `SeaType00`, `SeaType80`, `SeaType150`); the
    /// region's default file ([`env_colors_path`]) where the file or the key is missing.
    pub fn load_sea_type(vfs: &Vfs, sea_type: i64) -> Result<Self, WorldError> {
        let named = vfs.read(ENV_CFG_PATH).ok().and_then(|bytes| {
            let ini =
                opensh_formats::ini::Ini::parse(&bytes, opensh_formats::ini::Comments::Inline);
            ini.get("EnvColors", &format!("SeaType{sea_type:02}"))
                .map(|f| format!("data/Env/{}", f.trim()))
        });
        match named {
            Some(path) => Self::load_path(vfs, &path),
            None => Self::load(vfs, SeaRegion::from_id(u8::try_from(sea_type).unwrap_or(0))),
        }
    }

    fn load_path(vfs: &Vfs, path: &str) -> Result<Self, WorldError> {
        let tree = find_tree(vfs, path, "EnvColors")?;
        Self::from_tree(&tree).ok_or_else(|| {
            WorldError::Inconsistent(format!("{path}: `EnvColors` without colour sets"))
        })
    }

    /// From a decoded `EnvColors` property tree; `None` if it holds no complete set.
    pub fn from_tree(tree: &PropertyTree) -> Option<Self> {
        let weathers = tree
            .get("WeatherTypes")?
            .as_array()?
            .iter()
            .map(|w| {
                let mut sets: Vec<EnvColorSet> = w
                    .get("Colors")
                    .and_then(Value::as_array)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(color_set)
                    .collect();
                // Descending altitude (the files' order; enforced for `sample`).
                sets.sort_by(|a, b| b.sun_altitude_deg.total_cmp(&a.sun_altitude_deg));
                sets
            })
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        (!weathers.is_empty()).then_some(EnvColors { weathers })
    }

    /// The colours of weather type `weather` (clamped to the table) at a sun altitude:
    /// linear blend of the two neighbouring keys, the end sets beyond them.
    pub fn sample(&self, weather: usize, sun_altitude_deg: f32) -> EnvColorSet {
        let sets = &self.weathers[weather.min(self.weathers.len() - 1)];
        let alt = if sun_altitude_deg.is_finite() {
            sun_altitude_deg
        } else {
            0.0
        };
        if alt >= sets[0].sun_altitude_deg {
            return sets[0];
        }
        for pair in sets.windows(2) {
            let (hi, lo) = (&pair[0], &pair[1]);
            if alt >= lo.sun_altitude_deg {
                let span = hi.sun_altitude_deg - lo.sun_altitude_deg;
                let t = if span > 0.0 {
                    (alt - lo.sun_altitude_deg) / span
                } else {
                    0.0
                };
                return lo.lerp(hi, t);
            }
        }
        sets[sets.len() - 1]
    }
}

fn srgb(v: &Value) -> Option<Vec3> {
    let c = match v {
        Value::Tuple(items) => items.first()?.as_u32()?,
        _ => v.as_rgba().map(|c| c.0).or_else(|| v.as_u32())?,
    };
    let [r, g, b, _] = c.to_be_bytes();
    Some(Vec3::new(f32::from(r), f32::from(g), f32::from(b)) / 255.0)
}

fn color_with_factor(v: &Value) -> Option<(Vec3, f32)> {
    match v {
        Value::Tuple(items) if items.len() >= 2 => Some((srgb(v)?, items[1].as_f32()?)),
        _ => Some((srgb(v)?, 1.0)),
    }
}

fn color_set(v: &Value) -> Option<EnvColorSet> {
    let c = |name: &str| v.get(name).and_then(srgb);
    Some(EnvColorSet {
        sun_altitude_deg: v.get("SunAltitudeAngle")?.as_f32()?,
        clouds: c("CloudsColor")?,
        fog: c("FogColor")?,
        underwater_fog: c("UnderwaterFogColor")?,
        sun: c("SunColor")?,
        sun_halo: c("SunHaloColor")?,
        sun_light: c("SunLightColor")?,
        sun_reflect: c("SunReflectColor")?,
        ambient_light: c("AmbientLightColor")?,
        water_light: c("WaterLightColor")?,
        water_dark: c("WaterDarkColor")?,
        underwater_up: v.get("UnderwaterUpColor").and_then(color_with_factor)?,
        underwater_down: v.get("UnderwaterDownColor").and_then(color_with_factor)?,
        wake_above: c("ShipWakeAboveWaterColor")?,
        wake_under: c("ShipWakeUnderWaterColor")?,
        sun_light_multiplication: v.get("SunLightMultiplication")?.as_f32()?,
    })
}

/// One wind band of `EnvSim.Wind.WavesProperties` (the original renderer's wave constants).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaveBand {
    /// Lower wind speed of the band (m/s).
    pub wind_speed: f32,
    /// `Scale` (X, Y, Z, Normal).
    pub scale: [f32; 4],
    /// `BumpScale` (U, V, Amplitude).
    pub bump_scale: [f32; 3],
    /// `FresnelCoef`.
    pub fresnel_coef: f32,
    /// `ReflIntensity`.
    pub refl_intensity: f32,
    /// `SeaSpeed`.
    pub sea_speed: f32,
    /// `WindCoef`.
    pub wind_coef: f32,
}

/// The sky scene's sea constants.
#[derive(Debug, Clone, PartialEq)]
pub struct SeaConstants {
    /// `EnvData.LightColor` (sRGB).
    pub light_color: Vec3,
    /// `EnvData.DarkColor` (sRGB).
    pub dark_color: Vec3,
    /// `EnvData.WaterOpacity` (0..255).
    pub water_opacity: i32,
    /// `EnvData.FresnelCoef`.
    pub fresnel_coef: f32,
    /// `EnvData.ReflIntensity`.
    pub refl_intensity: f32,
    /// `EnvData.ReflBias`.
    pub refl_bias: f32,
    /// `EnvData.Fog` (three floats, meaning Unknown).
    pub fog: [f32; 3],
    /// `EnvSim.Wind.WavesProperties`, ascending wind speed.
    pub wave_bands: Vec<WaveBand>,
    /// `EnvData.Underwater` (all zero when absent).
    pub underwater: UnderwaterConstants,
    /// `EnvSim.FogDistances[]` `UnderwaterObjectsRelativeZMin` / `…ZMax`, in file order
    /// (meaning Unknown; `notes/formats/env.md`).
    pub underwater_fog_z: Vec<(f32, f32)>,
    /// `EnvSim.FogDistances[]` above water, in file order (one entry per fog level, Likely;
    /// meaning of the relative distances Unknown, `notes/formats/env.md`).
    pub fog_distances: Vec<FogDistance>,
}

/// One `EnvSim.FogDistances[]` entry above water: the fog's start and end for objects, the
/// sea and the sky, relative to a far distance (meaning Unknown; `notes/formats/env.md`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FogDistance {
    /// `ObjectsRelativeZMin`, `ObjectsRelativeZMax`.
    pub objects: (f32, f32),
    /// `SeaRelativeZMin`, `SeaRelativeZMax`.
    pub sea: (f32, f32),
    /// `SkyRelativeZMin`, `SkyRelativeZMax`.
    pub sky: (f32, f32),
}

/// `EnvData.Underwater`: the sky scene's under-water constants (meanings Unknown beyond the
/// names; `notes/formats/env.md`, "Under water").
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UnderwaterConstants {
    /// `Underwater.FresnelCoef`.
    pub fresnel_coef: f32,
    /// `Underwater.Fog` (three floats).
    pub fog: [f32; 3],
    /// `Underwater.UpLight` colour (sRGB) and factor.
    pub up_light: (Vec3, f32),
    /// `Underwater.DownLight` colour (sRGB) and factor.
    pub down_light: (Vec3, f32),
}

/// How fast the weather follows a change, from the sky scene, per second of game time
/// (`documentation/simulation/sensors-light-weather.md`). `None`: a value the scene lacks (the
/// built-in rate holds then).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ChangeSpeeds {
    /// `EnvSim` `Wind.WindSpeedChangeSpeed` (m/s; 0.01 in every set).
    pub wind: Option<f64>,
    /// `EnvSim` `Wind.WindHeadingChangeSpeed` (degrees; 0.01 in every set).
    pub heading: Option<f64>,
    /// `EnvSim` `Fog.FogChangeSpeed` (share of the change; stock and OAE 1, GWX 0.001).
    pub fog: Option<f64>,
    /// The `Rain` controller's `RainIntensityChangeSpeed` (intensity 0..1; stock 0.01, OAE
    /// and GWX 0.017).
    pub rain: Option<f64>,
}

impl ChangeSpeeds {
    /// Reads the sky scene's values.
    pub fn load(vfs: &Vfs) -> Self {
        let tree = |name: &str| find_tree(vfs, SKY_SCENE_PATH, name).ok();
        Self::from_trees(tree("EnvSim").as_ref(), tree("Rain").as_ref())
    }

    /// From the decoded `EnvSim` and `Rain` trees.
    pub fn from_trees(sim: Option<&PropertyTree>, rain: Option<&PropertyTree>) -> Self {
        let f = |t: Option<&PropertyTree>, p: &str| {
            t.and_then(|t| t.get(p))
                .and_then(Value::as_f32)
                .map(f64::from)
        };
        Self {
            wind: f(sim, "Wind.WindSpeedChangeSpeed"),
            heading: f(sim, "Wind.WindHeadingChangeSpeed"),
            fog: f(sim, "Fog.FogChangeSpeed"),
            rain: f(rain, "RainIntensityChangeSpeed"),
        }
    }
}

impl SeaConstants {
    /// Loads `EnvData` and `EnvSim` from the sky scene.
    pub fn load(vfs: &Vfs) -> Result<Self, WorldError> {
        let data = find_tree(vfs, SKY_SCENE_PATH, "EnvData")?;
        let sim = find_tree(vfs, SKY_SCENE_PATH, "EnvSim").ok();
        Self::from_trees(&data, sim.as_ref()).ok_or_else(|| {
            WorldError::Inconsistent(format!("{SKY_SCENE_PATH}: incomplete `EnvData`"))
        })
    }

    /// From decoded `EnvData` and (optionally) `EnvSim` trees.
    pub fn from_trees(data: &PropertyTree, sim: Option<&PropertyTree>) -> Option<Self> {
        let f = |name: &str| data.get(name).and_then(Value::as_f32);
        let mut wave_bands: Vec<WaveBand> = sim
            .and_then(|s| s.get("Wind.WavesProperties"))
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(|b| {
                let g = |p: &str| b.path(p).and_then(Value::as_f32);
                Some(WaveBand {
                    wind_speed: g("WindSpeed")?,
                    scale: [
                        g("Scale.X").unwrap_or(0.0),
                        g("Scale.Y").unwrap_or(0.0),
                        g("Scale.Z").unwrap_or(0.0),
                        g("Scale.Normal").unwrap_or(0.0),
                    ],
                    bump_scale: [
                        g("BumpScale.U").unwrap_or(0.0),
                        g("BumpScale.V").unwrap_or(0.0),
                        g("BumpScale.Amplitude").unwrap_or(0.0),
                    ],
                    fresnel_coef: g("FresnelCoef").unwrap_or(0.0),
                    refl_intensity: g("ReflIntensity").unwrap_or(0.0),
                    sea_speed: g("SeaSpeed").unwrap_or(0.0),
                    wind_coef: g("WindCoef").unwrap_or(0.0),
                })
            })
            .collect();
        wave_bands.sort_by(|a, b| a.wind_speed.total_cmp(&b.wind_speed));
        let fog = data.get("Fog").and_then(Value::as_vec3).unwrap_or([0.0; 3]);
        let underwater = UnderwaterConstants {
            fresnel_coef: f("Underwater.FresnelCoef").unwrap_or(0.0),
            fog: data
                .get("Underwater.Fog")
                .and_then(Value::as_vec3)
                .unwrap_or([0.0; 3]),
            up_light: data
                .get("Underwater.UpLight")
                .and_then(color_with_factor)
                .unwrap_or((Vec3::ZERO, 0.0)),
            down_light: data
                .get("Underwater.DownLight")
                .and_then(color_with_factor)
                .unwrap_or((Vec3::ZERO, 0.0)),
        };
        let underwater_fog_z = sim
            .and_then(|s| s.get("FogDistances"))
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(|d| {
                let g = |p: &str| d.path(p).and_then(Value::as_f32);
                Some((
                    g("UnderwaterObjectsRelativeZMin")?,
                    g("UnderwaterObjectsRelativeZMax")?,
                ))
            })
            .collect();
        let fog_distances = sim
            .and_then(|s| s.get("FogDistances"))
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .map(|d| {
                let g = |p: &str| d.path(p).and_then(Value::as_f32).unwrap_or(0.0);
                FogDistance {
                    objects: (g("ObjectsRelativeZMin"), g("ObjectsRelativeZMax")),
                    sea: (g("SeaRelativeZMin"), g("SeaRelativeZMax")),
                    sky: (g("SkyRelativeZMin"), g("SkyRelativeZMax")),
                }
            })
            .collect();
        Some(SeaConstants {
            light_color: data.get("LightColor").and_then(srgb)?,
            dark_color: data.get("DarkColor").and_then(srgb)?,
            water_opacity: data
                .get("WaterOpacity")
                .and_then(Value::as_i32)
                .unwrap_or(255),
            fresnel_coef: f("FresnelCoef")?,
            refl_intensity: f("ReflIntensity")?,
            refl_bias: f("ReflBias").unwrap_or(0.0),
            fog,
            wave_bands,
            underwater,
            underwater_fog_z,
            fog_distances,
        })
    }

    /// The wave band in force at a wind speed (the last band whose `wind_speed` is reached).
    pub fn wave_band(&self, wind_speed: f32) -> Option<&WaveBand> {
        self.wave_bands
            .iter()
            .rev()
            .find(|b| wind_speed >= b.wind_speed)
            .or(self.wave_bands.first())
    }
}

/// `EnvSim.SeaFoam`: the sea's whitecap foam constants of the sky scene, one block per set
/// (stock 1.2 / 0.4, OAE 2.0 / 0.6, GWX 0.9 / 0.6 for the two speeds; `notes/formats/env.md`,
/// "`SeaFoam`"). Meanings come from the key names; units are our reading (Likely).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeaFoam {
    /// `UseSlope`: foam builds by the wave face's slope angle.
    pub use_slope: bool,
    /// `IncreaseSpeed`: foam level rise per second (1 / speed seconds to full).
    pub increase_speed: f32,
    /// `DecreaseSpeed`: foam level fall per second (1 / speed seconds to none).
    pub decrease_speed: f32,
    /// `IncreaseAngleMin`: slope angle (rad) from which foam starts to build.
    pub increase_angle_min: f32,
    /// `IncreaseAngleMax`: slope angle (rad) at which foam builds fully.
    pub increase_angle_max: f32,
    /// `TextureScale`: size (m) of one foam texture tile on the sea.
    pub texture_scale: f32,
    /// `MaskTextureScale` (meaning Unknown beyond the name).
    pub mask_texture_scale: f32,
    /// `WindSpeed` (meaning Unknown beyond the name).
    pub wind_speed: f32,
    /// `AnimationSpeed`: foam frames a second (Likely; 0 in the mod sets).
    pub animation_speed: f32,
}

impl SeaFoam {
    /// Loads `EnvSim.SeaFoam` from the sky scene; `None` when absent.
    pub fn load(vfs: &Vfs) -> Option<Self> {
        let sim = find_tree(vfs, SKY_SCENE_PATH, "EnvSim").ok()?;
        Self::from_tree(&sim)
    }

    /// From a decoded `EnvSim` tree. The five main keys must be present; the others
    /// default to 0.
    pub fn from_tree(sim: &PropertyTree) -> Option<Self> {
        let f = |k: &str| sim.get(&format!("SeaFoam.{k}")).and_then(Value::as_f32);
        Some(SeaFoam {
            use_slope: sim
                .get("SeaFoam.UseSlope")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            increase_speed: f("IncreaseSpeed")?,
            decrease_speed: f("DecreaseSpeed")?,
            increase_angle_min: f("IncreaseAngleMin")?,
            increase_angle_max: f("IncreaseAngleMax")?,
            texture_scale: f("TextureScale")?,
            mask_texture_scale: f("MaskTextureScale").unwrap_or(0.0),
            wind_speed: f("WindSpeed").unwrap_or(0.0),
            animation_speed: f("AnimationSpeed").unwrap_or(0.0),
        })
    }

    /// Seconds a full foam level takes to fade (`1 / DecreaseSpeed`; `None` when it never does).
    pub fn fade_seconds(&self) -> Option<f32> {
        (self.decrease_speed > 0.0).then(|| 1.0 / self.decrease_speed)
    }
}

/// The first controller of class `class` in a scene file, decoded as a property tree.
pub(crate) fn find_tree(vfs: &Vfs, path: &str, class: &str) -> Result<PropertyTree, WorldError> {
    let bytes = vfs.read(path)?;
    let scene = Scene::parse(&bytes).map_err(|e| WorldError::format(path, e))?;
    let c = scene
        .controllers
        .iter()
        .find(|c| c.class == class)
        .ok_or_else(|| WorldError::Inconsistent(format!("{path}: no `{class}` controller")))?;
    match controllers::decode(c).map_err(|e| WorldError::format(path, e))? {
        controllers::ControllerBody::Tree(t) => Ok(t),
        _ => Err(WorldError::Inconsistent(format!(
            "{path}: `{class}` is not a property tree"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(alt: f32, fog: f32) -> EnvColorSet {
        let v = Vec3::splat(fog);
        EnvColorSet {
            sun_altitude_deg: alt,
            clouds: v,
            fog: v,
            underwater_fog: v,
            sun: v,
            sun_halo: v,
            sun_light: v,
            sun_reflect: v,
            ambient_light: v,
            water_light: v,
            water_dark: v,
            underwater_up: (v, fog),
            underwater_down: (v, fog),
            wake_above: v,
            wake_under: v,
            sun_light_multiplication: fog,
        }
    }

    #[test]
    fn sample_blends_neighbouring_altitudes() {
        let t = EnvColors {
            weathers: vec![vec![set(90.0, 1.0), set(10.0, 0.5), set(-10.0, 0.0)]],
        };
        assert_eq!(t.sample(0, 95.0).fog, Vec3::ONE);
        assert_eq!(t.sample(0, -40.0).fog, Vec3::ZERO);
        assert!((t.sample(0, 50.0).fog.x - 0.75).abs() < 1e-6);
        assert!((t.sample(0, 0.0).fog.x - 0.25).abs() < 1e-6);
        // Out-of-range weather index: the last type.
        assert!((t.sample(7, 0.0).fog.x - 0.25).abs() < 1e-6);
        assert_eq!(t.sample(0, f32::NAN).fog.x, 0.25);
    }

    #[test]
    fn colour_bytes_are_red_first() {
        let v = Value::Rgba(opensh_formats::controllers::Rgba(0x3950_5e00));
        let c = srgb(&v).unwrap() * 255.0;
        assert!((c - Vec3::new(57.0, 80.0, 94.0)).abs().max_element() < 1e-3);
    }

    #[test]
    fn sea_foam_fade_time() {
        let f = SeaFoam {
            use_slope: true,
            increase_speed: 1.2,
            decrease_speed: 0.4,
            increase_angle_min: 0.1,
            increase_angle_max: 0.2,
            texture_scale: 30.0,
            mask_texture_scale: 0.0,
            wind_speed: 0.0,
            animation_speed: 0.0,
        };
        assert!((f.fade_seconds().unwrap() - 2.5).abs() < 1e-6);
        let none = SeaFoam {
            decrease_speed: 0.0,
            ..f
        };
        assert_eq!(none.fade_seconds(), None);
    }

    #[test]
    fn wave_band_by_wind() {
        let band = |w| WaveBand {
            wind_speed: w,
            scale: [0.0; 4],
            bump_scale: [0.0; 3],
            fresnel_coef: w,
            refl_intensity: 0.0,
            sea_speed: 0.0,
            wind_coef: 0.0,
        };
        let s = SeaConstants {
            light_color: Vec3::ZERO,
            dark_color: Vec3::ZERO,
            water_opacity: 255,
            fresnel_coef: 0.0,
            refl_intensity: 0.0,
            refl_bias: 0.0,
            fog: [0.0; 3],
            wave_bands: vec![band(0.0), band(5.0), band(10.0)],
            underwater: Default::default(),
            underwater_fog_z: Vec::new(),
            fog_distances: Vec::new(),
        };
        assert_eq!(s.wave_band(7.0).unwrap().wind_speed, 5.0);
        assert_eq!(s.wave_band(12.0).unwrap().wind_speed, 10.0);
        assert_eq!(s.wave_band(-1.0).unwrap().wind_speed, 0.0);
    }
}
