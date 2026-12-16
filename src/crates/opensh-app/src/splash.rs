//! The look of a hit's water column from the data (`documentation/rendering/effects/particles.md`,
//! "Water column"): the particle library's splash generator (`$Splash_water`) gives the
//! life of the white flash at the foot of a torpedo's column, its torpedo explosion
//! (`$torp_great_explosion`) the hue of the spray. Without them the renderer keeps its
//! default (the values all three sets carry).

use opensh_assets::AssetCache;
use opensh_formats::controllers::{self, Value};
use opensh_render::{Renderer, SplashLook};
use opensh_vfs::Vfs;

use opensh_fxdata::sinking::PARTICLE_LIBRARY;

/// The particle library's splash generator (the flash of a torpedo's column).
pub const SPLASH: &str = "$Splash_water";
/// The particle library's torpedo explosion generator (the column's white spray).
pub const TORPEDO_EXPLOSION: &str = "$torp_great_explosion";

/// Reads the splash look and hands it to `renderer`. Returns whether the data had any of
/// it.
pub fn apply(vfs: &Vfs, renderer: &mut Renderer) -> bool {
    let mut cache = AssetCache::new();
    match look(vfs, &mut cache) {
        Some(l) => {
            tracing::info!(
                "splash: flash {:.2} s, spray {:.3?}",
                l.flash_life,
                l.spray_albedo.to_array()
            );
            renderer.set_splash_look(l);
            true
        }
        None => false,
    }
}

/// The splash look of the data set, if it has either generator (the other's part keeps
/// the default):
///
/// - flash life: [`SPLASH`]'s first bitmap's `Life` (its mean, the first value);
/// - spray albedo: [`TORPEDO_EXPLOSION`]'s first bitmap's first `Color` key, as bright as
///   fresh foam ([`SplashLook::spray_albedo_of`]).
pub fn look(vfs: &Vfs, cache: &mut AssetCache) -> Option<SplashLook> {
    let first_bitmap = |cache: &mut AssetCache, effect: &str| -> Option<Value> {
        let scene = cache.scene(vfs, PARTICLE_LIBRARY).ok()?;
        let node = scene.node_by_name(effect)?;
        scene
            .controllers_of(node.id)
            .filter(|c| c.class.ends_with("ParticleGenerator"))
            .find_map(|c| controllers::decode(c).ok())
            .and_then(|body| {
                let bitmaps = body.tree()?.get("BitmapParticles")?.as_array()?;
                bitmaps.first().cloned()
            })
    };
    let life = first_bitmap(cache, SPLASH)
        .and_then(|b| b.get("Life").and_then(Value::as_vec2))
        .map(|l| l[0])
        .filter(|l| l.is_finite() && *l > 0.0);
    let hue = first_bitmap(cache, TORPEDO_EXPLOSION).and_then(|b| {
        let key = b.get("Color")?.as_array()?.first()?;
        match key {
            Value::Tuple(v) if v.len() >= 2 => {
                let [r, g, b, _] = v[1].as_rgba()?.components();
                Some([r, g, b])
            }
            _ => None,
        }
    });
    if life.is_none() && hue.is_none() {
        return None;
    }
    let d = SplashLook::default();
    Some(
        SplashLook {
            flash_life: life.unwrap_or(d.flash_life),
            spray_albedo: hue.map_or(d.spray_albedo, SplashLook::spray_albedo_of),
        }
        .sanitized(),
    )
}
