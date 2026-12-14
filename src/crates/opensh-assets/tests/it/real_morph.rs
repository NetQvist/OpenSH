//! Vertex morphs of meshes (`#[ignore]`; group `real_morph`; `notes/formats/anm.md`, "Mesh
//! morphs in `.dat` files"): every `MeshAnimation` or `SynchroMesh` node of the model files builds a morph
//! base, and the ones whose file carries a track on their mesh decode it: frames that fit the
//! mesh, a positive length, finite poses, and posed frames that differ from the stored mesh.
//!
//! Run: `cargo test -p opensh-assets --release --test it real_morph -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use std::collections::BTreeMap;

use glam::Mat4;
use opensh_assets::AssetCache;
use opensh_assets::deck_crew::DeckRun;
use opensh_assets::model::ModelBuilder;
use opensh_assets::morph::is_morph_class;
use opensh_testkit::par_sets;

/// Folders whose model files are surveyed.
const FOLDERS: [&str; 6] = [
    "data/Library",
    "data/Objects",
    "data/Land",
    "data/Sea",
    "data/Air",
    "data/Submarine",
];

#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_morph_mesh_morphs_decode() {
    let results = par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let (mut nodes, mut own, mut bytes) = (0, 0, 0usize);
        // Frame rate (frames per second, rounded) → morphs.
        let mut rates: BTreeMap<u32, usize> = BTreeMap::new();
        let mut first_is_rest = 0;
        let mut seen = std::collections::HashSet::new();
        for folder in FOLDERS {
            for e in vfs.files_in(folder) {
                if e.extension() != "dat" {
                    continue;
                }
                let Ok(scene) = cache.scene(vfs, &e.path) else {
                    continue;
                };
                if !scene.controllers.iter().any(|c| is_morph_class(&c.class)) {
                    continue;
                }
                let mut b = ModelBuilder::new(vfs, &mut cache);
                b.set_geometry_only(true);
                if b.add_file(&e.path, Mat4::IDENTITY).is_err() {
                    continue;
                }
                let model = b.finish();
                for m in &model.morphs {
                    nodes += 1;
                    assert_eq!(
                        m.base.remap.len(),
                        m.mesh.positions.len(),
                        "{set} {}",
                        e.path
                    );
                    let Some(morph) = &m.own else { continue };
                    own += 1;
                    if seen.insert(std::sync::Arc::as_ptr(&morph.data)) {
                        bytes += morph.data.bytes();
                    }
                    let name = &model.nodes[m.node].name;
                    assert!(morph.frame_count() >= 2, "{set} {} {name}", e.path);
                    assert!(morph.duration() > 0.0, "{set} {} {name}", e.path);
                    let rate = (morph.frame_count() - 1) as f64 / morph.duration();
                    *rates.entry(rate.round() as u32).or_default() += 1;
                    let (rest, _) = morph.sample(morph.rest());
                    let (first, _) = morph.sample(morph.pose_at(0.0));
                    let (mid, _) = morph.sample(morph.looped(morph.duration() * 0.5));
                    assert!(mid.iter().all(|p| p.is_finite()));
                    let gap = |a: &[glam::Vec3], b: &[glam::Vec3]| {
                        a.iter()
                            .zip(b)
                            .map(|(p, q)| p.distance(*q))
                            .fold(0.0, f32::max)
                    };
                    if gap(&first, &rest) < 0.01 {
                        first_is_rest += 1;
                    }
                    assert!(
                        gap(&mid, &rest) > 1e-3 || gap(&first, &mid) > 1e-3,
                        "{set} {} {name}: the morph does not move",
                        e.path
                    );
                }
            }
        }
        println!(
            "{set}: {nodes} morphing parts, {own} with their file's morph \
             ({} distinct, {:.1} MB), first frame = stored mesh within 1 cm in {first_is_rest}, \
             frames/s {rates:?}",
            seen.len(),
            bytes as f64 / 1e6
        );
        (set, nodes, own)
    });
    for (set, nodes, own) in results {
        assert!(nodes > 0 && own > 0, "{set}");
    }
}

/// OAE's crew on deck (`opensh_assets::deck_crew`): every figure of the deck-crew library
/// runs its graph to clips that move its head and morph its body, and a minute of
/// replay shows a waving or idle body away from its stored shape.
#[test]
#[ignore = "real data (OPENSH_DATA, OPENSH_DATA_OAE, OPENSH_DATA_GWX)"]
fn real_morph_deck_crew_plays() {
    let results = par_sets(|set, vfs| {
        let path = "data/Library/Ani _Crew.dat";
        if !vfs.exists(path) {
            return (set, None);
        }
        let mut cache = AssetCache::new();
        let mut b = ModelBuilder::new(vfs, &mut cache);
        b.add_file(path, Mat4::IDENTITY).expect("deck crew library");
        let model = b.finish();
        let figures = opensh_assets::deck_crew::deck_figures(vfs, &mut cache, &model);
        let mut bodies = 0;
        for f in &figures {
            let name = &model.nodes[f.node].name;
            assert!(f.clips.iter().all(|c| c.binding.is_some()), "{set} {name}");
            let mut p = f.player(0);
            let mut moved = false;
            let mut clips = std::collections::BTreeSet::new();
            for i in 0..600 {
                let t = f64::from(i) * 0.1;
                f.advance(
                    &mut p,
                    DeckRun {
                        epoch: 0,
                        since: t,
                        wave: None,
                    },
                );
                let pose = f.pose(&p, t);
                clips.extend(pose.clip.map(|c| f.clips[c].clip.name.clone()));
                if let (Some(c), Some(b)) = (pose.clip, pose.body) {
                    let (_, morph) = f.clips[c].body.as_ref().unwrap();
                    let (posed, normals) = morph.sample(b);
                    let (rest, _) = morph.sample(morph.rest());
                    assert!(normals.iter().all(|n| (n.length() - 1.0).abs() < 0.05));
                    moved |= posed.iter().zip(&rest).any(|(a, r)| a.distance(*r) > 0.01);
                }
            }
            if f.clips.iter().any(|c| c.body.is_some()) {
                bodies += 1;
                assert!(moved, "{set} {name}: the body never moves");
            }
            // The wave's order (ahead slow) from 5 s on: once the clips queued before it
            // have played, the figure only waves (`cod_wi_…`), drawn always or only now.
            assert_eq!(f.wave_cue.as_deref(), Some("Ahead_slow"), "{set} {name}");
            let run = |t: f64| DeckRun {
                epoch: 9,
                since: t,
                wave: (t >= 5.0).then_some(5.0),
            };
            let mut always = f.player(9);
            for i in 0..=900 {
                let t = f64::from(i) * 0.1;
                f.advance(&mut always, run(t));
                if t >= 40.0 {
                    let c = f
                        .pose(&always, t)
                        .clip
                        .map(|c| f.clips[c].clip.name.to_lowercase());
                    assert!(
                        c.as_deref().is_some_and(|c| c.starts_with("cod_wi")),
                        "{set} {name} at {t}: {c:?}"
                    );
                }
            }
            let mut now = f.player(0);
            f.advance(&mut now, run(90.0));
            assert_eq!(f.pose(&always, 90.0), f.pose(&now, 90.0), "{set} {name}");
            println!("{set} {name}: {} clips, played {clips:?}", f.clips.len());
        }
        (set, Some((figures.len(), bodies)))
    });
    for (set, r) in results {
        if let Some((figures, bodies)) = r {
            println!("{set}: {figures} deck figures, {bodies} with a body morph");
            if set == "oae" {
                assert!(figures >= 9 && bodies >= 9, "{set}");
            }
        }
    }
}
