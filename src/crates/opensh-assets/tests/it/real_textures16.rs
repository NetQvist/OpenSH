//! 16-bit textures (`#[ignore]`; group `real_textures16`; `notes/formats/tga.md`, "Alpha
//! bits"): every picture of 16-bit colours in a set, as a file or embedded in a model,
//! decodes opaque (its alpha bit ignored), so none draws fully transparent; and the
//! vegetation kit's 16-bit leaf textures on cut-out materials are still cut from their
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

/// The kit's cut-out materials whose texture is a 16-bit picture are keyed: some pixels
/// cut away (the background colour), some opaque. Stock has 25 such leaf, palm and bush
/// textures (`notes/formats/forests.md`, "Leaf textures").
#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_textures16_leaves_keyed() {
    par_sets(|set, vfs| {
        let bytes = vfs.read(KIT).expect("vegetation kit");
        let sixteen: BTreeSet<String> = scene::embedded_textures(&bytes)
            .expect("kit textures")
            .into_iter()
            .filter(|(_, t)| tga::Header::parse(t).is_ok_and(|h| h.sixteen_bit_colour()))
            .map(|(n, _)| n.to_lowercase())
            .collect();
        let mut cache = AssetCache::new();
        let mut b = ModelBuilder::new(vfs, &mut cache);
        b.add_file(KIT, Mat4::IDENTITY).expect("kit builds");
        let model = b.finish();
        let (mut keyed, mut whole) = (BTreeSet::new(), BTreeSet::new());
        for m in &model.materials {
            let (AlphaMode::Mask(_), Some(t)) = (&m.alpha, &m.base_texture) else {
                continue;
            };
            let name = t.name.to_lowercase();
            if !sixteen.contains(&name) {
                continue;
            }
            let cut = t.rgba.chunks_exact(4).any(|p| p[3] == 0);
            let shown = t.rgba.chunks_exact(4).any(|p| p[3] == 255);
            if cut && shown {
                keyed.insert(name);
            } else {
                whole.insert(name);
            }
        }
        println!(
            "{set}: kit 16-bit pictures {}, keyed on cut-out materials {}, not keyed {whole:?}",
            sixteen.len(),
            keyed.len()
        );
        if set == "stock" {
            assert_eq!(keyed.len(), 25, "{set}: keyed leaf textures");
        }
        assert!(
            sixteen.is_empty() || !keyed.is_empty(),
            "{set}: the kit's 16-bit leaves are keyed"
        );
    });
}
