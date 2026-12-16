//! The gun and air combat particle sprites from the data: the particle library's effects
//! named by the shells (`Shells.sim`, `amun_Shell` links `trace`, `splash`, `explosion`) and
//! guns (`wpn_Cannon` `Fire.effect`) name materials whose textures replace the renderer's
//! procedural spray and glow sprites when the data set has them.
//!
//! Game hook, once at load: `let sprites = opensh_fxdata::combat_sprites::load_sprites(&vfs,
//! &mut cache);` and once the renderer exists
//! `opensh_fxdata::sinking::apply_sprites(&mut renderer, &sprites);` (the same [`DataSprite`]
//! list and applier as the sinking sprites; both lists can be concatenated first).

use std::sync::Arc;

use opensh_assets::{AssetCache, TextureAsset};
use opensh_formats::container::ObjectId;
use opensh_formats::controllers;
use opensh_render::{EffectSprite, SpriteAlpha};
use opensh_vfs::Vfs;

use crate::sinking::DataSprite;

const PARTICLES: &str = "data/Library/particles.dat";
const MATERIALS: &str = "data/Library/Materials.dat";
const SHELLS: &str = "data/Library/Shells.sim";
const GUNS: &str = "data/Library/GUNS_SUB.sim";

/// What a library effect node makes: for each particle generator under it, the first
/// bitmap's name and its material's texture name.
fn effect_bitmaps(
    vfs: &Vfs,
    cache: &mut AssetCache,
    node: ObjectId,
) -> Vec<(String, String, Option<Arc<TextureAsset>>)> {
    let (Ok(p), Ok(m)) = (cache.scene(vfs, PARTICLES), cache.scene(vfs, MATERIALS)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut todo = vec![node];
    while let Some(n) = todo.pop() {
        todo.extend(p.children(n).map(|c| c.id));
        for c in p.controllers_of(n) {
            if !c.class.ends_with("ParticleGenerator") {
                continue;
            }
            let Some(items) = controllers::decode(c).ok().and_then(|b| {
                b.tree()
                    .and_then(|t| t.get("BitmapParticles"))
                    .and_then(|v| v.as_array().map(<[_]>::to_vec))
            }) else {
                continue;
            };
            for item in items.iter().take(1) {
                let bitmap = item
                    .get("Name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let Some(mat) = item.get("Material").and_then(|v| v.as_id()) else {
                    continue;
                };
                let tex = [&m, &p].into_iter().find_map(|lib| {
                    let path = if Arc::ptr_eq(lib, &m) {
                        MATERIALS
                    } else {
                        PARTICLES
                    };
                    let t = lib.material(mat)?.texture.as_ref()?;
                    Some((t.name.clone(), path, t.embedded.clone()))
                });
                match tex {
                    Some((name, path, embedded)) => {
                        let asset = cache
                            .textures
                            .resolve(vfs, &name, path, embedded.as_deref());
                        out.push((bitmap, name, asset));
                    }
                    None => out.push((bitmap, String::new(), None)),
                }
            }
        }
    }
    out
}

/// The effect nodes the shells and guns link to, by role: (role, effect name, textures).
#[allow(clippy::type_complexity)]
fn linked_effects(
    vfs: &Vfs,
    cache: &mut AssetCache,
) -> Vec<(
    &'static str,
    String,
    Vec<(String, String, Option<Arc<TextureAsset>>)>,
)> {
    let mut found = Vec::new();
    let Ok(p) = cache.scene(vfs, PARTICLES) else {
        return found;
    };
    let mut visit =
        |cache: &mut AssetCache, path: &str, class: &str, keys: &[(&'static str, &str)]| {
            let Ok(scene) = cache.scene(vfs, path) else {
                return;
            };
            let mut seen = std::collections::HashSet::new();
            for c in scene.controllers.iter().filter(|c| c.class == class) {
                let Some(body) = controllers::decode(c).ok() else {
                    continue;
                };
                let Some(tree) = body.tree() else { continue };
                for &(role, key) in keys {
                    let Some(id) = tree.get(key).and_then(|v| v.as_id()) else {
                        continue;
                    };
                    let Some(name) = p.name(id) else { continue };
                    if seen.insert((role, name.to_string())) {
                        found.push((role, name.to_string(), effect_bitmaps(vfs, cache, id)));
                    }
                }
            }
        };
    visit(
        cache,
        SHELLS,
        "amun_Shell",
        &[
            ("shell trace", "trace"),
            ("shell splash", "splash"),
            ("shell explosion", "explosion"),
        ],
    );
    visit(cache, GUNS, "wpn_Cannon", &[("gun fire", "Fire.effect")]);
    found
}

/// Finds the data textures for the gun effects and logs what the data names.
pub fn load_sprites(vfs: &Vfs, cache: &mut AssetCache) -> Vec<DataSprite> {
    let found = linked_effects(vfs, cache);
    let mut sprites = Vec::new();
    for (role, name, bitmaps) in &found {
        for (bitmap, tex, asset) in bitmaps {
            tracing::info!(
                "combat sprites: {role}: effect '{name}' bitmap '{bitmap}' texture '{tex}' {}",
                match asset {
                    Some(a) => format!("{}x{}", a.width, a.height),
                    None => "missing".into(),
                }
            );
        }
    }
    let mut pick = |role: &str, sprite: EffectSprite, mode: SpriteAlpha| {
        let hit = found
            .iter()
            .filter(|(r, ..)| *r == role)
            .flat_map(|(_, _, b)| b.iter())
            .find_map(|(_, _, a)| a.clone());
        if let Some(a) = hit {
            sprites.push((sprite, a, mode));
        }
    };
    pick("shell splash", EffectSprite::Spray, SpriteAlpha::Alpha);
    // The shell trace's additive blob is the glow of tracers and flashes.
    pick("shell trace", EffectSprite::Glow, SpriteAlpha::Luminance);
    tracing::info!("combat sprites: {} data sprites", sprites.len());
    sprites
}
