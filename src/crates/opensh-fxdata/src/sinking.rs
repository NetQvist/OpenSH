//! What a sinking ship needs from the data (`documentation/rendering/sinking.md`, "Sinking ships"),
//! shared by the game and the viewer's `--sink`:
//!
//! - **Hull halves**: ship models carry hidden fore and aft hull meshes (`<hull>_F`,
//!   `<hull>_B`, `notes/formats/dat/unit-assembly.md`, "Hidden hull halves") that the model builder
//!   skips; [`load_halves`] builds them from the unit's file with the model's materials, and
//!   [`break_z`] says where they meet.
//! - **Debris**: the debris library's roots (`data/Library/debris.dat`), one kind each
//!   ([`debris_models`]), and the men in the water each kind puts out where it lands
//!   ([`debris_swimmers`]: the packs' `Over_Water_NN` nodes create a man of the lifeboat
//!   library; stock's pieces create none).
//! - **Sprites**: the particle library's smoke, flame and bubble generators name their
//!   materials (`data/Library/particles.dat` → `Materials.dat`); their textures replace the
//!   renderer's procedural sprites when the data set has them ([`data_sprites`],
//!   [`apply_sprites`]).

use std::sync::Arc;

use glam::{Mat4, Vec3};
use opensh_assets::model::build_mesh;
use opensh_assets::{AssetCache, Model, Part, TextureAsset, UnitOptions, load_unit};
use opensh_formats::container::ObjectId;
use opensh_formats::controllers;
use opensh_formats::scene::Scene;
use opensh_render::sinking::HullHalf;
use opensh_render::{ColorSpace, EffectSprite, Renderer, SpriteAlpha, TextureData};
use opensh_vfs::Vfs;

/// The debris library.
pub const DEBRIS_LIBRARY: &str = "data/Library/debris.dat";
/// The lifeboat-and-debris library (OAE and GWX) whose men in the water the debris pieces
/// create.
pub const LIFEBOAT_LIBRARY: &str = "data/Library/LifeBoat&Debris.dat";
/// The particle library.
pub const PARTICLE_LIBRARY: &str = "data/Library/particles.dat";
/// The library's material file.
pub const MATERIAL_LIBRARY: &str = "data/Library/Materials.dat";

/// Model-space transform of every node (parents precede children).
pub fn node_transforms(model: &Model) -> Vec<Mat4> {
    let mut world: Vec<Mat4> = Vec::with_capacity(model.nodes.len());
    for n in &model.nodes {
        let parent = n.parent.and_then(|p| world.get(p)).copied();
        world.push(parent.map_or(n.local, |p| p * n.local));
    }
    world
}

/// The hidden fore and aft hull meshes of a ship model as parts (with the model's
/// materials, matched by name), and the whole hull's node; `None` unless the model has
/// both halves.
pub fn load_halves(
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

/// Model-space z where the halves meet: between the fore half's aft end and the aft half's
/// fore end; `None` without both halves.
pub fn break_z(halves: &[(HullHalf, Part)]) -> Option<f32> {
    let end = |h: HullHalf, aft_end: bool| {
        halves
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
    (fore_end.is_finite() && aft_start.is_finite() && fore_end > f32::MIN && aft_start < f32::MAX)
        .then_some(0.5 * (fore_end + aft_start))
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

/// Whether a unit's class has a sinking-effects entry: its `.zon` (next to the model)
/// holds a `SinkingEffects` body (`notes/formats/zon.md`; stock 49 bodies). Only such ships
/// shed debris as they go down (twoteam/behaviour_spec_two_team.md 7.1 (A)); false without
/// a `.zon`.
pub fn has_sinking_effects(vfs: &Vfs, model: &str) -> bool {
    let Some(zon) = opensh_vfs::sibling_of(model, "dat", "zon") else {
        return false;
    };
    opensh_assets::shared::unit_scene(vfs, &zon).is_ok_and(|scene| {
        scene
            .controllers
            .iter()
            .any(|c| c.class == "SinkingEffects")
    })
}

/// The debris library assembled, with the root of each debris kind (the roots that draw
/// something, in node order): the kinds of [`debris_models`] and [`debris_swimmers`].
fn debris_library(vfs: &Vfs, cache: &mut AssetCache) -> Option<(Model, Vec<usize>)> {
    if !vfs.exists(DEBRIS_LIBRARY) {
        return None;
    }
    let model = load_unit(vfs, cache, DEBRIS_LIBRARY, &UnitOptions::default()).ok()?;
    let kinds = (0..model.nodes.len())
        .filter(|&n| model.nodes[n].parent.is_none())
        .filter(|&root| model.parts.iter().any(|p| root_of(&model, p.node) == root))
        .collect();
    Some((model, kinds))
}

fn root_of(model: &Model, mut n: usize) -> usize {
    while let Some(p) = model.nodes[n].parent {
        n = p;
    }
    n
}

/// The debris library's roots as separate models (parts relative to their root); empty
/// when the data set has no debris library.
pub fn debris_models(vfs: &Vfs, cache: &mut AssetCache) -> Vec<Model> {
    debris_library(vfs, cache).map_or_else(Vec::new, |(model, kinds)| kind_models(&model, &kinds))
}

/// The debris kinds and the men in the water they put out, the library assembled once:
/// [`debris_models`] and [`debris_swimmers`] together.
#[derive(Debug, Default)]
pub struct DebrisKinds {
    /// The kinds' models ([`debris_models`]).
    pub models: Vec<Model>,
    /// The men each kind puts out ([`debris_swimmers`]).
    pub swimmers: Vec<Vec<DebrisSwimmer>>,
}

/// [`debris_models`] and [`debris_swimmers`] with the library assembled once.
pub fn debris_kinds(vfs: &Vfs, cache: &mut AssetCache, swimmer_nodes: &[&str]) -> DebrisKinds {
    let Some((model, kinds)) = debris_library(vfs, cache) else {
        return DebrisKinds::default();
    };
    DebrisKinds {
        swimmers: kind_swimmers(vfs, cache, &model, &kinds, swimmer_nodes),
        models: kind_models(&model, &kinds),
    }
}

/// The library's kinds (roots) as separate models.
fn kind_models(model: &Model, kinds: &[usize]) -> Vec<Model> {
    let world = node_transforms(model);
    kinds
        .iter()
        .map(|&root| {
            let inv = world[root].inverse();
            let parts: Vec<Part> = model
                .parts
                .iter()
                .filter(|p| root_of(model, p.node) == root)
                .map(|p| Part {
                    transform: inv * p.transform,
                    ..p.clone()
                })
                .collect();
            Model {
                parts,
                materials: model.materials.clone(),
                ..Model::default()
            }
        })
        .collect()
}

/// A man in the water that a debris piece puts out where it lands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DebrisSwimmer {
    /// Where, in the piece's model space (engine metres; the `Over_Water_NN` node).
    pub offset: Vec3,
    /// Which man: the index of his library node in the caller's `swimmer_nodes`.
    pub variant: u8,
}

/// The men in the water of each debris kind (the kinds of [`debris_models`], in order): an
/// `Over_Water…` node under the kind's root whose `WaterInteraction` creates one of
/// `swimmer_nodes` of the lifeboat library (`notes/content/units/library.md`, "Hazard
/// models"). A link to an id no library node has (GWX's disabled ones) puts out nobody.
/// Empty lists without the libraries (stock).
pub fn debris_swimmers(
    vfs: &Vfs,
    cache: &mut AssetCache,
    swimmer_nodes: &[&str],
) -> Vec<Vec<DebrisSwimmer>> {
    debris_library(vfs, cache).map_or_else(Vec::new, |(model, kinds)| {
        kind_swimmers(vfs, cache, &model, &kinds, swimmer_nodes)
    })
}

/// The men in the water of each of the library's kinds ([`debris_swimmers`]).
fn kind_swimmers(
    vfs: &Vfs,
    cache: &mut AssetCache,
    model: &Model,
    kinds: &[usize],
    swimmer_nodes: &[&str],
) -> Vec<Vec<DebrisSwimmer>> {
    let (Ok(debris), Ok(lifeboats)) = (
        cache.scene(vfs, DEBRIS_LIBRARY),
        cache.scene(vfs, LIFEBOAT_LIBRARY),
    ) else {
        return vec![Vec::new(); kinds.len()];
    };
    // The man each `Over_Water` node creates, by node name under each root name.
    let mut links: Vec<(String, String, u8)> = Vec::new();
    for c in debris
        .controllers
        .iter()
        .filter(|c| c.class == "WaterInteraction")
    {
        let Some(node) = debris.node(c.target) else {
            continue;
        };
        let name = debris.name(node.id).unwrap_or("").trim();
        if !name.to_ascii_lowercase().starts_with("over_water") {
            continue;
        }
        let created = controllers::decode(c)
            .ok()
            .and_then(|b| b.tree()?.get("CreateObject")?.as_id())
            .and_then(|id| lifeboats.name(id));
        let Some(variant) = created.and_then(|n| {
            swimmer_nodes
                .iter()
                .position(|s| s.eq_ignore_ascii_case(n.trim()))
        }) else {
            continue;
        };
        let mut root = node;
        while let Some(p) = debris.node(root.parent) {
            root = p;
        }
        let root = debris.name(root.id).unwrap_or("").trim().to_string();
        links.push((root, name.to_string(), variant as u8));
    }
    let world = node_transforms(model);
    kinds
        .iter()
        .map(|&root| {
            let root_name = model.nodes[root].name.trim();
            let inv = world[root].inverse();
            links
                .iter()
                .filter(|(r, _, _)| r.eq_ignore_ascii_case(root_name))
                .filter_map(|(_, node, variant)| {
                    let n = (0..model.nodes.len()).find(|&n| {
                        root_of(model, n) == root
                            && model.nodes[n].name.trim().eq_ignore_ascii_case(node)
                    })?;
                    Some(DebrisSwimmer {
                        offset: (inv * world[n]).w_axis.truncate(),
                        variant: *variant,
                    })
                })
                .collect()
        })
        .collect()
}

/// `BitmapParticles[index]` of the particle library's generator `effect`: its material
/// and its `Blending` value (`notes/formats/controllers/README.md`).
fn bitmap_particle(
    vfs: &Vfs,
    cache: &mut AssetCache,
    effect: &str,
    index: usize,
) -> Option<(ObjectId, Option<i32>)> {
    let scene = cache.scene(vfs, PARTICLE_LIBRARY).ok()?;
    let node = scene.node_by_name(effect)?;
    scene.controllers_of(node.id).find_map(|c| {
        if !c.class.ends_with("ParticleGenerator") {
            return None;
        }
        let body = controllers::decode(c).ok()?;
        let items = body.tree()?.get("BitmapParticles")?.as_array()?;
        let item = items.get(index)?;
        let blending = item.get("Blending").and_then(|v| v.as_i32());
        Some((item.get("Material")?.as_id()?, blending))
    })
}

/// The particle library's burning-oil generator: its `LifeTime` is how long a patch of
/// burning oil lasts in the simulation (`opensh_sim::fire::FireState::set_oil_life`).
pub const BURNING_OIL: &str = "#Burnning_oil";

/// `LifeTime` (s) of the particle library's generator `effect` (`ParticleGenerator` or
/// `FastParticleGenerator`), if the data set has it.
pub fn generator_life(vfs: &Vfs, cache: &mut AssetCache, effect: &str) -> Option<f64> {
    let scene = cache.scene(vfs, PARTICLE_LIBRARY).ok()?;
    let node = scene.node_by_name(effect)?;
    scene.controllers_of(node.id).find_map(|c| {
        if !c.class.ends_with("ParticleGenerator") {
            return None;
        }
        let body = controllers::decode(c).ok()?;
        body.tree()?.number("LifeTime")
    })
}

/// How a bitmap particle's `Blending` value draws its texture: 1 adds it (the additive
/// fire, flash and spray sprites, their textures named `*_add`), 0 blends it by the
/// texture's alpha (smoke, bubbles, oil; `notes/formats/controllers/README.md`, "Blending").
/// Other values are unknown (`None`).
pub fn sprite_alpha_of_blending(blending: i32) -> Option<SpriteAlpha> {
    match blending {
        0 => Some(SpriteAlpha::Alpha),
        1 => Some(SpriteAlpha::Luminance),
        _ => None,
    }
}

/// The texture of `BitmapParticles[index]` of the particle library's generator `effect`
/// (its material in the library's material file), if the data set has it.
pub fn particle_texture(
    vfs: &Vfs,
    cache: &mut AssetCache,
    effect: &str,
    index: usize,
) -> Option<Arc<TextureAsset>> {
    let (material, _) = bitmap_particle(vfs, cache, effect, index)?;
    for path in [MATERIAL_LIBRARY, PARTICLE_LIBRARY] {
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

/// How the data draws `BitmapParticles[index]` of `effect` (its `Blending`), if the data
/// set has the generator and a known value.
pub fn particle_alpha(
    vfs: &Vfs,
    cache: &mut AssetCache,
    effect: &str,
    index: usize,
) -> Option<SpriteAlpha> {
    let (_, blending) = bitmap_particle(vfs, cache, effect, index)?;
    sprite_alpha_of_blending(blending?)
}

/// The sprites from the data: (sprite, generator, bitmap index, alpha mode when the data
/// does not say). Smoke from the big ship fire's smoke, flames from burning oil, bubbles
/// (blasts, torpedoes and sinking ships) from the sinking bubbles, the propeller wash's three
/// bitmaps from its generator (`crate::prop_wash`).
pub const SPRITES: [(EffectSprite, &str, usize, SpriteAlpha); 6] = [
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
    (
        EffectSprite::Wash(0),
        crate::prop_wash::PROPELLER_WAKE,
        0,
        SpriteAlpha::Alpha,
    ),
    (
        EffectSprite::Wash(1),
        crate::prop_wash::PROPELLER_WAKE,
        1,
        SpriteAlpha::Alpha,
    ),
    (
        EffectSprite::Wash(2),
        crate::prop_wash::PROPELLER_WAKE,
        2,
        SpriteAlpha::Alpha,
    ),
];

/// A data texture for one of the renderer's particle sprites.
pub type DataSprite = (EffectSprite, Arc<TextureAsset>, SpriteAlpha);

/// The [`SPRITES`] the data set has, each drawn the way its generator's `Blending` asks
/// (the table's mode when the data gives none).
pub fn data_sprites(vfs: &Vfs, cache: &mut AssetCache) -> Vec<DataSprite> {
    SPRITES
        .iter()
        .filter_map(|&(sprite, effect, index, fallback)| {
            let texture = particle_texture(vfs, cache, effect, index)?;
            let mode = particle_alpha(vfs, cache, effect, index).unwrap_or(fallback);
            Some((sprite, texture, mode))
        })
        .collect()
}

/// Hands data sprites to the renderer (once per renderer).
pub fn apply_sprites(renderer: &mut Renderer, sprites: &[DataSprite]) {
    for (sprite, t, mode) in sprites {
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

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_assets::model::MeshAsset;

    fn part(z: &[f32]) -> Part {
        let mesh = MeshAsset {
            positions: z.iter().map(|&z| glam::Vec3::new(0.0, 0.0, z)).collect(),
            ..MeshAsset::default()
        };
        Part {
            name: String::new(),
            node: 0,
            transform: Mat4::IDENTITY,
            mesh: Arc::new(mesh),
        }
    }

    #[test]
    fn blending_picks_the_sprite_alpha() {
        assert_eq!(sprite_alpha_of_blending(0), Some(SpriteAlpha::Alpha));
        assert_eq!(sprite_alpha_of_blending(1), Some(SpriteAlpha::Luminance));
        assert_eq!(sprite_alpha_of_blending(7), None);
    }

    #[test]
    fn halves_meet_between_their_ends() {
        let halves = [
            (HullHalf::Fore, part(&[-60.0, 2.0])),
            (HullHalf::Aft, part(&[-1.0, 70.0])),
        ];
        assert_eq!(break_z(&halves), Some(0.5));
        assert_eq!(break_z(&halves[..1]), None);
    }
}
