//! Control surfaces of every submarine and ship model of the stock, OAE and GWX data
//! (`#[ignore]`; group `real_surfaces`; `notes/formats/dat/unit-assembly.md`, "Control surfaces").
//!
//! - Every submarine has its rudders but the two midget boats (`NO_RUDDER`, rudder nodes
//!   without geometry); the eight stock boat types (in every set) have bow and
//!   stern planes too. The boats without planes are listed (`NO_PLANES`): models with no
//!   plane nodes.
//! - Every hinge lies on its surface's forward part (between the leading edge and the
//!   middle along the hull), a rudder's within the surface across.
//! - Most ships have their rudder found (counts printed per set).
//! - Only the XXI's bow planes are modelled folded (`FOLDING`): one node per side, each
//!   turned about 80° about the vertical so it lies flat along the casing; rigged out
//!   (`PlaneFold`) each lies across the hull, tip outboard on its own side.
//!
//! Run: `cargo test -p opensh-assets --release --test it real_surfaces -- --ignored
//! --nocapture` with `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` set.

use opensh_assets::{
    AssetCache, ControlSurface, Model, SurfaceKind, UnitOptions, control_surfaces, load_unit,
    surface_names,
};
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

/// The stock boat types (unit folders), playable in every set.
const STOCK_BOATS: [&str; 8] = [
    "NSS_Uboat2A",
    "NSS_Uboat2D",
    "NSS_Uboat7b",
    "NSS_Uboat7c",
    "NSS_Uboat9b",
    "NSS_Uboat9c",
    "NSS_Uboat9d2",
    "NSS_Uboat21",
];

/// Submarines whose rudder node has no geometry to turn (OAE and GWX midget boats).
const NO_RUDDER: [&str; 2] = ["DLF", "HBW"];

/// Submarines whose models have no diving-plane nodes (OAE and GWX): two midget boats, two
/// small coastal boats and one model with a rudder node only.
const NO_PLANES: [&str; 5] = ["BARR_", "DLF", "HBW", "NSS_Uboat23", "NSS_Undine"];

/// The boat whose bow planes the model holds folded (every set).
const FOLDING: &str = "NSS_Uboat21";

/// Unit models under `dir`: `<dir>/<Unit>/<Unit>.dat`, with the unit folder.
fn unit_paths(vfs: &Vfs, dir: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for e in vfs.files_in(dir) {
        let parts: Vec<&str> = e.path.split('/').collect();
        if let [_, _, folder, file] = parts[..]
            && e.extension() == "dat"
            && file.to_lowercase() == format!("{}.dat", folder.to_lowercase())
        {
            out.push((folder.to_string(), e.path.clone()));
        }
    }
    out
}

fn load(vfs: &Vfs, cache: &mut AssetCache, path: &str) -> Option<(Model, Vec<ControlSurface>)> {
    let options = UnitOptions {
        geometry_only: true,
        ..UnitOptions::default()
    };
    let names = surface_names(vfs, cache, path);
    let model = load_unit(vfs, cache, path, &options).ok()?;
    let surfaces = control_surfaces(&model, &names);
    Some((model, surfaces))
}

/// The bounds of the vertices under `node` (model space; the meshes' stored bounds can be
/// stale in mod files).
fn vertex_bounds(model: &Model, node: usize) -> (glam::Vec3, glam::Vec3) {
    bounds_posed(model, node, glam::Mat4::IDENTITY)
}

/// The bounds of the vertices under `node` turned by `pose` (model space).
fn bounds_posed(model: &Model, node: usize, pose: glam::Mat4) -> (glam::Vec3, glam::Vec3) {
    model
        .parts
        .iter()
        .filter(|p| model.is_descendant(p.node, node))
        .flat_map(|p| {
            p.mesh
                .positions
                .iter()
                .map(move |&v| pose.transform_point3(p.transform.transform_point3(v)))
        })
        .fold(
            (glam::Vec3::splat(f32::MAX), glam::Vec3::splat(f32::MIN)),
            |(lo, hi), v| (lo.min(v), hi.max(v)),
        )
}

/// The hinge on the surface's forward part (`hinge_of`'s rule; a folding plane rigged
/// out), a rudder's across it.
fn check_hinge(model: &Model, s: &ControlSurface, label: &str) {
    let out = s.fold.map_or(glam::Mat4::IDENTITY, |f| f.transform(1.0));
    let (lo, hi) = bounds_posed(model, s.node, out);
    let f = (s.hinge.z - lo.z) / (hi.z - lo.z);
    assert!(
        (-0.06..=0.56).contains(&f),
        "{label}: hinge at {f:.2} of the chord"
    );
    if s.kind == SurfaceKind::Rudder {
        assert!(
            s.hinge.x >= lo.x - 1e-3 && s.hinge.x <= hi.x + 1e-3,
            "{label}: hinge {} across {lo}..{hi}",
            s.hinge
        );
    }
    assert!(s.chord_aft > 0.0, "{label}");
}

#[test]
#[ignore]
fn real_surfaces_boats_and_ships() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let mut summary = Vec::new();
        let mut without_planes = Vec::new();
        for (folder, path) in unit_paths(vfs, "data/Submarine") {
            let Some((model, surfaces)) = load(vfs, &mut cache, &path) else {
                continue;
            };
            let count = |k| surfaces.iter().filter(|s| s.kind == k).count();
            let (r, b, s) = (
                count(SurfaceKind::Rudder),
                count(SurfaceKind::BowPlanes),
                count(SurfaceKind::SternPlanes),
            );
            summary.push(format!("{folder} {r}/{b}/{s}"));
            assert_eq!(
                r == 0,
                NO_RUDDER.contains(&folder.as_str()),
                "{set} {folder}: rudders {r}"
            );
            if STOCK_BOATS.contains(&folder.as_str()) {
                assert!(b > 0 && s > 0, "{set} {folder}: planes {b}/{s}");
            }
            if b == 0 || s == 0 {
                without_planes.push(folder.clone());
            }
            for x in &surfaces {
                check_hinge(&model, x, &format!("{set} {folder} {:?}", x.kind));
                assert_eq!(
                    x.fold.is_some(),
                    folder == FOLDING && x.kind == SurfaceKind::BowPlanes,
                    "{set} {folder} {:?}: fold {:?}",
                    x.kind,
                    x.fold
                );
            }
        }
        without_planes.sort();
        let mut expected: Vec<String> = NO_PLANES
            .iter()
            .filter(|f| {
                unit_paths(vfs, "data/Submarine")
                    .iter()
                    .any(|(u, _)| u == *f)
            })
            .map(|f| f.to_string())
            .collect();
        expected.sort();
        assert_eq!(without_planes, expected, "{set}: boats without planes");
        assert!(summary.len() >= 8, "{set}: {} boats", summary.len());

        let (mut ships, mut with_rudder) = (0, 0);
        for (folder, path) in unit_paths(vfs, "data/Sea") {
            let Some((model, surfaces)) = load(vfs, &mut cache, &path) else {
                continue;
            };
            ships += 1;
            if surfaces.iter().any(|s| s.kind == SurfaceKind::Rudder) {
                with_rudder += 1;
            }
            assert!(
                surfaces.iter().all(|s| s.fold.is_none()),
                "{set} {folder}: a folding plane"
            );
            for x in surfaces.iter().filter(|s| s.kind == SurfaceKind::Rudder) {
                let (lo, hi) = vertex_bounds(&model, x.node);
                assert!(
                    x.hinge.z >= lo.z - 1e-3 && x.hinge.z <= hi.z + 1e-3,
                    "{set} {folder}: hinge {} on {lo}..{hi}",
                    x.hinge
                );
            }
        }
        println!(
            "{set}: boats (rudders/bow/stern) {}; without planes {without_planes:?}; ships {with_rudder}/{ships} with a rudder",
            summary.join(", ")
        );
        assert!(
            with_rudder * 10 >= ships * 8,
            "{set}: {with_rudder}/{ships}"
        );
    });
}

#[test]
#[ignore]
fn real_surfaces_type_xxi_bow_planes_fold() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let path = format!("data/Submarine/{FOLDING}/{FOLDING}.dat");
        let (model, surfaces) = load(vfs, &mut cache, &path).expect("the XXI loads");
        let bow: Vec<&ControlSurface> = surfaces
            .iter()
            .filter(|s| s.kind == SurfaceKind::BowPlanes)
            .collect();
        let names: Vec<&str> = bow
            .iter()
            .map(|s| model.nodes[s.node].name.as_str())
            .collect();
        assert_eq!(
            names,
            ["NSS_Uboat21_FW_L PLANE", "NSS_Uboat21_FW_R PLANE"],
            "{set}"
        );
        // The hull's middle across (the stock model lies 1.7 m to port of x = 0).
        let stern = surfaces
            .iter()
            .find(|s| s.kind == SurfaceKind::SternPlanes)
            .expect("stern planes")
            .hinge
            .x;
        for (s, side) in bow.iter().zip([-1.0f32, 1.0]) {
            let f = s.fold.expect("folded");
            assert!(
                f.axis.y.abs() > 0.99,
                "{set}: about the vertical {}",
                f.axis
            );
            assert!(
                (f.angle.abs().to_degrees() - 80.0).abs() < 0.5,
                "{set}: {}°",
                f.angle.to_degrees()
            );
            // Folded: along the hull, within the casing; out: across it, tip outboard.
            let (lo, hi) = vertex_bounds(&model, s.node);
            assert!(
                hi.z - lo.z > 2.0 * (hi.x - lo.x),
                "{set}: folded {lo}..{hi}"
            );
            let (lo, hi) = bounds_posed(&model, s.node, f.transform(1.0));
            assert!(hi.x - lo.x > 2.0 * (hi.z - lo.z), "{set}: out {lo}..{hi}");
            let tip = if side < 0.0 { lo.x } else { hi.x };
            assert!(
                (tip - stern) * side > 2.4,
                "{set}: tip {tip} outboard of {stern}"
            );
            assert_eq!(s.axis, glam::Vec3::X);
            assert!(
                s.chord_aft > 0.5 && s.chord_aft < 1.5,
                "{set}: chord {}",
                s.chord_aft
            );
        }
    });
}
