//! 16-bit textures (`#[ignore]`; group `real_textures16`; `notes/formats/tga.md`, "Alpha
//! bits"): every picture of 16-bit colours in a set, as a file or embedded in a model,
//! decodes opaque (its alpha bit ignored), so none draws fully transparent; and the
//! colour-keyed leaf textures of the vegetation and harbour kits are cut from their
//! background colour (`opensh_assets::textures::colour_key`).
//!
//! Run: `cargo test -p opensh-assets --release --test it real_textures16 -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use std::collections::BTreeSet;

use glam::Mat4;
use opensh_assets::model::ModelBuilder;
use opensh_assets::{AlphaMode, AssetCache};
use opensh_formats::{scene, tga};
use opensh_testkit::par_sets;

/// The vegetation kit (`notes/formats/forests.md`).
const KIT: &str = "data/Library/Vegetation_kit.dat";
const HARBOUR_KIT: &str = "data/Library/Harbor_kit.dat";

/// Per set: 16-bit pictures found, how many declare an alpha bit, and the ones that do not
/// decode opaque (with a reason).
#[derive(Debug, Default)]
struct Survey {
    pictures: usize,
    alpha_bit: usize,
    not_opaque: Vec<String>,
}

impl Survey {
    fn check(&mut self, what: &str, bytes: &[u8]) {
        let Ok(h) = tga::Header::parse(bytes) else {
            return;
        };
        if !h.sixteen_bit_colour() {
            return;
        }
        self.pictures += 1;
        self.alpha_bit += usize::from(h.alpha_bits() > 0);
        match tga::decode(bytes) {
            Ok(img) if img.rgba.chunks_exact(4).all(|p| p[3] == 255) => {}
            Ok(img) => {
                let clear = img.rgba.chunks_exact(4).filter(|p| p[3] == 0).count();
                self.not_opaque
                    .push(format!("{what}: {clear} clear pixels"));
            }
            Err(e) => self.not_opaque.push(format!("{what}: {e}")),
        }
    }
}

#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_textures16_decode_opaque() {
    let start = std::time::Instant::now();
    let results = par_sets(|set, vfs| {
        let entries: Vec<String> = vfs
            .files_in("data")
            .into_iter()
            .filter(|e| matches!(e.extension().as_str(), "tga" | "dat"))
            .map(|e| e.path.clone())
            .collect();
        let threads = opensh_core::parallel::all_cores();
        let parts = opensh_core::parallel::map(entries.len(), threads, |i| {
            let path = &entries[i];
            let mut s = Survey::default();
            let Ok(bytes) = vfs.read(path) else {
                return s;
            };
            if path.to_lowercase().ends_with(".tga") {
                s.check(path, &bytes);
            } else if let Ok(found) = scene::embedded_textures(&bytes) {
                for (name, tex) in found {
                    s.check(&format!("{path} ({name})"), tex);
                }
            }
            s
        });
        let mut s = Survey::default();
        for p in parts {
            s.pictures += p.pictures;
            s.alpha_bit += p.alpha_bit;
            s.not_opaque.extend(p.not_opaque);
        }
        (set, s)
    });
    for (set, s) in &results {
        println!(
            "{set}: {} pictures of 16-bit colours ({} declare an alpha bit), {} not opaque",
            s.pictures,
            s.alpha_bit,
            s.not_opaque.len()
        );
        assert!(s.pictures > 0, "{set}: the data has 16-bit pictures");
        assert!(
            s.not_opaque.is_empty(),
            "{set}: 16-bit pictures not opaque: {:?}",
            s.not_opaque
        );
    }
    println!(
        "real_textures16_decode_opaque: {:.1} s",
        start.elapsed().as_secs_f64()
    );
}

/// The colour-keyed materials of the vegetation and harbour kits are cut-outs; every leaf
/// picture (26 in stock, one of them of 24 bits, and the harbour's own trees) has its
/// background cut away and its leaves left.
#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_textures16_keyed_materials_are_cut_out() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        for (kit, least) in [(KIT, 24), (HARBOUR_KIT, 3)] {
            let mut b = ModelBuilder::new(vfs, &mut cache);
            b.add_file(kit, Mat4::IDENTITY).expect("kit builds");
            let model = b.finish();
            let mut keyed = BTreeSet::new();
            for m in model
                .materials
                .iter()
                .filter(|m| m.texture_flags & 0x40 != 0)
            {
                let t = m.base_texture.as_ref().expect("a keyed picture");
                assert!(matches!(m.alpha, AlphaMode::Mask(_)), "{set}: {}", t.name);
                let clear = t.rgba.chunks_exact(4).filter(|p| p[3] == 0).count();
                let share = clear * 100 / (t.rgba.len() / 4);
                println!("{set}: {kit}: {} {share} %", t.name);
                if clear > 0 {
                    assert!((10..90).contains(&share), "{set}: {} {share} %", t.name);
                    keyed.insert(t.name.to_lowercase());
                } else {
                    assert_eq!(kit, HARBOUR_KIT, "{set}: {} is a solid card", t.name);
                }
            }
            println!("{set}: {kit}: {} keyed pictures", keyed.len());
            assert!(keyed.len() >= least, "{set}: {kit}: {keyed:?}");
        }
    });
}
