//! Robustness of the asset readers against damaged input (the byte-level parsers live in
//! `opensh-formats`, whose own test damages every format: `robust_tests`). Here: the crew
//! state graphs, masked morph blocks and equipment lists from damaged bytes, and (real
//! data) damaged scene files run through the asset readers that consume a scene. Every
//! damaged version must return (a value or nothing) without panicking.

use std::panic::{AssertUnwindSafe, catch_unwind};

use opensh_assets::crew::graph::StateGraph;
use opensh_assets::crew::{eyes::EyeBall, face::masked_frames};
use opensh_assets::unit::{UnitOptions, select_equipment, waterline_lift};
use opensh_assets::{aerials, anim, morph};
use opensh_formats::controllers::STATE_MACHINE_CLASS;
use opensh_formats::scene::Scene;

/// About `max` damaged versions of `bytes`: at evenly spread places a cut, and the byte
/// xor 0xFF, set to 0, 0x7F and 0x80 (every place for short inputs).
fn mutations(bytes: &[u8], max: usize) -> impl Iterator<Item = Vec<u8>> + '_ {
    let stride = (bytes.len() / (max / 5).max(1)).max(1);
    (0..bytes.len()).step_by(stride).flat_map(move |i| {
        [None, Some(0u8), Some(0x7F), Some(0x80)]
            .map(|to| {
                let mut v = bytes.to_vec();
                v[i] = to.unwrap_or(v[i] ^ 0xFF);
                v
            })
            .into_iter()
            .chain([bytes[..i].to_vec()])
    })
}

/// Runs `parse` on the damaged versions of `bytes`; the panicking ones, described.
fn panics(what: &str, bytes: &[u8], max: usize, parse: impl Fn(&[u8])) -> Vec<String> {
    mutations(bytes, max)
        .filter(|m| catch_unwind(AssertUnwindSafe(|| parse(m))).is_err())
        .map(|m| format!("{what}: damaged version of {} bytes", m.len()))
        .collect()
}

/// A state-graph record: tag, integers, NUL-terminated strings.
fn rec(tag: [u8; 4], ints: &[i32], strs: &[&str]) -> Vec<u8> {
    let mut v = tag.to_vec();
    for i in ints {
        v.extend_from_slice(&i.to_le_bytes());
    }
    for s in strs {
        v.extend_from_slice(s.as_bytes());
        v.push(0);
    }
    v
}

/// The asset readers that take a parsed scene.
fn read_scene(scene: &Scene) {
    let _ = anim::clips_from_scene(scene, "robust");
    let _ = anim::node_tracks_from_scene(scene, "robust");
    let _ = aerials::revolving_sets(scene);
    let _ = EyeBall::of_scene(scene);
    let _ = waterline_lift(scene);
    for mesh in &scene.meshes {
        let _ = morph::own_track(scene, mesh.id);
    }
    for c in &scene.controllers {
        if c.class == STATE_MACHINE_CLASS {
            for d in &c.data {
                let _ = StateGraph::decode(&d.body);
            }
        }
    }
}

#[test]
fn robust_assets_damaged_input_never_panics() {
    const STATE: [u8; 4] = [0x74, 0x6E, 0xF4, 0x6C];
    const BRANCH: [u8; 4] = [0xFB, 0x44, 0x63, 0x59];
    const ACTION: [u8; 4] = [0x7B, 0x76, 0x03, 0x7E];
    let mut graph = b"\x00\x00\x00\x0fA;Bhelm_x\x00\x01\x02".to_vec();
    graph.extend(rec(STATE, &[0], &["Start"]));
    graph.extend(rec(BRANCH, &[0, 1, 1000], &["true"]));
    graph.extend(rec(STATE, &[1], &["Stalker_Idle"]));
    graph.extend(rec(BRANCH, &[1, 2, 2], &["Order", "Crash_dive"]));
    graph.extend(rec(ACTION, &[1, 0], &["PlayAnimIntr", "X_s1p4"]));
    assert!(
        StateGraph::decode(&graph).is_some(),
        "the graph fixture decodes"
    );
    let mut failed = panics("state graph", &graph, usize::MAX, |b| {
        let _ = StateGraph::decode(b);
    });

    // Two frames over three vertices, two coordinates masked (bits 0 and 4).
    let rest = [[0.0f32; 3]; 3];
    let mut block = Vec::new();
    block.extend(2u32.to_le_bytes());
    block.extend(2u32.to_le_bytes());
    for (scale, offset) in [(0.01f32, 0.0f32), (0.02, 1.0)] {
        block.extend(scale.to_le_bytes());
        block.extend(offset.to_le_bytes());
        block.extend(100i16.to_le_bytes());
        block.extend((-100i16).to_le_bytes());
    }
    block.extend([0b0001_0001, 0]);
    assert!(
        masked_frames(&block, &rest).is_some(),
        "the morph fixture decodes"
    );
    failed.extend(panics("morph block", &block, usize::MAX, |b| {
        let _ = masked_frames(b, &rest);
    }));

    let eqp = b"[Equipment 1]\r\nNodeName=G01\r\nLinkName=Gun\r\nStartDate=19390101\r\n\
        EndDate=19451231\r\n[Equipment 2]\r\nNodeName=G01\r\nLinkName=Flak\r\nLoadout=late\r\n";
    let options = UnitOptions {
        date: Some(19420101),
        loadout: Some("late".into()),
        ..UnitOptions::default()
    };
    failed.extend(panics("equipment", eqp, usize::MAX, |b| {
        let _ = select_equipment(b, &options);
    }));
    assert!(failed.is_empty(), "{} panics: {failed:#?}", failed.len());
}

/// Small real scene files (`.dat`, `.anm`, `.sim`, under 64 KB, eight per kind and set),
/// damaged, parsed and read by the scene's asset readers: no panic.
#[test]
#[ignore = "needs OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)"]
fn real_assets_robust_mutations() {
    let results = opensh_testkit::par_sets(|label, vfs| {
        let mut failed = Vec::new();
        let mut files = 0;
        for ext in ["dat", "anm", "sim"] {
            let mut small: Vec<_> = vfs
                .files_with_extension(ext)
                .into_iter()
                .filter(|e| e.size > 0 && e.size < 64 * 1024)
                .collect();
            small.sort_by(|a, b| a.path.cmp(&b.path));
            for e in small.into_iter().take(8) {
                let bytes = vfs.read(&e.path).expect("readable");
                files += 1;
                failed.extend(panics(&format!("{label} {}", e.path), &bytes, 300, |b| {
                    if let Ok(scene) = Scene::parse(b) {
                        read_scene(&scene);
                    }
                }));
            }
        }
        println!("{label}: {files} scene files damaged and read");
        failed
    });
    let failed: Vec<String> = results.into_iter().flatten().collect();
    assert!(failed.is_empty(), "{} panics: {failed:#?}", failed.len());
}
