//! Animated textures (`#[ignore]`; group `real_texanim`;
//! `notes/formats/controllers/dat-rendering.md`, "`AnimatedTexture`", and "Texture
//! animation in the data"): the survey of the time-driven texture controllers over every
//! `.dat` of a set. `AnimatedTexture` occurs only in the packs' flag library (OAE 2, GWX 1),
//! decodes as a 2 × 2 grid of 4 tiles stepped about every 1,111 s over a single picture
//! whose UVs cover the whole picture (so the flag is not shifted: it stays as drawn);
//! `Caustics` carries its frame rate on hundreds of nodes.
//!
//! Run: `cargo test -p opensh-assets --release --test it real_texanim -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use std::collections::BTreeMap;

use glam::Mat4;
use opensh_assets::AssetCache;
use opensh_assets::model::ModelBuilder;
use opensh_assets::texanim::{self, TexUnit, TextureAnimation};
use opensh_formats::controllers::{self, Value};
use opensh_testkit::par_sets;

/// The flag library of the packs.
const FLAG_LIBRARY: &str = "data/Library/SubsFlag.dat";

fn contains(bytes: &[u8], pattern: &[u8]) -> bool {
    let first = pattern[0];
    bytes
        .iter()
        .enumerate()
        .filter(|&(_, &b)| b == first)
        .any(|(i, _)| bytes[i..].starts_with(pattern))
}

#[derive(Debug, Default)]
struct Survey {
    files: usize,
    /// (file, decoded animation) per `AnimatedTexture` controller.
    animated: Vec<(String, Option<TextureAnimation>)>,
    caustics: usize,
    /// `Caustics.FPS` (rounded) → controllers.
    caustic_rates: BTreeMap<u32, usize>,
    /// `Caustics` placement (`ScaleX ScaleY OffsetY ScaleZ`) → controllers and a file.
    caustic_places: BTreeMap<String, (usize, String)>,
    caustic_targets: BTreeMap<&'static str, usize>,
}

#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_texanim_survey() {
    let start = std::time::Instant::now();
    let results = par_sets(|set, vfs| {
        let mut s = Survey::default();
        let mut cache = AssetCache::new();
        for e in vfs.files_in("data") {
            if e.extension() != "dat" {
                continue;
            }
            s.files += 1;
            let Ok(bytes) = vfs.read(&e.path) else {
                continue;
            };
            let has_anim = contains(&bytes, b"AnimatedTexture\0");
            let has_caustics = contains(&bytes, b"Caustics\0");
            if !has_anim && !has_caustics {
                continue;
            }
            let Ok(scene) = cache.scene_once(vfs, &e.path) else {
                continue;
            };
            for c in &scene.controllers {
                if c.class == texanim::CLASS {
                    s.animated
                        .push((e.path.clone(), TextureAnimation::from_controller(c)));
                } else if c.class == "Caustics" {
                    s.caustics += 1;
                    let fps = controllers::decode(c)
                        .ok()
                        .and_then(|b| b.tree().and_then(|t| t.get("FPS").and_then(Value::as_f32)));
                    if let Some(fps) = fps {
                        *s.caustic_rates.entry(fps.round() as u32).or_default() += 1;
                    }
                    let on_mesh = scene.node(c.target).is_some_and(|n| !n.mesh.is_none());
                    *s.caustic_targets
                        .entry(if on_mesh {
                            "mesh node"
                        } else if scene.node(c.target).is_some() {
                            "other node"
                        } else {
                            "not a node"
                        })
                        .or_default() += 1;
                    if let Some(p) = opensh_assets::caustics::Caustics::from_controller(c) {
                        let key = format!("{:?} {} {:?}", p.scale, p.offset_y, p.fps);
                        let e = s.caustic_places.entry(key).or_insert((0, e.path.clone()));
                        e.0 += 1;
                    }
                }
            }
        }
        (set, s)
    });
    for (set, s) in &results {
        println!(
            "{set}: {} .dat files; AnimatedTexture {} ({:?}); Caustics {} by FPS {:?}",
            s.files,
            s.animated.len(),
            s.animated
                .iter()
                .map(|(_, a)| a.map(|a| (a.tiles, a.frames, a.speed, a.unit)))
                .collect::<Vec<_>>(),
            s.caustics,
            s.caustic_rates
        );
        println!("  {set} caustics targets {:?}", s.caustic_targets);
        for (k, (n, file)) in &s.caustic_places {
            println!("  {set} caustics {k}: {n} (e.g. {file})");
        }
        let expected = match *set {
            "stock" => 0,
            "oae" => 2,
            "gwx" => 1,
            _ => continue,
        };
        assert_eq!(
            s.animated.len(),
            expected,
            "{set}: AnimatedTexture controllers"
        );
        for (path, a) in &s.animated {
            assert!(
                path.eq_ignore_ascii_case(FLAG_LIBRARY),
                "{set}: only the flag library: {path}"
            );
            let a = a.expect("decodes");
            assert_eq!((a.tiles, a.frames), ([2, 2], 4), "{set}");
            assert!(a.speed > 0.0);
        }
        assert!(s.caustics > 100, "{set}: Caustics on many nodes");
        assert!(
            s.caustic_rates.keys().all(|&f| f <= 16),
            "{set}: caustic frame rates {:?}",
            s.caustic_rates
        );
    }
    println!(
        "real_texanim_survey: {:.1} s",
        start.elapsed().as_secs_f64()
    );
}

/// The packs' flags: the war flag's controller steps about every 1,111 s, but its mesh's
/// UVs cover the whole picture, which a tile shift would wrap round: no material of the
/// library plays an animation, and the flags stay as drawn however long the game runs. The
/// picture is not a sheet of the tiles (the inspection aid says so). The civilian flag's
/// controller names the second texture stage, which its material lacks.
#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_texanim_flags_stay_still() {
    par_sets(|set, vfs| {
        if !vfs.exists(FLAG_LIBRARY) {
            assert_eq!(set, "stock", "{set}: the packs have the flag library");
            return;
        }
        let mut cache = AssetCache::new();
        let scene = cache.scene(vfs, FLAG_LIBRARY).expect("flag library");
        let animations: Vec<TextureAnimation> = scene
            .controllers
            .iter()
            .filter_map(TextureAnimation::from_controller)
            .collect();
        assert!(!animations.is_empty(), "{set}");
        // The controllers' timing as the data has it: a first step after about 1,111 s.
        let war_anim = animations
            .iter()
            .find(|a| a.unit == TexUnit::Base)
            .expect("the war flag's controller");
        let first_step = war_anim.start_delay_s + 1.0 / war_anim.speed;
        assert!(
            (1000.0..1250.0).contains(&first_step),
            "{set}: first tile step at {first_step} s"
        );
        // The nodes carrying the controller: their meshes' UVs span more than one tile.
        let mut checked = 0;
        for c in scene
            .controllers
            .iter()
            .filter(|c| c.class == texanim::CLASS)
        {
            let (Some(a), Some(mesh)) = (
                TextureAnimation::from_controller(c),
                scene.node(c.target).and_then(|n| scene.mesh(n.mesh)),
            ) else {
                continue;
            };
            if a.unit == TexUnit::Base {
                assert!(!a.steps_on_mesh(mesh, None), "{set}: a whole picture");
                checked += 1;
            }
        }
        assert!(
            checked > 0,
            "{set}: the war flag's controller sits on a mesh node"
        );
        let mut b = ModelBuilder::new(vfs, &mut cache);
        b.add_file(FLAG_LIBRARY, Mat4::IDENTITY)
            .expect("flag library builds");
        let model = b.finish();
        assert!(
            model.materials.iter().all(|m| m.animation.is_none()),
            "{set}: no flag material shifts"
        );
        let war = model
            .materials
            .iter()
            .find(|m| m.name.to_lowercase().contains("mil") && m.base_texture.is_some())
            .expect("the war flag's material");
        let flag = war.base_texture.clone().expect("war flag texture");
        for a in animations.iter().filter(|a| a.unit == TexUnit::Base) {
            assert!(!a.is_sheet(&flag), "{set}: the war flag is one picture");
        }
        println!(
            "{set}: {} AnimatedTexture, flag texture {}x{}: controller step every {first_step:.1} s, not shifted",
            animations.len(),
            flag.width,
            flag.height
        );
    });
}

/// The data's caustics (`documentation/rendering/under-water/surfaces-and-caustics.md`, "Caustics"): the picture
/// is a 1 × 4 flip-book whose frames pass the sheet check, and the sensors library, whose
/// meshes carry `Caustics`, builds materials that carry the controller's placement.
#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_texanim_caustics_from_the_data() {
    use opensh_assets::caustics::{self, Caustics};
    const LIBRARY: &str = "data/Library/Sensors.dat";
    par_sets(|set, vfs| {
        let bytes = vfs.read(caustics::TEXTURE).expect("caustics picture");
        let image = opensh_formats::tga::decode(&bytes).expect("caustics picture decodes");
        assert_eq!((image.width, image.height), (512, 256), "{set}");
        let picture = opensh_assets::textures::TextureAsset {
            name: caustics::TEXTURE.into(),
            width: image.width,
            height: image.height,
            rgba: image.rgba,
            ..Default::default()
        };
        let any = Caustics {
            scale: [0.0, -1.0, 1.0],
            offset_y: 0.4,
            fps: 16.0,
        };
        assert!(
            any.flip_book().is_sheet(&picture),
            "{set}: four alike frames"
        );
        let mut cache = AssetCache::new();
        let mut b = ModelBuilder::new(vfs, &mut cache);
        b.add_file(LIBRARY, Mat4::IDENTITY)
            .expect("sensors library builds");
        let model = b.finish();
        let lit: Vec<Caustics> = model.materials.iter().filter_map(|m| m.caustics).collect();
        assert!(!lit.is_empty(), "{set}: materials with caustics");
        assert!(lit.iter().all(|c| c.fps > 0.0), "{set}: {lit:?}");
        println!(
            "{set}: {} of {} materials with caustics",
            lit.len(),
            model.materials.len()
        );
    });
}
