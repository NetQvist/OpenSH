//! Real-data tests for unit assembly (`instructions/testing.md`, group `real_units`;
//! `notes/formats/dat/unit-assembly.md`, "Assembling a unit"): superstructure under hidden hull halves,
//! paint-scheme textures, equipment materials taken from the host, funnels from the `.sim`.
//! Run: `cargo test -p opensh-assets --release --test real_units -- --ignored --nocapture`
//! with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set (relative to `src/`).

use std::time::Instant;

use opensh_assets::unit::select_equipment;
use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_formats::ini::{Comments, Ini};
use opensh_formats::scene::Scene;
use opensh_testkit::{data_sets, par_sets};
use opensh_vfs::Vfs;

/// Unit models: `data/{Sea,Submarine}/<Unit>/<Unit>.dat`.
fn unit_paths(vfs: &Vfs) -> Vec<String> {
    let mut out = Vec::new();
    for dir in ["data/Sea", "data/Submarine"] {
        for e in vfs.files_in(dir) {
            let parts: Vec<&str> = e.path.split('/').collect();
            if let [_, _, folder, file] = parts[..]
                && e.extension() == "dat"
                && file.to_lowercase() == format!("{}.dat", folder.to_lowercase())
            {
                out.push(e.path.clone());
            }
        }
    }
    out
}

/// `obj_Funnel` controllers in the unit's `.sim`.
fn funnel_controllers(vfs: &Vfs, dat: &str) -> usize {
    let sim = format!("{}.sim", dat.trim_end_matches(".dat"));
    let Ok(Ok(scene)) = vfs.read(&sim).map(|d| Scene::parse(&d)) else {
        return 0;
    };
    scene
        .controllers
        .iter()
        .filter(|c| c.class.eq_ignore_ascii_case("obj_Funnel"))
        .count()
}

#[test]
#[ignore]
fn real_units_slow_ships_assemble_fully() {
    par_sets(|set, vfs| {
        let t = Instant::now();
        let mut cache = AssetCache::new();
        let (mut units, mut failures, mut parts) = (0, Vec::new(), 0usize);
        let (mut controllers, mut funnels, mut smoke) = (0, 0, 0);
        let (mut materials, mut untextured) = (0, 0);
        for path in unit_paths(vfs) {
            let model = match load_unit(vfs, &mut cache, &path, &UnitOptions::default()) {
                Ok(m) => m,
                Err(e) => {
                    failures.push(format!("{path}: {e}"));
                    continue;
                }
            };
            units += 1;
            parts += model.parts.len();
            controllers += funnel_controllers(vfs, &path);
            funnels += model.funnels().len();
            smoke += model.funnels().iter().filter(|f| f.smoke.is_some()).count();
            for f in model.funnels() {
                assert!(f.outlet.is_finite(), "{path}: {f:?}");
            }
            let used: std::collections::BTreeSet<usize> = model
                .parts
                .iter()
                .flat_map(|p| p.mesh.submeshes.iter().map(|s| s.material))
                .collect();
            materials += used.len();
            untextured += used
                .iter()
                .filter(|&&m| model.materials[m].base_texture.is_none())
                .count();
        }
        println!(
            "{set}: {units} units, {parts} parts; funnels {funnels} of {controllers} obj_Funnel \
             controllers, {smoke} with a smoke effect; {untextured} of {materials} used materials \
             untextured; {} failed; {:?}",
            failures.len(),
            t.elapsed()
        );
        for f in failures.iter().take(10) {
            println!("  {set} {f}");
        }
        assert!(failures.is_empty(), "{set}: units fail to load");
        assert!(funnels * 10 >= controllers * 9, "{set}: funnels resolve");
    });
}

#[test]
#[ignore]
fn real_units_merchant_superstructure_and_paint() {
    let Some((_, vfs)) = data_sets().into_iter().find(|(s, _)| *s == "stock") else {
        return;
    };
    let mut cache = AssetCache::new();
    // A cargo ship whose superstructure hangs under hidden fore/aft hull halves.
    let nkc3 = load_unit(
        &vfs,
        &mut cache,
        "data/Sea/NKC3/NKC3.dat",
        &UnitOptions::default(),
    )
    .unwrap();
    let names: Vec<String> = nkc3.parts.iter().map(|p| p.name.to_lowercase()).collect();
    assert!(names.iter().any(|n| n.ends_with("_cosh")), "funnel drawn");
    assert!(names.iter().any(|n| n.contains("catarg")), "derricks drawn");
    assert!(
        !names
            .iter()
            .any(|n| n.starts_with("shd_") || n.starts_with("reflect_"))
    );
    assert_eq!(nkc3.funnels().len(), 1);
    let f = &nkc3.funnels()[0];
    assert_eq!(f.smoke.as_deref(), Some("#funnel_smoke"));
    // The outlet is on top of the funnel, well above the deck.
    let opensh_core::bounds::Aabb { min: lo, max: hi } = nkc3.bounds().unwrap();
    assert!(
        f.outlet.y > lo.y + 0.6 * (hi.y - lo.y),
        "{f:?} in {lo}..{hi}"
    );

    // The slice merchant: paint-scheme materials (no texture of their own) and texture-less
    // equipment materials both end up textured.
    let mut untextured = Vec::new();
    for variant in [1, 2, 3] {
        let options = UnitOptions {
            texture_variant: Some(variant),
            ..UnitOptions::default()
        };
        let kls = load_unit(&vfs, &mut cache, "data/Sea/NKLS_/NKLS_.dat", &options).unwrap();
        for p in &kls.parts {
            for s in &p.mesh.submeshes {
                let m = &kls.materials[s.material];
                if m.base_texture.is_none() {
                    untextured.push(format!("{variant}: {} ({})", p.name, m.name));
                }
            }
        }
    }
    assert!(untextured.is_empty(), "{untextured:?}");
    assert!(cache.textures.missing().is_empty());
}

/// The playable boats' unit models: submarine folders whose `.cfg` says
/// `HumanPlayable=YES` (`notes/content/units/submarines.md`).
fn playable_boats(vfs: &Vfs) -> Vec<String> {
    unit_paths(vfs)
        .into_iter()
        .filter(|p| p.starts_with("data/Submarine/"))
        .filter(|p| {
            let cfg = format!("{}.cfg", stem(p));
            vfs.read(&cfg).is_ok_and(|b| {
                Ini::parse(&b, Comments::Inline).sections.iter().any(|s| {
                    s.get("HumanPlayable")
                        .is_some_and(|v| v.trim().eq_ignore_ascii_case("YES"))
                })
            })
        })
        .collect()
}

/// Every playable boat's dated equipment attaches (`notes/formats/eqp.md`; `notes/formats/dat/unit-assembly.md`,
/// "Gun mounts"): for each class and date the deck gun the `.eqp` puts on slot `M01` is
/// in the model with its turret and camera dummies; the gun and flak models attached are
/// listed. Every gun turret's barrel points along the elevating node's −z.
#[test]
#[ignore]
fn real_units_slow_playable_guns_by_date() {
    let dates: Vec<u32> = (1939..=1945)
        .flat_map(|y| [y * 10000 + 101, y * 10000 + 701])
        .filter(|&d| d >= 19390901 || d == 19390701)
        .collect();
    par_sets(|set, vfs| {
        let t = Instant::now();
        let mut cache = AssetCache::new();
        let boats = playable_boats(vfs);
        assert_eq!(boats.len(), 8, "{set}: playable boats {boats:?}");
        let (mut checked, mut decks, mut turrets, mut forward) = (0, 0, 0, 0);
        let mut problems = Vec::new();
        for path in &boats {
            let eqp = vfs.read(&format!("{}.eqp", stem(path))).unwrap_or_default();
            let class = path.rsplit('/').next().unwrap_or(path);
            let mut last = String::new();
            for &date in &dates {
                // Turrets and mount points only: no textures decoded.
                let options = UnitOptions {
                    date: Some(date),
                    geometry_only: true,
                    ..UnitOptions::default()
                };
                let want: Vec<String> = select_equipment(&eqp, &options)
                    .into_iter()
                    .filter(|e| e.node.eq_ignore_ascii_case("M01"))
                    .map(|e| e.link)
                    .collect();
                let m = load_unit(vfs, &mut cache, path, &options).unwrap();
                checked += 1;
                let guns: Vec<&str> = m.turrets.iter().map(|t| t.name.as_str()).collect();
                let line = format!("{guns:?}");
                if line != last {
                    println!("  {set} {class} {date}: {line}");
                    last = line;
                }
                for link in &want {
                    let Some(t) = m.turrets.iter().find(|t| t.name.eq_ignore_ascii_case(link))
                    else {
                        problems.push(format!("{class} {date}: deck gun {link} not attached"));
                        continue;
                    };
                    decks += 1;
                    let camera = m.mount_points.iter().any(|mp| {
                        mp.name.to_ascii_lowercase().ends_with("_camera")
                            && m.is_descendant(mp.node, t.train)
                    });
                    if !camera {
                        problems.push(format!("{class} {date}: {link} has no camera dummy"));
                    }
                }
                for t in &m.turrets {
                    turrets += 1;
                    let aim = t.barrel.unwrap_or(t.train);
                    let Some(opensh_core::bounds::Aabb { min: lo, max: hi }) =
                        m.subtree_bounds(aim)
                    else {
                        continue;
                    };
                    let rest = node_world(&m, aim);
                    let c = rest.inverse().transform_point3(0.5 * (lo + hi));
                    if c.z < 0.0 && c.z.abs() > c.x.abs() {
                        forward += 1;
                    } else {
                        problems.push(format!("{class} {date}: {} barrel centre {c}", t.name));
                    }
                }
            }
        }
        println!(
            "{set}: {} boats, {checked} class-dates, {decks} deck guns where the eqp puts one, \
             {forward} of {turrets} turrets with the barrel along -z; {:?}",
            boats.len(),
            t.elapsed()
        );
        for p in problems.iter().take(20) {
            println!("  {set} {p}");
        }
        assert!(problems.is_empty(), "{set}: {} problems", problems.len());
    });
}

/// A library `.dat` whose name differs from its `.sim`'s only by a space still finds it
/// (`Vfs::companion`): every ship whose `.eqp` links a gun of such a library mounts it as a
/// turret (OAE has one such library, its armed trawler's guns).
#[test]
#[ignore]
fn real_units_library_with_a_spaced_name_mounts_its_guns() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let (mut pairs, mut mounted) = (0, 0);
        for dat in vfs.files_in("data/Library") {
            if dat.extension() != "dat" || vfs.exists(&opensh_vfs::sibling(&dat.path, "sim")) {
                continue;
            }
            let Some(sim) = vfs.companion(&dat.path, "sim") else {
                continue;
            };
            pairs += 1;
            let sim_scene = Scene::parse(&vfs.read(&sim).unwrap()).unwrap();
            let names = Scene::parse_names(&vfs.read(&dat.path).unwrap())
                .unwrap()
                .names;
            let guns: Vec<String> = sim_scene
                .controllers
                .iter()
                .filter(|c| c.class == "wpn_Cannon")
                .filter_map(|c| names.get(&c.target).map(|n| n.to_ascii_lowercase()))
                .collect();
            assert!(!guns.is_empty(), "{set}: {sim} names its cannons");
            for eqp in vfs.files_in("data/Sea") {
                if eqp.extension() != "eqp" {
                    continue;
                }
                let ini = Ini::parse(&vfs.read(&eqp.path).unwrap(), Comments::Inline);
                for section in &ini.sections {
                    let Some(link) = section.get("LinkName") else {
                        continue;
                    };
                    if !guns.contains(&link.to_ascii_lowercase()) {
                        continue;
                    }
                    let date = section
                        .get("StartDate")
                        .and_then(|d| d.trim().parse::<u32>().ok());
                    let options = UnitOptions {
                        date,
                        geometry_only: true,
                        ..UnitOptions::default()
                    };
                    let model = opensh_vfs::sibling(&eqp.path, "dat");
                    let m = load_unit(vfs, &mut cache, &model, &options).unwrap();
                    assert!(
                        m.turrets.iter().any(|t| t.name.eq_ignore_ascii_case(link)),
                        "{set}: {model} mounts {link} as a turret"
                    );
                    mounted += 1;
                }
            }
        }
        println!("{set}: {pairs} spaced library pairs, {mounted} gun links mounted");
        assert!(
            pairs == 0 || mounted > 0,
            "{set}: some ship links such a gun"
        );
    });
}

/// A path without its extension.
fn stem(path: &str) -> &str {
    path.rsplit_once('.').map_or(path, |(s, _)| s)
}

/// Model-space rest transform of a node.
fn node_world(m: &opensh_assets::Model, node: usize) -> glam::Mat4 {
    let mut out = glam::Mat4::IDENTITY;
    let mut at = Some(node);
    while let Some(i) = at {
        out = m.nodes[i].local * out;
        at = m.nodes[i].parent.filter(|&p| p < i);
    }
    out
}

/// Every unit's used materials (`documentation/rendering/under-water/surfaces-and-caustics.md`, "Surfaces under water" and
/// "Missing textures"): textures that do not resolve (by unit), untextured materials with a
/// bright base colour (the "blank white hull" symptom; none) and emissive ones (none); and
/// each unit's hull material (the one covering most of its triangles) has a decoded texture
/// that is not mostly cut away by its alpha (`notes/formats/tga.md`, "Alpha bits").
#[test]
#[ignore]
fn real_units_materials_resolve() {
    par_sets(|set, vfs| {
        let t = Instant::now();
        let mut cache = AssetCache::new();
        let (mut units, mut used_total) = (0, 0);
        let mut misses = Vec::new();
        let mut bright = Vec::new();
        let mut emissive = Vec::new();
        let mut hulls = Vec::new();
        let mut unknown_slot = Vec::new();
        let (mut hull_masked, mut worst_cut) = (0, (0.0f32, String::new()));
        for path in unit_paths(vfs) {
            let before = cache.textures.missing().len();
            let Ok(model) = load_unit(vfs, &mut cache, &path, &UnitOptions::default()) else {
                continue;
            };
            units += 1;
            for name in &cache.textures.missing()[before..] {
                misses.push(format!("{path}: {name}"));
            }
            let mut used = std::collections::BTreeMap::new();
            let mut triangles = std::collections::BTreeMap::<usize, u32>::new();
            for p in &model.parts {
                for s in &p.mesh.submeshes {
                    used.entry(s.material).or_insert(p.name.as_str());
                    *triangles.entry(s.material).or_default() += s.index_count / 3;
                }
            }
            // The hull: the material over most of the unit's triangles.
            if let Some((&i, _)) = triangles.iter().max_by_key(|&(&i, &n)| (n, usize::MAX - i)) {
                let m = &model.materials[i];
                match &m.base_texture {
                    // Faces past a multi-material node's list: their slot is unknown (`notes/formats/dat/README.md`).
                    None if m.name == "fallback" => {
                        unknown_slot.push(format!("{path}: hull faces with no material slot"));
                    }
                    None => hulls.push(format!("{path}: hull {:?} has no texture", m.name)),
                    Some(t) => {
                        let cut = cut_fraction(t);
                        if cut > worst_cut.0 {
                            worst_cut = (cut, format!("{path}: {:?}", m.name));
                        }
                        if let opensh_assets::AlphaMode::Mask(_) = m.alpha {
                            hull_masked += 1;
                            if cut > 0.5 {
                                hulls.push(format!(
                                    "{path}: hull {:?} cut out over {:.0} %",
                                    m.name,
                                    cut * 100.0
                                ));
                            }
                        }
                    }
                }
            }
            used_total += used.len();
            for (&i, part) in &used {
                let m = &model.materials[i];
                let c = m.base_color;
                if m.base_texture.is_none() && c.x.min(c.y).min(c.z) > 0.6 {
                    bright.push(format!("{path}: {:?} on {part:?} base {c}", m.name));
                }
                if m.emissive != glam::Vec3::ZERO {
                    emissive.push(format!("{path}: {:?}", m.name));
                }
            }
        }
        println!(
            "{set}: {units} units, {used_total} used materials; {} texture misses, {} untextured \
             bright, {} emissive, {} hull problems, {} hulls of unknown slot ({hull_masked} \
             hulls alpha-tested; most transparent hull texture {:.0} % below the cutoff, {}); \
             {:?}",
            misses.len(),
            bright.len(),
            emissive.len(),
            hulls.len(),
            unknown_slot.len(),
            worst_cut.0 * 100.0,
            worst_cut.1,
            t.elapsed()
        );
        let lines = misses.iter().chain(&bright).chain(&emissive);
        for l in lines.chain(&hulls).chain(&unknown_slot) {
            println!("  {set} {l}");
        }
        // The data flags no unit material as self-lit (the light-map kind `selfillu` is a
        // baked light map, `notes/formats/dat/README.md`), and a texture miss draws mid-grey, never white.
        assert!(
            emissive.is_empty(),
            "{set}: unit materials are never emissive"
        );
        assert!(bright.is_empty(), "{set}: no blank white unit material");
        // A miss is a texture absent from the data set (stock none; OAE one, a mod file
        // naming a texture no folder holds), never one the lookup failed to find.
        let files: std::collections::HashSet<String> = vfs
            .files_with_extension("tga")
            .iter()
            .filter_map(|e| e.path.rsplit('/').next().map(str::to_lowercase))
            .collect();
        let findable: Vec<&String> = misses
            .iter()
            .filter(|m| files.contains(&m.rsplit(": ").next().unwrap_or("").to_lowercase()))
            .collect();
        assert!(
            findable.is_empty(),
            "{set}: textures in the data not found: {findable:?}"
        );
        if set == "stock" {
            assert!(misses.is_empty(), "stock: every unit texture resolves");
        }
        assert!(
            hulls.is_empty(),
            "{set}: every hull textured and not cut out"
        );
    });
}

/// Share of a texture's texels whose alpha is below the mask cutoff (0.5).
fn cut_fraction(t: &opensh_assets::TextureAsset) -> f32 {
    let texels = t.rgba.len() / 4;
    let cut = t.rgba.chunks_exact(4).filter(|p| p[3] < 128).count();
    cut as f32 / texels.max(1) as f32
}

/// With `UnitOptions::wrecks` each playable boat's library guns that have a wreck carry it
/// as a mesh subtree of its own (stock: the 2 cm twin, 3.7 cm and 8.8 cm), without camera
/// dummies, and without the option no wreck is mounted.
#[test]
#[ignore]
fn real_units_boat_guns_carry_their_wrecks() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let (mut guns, mut wrecked) = (0, 0);
        let mut named = std::collections::BTreeSet::new();
        for path in playable_boats(vfs) {
            let options = UnitOptions {
                date: Some(19_420_101),
                geometry_only: true,
                wrecks: true,
                ..UnitOptions::default()
            };
            let m = load_unit(vfs, &mut cache, &path, &options).unwrap();
            let bare = UnitOptions {
                wrecks: false,
                ..options
            };
            let plain = load_unit(vfs, &mut cache, &path, &bare).unwrap();
            assert!(plain.turrets.iter().all(|t| t.wreck.is_none()), "{set}");
            for t in &m.turrets {
                guns += 1;
                let Some(w) = t.wreck else { continue };
                wrecked += 1;
                named.insert(t.name.clone());
                assert!(
                    m.parts.iter().any(|p| m.is_descendant(p.node, w)),
                    "{set} {}: wreck without a mesh",
                    t.name
                );
                assert!(
                    !m.mount_points.iter().any(|mp| m.is_descendant(mp.node, w)),
                    "{set} {}: wreck dummies kept",
                    t.name
                );
            }
        }
        println!("{set}: {wrecked} of {guns} boat guns have a wreck: {named:?}");
        assert!(wrecked > 0, "{set}: no wrecks");
    });
}
