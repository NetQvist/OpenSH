//! Real-data test for the hull damage marks' data (`opensh_app::visual_damage`,
//! `notes/formats/val.md`, `VisualDamage`): a stock merchant's controller and its two
//! textures from `data/Misc`, and in every set each ship and boat class with a complete
//! controller whose textures load (a few mod units name files their set lacks). Ignored by
//! default; run with `cargo test -p opensh-app --test it real_hull_marks:: -- --ignored`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use opensh_app::visual_damage::{self, VisualDamage};
use opensh_vfs::Vfs;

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
fn real_hull_marks_stock_merchant_and_textures() {
    let Some(root) = root("OPENSH_DATA") else {
        eprintln!("skipped: OPENSH_DATA not set");
        return;
    };
    let vfs = Vfs::new([root]).expect("data root readable");
    let v = visual_damage::read(&vfs, "data/Sea/NKSs_/NKSs_.dat").expect("a VisualDamage");
    assert_eq!(
        v,
        VisualDamage {
            min_damage: 10.0,
            max_damage: 90.0,
            min_range: 0.3,
            max_range: 1.0,
            min_alpha: 0.5,
            mask: "Expl_mask01_a.tga".into(),
            dirt: "Damage_metal_a.tga".into(),
            dirt_tile: 1.0,
            dirt_angle: 45.0,
        }
    );
    for name in [&v.mask, &v.dirt] {
        let t = visual_damage::load_texture(&vfs, name).expect("the texture");
        assert_eq!((t.width, t.height), (64, 64), "{name}");
        // Black, the shape in the alpha.
        assert!(t.pixels.chunks(4).all(|p| p[..3] == [0, 0, 0]), "{name}");
        let alpha: u64 = t.pixels.chunks(4).map(|p| u64::from(p[3])).sum();
        assert!(alpha > 0, "{name}");
    }
    // The mask is densest in the middle (the splotch's core), faint at the corners.
    let mask = visual_damage::load_texture(&vfs, &v.mask).unwrap();
    let a = |x: usize, y: usize| mask.pixels[4 * (y * 64 + x) + 3];
    assert!(a(32, 32) > 200 && a(1, 1) < 40, "{} {}", a(32, 32), a(1, 1));
}

#[test]
#[ignore]
fn real_hull_marks_every_class_names_loadable_textures() {
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            eprintln!("skipped: {var} not set");
            continue;
        };
        let vfs = Vfs::new([root]).expect("data root readable");
        let (mut classes, mut marked) = (0, 0);
        let mut names = BTreeSet::new();
        for e in vfs.files_with_extension("val") {
            let lower = e.path.to_ascii_lowercase();
            if !(lower.starts_with("data/sea/") || lower.starts_with("data/submarine/")) {
                continue;
            }
            let dat = format!("{}.dat", &e.path[..e.path.len() - 4]);
            if !vfs.exists(&dat) {
                continue;
            }
            classes += 1;
            if let Some(v) = visual_damage::read(&vfs, &dat) {
                marked += 1;
                names.insert(v.mask.to_ascii_lowercase());
                names.insert(v.dirt.to_ascii_lowercase());
            }
        }
        let loaded = names
            .iter()
            .filter(|n| visual_damage::load_texture(&vfs, n).is_some())
            .count();
        eprintln!("{var}: {marked} of {classes} classes marked; textures {loaded} of {names:?}");
        // Nearly every ship and boat class has marks (two OAE ones have an empty controller).
        assert!(marked * 100 >= classes * 95, "{marked} of {classes}");
        // At most one set's names point at files it lacks (GWX's `_small` pair).
        assert!(
            loaded >= 2 && names.len() - loaded <= 2,
            "{loaded} of {names:?}"
        );
    }
}
