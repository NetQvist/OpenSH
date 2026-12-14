//! Hazard models from the data (`#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX`, each skipped when unset): every set has the mine and the net panel;
//! the sets with lifeboats have both rafts, their crews (with their figures' morph loops)
//! and both men in the water
//! (`opensh::hazards`; the sizes are printed), and some debris pieces put out men in the
//! water (stock's none).

use std::path::PathBuf;

use opensh::hazards::{
    LIFEBOAT_CREWS, LIFEBOAT_NODES, MINE_NODE, NET_NODE, SWIMMER_NODES, file_model,
};
use opensh::world::weapons::library_model;
use opensh_assets::{AssetCache, Model};
use opensh_vfs::Vfs;

fn root(var: &str) -> Option<PathBuf> {
    let root = PathBuf::from(std::env::var_os(var)?);
    Some(if root.is_relative() {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root)
    } else {
        root
    })
}

fn size(label: &str, m: &Model) -> glam::Vec3 {
    let (lo, hi) = m.bounds().unwrap_or_else(|| panic!("{label}: no bounds"));
    let s = hi - lo;
    println!("  {label}: {:.2} x {:.2} x {:.2} m", s.x, s.y, s.z);
    s
}

fn check_set(var: &str) {
    let Some(root) = root(var) else {
        eprintln!("{var} not set; skipped");
        return;
    };
    let vfs = Vfs::new([root]).expect("data root");
    let mut cache = AssetCache::new();
    println!("{var}:");
    let mine = library_model(&vfs, &mut cache, MINE_NODE).expect("mine model");
    let s = size(MINE_NODE, &mine);
    assert!(s.x > 1.0 && s.x < 6.0, "{var}: mine {s}");
    let net = library_model(&vfs, &mut cache, NET_NODE).expect("net model");
    let s = size(NET_NODE, &net);
    assert!(s.x > 50.0 && s.y > 20.0, "{var}: net panel {s}");
    let sets_lifeboats = vfs.exists(opensh_sim::hazards::LIFEBOAT_MODEL.0);
    let men = opensh_app::sinking::debris_swimmers(&vfs, &mut cache, &SWIMMER_NODES);
    let kinds = opensh_app::sinking::debris_models(&vfs, &mut cache).len();
    println!("  debris men per kind: {men:?}");
    assert_eq!(men.len(), kinds, "{var}: one list per debris kind");
    let linked = men.iter().flatten().count();
    if !sets_lifeboats {
        println!("  no lifeboat models");
        assert_eq!(linked, 0, "{var}: no men in the water without the library");
        return;
    }
    assert!(
        linked >= 3,
        "{var}: {linked} men in the water on the debris"
    );
    for m in men.iter().flatten() {
        assert!(m.offset.length() < 50.0 && m.variant < 2, "{var}: {m:?}");
    }
    for n in LIFEBOAT_NODES {
        let m = library_model(&vfs, &mut cache, n).unwrap_or_else(|e| panic!("{var} {n}: {e:#}"));
        let s = size(n, &m);
        assert!(s.x.max(s.z) > 3.0 && s.x.max(s.z) < 15.0, "{var}: {n} {s}");
    }
    for n in SWIMMER_NODES {
        let m = library_model(&vfs, &mut cache, n).unwrap_or_else(|e| panic!("{var} {n}: {e:#}"));
        let s = size(n, &m);
        assert!(s.max_element() < 3.0, "{var}: {n} {s}");
    }
    let crews: Vec<Model> = LIFEBOAT_CREWS
        .iter()
        .filter(|p| vfs.exists(p))
        .map(|p| file_model(&vfs, &mut cache, p).unwrap_or_else(|e| panic!("{var} {p}: {e:#}")))
        .collect();
    println!("  {} lifeboat crew files", crews.len());
    assert!(!crews.is_empty(), "{var}: no lifeboat crew");
    // The waving and weeping figures loop their file's own morph (played on game time,
    // `HazardModels::pose_morphs`).
    for crew in &crews {
        let loops: Vec<f64> = crew
            .morphs
            .iter()
            .filter_map(|m| m.own.as_ref().map(|o| o.duration()))
            .collect();
        println!("  crew morph loops: {loops:.1?} s");
        assert!(
            loops.len() >= 3 && loops.iter().all(|&d| d > 1.0),
            "{var}: crew morphs {loops:?}"
        );
    }
    // The lifeboats' own loop: in the sound table, looping, and its file decodes.
    let files: std::sync::Arc<dyn opensh_audio::SoundFiles> = std::sync::Arc::new(vfs);
    let bank = opensh_audio::SoundBank::open(files.clone()).expect("sound table");
    let def = bank
        .get(opensh_gamesound::audio::LIFEBOAT_SOUND)
        .unwrap_or_else(|| panic!("{var}: no lifeboat sound"));
    let path = def.path.clone().expect("lifeboat sound file");
    let mut source = opensh_audio::stream::open_source(files.read(&path).expect("file"), &path)
        .expect("lifeboat sound decodes");
    let mut pcm = Vec::new();
    while source.next_chunk(&mut pcm).expect("decodes") {}
    println!(
        "  lifeboat sound: looping {}, heard within {} m, {:.1} s",
        def.looping,
        def.max_radius,
        pcm.len() as f64 / 2.0 / f64::from(source.sample_rate())
    );
    assert!(def.looping && !pcm.is_empty(), "{var}");
}

#[test]
#[ignore = "needs OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX"]
fn real_hazards_models_load() {
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        check_set(var);
    }
}

/// The simulation's burning oil lasts the particle library's `#Burnning_oil` `LifeTime`
/// of each set, handed over at load (`opensh::session::hand_over_data`).
#[test]
#[ignore]
fn real_hazards_burning_oil_life_from_the_particle_library() {
    for (label, vfs) in opensh_testkit::data_sets() {
        let mut cache = AssetCache::default();
        let life =
            opensh_app::sinking::generator_life(&vfs, &mut cache, opensh_app::sinking::BURNING_OIL)
                .unwrap_or_else(|| panic!("{label}: no burning-oil life"));
        let mut state = opensh_sim::SimState::new(1);
        opensh::session::hand_over_data(&vfs, &mut state);
        println!("{label}: burning oil lasts {life} s");
        assert_eq!(state.fire.oil_life(), life, "{label}");
        assert!((30.0..600.0).contains(&life), "{label}: {life}");
    }
}

/// The lifeboats' sound comes from the lifeboat library's `.dsd`: its source names the
/// table's lifeboat loop and its `AmbientVolume` silences it inside the hull (the packs;
/// stock has no lifeboats).
#[test]
#[ignore]
fn real_hazards_lifeboat_sound_from_its_dsd() {
    use opensh_gamesound::unit_sounds::{Listening, dsd_path, parse_dsd};
    for (label, vfs) in opensh_testkit::data_sets() {
        let path = dsd_path(opensh_sim::hazards::LIFEBOAT_MODEL.0).expect("dsd path");
        let Ok(bytes) = vfs.read(&path) else {
            println!("{label}: no lifeboat sound file");
            continue;
        };
        let sounds = parse_dsd(&bytes).expect("dsd parses");
        let s = sounds.sources.first().expect("a source");
        println!("{label}: lifeboat sound {} gains {:?}", s.name, s.gains);
        assert_eq!(s.name, opensh_gamesound::audio::LIFEBOAT_SOUND, "{label}");
        assert_eq!(s.gains.gain(false, Listening::Interior), 0.0, "{label}");
        assert!(s.gains.gain(false, Listening::AboveWater) > 0.5, "{label}");
    }
}
