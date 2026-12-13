//! Real-data test for the particle sprites taken from the data (`sinking::data_sprites`,
//! `documentation/rendering/effects.md`, "Effects"): each sprite's alpha mode follows its
//! generator's `Blending`, and the bubble sprite (propeller wash, blasts, torpedoes,
//! sinking ships) has real coverage in its alpha. One mod pack ships its bubble texture as
//! a 32-bit TGA whose descriptor declares no alpha bits although the fourth byte is the
//! alpha (`notes/formats/tga.md`, "Alpha bits"); read as opaque it drew every bubble as a
//! square. Ignored by default; run with
//! `cargo test -p opensh-app --release --test it real_sprites:: -- --ignored --nocapture`.

use std::path::{Path, PathBuf};

use opensh_app::sinking::{self, SPRITES};
use opensh_assets::AssetCache;
use opensh_render::{EffectSprite, SpriteAlpha};
use opensh_vfs::Vfs;

/// The root an environment variable names (relative roots against `src/`).
fn root(var: &str) -> Option<PathBuf> {
    let mut root = PathBuf::from(std::env::var_os(var)?);
    if root.is_relative() {
        root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root);
    }
    Some(root)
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
