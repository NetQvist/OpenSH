//! Propeller geometry of the stock boats and some ships (`#[ignore]`, `OPENSH_DATA`):
//! every screw has a hub, an aft-pointing shaft axis within 18° of the hull's and a blade
//! radius of 5 cm to 5 m (`world::propeller_axes`; the list is printed).

use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_testkit::stock_root;
use opensh_vfs::Vfs;

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_propeller_hubs_and_axes() {
    let Some(root) = stock_root() else {
        eprintln!("OPENSH_DATA not set; skipped");
        return;
    };
    let vfs = Vfs::new([root]).unwrap();
    let mut cache = AssetCache::new();
    let models: Vec<String> = vfs
        .files_with_extension("dat")
        .into_iter()
        .map(|e| e.path.clone())
        .filter(|p| {
            let p = p.to_ascii_lowercase();
            (p.starts_with("data/submarine/") || p.starts_with("data/sea/"))
                && p.matches('/').count() == 3
        })
        .collect();
    let mut checked = 0;
    for path in models.iter().take(400) {
        let Ok(model) = load_unit(&vfs, &mut cache, path, &UnitOptions::default()) else {
            continue;
        };
        for (i, p) in opensh::world::propeller_axes(&model).iter().enumerate() {
            println!(
                "{path} #{i} {} (parent {:?}): hub {:.2} axis {:.3} radius {:.2} sense {} (bounds centre {:.2})",
                model.nodes[p.node].name,
                model.nodes[p.node].parent.map(|q| &model.nodes[q].name),
                p.hub,
                p.axis,
                p.radius,
                p.sense,
                p.bounds_centre
            );
            assert!(
                p.axis.is_normalized() && p.axis.z > 0.95,
                "{path}: {}",
                p.axis
            );
            assert!(p.radius > 0.05 && p.radius < 5.0, "{path}: {}", p.radius);
            checked += 1;
        }
    }
    println!("{checked} propellers checked");
    assert!(checked > 10);
}
