//! `--sink <mode>`: a ship sinking, burning and leaking oil, with debris
//! (`documentation/rendering.md`, "Sinking ships"). The clock (`--time`, running in the
//! window) is the time since the loss began; `--sink-at` shifts it.
//!
//! The viewer has no simulation, so [`demo_pose`] stands in for it: the sinking motion of
//! `documentation/simulation.md` ("Damage", "Sinking motion") with fixed mid-range values.
//! The renderer's [`ShipVisual`] does the rest; the game passes the simulation's pose
//! instead.
//!
//! Model side (all from the data):
//! - **Hull halves**: ship models carry hidden fore and aft hull meshes (`<hull>_F`,
//!   `<hull>_B`, `notes/formats/dat.md`, "Hidden hull halves") that the model builder
//!   skips; [`load_halves`] builds them from the unit's file with the model's materials.
//!   Broken, the whole hull is hidden and the halves shown, each part following the half
//!   it hangs under (else the half its origin lies in). The break is where the halves meet.
//! - **Debris**: the debris library's roots (`data/Library/debris.dat`), one kind each.
//! - **Sprites**: the particle library's smoke, flame and bubble generators name their
//!   materials (`data/Library/particles.dat` → `Materials.dat`); their textures replace the
//!   procedural sprites when the data set has them.

use std::sync::Arc;

use anyhow::{Context, Result};
use clap::ValueEnum;
use glam::{Mat4, Vec3};
use opensh_assets::model::build_mesh;
use opensh_assets::{AssetCache, Model, Part, TextureAsset, UnitOptions, load_unit};
use opensh_formats::container::ObjectId;
use opensh_formats::controllers;
use opensh_formats::scene::Scene;
use opensh_render::import::SceneImporter;
use opensh_render::sinking::{FireSpot, HullBox, HullHalf, ShipLoss, ShipVisual};
use opensh_render::{
    ColorSpace, DrawInstance, EffectSprite, Renderer, SceneDesc, SpriteAlpha, TextureData,
};
use opensh_vfs::Vfs;

use crate::hull::{HullInfo, node_transforms};

/// The loss modes `--sink` shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SinkMode {
    /// Settles level until awash, then goes down.
    Founder,
    /// Goes down by the bow.
    Bow,
    /// Goes down by the stern.
    Stern,
    /// Rolls over.
    Capsize,
    /// Breaks in two.
    Break,
}

impl SinkMode {
    /// The renderer's loss mode.
    pub fn loss(self) -> ShipLoss {
        match self {
            Self::Founder => ShipLoss::Founder,
            Self::Bow => ShipLoss::PlungeBow,
            Self::Stern => ShipLoss::PlungeStern,
            Self::Capsize => ShipLoss::Capsize,
            Self::Break => ShipLoss::BreakInTwo,
        }
    }
}

/// Seconds the oil and fires had before the loss began in the demo.
pub const DAMAGED_BEFORE_LOSS: f32 = 240.0;

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Depth gained after the settling phase: 0.15 m/s² up to 3 m/s (`simulation.md`).
fn descent(t: f32) -> f32 {
    let t = t.max(0.0);
    let (a, v) = (0.15, 3.0);
    let t_full = v / a;
    if t < t_full {
        0.5 * a * t * t
    } else {
        0.5 * a * t_full * t_full + v * (t - t_full)
    }
}

/// The ship's pose `t` seconds into the loss (model → render, about the waterplane
/// centre): the simulation's sinking motion with fixed mid-range values (*stand-in*):
/// founder settles over 180 s to the deck awash, trims 12° by the bow and lists 8°;
/// a plunge reaches 45° in 60 s; a capsize rolls to 160° in 50 s with 5° trim; a break
/// trims 30° by the stern in 45 s. Then down at 0.15 m/s² to 3 m/s; steep trims
/// (above 30°) steepen to 1.8× as it goes.
pub fn demo_pose(mode: SinkMode, hull: &HullBox, t: f32) -> Mat4 {
    let t = t.max(0.0);
    let settle_depth = hull.freeboard + 0.3;
    let (settle, sink, trim, roll) = match mode {
        SinkMode::Founder => (180.0, settle_depth, -12.0_f32, 8.0_f32),
        SinkMode::Bow => (60.0, 0.5 * settle_depth, -45.0, 4.0),
        SinkMode::Stern => (60.0, 0.5 * settle_depth, 45.0, -4.0),
        SinkMode::Capsize => (50.0, 0.4 * settle_depth, -5.0, 160.0),
        SinkMode::Break => (45.0, 0.5 * settle_depth, 30.0, 6.0),
    };
    let f = smoothstep(0.0, settle, t);
    let down = descent(t - settle);
    let steepen = if f32::abs(trim) >= 30.0 {
        1.0 + 0.8 * smoothstep(0.0, 60.0, t - settle)
    } else {
        1.0
    };
    let trim = (trim * f * steepen).clamp(-89.0, 89.0).to_radians();
    let roll = (roll * f).to_radians();
    let c = hull.centre;
    Mat4::from_translation(c - Vec3::Y * (sink * f + down))
        * Mat4::from_rotation_x(trim)
        * Mat4::from_rotation_z(roll)
        * Mat4::from_translation(-c)
}

/// What a scene instance is to the sinking.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Role {
    /// The whole hull: hidden when the ship is in two.
    WholeHull,
    /// A hull half: shown only when the ship is in two.
    Half(HullHalf),
    /// Anything else on the ship: follows its half when broken (by its parent half, else
    /// its origin's z).
    Body { half: Option<HullHalf>, z: f32 },
    /// A debris model (drawn only at debris poses).
    Debris(usize),
}

/// The sinking setup of a loaded model.
#[derive(Debug, Clone)]
pub struct SinkParts {
    /// Per scene instance.
    pub roles: Vec<Role>,
    /// The hull box.
    pub hull: HullBox,
    /// Model-space z where the halves meet.
    pub break_z: f32,
    /// Debris kinds loaded.
    pub debris_kinds: usize,
    /// Data textures for the particle sprites.
    pub sprites: Vec<(EffectSprite, Arc<TextureAsset>, SpriteAlpha)>,
    /// True if the model has hull halves.
    pub has_halves: bool,
}

/// The hull box of a model from its bounds: waterplane centre and size, keel below,
/// deck at the fire anchor's height (the deck forward of midships).
pub fn hull_box(model: &Model, hull: &HullInfo) -> HullBox {
    let (min, _) = model
        .bounds()
        .unwrap_or((Vec3::splat(-1.0), Vec3::splat(1.0)));
    HullBox {
        centre: hull.centre,
        length: hull.length,
        beam: hull.beam,
        draught: (-min.y).max(0.5),
        freeboard: hull.fire.y.max(1.0),
    }
}

/// The hidden fore and aft hull meshes of a ship model as parts (with the model's
/// materials, matched by name), and the whole hull's node; `None` if the model has none.
fn load_halves(
    vfs: &Vfs,
    cache: &mut AssetCache,
    path: &str,
    model: &Model,
) -> Option<(usize, Vec<(HullHalf, Part)>)> {
    let scene = cache.scene(vfs, path).ok()?;
    let world = node_transforms(model);
    let mut whole = None;
    let mut out = Vec::new();
    for (index, node) in model.nodes.iter().enumerate() {
        let lower = node.name.to_ascii_lowercase();
        let half = if lower.ends_with("_f") {
            HullHalf::Fore
        } else if lower.ends_with("_b") {
            HullHalf::Aft
        } else {
            continue;
        };
        // The halves hang under the whole hull, named like it.
        let Some(parent) = node.parent else { continue };
        let stem = &lower[..lower.len() - 2];
        if model.nodes[parent].name.to_ascii_lowercase() != stem {
            continue;
        }
        let Some(src) = scene.node_by_name(&node.name) else {
            continue;
        };
        let Some(mesh) = scene.mesh(src.mesh) else {
            continue;
        };
        let slots: Vec<usize> = src
            .materials
            .iter()
            .map(|&id| material_slot(&scene, model, id))
            .collect();
        let built = build_mesh(mesh, &slots, 0, None);
        if built.indices.is_empty() {
            continue;
        }
        whole = Some(parent);
        out.push((
            half,
            Part {
                name: node.name.clone(),
                node: index,
                transform: world[index],
                mesh: Arc::new(built),
            },
        ));
    }
    let both = out.iter().any(|(h, _)| *h == HullHalf::Fore)
        && out.iter().any(|(h, _)| *h == HullHalf::Aft);
    both.then(|| (whole.unwrap_or(0), out))
}

/// The model material with the scene material's name (the builder made one per name for
/// the unit's own file), else the first.
fn material_slot(scene: &Scene, model: &Model, id: ObjectId) -> usize {
    let name = scene.name(id).unwrap_or("");
    model
        .materials
        .iter()
        .position(|m| m.name == name)
        .unwrap_or(0)
}

/// The debris library's roots as separate models (parts relative to their root).
fn debris_models(vfs: &Vfs, cache: &mut AssetCache) -> Vec<Model> {
    const PATH: &str = "data/Library/debris.dat";
    if !vfs.exists(PATH) {
        return Vec::new();
    }
    let Ok(model) = load_unit(vfs, cache, PATH, &UnitOptions::default()) else {
        return Vec::new();
    };
    let world = node_transforms(&model);
    let root_of = |mut n: usize| {
        while let Some(p) = model.nodes[n].parent {
            n = p;
        }
        n
    };
    let roots: Vec<usize> = (0..model.nodes.len())
        .filter(|&n| model.nodes[n].parent.is_none())
        .collect();
    roots
        .into_iter()
        .filter_map(|root| {
            let inv = world[root].inverse();
            let parts: Vec<Part> = model
                .parts
                .iter()
                .filter(|p| root_of(p.node) == root)
                .map(|p| Part {
                    transform: inv * p.transform,
                    ..p.clone()
                })
                .collect();
            (!parts.is_empty()).then(|| Model {
                parts,
                materials: model.materials.clone(),
                ..Model::default()
            })
        })
        .collect()
}

/// The texture of `BitmapParticles[index]` of the particle library's generator `effect`
/// (its material in the library's material file), if the data set has it.
fn particle_texture(
    vfs: &Vfs,
    cache: &mut AssetCache,
    effect: &str,
    index: usize,
) -> Option<Arc<TextureAsset>> {
    const PARTICLES: &str = "data/Library/particles.dat";
    const MATERIALS: &str = "data/Library/Materials.dat";
    let scene = cache.scene(vfs, PARTICLES).ok()?;
    let node = scene.node_by_name(effect)?;
    let material = scene.controllers_of(node.id).find_map(|c| {
        if !c.class.ends_with("ParticleGenerator") {
            return None;
        }
        let body = controllers::decode(c).ok()?;
        let items = body.tree()?.get("BitmapParticles")?.as_array()?;
        items.get(index)?.get("Material")?.as_id()
    })?;
    for path in [MATERIALS, PARTICLES] {
        let Ok(lib) = cache.scene(vfs, path) else {
            continue;
        };
        if let Some(m) = lib.material(material)
            && let Some(t) = &m.texture
        {
            return cache
                .textures
                .resolve(vfs, &t.name, path, t.embedded.as_deref());
        }
    }
    None
}

/// The sprites from the data: (sprite, generator, bitmap index, alpha mode). Smoke from
/// the big ship fire's smoke, flames from burning oil, bubbles from the sinking bubbles.
const SPRITES: [(EffectSprite, &str, usize, SpriteAlpha); 3] = [
    (EffectSprite::Smoke, "#Smoke_big", 0, SpriteAlpha::Alpha),
    (
        EffectSprite::Flame,
        "#Burnning_oil_fire",
        0,
        SpriteAlpha::Luminance,
    ),
    (
        EffectSprite::Bubbles,
        "#sink_bubbles",
        0,
        SpriteAlpha::Alpha,
    ),
];

/// Loads a unit for `--sink`: the model with its hull halves and the debris kinds added
/// to the scene, and the roles of every instance.
pub fn load(
    vfs: &Vfs,
    cache: &mut AssetCache,
    path: &str,
    options: &UnitOptions,
) -> Result<(Model, SceneDesc, SinkParts)> {
    let model = load_unit(vfs, cache, path, options).with_context(|| format!("loading {path}"))?;
    anyhow::ensure!(!model.parts.is_empty(), "{path} has no visible geometry");
    let info = HullInfo::from_model(&model);
    let hull = hull_box(&model, &info);
    let halves = load_halves(vfs, cache, path, &model);
    let mut importer = SceneImporter::new();
    let mut roles = Vec::new();
    let world = node_transforms(&model);
    let (whole, half_parts) = match &halves {
        Some((w, parts)) => (Some(*w), parts.as_slice()),
        None => (None, &[][..]),
    };
    let half_node = |h: HullHalf| {
        half_parts
            .iter()
            .find(|(k, _)| *k == h)
            .map(|(_, p)| p.node)
    };
    let placed = importer.add_model(&model, Mat4::IDENTITY);
    for (part, range) in model.parts.iter().zip(&placed.parts) {
        let role = if Some(part.node) == whole {
            Role::WholeHull
        } else {
            let half = [HullHalf::Fore, HullHalf::Aft]
                .into_iter()
                .find(|&h| half_node(h).is_some_and(|n| model.is_descendant(part.node, n)));
            Role::Body {
                half,
                z: world[part.node].w_axis.z,
            }
        };
        roles.extend(std::iter::repeat_n(role, range.len()));
    }
    // The halves, as a model of their own with the same materials.
    let mut break_z = hull.centre.z;
    if !half_parts.is_empty() {
        let halves_model = Model {
            parts: half_parts.iter().map(|(_, p)| p.clone()).collect(),
            materials: model.materials.clone(),
            ..Model::default()
        };
        let placed = importer.add_model(&halves_model, Mat4::IDENTITY);
        for ((h, _), range) in half_parts.iter().zip(&placed.parts) {
            roles.extend(std::iter::repeat_n(Role::Half(*h), range.len()));
        }
        // Where they meet: between the fore half's aft end and the aft half's fore end.
        let end = |h: HullHalf, aft_end: bool| {
            half_parts
                .iter()
                .filter(|(k, _)| *k == h)
                .flat_map(|(_, p)| {
                    p.mesh
                        .positions
                        .iter()
                        .map(|&v| p.transform.transform_point3(v).z)
                })
                .fold(if aft_end { f32::MIN } else { f32::MAX }, |a, z| {
                    if aft_end { a.max(z) } else { a.min(z) }
                })
        };
        let (fore_end, aft_start) = (end(HullHalf::Fore, true), end(HullHalf::Aft, false));
        if fore_end.is_finite() && aft_start.is_finite() {
            break_z = 0.5 * (fore_end + aft_start);
        }
    }
    let debris = debris_models(vfs, cache);
    for (k, d) in debris.iter().enumerate() {
        let placed = importer.add_model(d, Mat4::IDENTITY);
        for range in &placed.parts {
            roles.extend(std::iter::repeat_n(Role::Debris(k), range.len()));
        }
    }
    let sprites = SPRITES
        .iter()
        .filter_map(|&(sprite, effect, index, mode)| {
            particle_texture(vfs, cache, effect, index).map(|t| (sprite, t, mode))
        })
        .collect::<Vec<_>>();
    eprintln!(
        "sink: hull halves {}, break at z {:.1} m, {} debris kinds, {} data sprites",
        if half_parts.is_empty() {
            "none"
        } else {
            "found"
        },
        break_z,
        debris.len(),
        sprites.len()
    );
    Ok((
        model,
        importer.finish(),
        SinkParts {
            roles,
            hull,
            break_z,
            debris_kinds: debris.len(),
            sprites,
            has_halves: !half_parts.is_empty(),
        },
    ))
}

impl SinkParts {
    /// Hands the data sprites to the renderer.
    pub fn apply_sprites(&self, renderer: &mut Renderer) {
        for (sprite, t, mode) in &self.sprites {
            let data = TextureData {
                label: t.name.clone(),
                width: t.width,
                height: t.height,
                pixels: t.rgba.clone(),
                color_space: ColorSpace::Srgb,
            };
            renderer.set_effect_sprite(*sprite, Some((&data, *mode)));
        }
    }

    /// The renderer's view of the ship `t` seconds into the loss (negative: still
    /// afloat, damaged) with `fires`.
    pub fn visual<'a>(
        &self,
        mode: SinkMode,
        t: f32,
        oil: f32,
        fires: &'a [FireSpot],
    ) -> ShipVisual<'a> {
        let broken_possible = mode != SinkMode::Break || self.has_halves;
        let loss = (t >= 0.0 && broken_possible)
            .then(|| mode.loss())
            .or_else(|| (t >= 0.0).then_some(ShipLoss::Founder));
        let pose_mode = if broken_possible {
            mode
        } else {
            SinkMode::Founder
        };
        ShipVisual {
            pose: demo_pose(pose_mode, &self.hull, t),
            hull: self.hull,
            velocity: Vec3::ZERO,
            loss,
            since_loss: t.max(0.0),
            damaged_for: (t + DAMAGED_BEFORE_LOSS).max(0.0),
            break_z: self.break_z,
            fires,
            oil,
            seed: 0x5eed,
        }
    }

    /// The scene's instances posed for `ship` (debris at `debris`, each piece's model
    /// instances placed by its transform; `sea_height(x, z)` lifts it onto the waves).
    pub fn pose(
        &self,
        ship: &ShipVisual<'_>,
        scene: &[DrawInstance],
        debris: &[opensh_render::DebrisPiece],
        sea_height: impl Fn(f32, f32) -> f32,
        out: &mut Vec<DrawInstance>,
    ) {
        let broken = ship.is_broken();
        let halves = ship.half_poses();
        for (d, role) in scene.iter().zip(&self.roles) {
            let pose = match *role {
                Role::WholeHull if broken => continue,
                Role::WholeHull => ship.pose,
                Role::Half(h) if broken => halves.of(h),
                Role::Half(_) => continue,
                Role::Body { half, z } => match half {
                    Some(h) if broken => halves.of(h),
                    _ => ship.part_pose(z),
                },
                Role::Debris(_) => continue,
            };
            out.push(DrawInstance {
                transform: pose * d.transform,
                ..*d
            });
        }
        for piece in debris {
            let p = piece.transform.w_axis;
            let lift = Mat4::from_translation(Vec3::Y * sea_height(p.x, p.z));
            for (d, role) in scene.iter().zip(&self.roles) {
                if *role == Role::Debris(piece.kind) {
                    out.push(DrawInstance {
                        transform: lift * piece.transform * d.transform,
                        ..*d
                    });
                }
            }
        }
    }
}

/// Fires of the demo: on deck forward of midships and aft, burning up after the hit.
pub fn demo_fires(hull: &HullBox, fire_anchor: Vec3, t: f32) -> Vec<FireSpot> {
    let since_hit = t + DAMAGED_BEFORE_LOSS;
    let grow = smoothstep(0.0, 60.0, since_hit);
    let size = (0.45 * hull.beam).clamp(3.0, 12.0);
    let aft = Vec3::new(
        hull.centre.x,
        fire_anchor.y,
        hull.centre.z + 0.22 * hull.length,
    );
    vec![
        FireSpot {
            position: fire_anchor,
            size,
            intensity: grow,
        },
        FireSpot {
            position: aft,
            size: 0.7 * size,
            intensity: 0.8 * smoothstep(30.0, 120.0, since_hit),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hull() -> HullBox {
        HullBox {
            centre: Vec3::new(0.0, 0.0, 2.0),
            length: 130.0,
            beam: 17.0,
            draught: 8.0,
            freeboard: 6.0,
        }
    }

    #[test]
    fn demo_poses_follow_the_modes() {
        let h = hull();
        let bow = |m, t| demo_pose(m, &h, t).transform_point3(Vec3::new(0.0, 0.0, -63.0));
        let stern = |m, t| demo_pose(m, &h, t).transform_point3(Vec3::new(0.0, 0.0, 67.0));
        assert!(demo_pose(SinkMode::Founder, &h, 0.0).abs_diff_eq(Mat4::IDENTITY, 1e-5));
        // Founder: settles nearly level first.
        let p = demo_pose(SinkMode::Founder, &h, 180.0).transform_point3(h.centre);
        assert!((p.y + 6.3).abs() < 0.1, "{p}");
        assert!(bow(SinkMode::Bow, 60.0).y < -30.0 && stern(SinkMode::Bow, 60.0).y > 30.0);
        assert!(stern(SinkMode::Stern, 60.0).y < -30.0);
        let up = demo_pose(SinkMode::Capsize, &h, 50.0).transform_vector3(Vec3::Y);
        assert!(up.y < -0.8, "{up}");
        // Then down at up to 3 m/s.
        let y0 = demo_pose(SinkMode::Founder, &h, 300.0)
            .transform_point3(h.centre)
            .y;
        let y1 = demo_pose(SinkMode::Founder, &h, 310.0)
            .transform_point3(h.centre)
            .y;
        assert!((y0 - y1 - 30.0).abs() < 1e-3, "{y0} {y1}");
        assert!((descent(10.0) - 7.5).abs() < 1e-4);
    }

    #[test]
    fn fires_grow_after_the_hit() {
        let f = demo_fires(&hull(), Vec3::new(0.0, 6.0, -30.0), -DAMAGED_BEFORE_LOSS);
        assert_eq!(f[0].intensity, 0.0);
        let f = demo_fires(&hull(), Vec3::new(0.0, 6.0, -30.0), 0.0);
        assert!(f[0].intensity > 0.99 && f[1].intensity > 0.7);
    }
}
