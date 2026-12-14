//! Real-data test for the propeller wash read from the particle library
//! (`opensh_app::prop_wash`, `documentation/rendering/propeller-wash.md`, "Propeller wash"):
//! every set has `#Propeller_wake` with three bubble bitmaps (stock: 20 / 35 / 10 a second
//! × `DensityScale` 0.5, `Life` 1.5 s × `LifeScale` 1.4, `Size` 0.06 × `SizeScale` 4.5, light
//! blue, rising), the packs fading it out between 10 and 35 m from the camera, and each
//! bitmap's texture loads as an alpha sprite. Ignored by default; run with
//! `cargo test -p opensh-app --release --test it real_prop_wash:: -- --ignored --nocapture`.

use std::path::{Path, PathBuf};

use opensh_app::{prop_wash, sinking};
use opensh_assets::AssetCache;
use opensh_render::SpriteAlpha;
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
fn propeller_wash_from_the_particle_library() {
    let mut seen = 0;
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            eprintln!("skipped: {var} not set");
            continue;
        };
        seen += 1;
        // The packs are layered over stock, as the game reads them.
        let mut roots = Vec::new();
        if var != "OPENSH_DATA"
            && let Some(stock) = root_of_stock()
        {
            roots.push(stock);
        }
        roots.push(root);
        let vfs = Vfs::new(roots).expect("data roots readable");
        let mut cache = AssetCache::new();
        let wash = prop_wash::read(&vfs, &mut cache).expect("the propeller wash generator");
        println!("{var}: {wash:?}");
        assert_eq!(wash.bitmaps.len(), 3, "{var}: three bitmaps");
        for b in &wash.bitmaps {
            assert!((b.life - 2.1).abs() < 0.01, "{var}: life {}", b.life);
            assert!((b.size - 0.27).abs() < 0.01, "{var}: size {}", b.size);
            assert!(b.velocity.y > 0.1 && b.weight < 0.0, "{var}: rising");
            assert!(b.colour.z >= b.colour.x, "{var}: bluish {:?}", b.colour);
            assert!(
                b.opacity_curve.last().is_some_and(|k| k.y == 0.0),
                "fades out"
            );
        }
        let rates: Vec<f32> = wash.bitmaps.iter().map(|b| b.rate).collect();
        assert_eq!(rates, vec![10.0, 17.5, 5.0], "{var}");
        match var {
            "OPENSH_DATA" => assert!(wash.fade.is_none(), "stock: no far scale"),
            _ => {
                let f = wash.fade.expect("the packs' far scale");
                assert_eq!((f.near, f.far, f.far_share), (10.0, 35.0, 0.0), "{var}");
            }
        }
        for i in 0..3 {
            let t = sinking::particle_texture(&vfs, &mut cache, prop_wash::PROPELLER_WAKE, i)
                .expect("bitmap texture");
            let mode = sinking::particle_alpha(&vfs, &mut cache, prop_wash::PROPELLER_WAKE, i);
            println!(
                "{var}: bitmap {i}: {} {}x{} {mode:?}",
                t.name, t.width, t.height
            );
            // White textures whose alpha is the coverage: fine bubbles, mostly clear (the
            // colour carries nothing; read as coverage they would be opaque squares).
            let n = (t.width * t.height).max(1) as usize;
            let alpha = t.rgba.iter().skip(3).step_by(4);
            let mean = alpha.clone().map(|&a| f64::from(a)).sum::<f64>() / n as f64;
            let clear = alpha.filter(|&&a| a < 16).count();
            let grey = t.rgba.chunks(4).map(|p| f64::from(p[0])).sum::<f64>() / n as f64;
            println!(
                "{var}: bitmap {i}: alpha mean {mean:.1}, {clear} of {n} clear, grey {grey:.0}"
            );
            assert!(
                mean < 64.0 && clear * 2 > n,
                "{var}: bitmap {i} coverage in its alpha"
            );
            assert!(grey > 200.0, "{var}: bitmap {i} a white texture");
            assert_eq!(mode, Some(SpriteAlpha::Alpha), "{var}: bitmap {i}");
        }
    }
    if seen == 0 {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
}

fn root_of_stock() -> Option<PathBuf> {
    root("OPENSH_DATA")
}
