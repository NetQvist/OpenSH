//! Real-data tests for animation clips (`instructions/testing.md`, group `real_anim`;
//! `notes/formats/anm.md`, `documentation/animation.md`).
//! Run: `cargo test -p opensh-assets --release --test real_anim -- --ignored --nocapture`
//! with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set (relative to `src/`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use glam::{Mat4, Quat};
use opensh_assets::anim::binding_key;
use opensh_assets::{AssetCache, Pose, UnitOptions, frame, load_unit};
use opensh_vfs::Vfs;

/// The data sets whose variable is set (relative roots resolve against `src/`).
fn data_sets() -> Vec<(&'static str, Vfs)> {
    let mut out = Vec::new();
    for (name, var) in [
        ("stock", "OPENSH_DATA"),
        ("OAE", "OPENSH_DATA_OAE"),
        ("GWX", "OPENSH_DATA_GWX"),
    ] {
        let Some(root) = std::env::var_os(var) else {
            eprintln!("{name}: skipped, set {var}");
            continue;
        };
        let mut root = PathBuf::from(root);
        if root.is_relative() {
            root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(root);
        }
        out.push((name, Vfs::new([root]).expect("data root readable")));
    }
    out
}

fn finite(m: Mat4) -> bool {
    m.to_cols_array().iter().all(|v| v.is_finite())
}

#[derive(Debug, Default)]
struct Counts {
    files: usize,
    clips: usize,
    node_tracks: usize,
    morph_tracks: usize,
    unresolved: usize,
    position_keys: usize,
    rotation_keys: usize,
    morph_raw: usize,
    /// Tracks whose first key is not at time 0.
    late_start: usize,
    /// First position / rotation key equal to the transform track's rest value (hits, all).
    first_position_is_rest: (usize, usize),
    first_rotation_is_rest: (usize, usize),
    /// `.dat` tracks whose node is in the same file: rest pose reproduces the stored node.
    rest_matches_node: (usize, usize),
    max_duration: f64,
}

#[test]
#[ignore]
fn real_anim_all_clips() {
    for (set, vfs) in data_sets() {
        let t0 = Instant::now();
        let mut cache = AssetCache::new();
        let mut c = Counts::default();
        let mut failures = Vec::new();
        let paths: Vec<String> = vfs
            .files()
            .into_iter()
            .filter(|e| matches!(e.extension().as_str(), "anm" | "dat"))
            .map(|e| e.path.clone())
            .collect();
        for path in paths {
            let clips = match cache.clips(&vfs, &path) {
                Ok(clips) => clips,
                Err(e) => {
                    failures.push(format!("{path}: {e}"));
                    continue;
                }
            };
            if clips.is_empty() {
                continue;
            }
            c.files += 1;
            let scene = cache.scene(&vfs, &path).expect("parsed above");
            for clip in clips.iter() {
                c.clips += 1;
                c.node_tracks += clip.tracks.len();
                c.morph_tracks += clip.morphs.len();
                c.unresolved += clip.unresolved.len();
                c.morph_raw += clip
                    .morphs
                    .iter()
                    .filter(|m| m.frame_count.is_none())
                    .count();
                let d = clip.duration();
                c.max_duration = c.max_duration.max(d);
                for t in [0.0, d * 0.37, d, d + 1.0] {
                    for m in clip.sample(t) {
                        assert!(finite(m), "{path} {}: non-finite pose at {t}", clip.name);
                    }
                }
                for tr in &clip.tracks {
                    c.position_keys += tr.positions.len();
                    c.rotation_keys += tr.rotations.len();
                    assert!(tr.positions.is_sorted_by(|a, b| a.time <= b.time));
                    assert!(tr.rotations.is_sorted_by(|a, b| a.time <= b.time));
                    let starts = [
                        tr.positions.first().map(|k| k.time),
                        tr.rotations.first().map(|k| k.time),
                    ];
                    if starts.iter().flatten().any(|&t| t != 0.0) {
                        c.late_start += 1;
                    }
                    if let Some(k) = tr.positions.first() {
                        c.first_position_is_rest.1 += 1;
                        if k.value.abs_diff_eq(tr.rest_translation, 1e-3) {
                            c.first_position_is_rest.0 += 1;
                        }
                    }
                    if let Some(k) = tr.rotations.first() {
                        c.first_rotation_is_rest.1 += 1;
                        if k.value.dot(tr.rest_rotation).abs() > 1.0 - 1e-5 {
                            c.first_rotation_is_rest.0 += 1;
                        }
                    }
                    // Same-file node by the bracket rule: does the pivot rule reproduce it?
                    if path.to_lowercase().ends_with(".dat") {
                        let key = binding_key(&tr.node);
                        // Variants of a gun repeat a name; any of them may be the one.
                        let mut nodes = scene
                            .nodes
                            .iter()
                            .filter(|n| {
                                scene
                                    .name(n.id)
                                    .is_some_and(|s| binding_key(s).eq_ignore_ascii_case(key))
                            })
                            .peekable();
                        if nodes.peek().is_some() {
                            c.rest_matches_node.1 += 1;
                            if nodes.any(|n| {
                                frame::local_transform(n.translation, n.rotation)
                                    .abs_diff_eq(tr.rest_local(), 2e-2)
                            }) {
                                c.rest_matches_node.0 += 1;
                            }
                        }
                    }
                }
            }
        }
        println!("{set}: {c:#?}");
        println!(
            "{set}: {} clips in {} files, {} node + {} morph tracks, {} failures, {:.2?}",
            c.clips,
            c.files,
            c.node_tracks,
            c.morph_tracks,
            failures.len(),
            t0.elapsed()
        );
        for f in &failures {
            println!("  {f}");
        }
        assert!(c.clips > 0);
        if set == "stock" {
            // controllers.md: 427 `AnimationObject`s in stock.
            assert_eq!(c.clips, 427);
            assert_eq!(c.late_start, 0, "stock tracks start at time 0");
            assert_eq!(c.rest_matches_node.0, c.rest_matches_node.1);
        }
    }
}

#[test]
#[ignore]
fn real_anim_units() {
    for (set, vfs) in data_sets() {
        let t0 = Instant::now();
        let mut cache = AssetCache::new();
        // Clip name → (bindings, bound nodes).
        let mut by_clip: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        let (mut units, mut animated, mut bindings, mut moved_at_zero) = (0, 0, 0, 0);
        let mut paths = Vec::new();
        for dir in ["data/Sea", "data/Submarine"] {
            for e in vfs.files_in(dir) {
                let parts: Vec<&str> = e.path.split('/').collect();
                if let [_, _, folder, file] = parts[..]
                    && e.extension() == "dat"
                    && file.to_lowercase().starts_with(&folder.to_lowercase())
                {
                    paths.push(e.path.clone());
                }
            }
        }
        for path in &paths {
            let Ok(model) = load_unit(&vfs, &mut cache, path, &UnitOptions::default()) else {
                continue;
            };
            units += 1;
            let mut pose = Pose::new(&model);
            let rest: Vec<Mat4> = pose.part_transforms(&model).collect();
            for (r, p) in rest.iter().zip(&model.parts) {
                assert!(
                    r.abs_diff_eq(p.transform, 1e-3),
                    "{path}: rest pose differs"
                );
            }
            if model.animations.is_empty() {
                continue;
            }
            animated += 1;
            bindings += model.animations.len();
            for b in &model.animations {
                let e = by_clip.entry(b.clip.name.clone()).or_default();
                e.0 += 1;
                e.1 += b.bound_count();
                let d = b.clip.duration();
                for t in [0.0, d * 0.5, d] {
                    pose.reset(&model);
                    pose.apply(b, t);
                    pose.compose(&model);
                    assert!(pose.world().iter().all(|m| finite(*m)));
                }
                // At time 0 the pose is expected to be the rest pose (first key = rest).
                pose.reset(&model);
                pose.apply(b, 0.0);
                pose.compose(&model);
                let moved = pose
                    .part_transforms(&model)
                    .zip(&rest)
                    .filter(|(a, b)| !a.abs_diff_eq(**b, 1e-2))
                    .count();
                if moved > 0 {
                    moved_at_zero += 1;
                    println!("  {path}: {} moves {moved} parts at t=0", b.clip.name);
                }
            }
        }
        println!(
            "{set}: {units} units, {animated} with clips, {bindings} bindings \
             ({moved_at_zero} not at rest at t=0), {:.2?}",
            t0.elapsed()
        );
        for (clip, (n, nodes)) in &by_clip {
            println!("  {clip}: {n} bindings, {nodes} nodes");
        }
        assert!(units > 0);
    }
}

#[test]
#[ignore]
fn real_anim_deck_gun_turns() {
    let Some((_, vfs)) = data_sets().into_iter().find(|(s, _)| *s == "stock") else {
        return;
    };
    let mut cache = AssetCache::new();
    let model = load_unit(
        &vfs,
        &mut cache,
        "data/Submarine/NSS_Uboat7c/NSS_Uboat7c.dat",
        &UnitOptions {
            date: Some(19410601),
            ..UnitOptions::default()
        },
    )
    .unwrap();
    let names: Vec<&str> = model
        .animations
        .iter()
        .map(|b| b.clip.name.as_str())
        .collect();
    println!("VIIC clips: {names:?}");
    let oriz = model
        .animations
        .iter()
        .find(|b| b.clip.name.eq_ignore_ascii_case("88mm_UDeck_Gun_High_oriz"))
        .expect("deck gun traverse clip bound");
    let driver = oriz.driver.expect("driven by ExtAnimCtl");
    assert_eq!((driver.min, driver.max), (0.0, 360.0));
    // Half way through the traverse clip the gun has turned about the vertical by 180°.
    let barrel = model
        .parts
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case("88mm_UDeck_Gun_High_Barrel"))
        .expect("barrel part");
    let mut pose = Pose::new(&model);
    let rest = pose.part_transforms(&model).nth(barrel).unwrap();
    pose.apply(oriz, oriz.clip.duration() * 0.5);
    pose.compose(&model);
    let half = pose.part_transforms(&model).nth(barrel).unwrap();
    let turn = Quat::from_mat4(&half) * Quat::from_mat4(&rest).inverse();
    let (axis, angle) = turn.to_axis_angle();
    println!("barrel turn: axis {axis}, angle {:.1}°", angle.to_degrees());
    assert!(axis.y.abs() > 0.99 && (angle.to_degrees() - 180.0).abs() < 2.0);
}
