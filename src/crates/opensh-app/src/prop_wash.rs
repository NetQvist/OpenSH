//! The propeller wash under water from the data (`documentation/rendering/propeller-wash.md`,
//! "Propeller wash"): the particle library's `#Propeller_wake` generator
//! (`notes/formats/controllers/dat-effects.md`, "Propeller wash") gives each bitmap's rate,
//! life, size and its curve, opacity and its curve, colour, rise and spin, and its texture
//! ([`crate::sinking::SPRITES`], the sprites `EffectSprite::Wash`). Without it the renderer
//! keeps its procedural bubbles.

use glam::{Vec2, Vec3};
use opensh_assets::frame::UNIT_METRES;
use opensh_assets::{AssetCache, frame};
use opensh_formats::controllers::{self, PropertyTree, Value};
use opensh_render::{PropWash, Renderer, WASH_BITMAPS, WashBitmap, WashFade};
use opensh_vfs::Vfs;

use crate::sinking::PARTICLE_LIBRARY;

/// The particle library's propeller wash generator (no unit file links it: the screws
/// carry it).
pub const PROPELLER_WAKE: &str = "#Propeller_wake";

/// Reads the propeller wash and hands it to `renderer` (its textures go with the data
/// sprites). Returns whether the data had it.
pub fn apply(vfs: &Vfs, renderer: &mut Renderer) -> bool {
    let mut cache = AssetCache::new();
    let wash = read(vfs, &mut cache);
    if let Some(w) = &wash {
        tracing::info!(
            "propeller wash: {} bitmaps, {:.0} particles/s, life {:.2?} s",
            w.bitmaps.len(),
            w.bitmaps.iter().map(|b| b.rate).sum::<f32>(),
            w.bitmaps.iter().map(|b| b.life).collect::<Vec<_>>()
        );
    }
    let found = wash.is_some();
    renderer.set_propeller_wash(wash);
    found
}

/// The [`PROPELLER_WAKE`] generator of the data set, if it has it.
pub fn read(vfs: &Vfs, cache: &mut AssetCache) -> Option<PropWash> {
    let scene = cache.scene(vfs, PARTICLE_LIBRARY).ok()?;
    let node = scene.node_by_name(PROPELLER_WAKE)?;
    let body = scene
        .controllers_of(node.id)
        .filter(|c| c.class.ends_with("ParticleGenerator"))
        .find_map(|c| controllers::decode(c).ok())?;
    from_tree(body.tree()?)
}

/// The wash from a generator's property tree.
///
/// - rate `Creation.Rate × DensityScale`, life `Life[0] × LifeScale` (± `Life[1]`), size
///   `Size.Size × SizeScale` (± `Size.Variation`): with the stock values these give the
///   bitmaps' `MaxParticles` (rate × life), so the scales apply as read; size (the sprite's
///   width) and velocity in the data's length unit of 10 m, as the library's other
///   generators (`crate::data_effects`; 2.7–6.75 m sprites rising 2 m/s: the observed cloud's
///   15–20 m at 8 kn), drawn fainter (`opensh_render::screws`);
/// - the curves: the `OverLife` keys up to the first at the life's end (the rest of the six
///   slots are padding at (1, 1));
/// - colour: the first `Color` key's (the rest are white padding) × `GlobalColorScale`
///   (an `f32`; 0 read as unset);
/// - the fall with the camera's distance: `GlobalScale.Distance` to `GlobalScaleFar.Distance`
///   in the data's length unit (*Likely*: 100 to 350 m; read as metres the cloud was gone at
///   35 m, where the observer saw it dense), the far `DensityScale` over the near one (the
///   packs; stock has none).
pub fn from_tree(tree: &PropertyTree) -> Option<PropWash> {
    let scale = |group: &str, name: &str| tree.get(group)?.get(name)?.as_f32();
    let global = |name: &str| scale("GlobalScale", name).unwrap_or(1.0);
    let bitmaps: Vec<WashBitmap> = tree
        .get("BitmapParticles")?
        .as_array()?
        .iter()
        .take(WASH_BITMAPS)
        .map(|b| bitmap(b, &global))
        .collect();
    let fade = match (
        scale("GlobalScale", "Distance"),
        scale("GlobalScaleFar", "Distance"),
        scale("GlobalScaleFar", "DensityScale"),
    ) {
        (Some(near), Some(far), Some(density)) => {
            let near_density = global("DensityScale");
            Some(WashFade {
                near: near * UNIT_METRES,
                far: far * UNIT_METRES,
                far_share: if near_density > 0.0 {
                    density / near_density
                } else {
                    0.0
                },
            })
        }
        _ => None,
    };
    let wash = PropWash { bitmaps, fade }.sanitized();
    (!wash.bitmaps.is_empty()).then_some(wash)
}

fn bitmap(b: &Value, global: &dyn Fn(&str) -> f32) -> WashBitmap {
    let f = |path: &str| b.path(path).and_then(Value::as_f32).unwrap_or(0.0);
    let life = b.get("Life").and_then(Value::as_vec2).unwrap_or([0.0; 2]);
    let direction = b
        .path("Velocity.SpeedDirection")
        .and_then(Value::as_vec3)
        .map_or(Vec3::ZERO, frame::direction);
    let colour = b
        .get("Color")
        .and_then(Value::as_array)
        .and_then(|keys| keys.first())
        .and_then(|k| match k {
            Value::Tuple(v) => v.iter().find_map(Value::as_rgba),
            _ => None,
        })
        .map_or(Vec3::ONE, |c| {
            let [r, g, b, _] = c.components();
            Vec3::new(srgb(r), srgb(g), srgb(b))
        });
    let colour_scale = b
        .get("GlobalColorScale")
        .and_then(Value::as_rgba)
        .map(|c| f32::from_bits(c.0))
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(1.0);
    WashBitmap {
        rate: f("Creation.Rate") * global("DensityScale"),
        life: life[0] * global("LifeScale"),
        life_variation: life[1] * global("LifeScale"),
        size: f("Size.Size") * global("SizeScale") * UNIT_METRES,
        size_variation: f("Size.Variation") * global("SizeScale") * UNIT_METRES,
        size_curve: curve(b.path("Size.OverLife")),
        opacity: f("Opacity.Opacity"),
        opacity_variation: f("Opacity.Variation"),
        opacity_curve: curve(b.path("Opacity.OverLife")),
        colour: colour * colour_scale,
        velocity: direction * f("Velocity.Velocity") * global("VelocityScale") * UNIT_METRES,
        weight: f("Weight.Weight") * global("WeightScale"),
        spin_variation: f("Spin.Variation").to_radians(),
    }
}

/// The `OverLife` keys (share of the life, factor) up to the first at the life's end.
fn curve(v: Option<&Value>) -> Vec<Vec2> {
    let mut out = Vec::new();
    for k in v.and_then(Value::as_array).unwrap_or(&[]) {
        let Some([t, f]) = k.as_vec2() else { break };
        out.push(Vec2::new(t, f));
        if t >= 1.0 {
            break;
        }
    }
    out
}

fn srgb(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_formats::controllers::{Property, Rgba};

    fn prop(name: &str, value: Value) -> Property {
        Property {
            name: name.into(),
            value,
        }
    }

    fn keys(k: &[[f32; 2]]) -> Value {
        Value::Array(k.iter().map(|k| Value::Floats(k.to_vec())).collect())
    }

    /// A generator shaped like the data's (one bitmap; the packs' far scale).
    fn tree(far: bool) -> PropertyTree {
        let mut global = vec![
            prop("LifeScale", Value::Float(1.4)),
            prop("DensityScale", Value::Float(0.5)),
            prop("SizeScale", Value::Float(4.5)),
        ];
        if far {
            global.push(prop("Distance", Value::Float(10.0)));
        }
        let bitmap = Value::Struct(vec![
            prop("Life", Value::Floats(vec![1.5, 0.01])),
            prop(
                "Creation",
                Value::Struct(vec![prop("Rate", Value::Float(35.0))]),
            ),
            prop(
                "Size",
                Value::Struct(vec![
                    prop("Size", Value::Float(0.06)),
                    prop("Variation", Value::Float(0.02)),
                    prop(
                        "OverLife",
                        keys(&[[0.0, 1.0], [0.7, 2.5], [1.0, 1.5], [1.0, 1.0], [1.0, 1.0]]),
                    ),
                ]),
            ),
            prop(
                "Velocity",
                Value::Struct(vec![
                    prop("SpeedDirection", Value::Floats(vec![0.0, 1.0, 0.0])),
                    prop("Velocity", Value::Float(0.2)),
                ]),
            ),
            prop(
                "Weight",
                Value::Struct(vec![prop("Weight", Value::Float(-0.1))]),
            ),
            prop(
                "Opacity",
                Value::Struct(vec![
                    prop("Opacity", Value::Float(0.4)),
                    prop("OverLife", keys(&[[0.0, 1.0], [1.0, 0.0], [1.0, 1.0]])),
                ]),
            ),
            prop(
                "Color",
                Value::Array(vec![
                    Value::Tuple(vec![Value::Float(1.0), Value::Rgba(Rgba(0xA6D0_D700))]),
                    Value::Tuple(vec![Value::Float(1.0), Value::Rgba(Rgba(0xFFFF_FF00))]),
                ]),
            ),
            prop("GlobalColorScale", Value::Rgba(Rgba(0))),
        ]);
        let mut top = vec![
            prop("GlobalScale", Value::Struct(global)),
            prop("BitmapParticles", Value::Array(vec![bitmap])),
        ];
        if far {
            top.push(prop(
                "GlobalScaleFar",
                Value::Struct(vec![
                    prop("Distance", Value::Float(35.0)),
                    prop("DensityScale", Value::Float(0.0)),
                ]),
            ));
        }
        PropertyTree {
            class: "ParticleGenerator".into(),
            properties: top,
            diagnostics: Vec::new(),
        }
    }

    #[test]
    fn wash_reads_scales_curves_and_colour() {
        let w = from_tree(&tree(false)).expect("a wash");
        assert!(w.fade.is_none());
        let b = &w.bitmaps[0];
        assert!((b.rate - 17.5).abs() < 1e-5 && (b.life - 2.1).abs() < 1e-5);
        assert!((b.size - 2.7).abs() < 1e-5 && (b.size_variation - 0.9).abs() < 1e-5);
        assert_eq!(b.size_curve.len(), 3, "padding keys dropped");
        assert_eq!(
            b.opacity_curve,
            vec![Vec2::new(0.0, 1.0), Vec2::new(1.0, 0.0)]
        );
        assert!(
            (b.velocity - Vec3::new(0.0, 2.0, 0.0)).length() < 1e-5,
            "rising"
        );
        assert_eq!(b.weight, -0.1);
        // Light blue (166, 208, 215), the 0 colour scale read as unset.
        assert!(b.colour.z > b.colour.y && b.colour.y > b.colour.x && b.colour.x > 0.3);
    }

    #[test]
    fn packs_fade_with_distance() {
        let f = from_tree(&tree(true)).and_then(|w| w.fade).expect("a fade");
        assert_eq!((f.near, f.far, f.far_share), (100.0, 350.0, 0.0));
    }
}
