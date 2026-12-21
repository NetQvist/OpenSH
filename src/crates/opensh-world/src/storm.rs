//! Rain, lightning and lens droplets from the data (`notes/formats/storm.md`):
//!
//! - [`RainData`]: the sky scene's `Rain` controller (`data/scene.dat`): drop count, fall
//!   speed, drop sizes, head and tail colours, how fast the rain's strength follows.
//! - [`LightningData`]: the sky scene's `Flash` controller (when, how far and how high a
//!   flash stands) and the effects it names (`@Lightning01` … in the particle library):
//!   each effect's light (`lightning_omni*` in the materials library, its colour, range and
//!   flicker track) and its three sprites (the bolt, the glow on the clouds, the glow on
//!   the water) with their textures and lives.
//! - [`DropletData`]: `Effects.cfg` `[WaterDroplets]` (refraction strength, run-off speed,
//!   blur), the droplet normal map in `data/Misc` and the effects that splash the lens when
//!   they burst near the camera (`EffectsProximityCtrl`, the packs' effect libraries).
//! - [`Strike`], [`LightningData::strike`]: the lightning schedule, a pure function of a
//!   seed, the clock and the storm's strength.
//! - [`load_misc_image`]: a texture of `data/Misc` (the cloud transition mask).
//!
//! Every value comes from the files; where a meaning is our reading the item says so.

use glam::Vec3;
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, ControllerBody, PropertyTree, TrackKeys, Value};
use opensh_formats::ini::{Comments, Ini};
use opensh_formats::scene::{NodeKind, Scene};
use opensh_formats::tga;
use opensh_vfs::Vfs;

use crate::WorldError;
use crate::environment::{SKY_SCENE_PATH, find_tree};
use crate::sky::RgbaImage;

/// The particle library (effect nodes `@Lightning01` …).
pub const PARTICLES_PATH: &str = "data/Library/particles.dat";
/// The materials library (the lightning lights and sprite materials).
pub const MATERIALS_PATH: &str = "data/Library/Materials.dat";
/// The rendering effects' settings (`[WaterDroplets]`).
pub const EFFECTS_CFG_PATH: &str = "data/Cfg/Effects.cfg";
/// The folder of the environment textures (droplets, the cloud transition mask).
pub const MISC_FOLDER: &str = "data/Misc";
/// The droplet normal map in [`MISC_FOLDER`] (all three sets; named by no data file).
pub const DROPLETS_TEXTURE: &str = "WaterDroplets.tga";
/// Effect libraries of the packs that carry `EffectsProximityCtrl` (OAE, GWX).
const PROXIMITY_LIBRARIES: [&str; 2] = [
    "data/Library/Baza_FX.dat",
    "data/Library/U-Boat_Streams_Baza_FX.dat",
];

/// The sky scene's `Rain` controller.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RainData {
    /// `DropsNumber`: drops drawn at full strength (`None` when the controller lacks it).
    pub drops: Option<u32>,
    /// `FallSpeed` (unit Unknown; stock 0.7, OAE 0.6).
    pub fall_speed: f32,
    /// `RainIntensityChangeSpeed`: how fast the drawn strength follows the weather's, per
    /// second (our reading: stock 0.01, the packs 0.017, so 100 s or 60 s from none to
    /// full).
    pub intensity_change_speed: f32,
    /// `MinSize`, `MaxSize`: the drops' size range (model units, Likely).
    pub size: (f32, f32),
    /// `HeadColor` (sRGB 0..1) and `HeadAlpha`: the streak's lower end.
    pub head: (Vec3, f32),
    /// `TailColor` and `TailAlpha`: the streak's upper end.
    pub tail: (Vec3, f32),
}

impl RainData {
    /// Loads the `Rain` controller of the sky scene.
    pub fn load(vfs: &Vfs) -> Result<Self, WorldError> {
        Ok(Self::from_tree(&find_tree(vfs, SKY_SCENE_PATH, "Rain")?))
    }

    fn from_tree(t: &PropertyTree) -> Self {
        let f = |p: &str| t.get(p).and_then(Value::as_number).unwrap_or(0.0) as f32;
        let c = |p: &str| t.get(p).and_then(srgb).unwrap_or(Vec3::ONE);
        Self {
            drops: t
                .get("DropsNumber")
                .and_then(Value::as_number)
                .map(|n| n.max(0.0) as u32),
            fall_speed: f("FallSpeed"),
            intensity_change_speed: f("RainIntensityChangeSpeed"),
            size: (f("MinSize"), f("MaxSize")),
            head: (c("HeadColor"), f("HeadAlpha")),
            tail: (c("TailColor"), f("TailAlpha")),
        }
    }
}

/// One sprite of a lightning effect: a bitmap particle of the materials library.
#[derive(Debug, Clone, PartialEq)]
pub struct FlashSprite {
    /// The node's name (`@lightning_system01`).
    pub node: String,
    /// The material's texture (embedded in the library), if decoded.
    pub texture: Option<RgbaImage>,
    /// The texture's name.
    pub texture_name: String,
    /// Height of the sprite: `Size` × `GlobalScale.SizeScale` (model units).
    pub size: f32,
    /// `AspectRatio`: width over height (Likely; the bolt 2, the glows 1).
    pub aspect: f32,
    /// `Size.OverLife` keys (share of the life, factor), up to the first at the end.
    pub size_curve: Vec<(f32, f32)>,
    /// `Opacity.Opacity`.
    pub opacity: f32,
    /// `Opacity.Variation`.
    pub opacity_variation: f32,
    /// `Opacity.OverLife` keys.
    pub opacity_curve: Vec<(f32, f32)>,
    /// `Life` (seconds): one particle's life.
    pub life_s: f32,
    /// The generator's `LifeTime` (seconds): how long it makes particles.
    pub emit_s: f32,
    /// `Creation.Rate` (particles per second).
    pub rate: f32,
    /// `MaxParticles`.
    pub max_particles: u32,
    /// `RefPoint`: the point of the sprite (u, v from its top left) that stands at the
    /// effect's position.
    pub ref_point: [f32; 2],
    /// `Alignement` (0 faces the camera, 2 lies along `Direction`: flat on the water or
    /// facing down from the clouds; our reading).
    pub alignment: i32,
    /// `Blending` 1: added (`notes/formats/controllers/dat-effects.md`).
    pub additive: bool,
}

impl FlashSprite {
    /// The opacity factor at a share `t` (0..1) of the particle's life.
    pub fn opacity_at(&self, t: f32) -> f32 {
        self.opacity * curve_at(&self.opacity_curve, t)
    }

    /// The size factor at a share `t` of the particle's life.
    pub fn size_at(&self, t: f32) -> f32 {
        curve_at(&self.size_curve, t)
    }
}

/// One lightning effect (`@Lightning01` …): its light and sprites.
#[derive(Debug, Clone, PartialEq)]
pub struct LightningEffect {
    /// The effect node's name in the particle library (the sound table names its thunder
    /// `Particles.P<nn>_<name>`).
    pub name: String,
    /// The object particle's `Life` (seconds): how long the effect's object (light and
    /// sprites) is shown.
    pub life_s: f32,
    /// The light's colour (sRGB 0..1; bytes stored unused, B, G, R: Likely, the stock sun
    /// light reads warm white and the packs' distress flare red that way).
    pub light_color: Vec3,
    /// The light's intensity.
    pub light_intensity: f32,
    /// The light's range (model units), if stored.
    pub light_range: Option<f32>,
    /// The light's scalar track: (seconds, intensity) keys, the flicker. Our reading: the
    /// light's intensity over time (in all sets its first key is the stored intensity,
    /// 1.2, and it wanders 1.0 … 1.4).
    pub flicker: Vec<(f32, f32)>,
    /// The bolt (`@lightning_system*`), drawn added, facing the camera.
    pub bolt: Option<FlashSprite>,
    /// The glow on the clouds (`@lightning_reflection_on_sky*`).
    pub sky_glow: Option<FlashSprite>,
    /// The glow on the water (`@lightning_reflection_on_water*`).
    pub water_glow: Option<FlashSprite>,
}

impl LightningEffect {
    /// The light's intensity at `t` seconds into the effect: the track's value (it is the
    /// intensity animated), the stored intensity without a track.
    pub fn intensity_at(&self, t: f32) -> f32 {
        if self.flicker.is_empty() {
            return self.light_intensity;
        }
        curve_at(&self.flicker, t)
    }
}

/// The sky scene's `Flash` controller and the effects it names.
#[derive(Debug, Clone, PartialEq)]
pub struct LightningData {
    /// `Height` (model units): how high a flash stands.
    pub height: f32,
    /// `MinDistance`, `MaxDistance` (model units): how far from the eye.
    pub distance: (f32, f32),
    /// `MinTime`, `MaxTime` (seconds): the time between flashes.
    pub interval_s: (f32, f32),
    /// The effects of `EffectNames`, in order (those found in the libraries).
    pub effects: Vec<LightningEffect>,
    /// `EffectNames` as listed.
    pub effect_names: Vec<String>,
}

impl LightningData {
    /// Loads the `Flash` controller and its effects (an effect the libraries lack is left
    /// out, logged).
    pub fn load(vfs: &Vfs) -> Result<Self, WorldError> {
        let t = find_tree(vfs, SKY_SCENE_PATH, "Flash")?;
        let f = |p: &str| t.get(p).and_then(Value::as_number).unwrap_or(0.0) as f32;
        let effect_names: Vec<String> = t
            .get("EffectNames")
            .and_then(Value::as_strings)
            .map(|s| s.map(str::to_string).collect())
            .unwrap_or_default();
        let particles = parse(vfs, PARTICLES_PATH)?;
        let materials = parse(vfs, MATERIALS_PATH)?;
        let effects = effect_names
            .iter()
            .filter_map(|name| {
                let e = lightning_effect(&particles, &materials, name);
                if e.is_none() {
                    tracing::warn!("lightning effect {name}: not in the libraries");
                }
                e
            })
            .collect();
        Ok(Self {
            height: f("Height"),
            distance: (f("MinDistance"), f("MaxDistance")),
            interval_s: (f("MinTime"), f("MaxTime")),
            effects,
            effect_names,
        })
    }
}

/// One lightning strike of the schedule ([`LightningData::strike`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strike {
    /// The schedule's cell (one strike at most per cell).
    pub cell: i64,
    /// When the flash starts (s, on the schedule's clock).
    pub start_s: f64,
    /// Index into [`LightningData::effects`].
    pub effect: usize,
    /// Direction from the anchor, radians from +x towards +z.
    pub bearing: f32,
    /// Distance from the anchor (model units, between `MinDistance` and `MaxDistance`).
    pub distance: f32,
    /// How high it stands (model units, `Height`).
    pub height: f32,
}

impl LightningData {
    /// The schedule's cell length (s): the mean of `MinTime` and `MaxTime`. Each cell holds
    /// at most one strike, placed so the time between two strikes of neighbouring cells
    /// stays between `MinTime` and `MaxTime` (*our reading* of the two values).
    pub fn cell_s(&self) -> f64 {
        let (lo, hi) = self.interval_s;
        f64::from(0.5 * (lo + hi)).max(0.1)
    }

    /// The strike of schedule cell `cell` under storm `strength` (0 … 1: no storm … full
    /// storm), or none: a pure function of the seed, the cell and the strength, so every
    /// run and every time compression sees the same strikes at the same clock times. A
    /// full storm strikes in every cell; a weaker one in that share of the cells.
    pub fn strike(&self, seed: u64, cell: i64, strength: f32) -> Option<Strike> {
        if self.effects.is_empty() || strength <= 0.0 {
            return None;
        }
        let base =
            opensh_core::rng::splitmix64(seed ^ (cell as u64).wrapping_mul(0xA24B_AED4_963E_E407));
        let u = |k: u64| opensh_core::rng::unit_f64(opensh_core::rng::splitmix64(base ^ k));
        if u(1) >= f64::from(strength.min(1.0)) {
            return None;
        }
        let (lo, hi) = self.interval_s;
        let spread = f64::from((hi - lo).max(0.0)) * 0.5;
        let start_s = cell as f64 * self.cell_s() + u(2) * spread;
        let effect = ((u(3) * self.effects.len() as f64) as usize).min(self.effects.len() - 1);
        let (near, far) = self.distance;
        Some(Strike {
            cell,
            start_s,
            effect,
            bearing: (u(4) * std::f64::consts::TAU) as f32,
            distance: near + (far - near) * u(5) as f32,
            height: self.height,
        })
    }

    /// The strike lit at clock `t_s` (the latest whose effect's life covers `t_s`) and the
    /// time since it started; none between flashes.
    pub fn strike_at(&self, seed: u64, t_s: f64, strength: f32) -> Option<(Strike, f32)> {
        let cell = (t_s / self.cell_s()).floor() as i64;
        (cell - 1..=cell).rev().find_map(|c| {
            let s = self.strike(seed, c, strength)?;
            let age = t_s - s.start_s;
            let life = f64::from(self.effects[s.effect].life_s);
            (age >= 0.0 && age < life).then_some((s, age as f32))
        })
    }

    /// The strikes that start in `(from_s, to_s]` (for the thunder of each new flash).
    pub fn strikes_between(&self, seed: u64, from_s: f64, to_s: f64, strength: f32) -> Vec<Strike> {
        if to_s <= from_s {
            return Vec::new();
        }
        let first = (from_s / self.cell_s()).floor() as i64;
        let last = (to_s / self.cell_s()).floor() as i64;
        // A long step (a jump in the clock) keeps only its last few cells.
        (first.max(last - 8)..=last)
            .filter_map(|c| self.strike(seed, c, strength))
            .filter(|s| s.start_s > from_s && s.start_s <= to_s)
            .collect()
    }
}

/// The droplets one effect puts on the lens when it bursts near the camera
/// (`EffectsProximityCtrl`).
#[derive(Debug, Clone, PartialEq)]
pub struct ProximityDroplets {
    /// The effect node's name.
    pub effect: String,
    /// `DropletsMinimumDistance` (model units, metres Likely): the lens is splashed when
    /// the effect is nearer than this (our reading).
    pub distance: f32,
    /// `DropletsSizeScale`.
    pub size_scale: f32,
    /// `DropletsMaxDuration` (seconds).
    pub max_duration: f32,
    /// `DropletsPerSec`.
    pub per_second: f32,
}

/// Water drops on the lens: `Effects.cfg` `[WaterDroplets]`, the normal map, the
/// effects that splash the lens.
#[derive(Debug, Clone, PartialEq)]
pub struct DropletData {
    /// `DifractionCoef`: how far a drop shifts the picture behind it (share of the
    /// screen, our reading).
    pub diffraction: f32,
    /// `WaterSpeed`: how fast drops run off (unit Unknown).
    pub water_speed: f32,
    /// `MaxBlurMipMap`: the blur seen through a drop (a mip level).
    pub max_blur_mip: u32,
    /// The droplet normal map (`data/Misc/WaterDroplets.tga`), if found.
    pub normal_map: Option<RgbaImage>,
    /// The effects with an `EffectsProximityCtrl` (empty in stock).
    pub proximity: Vec<ProximityDroplets>,
}

impl DropletData {
    /// Loads the settings (the file's values; missing keys 0), the normal map and the
    /// proximity controllers.
    pub fn load(vfs: &Vfs) -> Result<Self, WorldError> {
        let cfg = Ini::parse(&vfs.read(EFFECTS_CFG_PATH)?, Comments::Inline);
        let num = |k: &str| cfg.section("WaterDroplets").and_then(|s| s.get_f64(k));
        let normal_map = load_misc_image(vfs, DROPLETS_TEXTURE);
        let mut proximity = Vec::new();
        for path in PROXIMITY_LIBRARIES {
            if !vfs.exists(path) {
                continue;
            }
            let scene = parse(vfs, path)?;
            for c in scene
                .controllers
                .iter()
                .filter(|c| c.class == "EffectsProximityCtrl")
            {
                let Some(t) = tree_of(c) else { continue };
                let f = |p: &str| t.get(p).and_then(Value::as_number).unwrap_or(0.0) as f32;
                proximity.push(ProximityDroplets {
                    effect: scene.names.get(&c.target).cloned().unwrap_or_default(),
                    distance: f("DropletsMinimumDistance"),
                    size_scale: f("DropletsSizeScale"),
                    max_duration: f("DropletsMaxDuration"),
                    per_second: f("DropletsPerSec"),
                });
            }
        }
        Ok(Self {
            diffraction: num("DifractionCoef").unwrap_or(0.0) as f32,
            water_speed: num("WaterSpeed").unwrap_or(0.0) as f32,
            max_blur_mip: num("MaxBlurMipMap").unwrap_or(0.0).max(0.0) as u32,
            normal_map,
            proximity,
        })
    }

    /// The proximity entry of an effect (case-insensitive), if any.
    pub fn proximity_of(&self, effect: &str) -> Option<&ProximityDroplets> {
        self.proximity
            .iter()
            .find(|p| p.effect.eq_ignore_ascii_case(effect))
    }
}

/// A TGA of `data/Misc` by file name, decoded; `None` (logged) if missing or bad.
pub fn load_misc_image(vfs: &Vfs, name: &str) -> Option<RgbaImage> {
    let path = format!("{MISC_FOLDER}/{name}");
    let bytes = vfs
        .read(&path)
        .inspect_err(|e| tracing::warn!("{path}: {e}"))
        .ok()?;
    tga::decode(&bytes)
        .inspect_err(|e| tracing::warn!("{path}: {e}"))
        .ok()
        .map(RgbaImage::from)
}

fn parse(vfs: &Vfs, path: &str) -> Result<Scene, WorldError> {
    Scene::parse(&vfs.read(path)?).map_err(|e| WorldError::format(path, e))
}

fn tree_of(c: &opensh_formats::scene::Controller) -> Option<PropertyTree> {
    match controllers::decode(c).ok()? {
        ControllerBody::Tree(t) => Some(t),
        _ => None,
    }
}

/// The node named `name` (case-insensitive) of a scene.
fn node_named(scene: &Scene, name: &str) -> Option<ObjectId> {
    scene
        .nodes
        .iter()
        .find(|n| {
            scene
                .names
                .get(&n.id)
                .is_some_and(|s| s.eq_ignore_ascii_case(name))
        })
        .map(|n| n.id)
}

/// The first `ParticleGenerator` tree of a node.
fn generator(scene: &Scene, node: ObjectId) -> Option<PropertyTree> {
    scene
        .controllers_of(node)
        .filter(|c| c.class == "ParticleGenerator")
        .find_map(tree_of)
}

/// `@LightningNN` of the particle library → its object particle's node in the materials
/// library (a light with three sprite children).
fn lightning_effect(particles: &Scene, materials: &Scene, name: &str) -> Option<LightningEffect> {
    let node = node_named(particles, name)?;
    let g = generator(particles, node)?;
    let object = g
        .get("ObjectParticles")
        .and_then(Value::as_array)?
        .first()?
        .clone();
    let target = object.get("Object").and_then(Value::as_id)?;
    let life_s = object
        .get("Life")
        .and_then(Value::as_floats)
        .and_then(|v| v.first().copied())
        .unwrap_or(0.0);
    let light_node = materials.node(target)?;
    let (light_color, light_intensity, light_range) = match &light_node.kind {
        NodeKind::Light(l) => {
            // Stored (unused, B, G, R): the stock sun light reads warm white, the packs'
            // distress flare red.
            let [_, b, g, r] = l.color;
            (
                Vec3::new(f32::from(r), f32::from(g), f32::from(b)) / 255.0,
                l.intensity,
                l.range,
            )
        }
        _ => (Vec3::ONE, 1.0, None),
    };
    let flicker = materials
        .controllers_of(target)
        .find_map(|c| match controllers::decode(c).ok()? {
            ControllerBody::Track(t) => match t.keys {
                TrackKeys::Scalar(keys) => Some(keys.iter().map(|k| (k.time, k.value)).collect()),
                _ => None,
            },
            _ => None,
        })
        .unwrap_or_default();
    let mut e = LightningEffect {
        name: name.to_string(),
        life_s,
        light_color,
        light_intensity,
        light_range,
        flicker,
        bolt: None,
        sky_glow: None,
        water_glow: None,
    };
    for child in materials.children(target) {
        let child_name = materials.names.get(&child.id).cloned().unwrap_or_default();
        let Some(sprite) = flash_sprite(materials, child.id, &child_name) else {
            continue;
        };
        let lower = child_name.to_ascii_lowercase();
        if lower.contains("sky") {
            e.sky_glow = Some(sprite);
        } else if lower.contains("water") {
            e.water_glow = Some(sprite);
        } else {
            e.bolt = Some(sprite);
        }
    }
    Some(e)
}

fn flash_sprite(lib: &Scene, node: ObjectId, name: &str) -> Option<FlashSprite> {
    let g = generator(lib, node)?;
    let b = g
        .get("BitmapParticles")
        .and_then(Value::as_array)?
        .first()?
        .clone();
    let f = |p: &str| b.path(p).and_then(Value::as_number).unwrap_or(0.0) as f32;
    let scale = g
        .get("GlobalScale.SizeScale")
        .and_then(Value::as_number)
        .unwrap_or(1.0) as f32;
    let (texture_name, texture) = b
        .get("Material")
        .and_then(Value::as_id)
        .and_then(|id| lib.material(id))
        .and_then(|m| m.texture.as_ref())
        .map(|t| {
            let img = t
                .embedded
                .as_deref()
                .and_then(|bytes| tga::decode(bytes).ok())
                .map(RgbaImage::from);
            (t.name.clone(), img)
        })
        .unwrap_or_default();
    Some(FlashSprite {
        node: name.to_string(),
        texture,
        texture_name,
        size: f("Size.Size") * scale,
        aspect: f("Size.AspectRatio"),
        size_curve: curve(b.path("Size.OverLife")),
        opacity: f("Opacity.Opacity"),
        opacity_variation: f("Opacity.Variation"),
        opacity_curve: curve(b.path("Opacity.OverLife")),
        life_s: b
            .get("Life")
            .and_then(Value::as_floats)
            .and_then(|v| v.first().copied())
            .unwrap_or(0.0),
        emit_s: g.get("LifeTime").and_then(Value::as_number).unwrap_or(0.0) as f32,
        rate: f("Creation.Rate"),
        max_particles: f("MaxParticles").max(0.0) as u32,
        ref_point: b
            .get("RefPoint")
            .and_then(Value::as_vec2)
            .unwrap_or([0.5, 0.5]),
        alignment: b.get("Alignement").and_then(Value::as_i32).unwrap_or(0),
        additive: b.get("Blending").and_then(Value::as_i32) == Some(1),
    })
}

/// The `OverLife` keys (share of the life, factor) up to the first at the life's end (the
/// rest of the six stored keys are unused, as in the other particle readers).
fn curve(v: Option<&Value>) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    for k in v.and_then(Value::as_array).unwrap_or(&[]) {
        let Some([t, f]) = k.as_vec2() else { break };
        out.push((t, f));
        if t >= 1.0 {
            break;
        }
    }
    out
}

/// Linear interpolation through keys sorted by time, clamped at the ends (1 without keys).
pub fn curve_at(keys: &[(f32, f32)], t: f32) -> f32 {
    if keys.is_empty() {
        return 1.0;
    }
    crate::sky::piecewise(keys, t)
}

fn srgb(v: &Value) -> Option<Vec3> {
    let c = v.as_rgba().map(|c| c.0).or_else(|| v.as_u32())?;
    let [r, g, b, _] = c.to_be_bytes();
    Some(Vec3::new(f32::from(r), f32::from(g), f32::from(b)) / 255.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_stop_at_the_end_of_life() {
        let keys = Value::Array(vec![
            Value::Floats(vec![0.0, 0.0]),
            Value::Floats(vec![0.011, 1.0]),
            Value::Floats(vec![1.0, 1.0]),
            Value::Floats(vec![0.016, 1.5]),
        ]);
        let c = curve(Some(&keys));
        assert_eq!(c, vec![(0.0, 0.0), (0.011, 1.0), (1.0, 1.0)]);
        assert_eq!(curve_at(&c, 0.5), 1.0);
        assert!((curve_at(&c, 0.0055) - 0.5).abs() < 1e-4);
        assert_eq!(curve_at(&[], 0.3), 1.0);
    }

    fn schedule() -> LightningData {
        let effect = LightningEffect {
            name: "e".into(),
            life_s: 0.5,
            light_color: Vec3::ONE,
            light_intensity: 1.0,
            light_range: None,
            flicker: Vec::new(),
            bolt: None,
            sky_glow: None,
            water_glow: None,
        };
        LightningData {
            height: 20.0,
            distance: (120.0, 180.0),
            interval_s: (10.0, 20.0),
            effects: vec![effect.clone(), effect],
            effect_names: Vec::new(),
        }
    }

    #[test]
    fn lightning_schedule_is_deterministic_and_spaced() {
        let d = schedule();
        let a: Vec<_> = (0..200).filter_map(|c| d.strike(7, c, 1.0)).collect();
        let b: Vec<_> = (0..200).filter_map(|c| d.strike(7, c, 1.0)).collect();
        assert_eq!(a, b);
        assert_eq!(a.len(), 200, "a full storm strikes in every cell");
        for w in a.windows(2) {
            let gap = w[1].start_s - w[0].start_s;
            assert!((10.0..=20.0).contains(&gap), "gap {gap}");
        }
        for s in &a {
            assert!((120.0..=180.0).contains(&s.distance));
            assert_eq!(s.height, 20.0);
        }
        // Another seed, other strikes; no storm, none.
        assert_ne!(a[0], d.strike(8, 0, 1.0).unwrap());
        assert!((0..50).all(|c| d.strike(7, c, 0.0).is_none()));
        let half = (0..400).filter(|&c| d.strike(7, c, 0.5).is_some()).count();
        assert!((150..250).contains(&half), "{half}");
    }

    #[test]
    fn strikes_are_found_by_time_whatever_the_steps() {
        let d = schedule();
        let s = d.strike(3, 5, 1.0).unwrap();
        let (lit, age) = d.strike_at(3, s.start_s + 0.1, 1.0).unwrap();
        assert_eq!(lit, s);
        assert!((age - 0.1).abs() < 1e-4);
        assert!(d.strike_at(3, s.start_s + 0.6, 1.0).is_none());
        // Fine steps and one coarse step find the same strikes.
        let fine: Vec<_> = (0..1000)
            .flat_map(|k| d.strikes_between(3, f64::from(k) * 0.1, f64::from(k + 1) * 0.1, 1.0))
            .collect();
        assert_eq!(fine, d.strikes_between(3, 0.0, 100.0, 1.0));
    }

    #[test]
    fn flicker_follows_the_track() {
        let e = LightningEffect {
            name: "@L".into(),
            life_s: 0.2,
            light_color: Vec3::ONE,
            light_intensity: 1.0,
            light_range: None,
            flicker: vec![(0.0, 1.2), (0.1, 1.0)],
            bolt: None,
            sky_glow: None,
            water_glow: None,
        };
        assert!((e.intensity_at(0.05) - 1.1).abs() < 1e-5);
        assert_eq!(e.intensity_at(5.0), 1.0);
        // The track is the intensity itself, not a factor on it.
        let bright = LightningEffect {
            light_intensity: 1.2,
            ..e
        };
        assert!((bright.intensity_at(0.0) - 1.2).abs() < 1e-5);
        assert!((bright.intensity_at(0.05) - 1.1).abs() < 1e-5);
        let still = LightningEffect {
            flicker: Vec::new(),
            ..bright
        };
        assert_eq!(still.intensity_at(0.05), 1.2);
    }
}
