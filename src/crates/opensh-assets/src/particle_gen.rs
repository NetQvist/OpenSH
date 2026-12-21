//! Particle generators of the data (`notes/formats/controllers/dat-effects.md`,
//! "ParticleGenerator" and "Generator reader"): the typed values of a `ParticleGenerator`,
//! `FastParticleGenerator` or `TrailParticleGenerator` body, and the effects of the particle
//! library (a node and the generators on it and below it) that the units' and weapons' effect
//! links name.
//!
//! The values are the data's as read (seconds, the data's sizes and speeds); only the
//! emission direction is turned into the engine frame ([`crate::frame::direction`]). What
//! they mean on screen is decided where they are used (`opensh_fxdata::data_effects`).

use glam::Vec3;
use opensh_formats::container::ObjectId;
use opensh_formats::controllers::{self, PropertyTree, Value};
use opensh_formats::scene::{Controller, Scene};

use crate::frame;

/// The particle library: the effects the units, weapons and rooms link to.
pub const PARTICLE_LIBRARY: &str = "data/Library/particles.dat";

/// The material library some generators' bitmaps name their materials in.
pub const MATERIAL_LIBRARY: &str = "data/Library/Materials.dat";

/// A curve over a particle's life: `(share of the life, factor)` keys rising in time.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Curve(pub Vec<[f32; 2]>);

impl Curve {
    /// The `OverLife` keys up to the first at the life's end (the data's six slots end in
    /// `(1, 1)` padding after it; Likely, `dat-effects.md`).
    pub fn from_value(v: Option<&Value>) -> Self {
        let mut keys = Vec::new();
        for k in v.and_then(Value::as_array).unwrap_or(&[]) {
            let Some([t, f]) = k.as_vec2() else { break };
            if !(t.is_finite() && f.is_finite()) {
                break;
            }
            keys.push([t, f]);
            if t >= 1.0 {
                break;
            }
        }
        Self(keys)
    }

    /// The factor at share `t` of the life: linear between the keys, the end keys' beyond
    /// them; 1 without keys.
    pub fn at(&self, t: f32) -> f32 {
        let k = &self.0;
        match k.len() {
            0 => 1.0,
            _ if t <= k[0][0] => k[0][1],
            n if t >= k[n - 1][0] => k[n - 1][1],
            _ => k
                .windows(2)
                .find(|w| t <= w[1][0])
                .map_or(k[k.len() - 1][1], |w| {
                    let span = (w[1][0] - w[0][0]).max(1e-6);
                    w[0][1] + (w[1][1] - w[0][1]) * (t - w[0][0]) / span
                }),
        }
    }

    /// The largest factor (1 without keys).
    pub fn max(&self) -> f32 {
        if self.0.is_empty() {
            return 1.0;
        }
        self.0
            .iter()
            .map(|k| k[1])
            .fold(f32::NEG_INFINITY, f32::max)
    }

    /// The keys, or `[(0, 1)]` when there are none.
    pub fn keys(&self) -> Vec<[f32; 2]> {
        if self.0.is_empty() {
            vec![[0.0, 1.0]]
        } else {
            self.0.clone()
        }
    }
}

/// How a bitmap's sprites are blended (`Blending`; Likely, `dat-effects.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Blending {
    /// 0: blended by the texture's alpha (smoke, spray, foam, bubbles).
    #[default]
    Alpha,
    /// 1: added (fire, flashes, glows; the `*_add` textures).
    Additive,
}

/// The generator's scales on its bitmaps (`GlobalScale`; 1 where the data has none).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlobalScale {
    pub life: f32,
    pub density: f32,
    pub velocity: f32,
    pub weight: f32,
    pub size: f32,
    pub spin: f32,
    /// `OpacityScale` (the packs' bodies; 1 in stock).
    pub opacity: f32,
    /// `Distance` (the packs' bodies): where the far scale starts to apply.
    pub distance: Option<f32>,
}

impl Default for GlobalScale {
    fn default() -> Self {
        Self {
            life: 1.0,
            density: 1.0,
            velocity: 1.0,
            weight: 1.0,
            size: 1.0,
            spin: 1.0,
            opacity: 1.0,
            distance: None,
        }
    }
}

/// The far scale of the packs' generators (`GlobalScaleFar`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FarScale {
    pub distance: f32,
    pub density: f32,
    pub opacity: f32,
}

/// A bitmap's flip-book (`SequenceParameters`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sequence {
    pub run: i32,
    pub frames: u32,
    pub x_tiles: u32,
    pub y_tiles: u32,
    pub fps: f32,
}

/// One bitmap (sprite) emitter of a generator (`BitmapParticles[]`), as stored (without
/// the generator's [`GlobalScale`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GenBitmap {
    pub name: String,
    pub blending: Blending,
    /// The bitmap's material (in the particle or material library).
    pub material: Option<ObjectId>,
    pub max_particles: u32,
    /// Life (s) and its ± variation.
    pub life: [f32; 2],
    /// Particles a second, its variation and its factor over the generator's life.
    pub rate: f32,
    pub rate_variation: f32,
    pub rate_curve: Curve,
    pub aspect: f32,
    pub size: f32,
    pub size_variation: f32,
    pub size_curve: Curve,
    /// Start direction (engine frame, `Velocity.SpeedDirection`), speed, its variation and
    /// its factor over the life.
    pub direction: Vec3,
    pub speed: f32,
    pub speed_variation: f32,
    pub speed_curve: Curve,
    pub drag: f32,
    /// Share of gravity (negative: rising), its variation and its factor over the life.
    pub weight: f32,
    pub weight_variation: f32,
    pub weight_curve: Curve,
    pub opacity: f32,
    pub opacity_variation: f32,
    pub opacity_curve: Curve,
    /// Spin (degrees) and its ± variation.
    pub spin_angle: f32,
    pub spin_variation: f32,
    /// `Color` keys: share of the life and `[r, g, b, a]`.
    pub colours: Vec<(f32, [u8; 4])>,
    /// The `Color` keys' third value where they have one (`FastParticleGenerator`, which
    /// has no `Opacity.OverLife`): `(share, opacity)`, up to the first key at the life's
    /// end. *Likely* the opacity over the life (fade-ins and -outs of the burning oil and
    /// smoke generators, `notes/formats/controllers/dat-effects-reader.md`).
    pub colour_opacity: Curve,
    /// `GlobalColorScale` read as an `f32` (0: unset, 1).
    pub colour_scale: f32,
    pub wind_coef: f32,
    pub inertia_coef: f32,
    /// `TimeToStart` (s) and its variation (the 1001 revision; 0 elsewhere).
    pub time_to_start: [f32; 2],
    pub sequence: Sequence,
    pub alignment: i32,
}

impl GenBitmap {
    /// The colour at share `t` of the life (`[r, g, b]` 0 … 1, display values): the keys
    /// up to the life's end, linear between them; white without keys.
    pub fn colour_at(&self, t: f32) -> [f32; 3] {
        let keys: Vec<(f32, [f32; 3])> = self
            .colours
            .iter()
            .take_while(|(at, _)| at.is_finite())
            .map(|(at, c)| (*at, [c[0], c[1], c[2]].map(|v| f32::from(v) / 255.0)))
            .collect();
        let Some(first) = keys.first() else {
            return [1.0; 3];
        };
        if keys.len() == 1 || t <= first.0 {
            return first.1;
        }
        for w in keys.windows(2) {
            if t <= w[1].0 {
                let s = ((t - w[0].0) / (w[1].0 - w[0].0).max(1e-6)).clamp(0.0, 1.0);
                return [0, 1, 2].map(|i| w[0].1[i] + (w[1].1[i] - w[0].1[i]) * s);
            }
        }
        keys[keys.len() - 1].1
    }

    /// The first colour key (`[r, g, b]` 0 … 1; white without keys).
    pub fn first_colour(&self) -> [f32; 3] {
        self.colours.first().map_or([1.0; 3], |(_, c)| {
            [c[0], c[1], c[2]].map(|v| f32::from(v) / 255.0)
        })
    }
}

/// The class of a generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GenKind {
    #[default]
    Particle,
    Fast,
    Trail,
}

/// A particle generator (`ParticleGenerator`, `FastParticleGenerator`,
/// `TrailParticleGenerator`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParticleGen {
    pub kind: GenKind,
    /// The generator's own life (s; 0: as long as its effect).
    pub life_time: f32,
    /// 0 runs once, 1 repeats while its effect plays (Likely), 2 Unknown.
    pub run_mode: i32,
    /// `IsDensityModifierActive`: the graphics particle-density setting thins this
    /// generator. True without the flag (*guess*: as every generator was thinned before the
    /// flag was read); false on the halos, flashes and flat patches on the sea (stock 19 of
    /// the particle library's 112 generators, OAE 2, GWX none).
    pub density_modifier: bool,
    pub emission_area: [f32; 2],
    pub global: GlobalScale,
    pub far: Option<FarScale>,
    pub bitmaps: Vec<GenBitmap>,
}

impl ParticleGen {
    /// The generator of a controller, if it is one and decodes.
    pub fn of_controller(c: &Controller) -> Option<Self> {
        let kind = match c.class.as_str() {
            "ParticleGenerator" => GenKind::Particle,
            "FastParticleGenerator" => GenKind::Fast,
            "TrailParticleGenerator" => GenKind::Trail,
            _ => return None,
        };
        let body = controllers::decode(c).ok()?;
        Some(Self::from_tree(body.tree()?, kind))
    }

    /// The generator of a decoded body.
    pub fn from_tree(tree: &PropertyTree, kind: GenKind) -> Self {
        let num = |path: &str| tree.number(path).map(|v| v as f32);
        let scale = |path: &str| num(path).filter(|v| v.is_finite()).unwrap_or(1.0);
        let global = GlobalScale {
            life: scale("GlobalScale.LifeScale"),
            density: scale("GlobalScale.DensityScale"),
            velocity: scale("GlobalScale.VelocityScale"),
            weight: scale("GlobalScale.WeightScale"),
            size: scale("GlobalScale.SizeScale"),
            spin: scale("GlobalScale.SpinScale"),
            opacity: scale("GlobalScale.OpacityScale"),
            distance: num("GlobalScale.Distance"),
        };
        let far = match (
            num("GlobalScaleFar.Distance"),
            num("GlobalScaleFar.DensityScale"),
            num("GlobalScaleFar.OpacityScale"),
        ) {
            (Some(distance), Some(density), opacity) => Some(FarScale {
                distance,
                density,
                opacity: opacity.unwrap_or(1.0),
            }),
            _ => None,
        };
        let bitmaps = tree
            .get("BitmapParticles")
            .and_then(Value::as_array)
            .unwrap_or(&[])
            .iter()
            .map(bitmap)
            .collect();
        Self {
            kind,
            life_time: num("LifeTime").unwrap_or(0.0),
            run_mode: num("RunMode").map_or(0, |v| v as i32),
            density_modifier: tree
                .get("IsDensityModifierActive")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            emission_area: tree
                .get("EmissionArea")
                .and_then(Value::as_vec2)
                .unwrap_or([0.0; 2]),
            global,
            far,
            bitmaps,
        }
    }
}

fn bitmap(b: &Value) -> GenBitmap {
    let num = |path: &str| {
        b.path(path)
            .and_then(Value::as_number)
            .map_or(0.0, |v| v as f32)
    };
    let pair = |path: &str| {
        b.path(path)
            .and_then(|v| v.as_floats())
            .map_or([0.0; 2], |f| {
                [
                    f.first().copied().unwrap_or(0.0),
                    f.get(1).copied().unwrap_or(0.0),
                ]
            })
    };
    let curve = |path: &str| Curve::from_value(b.path(path));
    let colours = match b.get("Color") {
        Some(Value::Raw(bytes)) => raw_colours(bytes),
        c => c
            .and_then(Value::as_array)
            .unwrap_or(&[])
            .iter()
            .filter_map(|k| match k {
                Value::Tuple(v) if v.len() >= 2 => {
                    Some((v[0].as_f32()?, v[1].as_rgba()?.components()))
                }
                _ => None,
            })
            .collect(),
    };
    let colour_opacity = Curve(
        b.get("Color")
            .and_then(Value::as_array)
            .unwrap_or(&[])
            .iter()
            .map_while(|k| match k {
                Value::Tuple(v) if v.len() >= 3 => Some([v[0].as_f32()?, v[2].as_f32()?]),
                _ => None,
            })
            .scan(false, |ended, k| {
                // The keys up to the first at the life's end (padding after it).
                (!*ended).then(|| {
                    *ended = k[0] >= 1.0;
                    k
                })
            })
            .collect(),
    );
    let colour_scale = b
        .get("GlobalColorScale")
        .and_then(Value::as_rgba)
        .map(|c| f32::from_bits(c.0))
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(1.0);
    GenBitmap {
        name: b
            .get("Name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim_end_matches('\0')
            .to_string(),
        blending: if num("Blending") as i32 == 1 {
            Blending::Additive
        } else {
            Blending::Alpha
        },
        material: b
            .get("Material")
            .and_then(Value::as_id)
            .filter(|id| *id != ObjectId::NONE),
        max_particles: num("MaxParticles").max(0.0) as u32,
        life: pair("Life"),
        rate: num("Creation.Rate"),
        rate_variation: num("Creation.Variation"),
        rate_curve: curve("Creation.OverLife"),
        aspect: num("Size.AspectRatio"),
        size: num("Size.Size"),
        size_variation: num("Size.Variation"),
        size_curve: curve("Size.OverLife"),
        direction: b
            .path("Velocity.SpeedDirection")
            .and_then(Value::as_vec3)
            .map_or(Vec3::Y, frame::direction),
        speed: num("Velocity.Velocity"),
        speed_variation: num("Velocity.Variation"),
        speed_curve: curve("Velocity.OverLife"),
        drag: num("Velocity.Drag"),
        weight: num("Weight.Weight"),
        weight_variation: num("Weight.Variation"),
        weight_curve: curve("Weight.OverLife"),
        opacity: num("Opacity.Opacity"),
        opacity_variation: num("Opacity.Variation"),
        opacity_curve: curve("Opacity.OverLife"),
        spin_angle: num("Spin.SpinAngle"),
        spin_variation: num("Spin.Variation"),
        colours,
        colour_opacity,
        colour_scale,
        wind_coef: num("WindCoef"),
        inertia_coef: num("InertiaCoef"),
        time_to_start: pair("TimeToStart"),
        sequence: Sequence {
            run: num("SequenceParameters.Run") as i32,
            frames: num("SequenceParameters.Frames").max(0.0) as u32,
            x_tiles: num("SequenceParameters.XTiles").max(0.0) as u32,
            y_tiles: num("SequenceParameters.YTiles").max(0.0) as u32,
            fps: num("SequenceParameters.FPS"),
        },
        alignment: num("Alignement") as i32,
    }
}

/// `Color` keys the controller decoder left as bytes: 12-byte records of a size word, the
/// key's share (`f32`) and its colour (`0xRRGGBBAA`, little-endian). OAE's and GWX's oil
/// spots have one such list (a record's size word reads 10 where its neighbours read 8);
/// its other records match the generator's sibling bitmaps' decoded keys (*Likely*).
fn raw_colours(bytes: &[u8]) -> Vec<(f32, [u8; 4])> {
    if !bytes.len().is_multiple_of(12) {
        return Vec::new();
    }
    bytes
        .chunks_exact(12)
        .map_while(|r| {
            let t = f32::from_le_bytes([r[4], r[5], r[6], r[7]]);
            let c = u32::from_le_bytes([r[8], r[9], r[10], r[11]]).to_be_bytes();
            t.is_finite().then_some((t, c))
        })
        .collect()
}

/// A generator of an effect, with the node it sits on.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectGen {
    /// The node carrying it.
    pub node: ObjectId,
    pub node_name: String,
    /// The node's offset from the effect's root (engine frame, metres).
    pub offset: Vec3,
    /// Depth below the effect's root (0: the root itself).
    pub depth: u32,
    pub generator: ParticleGen,
}

/// The generators of the effect at `root` of `scene` (the particle library): the root's and
/// every descendant's, depth first, in file order.
pub fn effect(scene: &Scene, root: ObjectId) -> Vec<EffectGen> {
    let mut out = Vec::new();
    let mut todo = vec![(root, Vec3::ZERO, 0u32)];
    while let Some((id, offset, depth)) = todo.pop() {
        let name = scene.name(id).unwrap_or("").to_string();
        for c in scene.controllers_of(id) {
            if let Some(generator) = ParticleGen::of_controller(c) {
                out.push(EffectGen {
                    node: id,
                    node_name: name.clone(),
                    offset,
                    depth,
                    generator,
                });
            }
        }
        let children: Vec<_> = scene
            .children(id)
            .map(|n| (n.id, offset + frame::point(n.translation), depth + 1))
            .collect();
        todo.extend(children.into_iter().rev());
    }
    out
}

/// True when the effect at `root` is the one seen under water (its `VisibleUnderWater`
/// controller's `Under`; `dat-effects.md`, "Generator reader": the depth charge's blast has it).
pub fn under_water(scene: &Scene, root: ObjectId) -> bool {
    scene
        .controllers_of(root)
        .filter(|c| c.class == "VisibleUnderWater")
        .filter_map(|c| controllers::decode(c).ok())
        .any(|b| {
            b.tree()
                .and_then(|t| t.get("Under"))
                .and_then(Value::as_bool)
                .unwrap_or(false)
        })
}

/// An `EffectChoices` record (`notes/formats/controllers/dat-effects.md`): the effect is
/// swapped for `alternative` (nothing when the link is empty) when it starts below
/// `height` (`under`) or above it (not `under`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChoiceRecord {
    /// `Water.Under`.
    pub under: bool,
    /// `Water.Height`, in the data's length unit (0 or 5 in all three sets).
    pub height: f32,
    /// `Water.Alternative` (`None`: the link is empty).
    pub alternative: Option<ObjectId>,
}

impl ChoiceRecord {
    /// The record of a decoded `EffectChoices` body (`None` without a finite height).
    pub fn from_tree(tree: &PropertyTree) -> Option<Self> {
        let height = tree
            .number("Water.Height")
            .map(|v| v as f32)
            .filter(|v| v.is_finite())?;
        Some(Self {
            under: tree
                .get("Water.Under")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            height,
            alternative: tree
                .get("Water.Alternative")
                .and_then(Value::as_id)
                .filter(|id| !id.is_none()),
        })
    }
}

/// The `EffectChoices` record on `node`, if it has one that decodes.
pub fn choice(scene: &Scene, node: ObjectId) -> Option<ChoiceRecord> {
    scene
        .controllers_of(node)
        .filter(|c| c.class == "EffectChoices")
        .filter_map(|c| controllers::decode(c).ok())
        .find_map(|b| b.tree().and_then(ChoiceRecord::from_tree))
}

/// A `ScalableParticleEffect` record (`notes/formats/controllers/dat-effects.md`): how the
/// generators at and below its node grow with a source value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScalableRecord {
    /// `EmissionArea` at full scale: the disc's radius (data unit) and the cone's half-angle
    /// (degrees).
    pub emission_area: [f32; 2],
    /// `GlobalScale`: the factors on the generators' own values at full scale (1 where the
    /// record has none).
    pub global: GlobalScale,
    /// `Scale`: the factor on the source value (0 or 1 in all three sets).
    pub scale: f32,
    /// `MoveTo`: the node the effect is pulled towards (`None`: the link is empty).
    pub move_to: Option<ObjectId>,
}

impl ScalableRecord {
    /// The record of a decoded `ScalableParticleEffect` body.
    pub fn from_tree(tree: &PropertyTree) -> Self {
        let num = |path: &str| {
            tree.number(path)
                .map(|v| v as f32)
                .filter(|v| v.is_finite())
        };
        let factor = |path: &str| num(path).unwrap_or(1.0);
        Self {
            emission_area: tree
                .get("EmissionArea")
                .and_then(Value::as_vec2)
                .filter(|a| a.iter().all(|v| v.is_finite()))
                .unwrap_or([0.0; 2]),
            global: GlobalScale {
                life: factor("GlobalScale.LifeScale"),
                density: factor("GlobalScale.DensityScale"),
                velocity: factor("GlobalScale.VelocityScale"),
                weight: factor("GlobalScale.WeightScale"),
                size: factor("GlobalScale.SizeScale"),
                spin: factor("GlobalScale.SpinScale"),
                ..GlobalScale::default()
            },
            scale: num("Scale").unwrap_or(1.0),
            move_to: tree
                .get("MoveTo")
                .and_then(Value::as_id)
                .filter(|id| !id.is_none()),
        }
    }
}

/// The `ScalableParticleEffect` record on `node`, if it has one that decodes.
pub fn scalable(scene: &Scene, node: ObjectId) -> Option<ScalableRecord> {
    scene
        .controllers_of(node)
        .filter(|c| c.class == "ScalableParticleEffect")
        .filter_map(|c| controllers::decode(c).ok())
        .find_map(|b| b.tree().map(ScalableRecord::from_tree))
}

/// The nodes of the effect at `root` of `scene`, depth first in file order as [`effect`]
/// walks them: each node's id, its offset from the root (engine frame, metres)
/// and its parent within the effect (`None` for the root).
pub fn effect_nodes(scene: &Scene, root: ObjectId) -> Vec<(ObjectId, Vec3, Option<ObjectId>)> {
    let mut out = Vec::new();
    let mut todo = vec![(root, Vec3::ZERO, None)];
    while let Some((id, offset, parent)) = todo.pop() {
        out.push((id, offset, parent));
        let children: Vec<_> = scene
            .children(id)
            .map(|n| (n.id, offset + frame::point(n.translation), Some(id)))
            .collect();
        todo.extend(children.into_iter().rev());
    }
    out
}

/// The generators of the effect named `name` in `scene` (empty when it has no such node).
pub fn effect_by_name(scene: &Scene, name: &str) -> Vec<EffectGen> {
    scene
        .node_by_name(name)
        .map(|n| effect(scene, n.id))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_keys_from_raw_bytes_and_opacity_from_their_third_value() {
        // The packs' undecoded list: (0, #0a0a0a), (0.005, #0a0a0a), size word 10 kept.
        let mut raw = Vec::new();
        for (size, t, c) in [(8u32, 0.0f32, 0x0a0a_0a00u32), (10, 0.005, 0x0a0a_0a00)] {
            raw.extend_from_slice(&size.to_le_bytes());
            raw.extend_from_slice(&t.to_le_bytes());
            raw.extend_from_slice(&c.to_le_bytes());
        }
        assert_eq!(
            raw_colours(&raw),
            vec![(0.0, [10, 10, 10, 0]), (0.005, [10, 10, 10, 0])]
        );
        assert!(raw_colours(&raw[..13]).is_empty());
        // A fast generator's keys carry an opacity: kept up to the first key at the end.
        let key = |t: f32, o: f32| {
            Value::Tuple(vec![
                Value::Float(t),
                Value::Rgba(opensh_formats::controllers::Rgba(0xff80_4000)),
                Value::Float(o),
            ])
        };
        let b = bitmap(&Value::Struct(vec![
            opensh_formats::controllers::Property {
                name: "Color".into(),
                value: Value::Array(vec![
                    key(0.0, 1.0),
                    key(0.2, 0.7),
                    key(1.0, 1.0),
                    key(1.0, 0.0),
                ]),
            },
        ]));
        assert_eq!(b.colour_opacity.0, vec![[0.0, 1.0], [0.2, 0.7], [1.0, 1.0]]);
        assert_eq!(b.colours[0].1, [0xff, 0x80, 0x40, 0x00]);
    }

    #[test]
    fn a_curve_ends_at_the_first_key_at_the_life_s_end() {
        let keys = |k: &[[f32; 2]]| {
            Value::Array(k.iter().map(|&[a, b]| Value::Floats(vec![a, b])).collect())
        };
        let c = Curve::from_value(Some(&keys(&[
            [0.0, 1.0],
            [0.5, 3.0],
            [1.0, 2.0],
            [1.0, 1.0],
        ])));
        assert_eq!(c.0.len(), 3);
        assert_eq!(c.at(0.25), 2.0);
        assert_eq!(c.at(0.75), 2.5);
        assert_eq!(c.at(2.0), 2.0);
        assert_eq!(c.max(), 3.0);
        assert_eq!(Curve::default().at(0.3), 1.0);
        assert_eq!(Curve::default().max(), 1.0);
    }

    fn tree(class: &str, props: Vec<(&str, Value)>) -> PropertyTree {
        use opensh_formats::controllers::Property;
        PropertyTree {
            class: class.into(),
            properties: props
                .into_iter()
                .map(|(name, value)| Property {
                    name: name.into(),
                    value,
                })
                .collect(),
            diagnostics: Vec::new(),
        }
    }

    fn strukt(props: Vec<(&str, Value)>) -> Value {
        use opensh_formats::controllers::Property;
        Value::Struct(
            props
                .into_iter()
                .map(|(name, value)| Property {
                    name: name.into(),
                    value,
                })
                .collect(),
        )
    }

    #[test]
    fn effect_choices_and_strength_records_are_read() {
        let water = |under: bool, height: f32, alt: u64| {
            tree(
                "EffectChoices",
                vec![(
                    "Water",
                    strukt(vec![
                        ("Under", Value::Bool(under)),
                        ("Height", Value::Float(height)),
                        ("Alternative", Value::Id(ObjectId(alt))),
                    ]),
                )],
            )
        };
        let c = ChoiceRecord::from_tree(&water(true, 0.0, 7)).unwrap();
        assert_eq!(
            c,
            ChoiceRecord {
                under: true,
                height: 0.0,
                alternative: Some(ObjectId(7)),
            }
        );
        // An empty link plays nothing.
        let c = ChoiceRecord::from_tree(&water(false, 5.0, 0)).unwrap();
        assert!(!c.under && c.height == 5.0 && c.alternative.is_none());
        assert_eq!(
            ChoiceRecord::from_tree(&water(true, f32::NAN, 7)),
            None,
            "no usable height"
        );
        let s = ScalableRecord::from_tree(&tree(
            "ScalableParticleEffect",
            vec![
                ("EmissionArea", Value::Floats(vec![0.5, 45.0])),
                (
                    "GlobalScale",
                    strukt(vec![
                        ("LifeScale", Value::Float(2.0)),
                        ("SizeScale", Value::Float(4.0)),
                    ]),
                ),
                ("MoveTo", Value::Id(ObjectId(0))),
                ("Scale", Value::Float(1.0)),
            ],
        ));
        assert_eq!(s.emission_area, [0.5, 45.0]);
        assert_eq!(
            (s.global.life, s.global.size, s.global.density),
            (2.0, 4.0, 1.0)
        );
        assert_eq!((s.scale, s.move_to), (1.0, None));
    }

    #[test]
    fn the_density_flag_is_read_and_defaults_to_thinned() {
        let generator = |flag: Option<bool>| {
            let props = flag
                .map(|f| vec![("IsDensityModifierActive", Value::Bool(f))])
                .unwrap_or_default();
            ParticleGen::from_tree(&tree("ParticleGenerator", props), GenKind::Particle)
        };
        assert!(generator(Some(true)).density_modifier);
        assert!(!generator(Some(false)).density_modifier);
        assert!(generator(None).density_modifier);
    }

    #[test]
    fn colours_blend_between_their_keys() {
        let b = GenBitmap {
            colours: vec![(0.0, [255, 0, 0, 0]), (1.0, [0, 0, 255, 0])],
            ..GenBitmap::default()
        };
        let c = b.colour_at(0.5);
        assert!((c[0] - 0.5).abs() < 1e-3 && (c[2] - 0.5).abs() < 1e-3);
        assert_eq!(b.first_colour(), [1.0, 0.0, 0.0]);
        assert_eq!(GenBitmap::default().colour_at(0.4), [1.0; 3]);
    }
}
