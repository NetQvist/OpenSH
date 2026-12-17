//! Real-data checks of the forest patches (`notes/formats/forests.md`), group `real_world`
//! style: ignored by default, `OPENSH_DATA*` roots.

use opensh_testkit::data_sets;
use opensh_world::{ForestSet, LandCover};

#[test]
#[ignore = "needs the data sets (OPENSH_DATA*)"]
fn every_named_patch_loads_with_hundreds_of_trees() {
    for (label, vfs) in data_sets() {
        let cover = LandCover::open(&vfs).expect("land cover");
        let set = ForestSet::open(&vfs, &cover);
        assert_eq!(set.patches.len(), 6, "[{label}]");
        for p in &set.patches {
            let targets: std::collections::BTreeSet<_> = p.trees.iter().map(|t| t.target).collect();
            println!(
                "[{label}] {}: {} trees, {} models, extent {:.0} x {:.0} m",
                p.name,
                p.trees.len(),
                targets.len(),
                p.extent[0],
                p.extent[1]
            );
            assert!(
                (600..=2300).contains(&p.trees.len()),
                "[{label}] {}",
                p.name
            );
            assert!(p.extent.iter().all(|&v| (2_000.0..8_000.0).contains(&v)));
        }
        // Summer and winter of the temperate type (0) carry different patches.
        let (summer, winter) = (set.by_type(&cover, 701), set.by_type(&cover, 115));
        println!("[{label}] by type, July {summer:?}, January {winter:?}");
        assert!(summer[0].is_some() && summer[0] != winter[0]);
    }
}

/// The kit's tree sizes: each target node's own mesh extent (file units x 10 m).
#[test]
#[ignore = "needs the data sets (OPENSH_DATA*)"]
fn the_patch_trees_are_kit_models_metres_tall() {
    let Some((label, vfs)) = data_sets().into_iter().next() else {
        return;
    };
    let cover = LandCover::open(&vfs).expect("land cover");
    let set = ForestSet::open(&vfs, &cover);
    let kit = opensh_formats::scene::Scene::parse(
        &vfs.read("data/Library/Vegetation_kit.dat").expect("kit"),
    )
    .expect("kit parses");
    let mut targets: Vec<_> = set
        .patches
        .iter()
        .flat_map(|p| p.trees.iter().map(|t| t.target))
        .collect();
    targets.sort_unstable();
    targets.dedup();
    for t in targets {
        let node = kit
            .nodes
            .iter()
            .find(|n| n.id == t)
            .expect("target in the kit");
        // The node's mesh, or its children's.
        let meshes: Vec<_> = kit
            .nodes
            .iter()
            .filter(|n| n.id == t || n.parent == t)
            .filter_map(|n| kit.meshes.iter().find(|m| m.id == n.mesh))
            .collect();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in meshes.iter().flat_map(|m| m.positions.iter()) {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        println!(
            "[{label}] {}: {} meshes, width {:.1} m, height {:.1} m (base {:.1} m)",
            kit.names.get(&node.id).map_or("?", String::as_str),
            meshes.len(),
            (hi[0] - lo[0]) * 10.0,
            (hi[1] - lo[1]) * 10.0,
            lo[1] * 10.0
        );
        assert!(!meshes.is_empty());
    }
}
