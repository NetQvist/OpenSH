//! Real-data test for the particle sprites taken from the data (`sinking::data_sprites`,
//! `documentation/rendering/effects/README.md`, "Effects"): each sprite's alpha mode follows its
//! generator's `Blending`, and the bubble sprite (propeller wash, blasts, torpedoes,
//! sinking ships) has real coverage in its alpha. One mod pack ships its bubble texture as
//! a 32-bit TGA whose descriptor declares no alpha bits although the fourth byte is the
//! alpha (`notes/formats/tga.md`, "Alpha bits"); read as opaque it drew every bubble as a
//! square. Ignored by default; run with
//! `cargo test -p opensh-app --release --test it real_sprites:: -- --ignored --nocapture`.

use std::path::PathBuf;

use opensh_assets::AssetCache;
use opensh_fxdata::sinking::{self, SPRITES};
use opensh_render::{EffectSprite, SpriteAlpha};
use opensh_vfs::Vfs;

/// The root an environment variable names (relative roots against `src/`).
fn root(var: &str) -> Option<PathBuf> {
    opensh_testkit::data_root(var)
}

#[test]
#[ignore]
fn data_sprites_follow_blending_and_alpha() {
    let mut seen = 0;
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            eprintln!("skipped: {var} not set");
            continue;
        };
        seen += 1;
        let vfs = Vfs::new([root]).expect("data root readable");
        let mut cache = AssetCache::new();
        let sprites = sinking::data_sprites(&vfs, &mut cache);
        // Not every data set has every generator (one pack drops the oil fire's).
        println!("{var}: {} of {} data sprites", sprites.len(), SPRITES.len());
        assert!(
            sprites.iter().any(|(s, ..)| *s == EffectSprite::Bubbles),
            "{var}: bubble sprite found"
        );
        for (sprite, t, mode) in &sprites {
            let n = (t.width * t.height) as usize;
            let alpha: Vec<u8> = t.rgba.iter().skip(3).step_by(4).copied().collect();
            let clear = alpha.iter().filter(|&&a| a < 16).count();
            let mean = alpha.iter().map(|&a| a as f64).sum::<f64>() / n.max(1) as f64;
            println!(
                "{var}: {sprite:?} {}x{} {mode:?}: alpha mean {mean:.1}, {:.0}% clear",
                t.width,
                t.height,
                100.0 * clear as f64 / n.max(1) as f64
            );
            // The data's modes: additive flames, alpha-blended smoke and bubbles.
            let expected = match sprite {
                EffectSprite::Flame => SpriteAlpha::Luminance,
                _ => SpriteAlpha::Alpha,
            };
            assert_eq!(*mode, expected, "{var}: {sprite:?}");
            if *sprite == EffectSprite::Bubbles {
                // Small bubbles on a clear ground: most of the quad is transparent.
                assert!(
                    clear * 2 > n && mean < 128.0,
                    "{var}: bubble sprite has no coverage in its alpha"
                );
            }
        }
    }
    if seen == 0 {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
}

/// The funnel smoke look read from the data (`opensh_fxdata::funnel_smoke`): the stock
/// generator's life (12 s × 0.7), opacity (rate-weighted 0.24 × 0.5) and curves, and a dark
/// albedo (a thin brown-black wisp, as observed); sets without the generator keep the
/// renderer's default.
#[test]
#[ignore]
fn funnel_smoke_look_from_data() {
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            eprintln!("skipped: {var} not set");
            continue;
        };
        let vfs = Vfs::new([root]).expect("data root readable");
        let mut cache = AssetCache::new();
        let Some(look) = opensh_fxdata::funnel_smoke::look(&vfs, &mut cache) else {
            eprintln!("{var}: no funnel smoke generator");
            continue;
        };
        eprintln!("{var}: {look:?}");
        assert!(
            (5.0..=10.0).contains(&look.life),
            "{var}: life {}",
            look.life
        );
        assert!(
            (0.05..=0.3).contains(&look.opacity),
            "{var}: opacity {}",
            look.opacity
        );
        assert!(
            look.albedo.max_element() < 0.2,
            "{var}: albedo {}",
            look.albedo
        );
        assert!(look.alpha_keys >= 2 && look.size_keys >= 2);
        assert!(look.size_at(1.0) > 1.5, "{var}: the puffs grow");
        if var == "OPENSH_DATA" {
            assert!((look.life - 8.4).abs() < 1e-3);
            assert!((look.opacity - 0.1194).abs() < 1e-3);
        }
    }
}

/// The splash look read from the data (`opensh_app::splash`): every set's library has the
/// splash generator (flash 0.8 s) and the torpedo explosion's spray, 226, 233, 233 in stock
/// and GWX (the renderer's default), pure white in OAE.
#[test]
#[ignore]
fn splash_look_from_data() {
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            eprintln!("skipped: {var} not set");
            continue;
        };
        let vfs = Vfs::new([root]).expect("data root readable");
        let mut cache = AssetCache::new();
        let look = opensh_app::splash::look(&vfs, &mut cache);
        eprintln!("{var}: {look:?}");
        let mut want = opensh_render::SplashLook::default();
        if var == "OPENSH_DATA_OAE" {
            want.spray_albedo = opensh_render::SplashLook::spray_albedo_of([255, 255, 255]);
        }
        assert_eq!(look, Some(want), "{var}");
    }
}

/// The debris library's kinds as read: every set has the same eight one-piece boxes, 1.5 to
/// 4 m across at scale 1 (no node scales them down), so the renderer's own scale
/// (`opensh_render::sinking::DEBRIS_SCALE`, *our fit* to the observer's screenshots of the
/// original, `notes/observed/combat/sinking.md`, "Burning merchant afloat") is what makes
/// them the observed small crates and planks.
#[test]
#[ignore]
fn debris_kinds_are_metre_sized_boxes() {
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            eprintln!("skipped: {var} not set");
            continue;
        };
        let vfs = Vfs::new([root]).expect("data root readable");
        let mut cache = AssetCache::new();
        let kinds = sinking::debris_models(&vfs, &mut cache);
        assert_eq!(kinds.len(), 8, "{var}: debris kinds");
        for (k, m) in kinds.iter().enumerate() {
            let (mut lo, mut hi) = (glam::Vec3::splat(f32::MAX), glam::Vec3::splat(f32::MIN));
            for p in &m.parts {
                for &v in &p.mesh.positions {
                    let w = p.transform.transform_point3(v);
                    lo = lo.min(w);
                    hi = hi.max(w);
                }
            }
            let extent = hi - lo;
            println!("{var}: kind {k} extent {extent:.2?}");
            assert!(
                extent.max_element() > 1.5 && extent.max_element() < 4.0,
                "{var}: kind {k} extent {extent}"
            );
        }
    }
}

/// The ship fire effects the zones link (`#Fire_small`, `#Fire_big`) register in every set,
/// each with additive flames and alpha-blended smoke.
#[test]
#[ignore]
fn ship_fire_effects_from_data() {
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            eprintln!("skipped: {var} not set");
            continue;
        };
        let vfs = Vfs::new([root]).expect("data root readable");
        let mut cache = AssetCache::new();
        let set = opensh_fxdata::data_effects::DataEffectSet::load(&vfs, &mut cache);
        for id in [set.ship_fire.small, set.ship_fire.big] {
            let id = id.unwrap_or_else(|| panic!("{var}: a ship fire effect"));
            let (name, e) = &set.effects[usize::from(id.0)];
            let bitmaps = || e.emitters.iter().flat_map(|g| &g.bitmaps);
            println!("{var}: {name}, {} bitmaps", bitmaps().count());
            assert!(bitmaps().any(|b| b.additive), "{var}: {name} flames");
            assert!(bitmaps().any(|b| !b.additive), "{var}: {name} smoke");
        }
    }
}
