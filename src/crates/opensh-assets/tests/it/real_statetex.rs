//! State-driven materials (`#[ignore]`; group `real_statetex`;
//! `notes/formats/controllers/state-materials.md`): the survey of `SelfColor`,
//! `TextureChanger`, `CityLights` and `CityLightsR` over every `.dat` and `.sim` of a set
//! (counts, decoding, targets), the models whose lit windows the builder marks, and the
//! rooms' switched bulbs and glass.
//!
//! Run: `cargo test -p opensh-assets --release --test it real_statetex -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use std::collections::BTreeMap;

use glam::{Mat4, Vec2};
use opensh_assets::model::ModelBuilder;
use opensh_assets::statetex::{
    CITY_LIGHTS_CLASSES, CityLights, SELF_COLOR_CLASS, SelfColor, TEXTURE_CHANGER_CLASS,
    TextureChange,
};
use opensh_assets::{AssetCache, Interior, SwitchDrive, interior};
use opensh_testkit::par_sets;

fn contains(bytes: &[u8], pattern: &[u8]) -> bool {
    bytes.windows(pattern.len()).any(|w| w == pattern)
}

#[derive(Debug, Default)]
struct Survey {
    /// Class → (controllers, decoded, target resolved in the file or its `.dat`).
    classes: BTreeMap<String, (usize, usize, usize)>,
    /// `SelfColor.Variable` → controllers.
    variables: BTreeMap<i32, usize>,
    /// Glass offsets seen.
    offsets: Vec<Vec2>,
    /// (night, day) levels seen.
    levels: Vec<(f32, f32)>,
}

#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_statetex_survey() {
    let start = std::time::Instant::now();
    let results = par_sets(|set, vfs| {
        let mut s = Survey::default();
        let mut cache = AssetCache::new();
        let classes = [SELF_COLOR_CLASS, TEXTURE_CHANGER_CLASS]
            .into_iter()
            .chain(CITY_LIGHTS_CLASSES);
        let patterns: Vec<Vec<u8>> = classes.map(|c| [c.as_bytes(), b"\0"].concat()).collect();
        for e in vfs.files_in("data") {
            let ext = e.extension();
            if !matches!(ext.as_str(), "dat" | "sim") {
                continue;
            }
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            if !patterns.iter().any(|p| contains(&bytes, p)) {
                continue;
            }
            let Ok(scene) = cache.scene_once(vfs, &e.path) else {
                continue;
            };
            let dat = (ext == "sim")
                .then(|| {
                    e.path
                        .rsplit_once('.')
                        .map(|(stem, _)| format!("{stem}.dat"))
                })
                .flatten()
                .and_then(|p| cache.scene_once(vfs, &p).ok());
            let look = dat.as_deref().unwrap_or(&scene);
            for c in &scene.controllers {
                let decoded = match c.class.as_str() {
                    SELF_COLOR_CLASS => SelfColor::from_controller(c).map(|b| {
                        *s.variables.entry(b.variable).or_default() += 1;
                    }),
                    TEXTURE_CHANGER_CLASS => {
                        TextureChange::from_controller(c).map(|t| s.offsets.push(t.offset))
                    }
                    k if CITY_LIGHTS_CLASSES.contains(&k) => {
                        CityLights::from_controller(c).map(|l| s.levels.push((l.night, l.day)))
                    }
                    _ => continue,
                };
                let resolved = look.node(c.target).is_some()
                    || look.materials.iter().any(|m| m.id == c.target)
                    || look.texture_maps.iter().any(|t| t.id == c.target);
                let entry = s.classes.entry(c.class.clone()).or_default();
                entry.0 += 1;
                entry.1 += usize::from(decoded.is_some());
                entry.2 += usize::from(resolved);
            }
        }
        (set, s)
    });
    for (set, s) in &results {
        println!("{set}: {:?}; variables {:?}", s.classes, s.variables);
        let expected: &[(&str, usize, usize)] = match *set {
            // (class, controllers, resolved targets)
            "stock" => &[
                ("CityLights", 6, 6),
                ("SelfColor", 86, 86),
                ("TextureChanger", 50, 50),
            ],
            "oae" => &[
                ("CityLights", 7, 7),
                ("CityLightsR", 20, 20),
                ("SelfColor", 96, 95),
                ("TextureChanger", 50, 50),
            ],
            "gwx" => &[
                ("CityLights", 16, 16),
                ("SelfColor", 76, 74),
                ("TextureChanger", 47, 47),
            ],
            _ => continue,
        };
        assert_eq!(s.classes.len(), expected.len(), "{set}: {:?}", s.classes);
        for &(class, n, resolved) in expected {
            let (count, decoded, res) = s.classes[class];
            assert_eq!((count, res), (n, resolved), "{set} {class}");
            assert_eq!(decoded, count, "{set} {class}: every body decodes");
        }
        // The bulbs' variables are 0..=11; every glass moves by half the texture.
        assert!(s.variables.keys().all(|v| (0..=11).contains(v)), "{set}");
        assert!(s.offsets.iter().all(|&o| o == Vec2::splat(0.5)), "{set}");
        // Every lit window comes on below a lower level than it goes off.
        assert!(s.levels.iter().all(|&(n, d)| n < d), "{set} {:?}", s.levels);
    }
    println!(
        "real_statetex_survey: {:.1} s",
        start.elapsed().as_secs_f64()
    );
}

/// The models with lit windows: the builder marks the materials whose self-illumination
/// map is a `CityLights` picture (stock and GWX harbour kit, the packs' town and naval
/// memorial, GWX's AC-4); OAE's harbour kit has no window pictures, and its city blocks
/// (`CityLightsR`) have no self-illumination maps to light.
#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_statetex_city_models() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut marked = BTreeMap::new();
        for file in [
            "data/Library/Harbor_kit.dat",
            "data/Library/moltenort.dat",
            "data/Land/LNM_Laboe/LNM_Laboe.dat",
            "data/Library/CityBlocks_kit.dat",
            "data/Sea/AC-4/AC-4.dat",
            "data/Sea/NPTL/NPTL.dat",
        ] {
            if !vfs.exists(file) {
                continue;
            }
            let mut b = ModelBuilder::new(vfs, &mut cache);
            b.add_file(file, Mat4::IDENTITY).unwrap();
            let m = b.finish();
            let lit: Vec<_> = m
                .materials
                .iter()
                .filter(|m| m.city_lights.is_some())
                .collect();
            assert!(
                lit.iter().all(|m| m.light_map.is_some()),
                "{set} {file}: lit windows need their picture"
            );
            let drawn = m
                .parts
                .iter()
                .flat_map(|p| p.mesh.submeshes.iter())
                .filter(|s| m.materials[s.material].city_lights.is_some())
                .count();
            let name = file.rsplit('/').next().unwrap_or(file).to_lowercase();
            marked.insert(name, (lit.len(), drawn));
        }
        println!("{set}: lit-window materials (marked, drawn submeshes) {marked:?}");
        let drawn = |name: &str| marked.get(name).map_or(0, |&(_, d)| d);
        match set {
            "stock" => assert!(drawn("harbor_kit.dat") > 0, "{set}"),
            "oae" => {
                assert_eq!(drawn("harbor_kit.dat"), 0, "{set}");
                assert_eq!(drawn("cityblocks_kit.dat"), 0, "{set}");
                assert!(drawn("moltenort.dat") > 0, "{set}");
            }
            "gwx" => {
                assert!(drawn("harbor_kit.dat") > 0, "{set}");
                assert!(drawn("ac-4.dat") > 0, "{set}");
            }
            _ => {}
        }
    });
}

/// Every room of every boat type: its bulbs and glass are switched parts with a material
/// per state (a bulb per colour, glowing in it; glass intact and cracked), and the stock
/// type VII command room has its five tube lamps.
#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_statetex_rooms() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut totals = (0, 0);
        for boat in interior::boat_types(vfs) {
            for room in interior::rooms_of(vfs, &boat) {
                let Ok(i) = Interior::load(vfs, &mut cache, &boat, room) else {
                    continue;
                };
                let m = &i.model.materials;
                for s in &i.switches {
                    match s.drive {
                        SwitchDrive::Lamp(v) => {
                            totals.0 += 1;
                            assert!((0..=11).contains(&v), "{set} {boat} {room:?}");
                            assert!(s.states.len() >= 2, "{set}");
                            // Each colour its own glow (GWX has a black one: off).
                            for &(_, variant) in s.states.iter().flatten() {
                                assert!(m[variant].emissive_untinted);
                            }
                        }
                        SwitchDrive::Glass => {
                            totals.1 += 1;
                            assert_eq!(s.states.len(), 2, "{set}");
                            for &(base, variant) in &s.states[1] {
                                assert_ne!(base, variant);
                                assert_eq!(m[variant].uv_offset, Vec2::splat(0.5));
                            }
                        }
                    }
                }
                if set == "stock" && boat == "7" && room == opensh_assets::Room::Command {
                    let tubes = i
                        .switches
                        .iter()
                        .filter(|s| matches!(s.drive, SwitchDrive::Lamp(0..=5)))
                        .count();
                    assert_eq!(tubes, 5, "type VII command room tube lamps");
                }
            }
        }
        println!("{set}: switched bulbs {}, glass {}", totals.0, totals.1);
        assert!(totals.0 > 20 && totals.1 > 20, "{set}: {totals:?}");
    });
}
