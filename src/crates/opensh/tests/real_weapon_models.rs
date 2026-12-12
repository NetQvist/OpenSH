//! Weapon models from the data (`#[ignore]`; `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX`, each skipped when unset): every torpedo class of a set has its library
//! model, about 7 m long along Z with its screws aft turning about the shaft; every depth
//! charge and hedgehog bomb and the common aircraft stores resolve to a model under 3 m
//! (`world::weapons`; the list is printed).

use std::path::PathBuf;

use glam::Vec3;
use opensh::world::weapons::{WeaponKind, torpedo_model, weapon_model};
use opensh_assets::{AssetCache, Model};
use opensh_sim::asw::AswLibrary;
use opensh_sim::weapons::load_torpedo_classes;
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

/// Aircraft stores every set names in its bomb library.
const STORES: [&str; 4] = ["Bomb100Kg", "Bomb250Kg", "Bomb500Kg", "AirDepthCharge"];

fn size(m: &Model) -> Vec3 {
    let (lo, hi) = m.bounds().expect("bounds");
    hi - lo
}

/// The mean distance from the body's axis of the vertices in the front (−Z) and the rear
/// half (the warhead end is the fuller one).
fn ends(m: &Model) -> String {
    let (lo, hi) = m.bounds().unwrap();
    let mid = 0.5 * (lo + hi);
    let (mut f, mut r) = ((0.0, 0), (0.0, 0));
    for p in &m.parts {
        for &v in &p.mesh.positions {
            let w = p.transform.transform_point3(v);
            let d = (w - mid).truncate().length();
            let acc = if w.z < mid.z { &mut f } else { &mut r };
            acc.0 += d;
            acc.1 += 1;
        }
    }
    format!(
        "front {:.3} m ({} vertices), rear {:.3} m ({})",
        f.0 / f.1.max(1) as f32,
        f.1,
        r.0 / r.1.max(1) as f32,
        r.1
    )
}

fn check_set(var: &str) {
    let Some(root) = root(var) else {
        eprintln!("{var} not set; skipped");
        return;
    };
    let vfs = Vfs::new([root]).unwrap();
    let mut cache = AssetCache::new();
    let classes = load_torpedo_classes(&vfs).expect("torpedo classes");
    for c in &classes {
        let m = torpedo_model(&vfs, &mut cache, &c.model, &c.name)
            .unwrap_or_else(|e| panic!("{var} {}: {e:#}", c.name));
        let (lo, hi) = m.bounds().unwrap();
        let props = opensh::world::propeller_axes(&m);
        println!(
            "{var} torpedo {}: {} parts, {} triangles, bounds {lo:.2} .. {hi:.2}, {} screw(s)",
            c.name,
            m.parts.len(),
            m.triangle_count(),
            props.len()
        );
        for p in &props {
            println!(
                "    {}: node origin {:.3} axis {:.3} bounds centre {:.3}",
                m.nodes[p.node].name, p.hub, p.axis, p.bounds_centre
            );
            // The game turns a torpedo's screws about model Z through the body's centre
            // across, at the screw's bounds' centre along: aft, near the body's axis.
            let c3 = p.bounds_centre;
            assert!(c3.z > 0.5 * hi.z, "{}: screw {c3} not aft", c.name);
            assert!(
                c3.truncate().length() < 0.06,
                "{}: screw {c3} off the axis",
                c.name
            );
        }
        let s = size(&m);
        let axis = 0.5 * (lo + hi).truncate();
        assert!(axis.length() < 0.03, "{}: body axis {axis}", c.name);
        assert!(s.z > 5.0 && s.z < 9.0, "{}: length {}", c.name, s.z);
        assert!(s.x < 1.0 && s.y < 1.0, "{}: {s}", c.name);
        // The origin lies inside the body (the simulation's position is the body's).
        assert!(lo.z < 0.0 && hi.z > 0.0, "{}: origin outside", c.name);
    }
    let asw = AswLibrary::load(&vfs);
    let mut charges: Vec<(&str, bool)> = asw
        .charges
        .values()
        .map(|c| (c.name.as_str(), c.default_depth > 1000.0))
        .collect();
    charges.sort_unstable();
    charges.dedup();
    for (name, contact) in charges {
        let kind = if contact {
            WeaponKind::ContactBomb
        } else {
            WeaponKind::Drum
        };
        let m = weapon_model(&vfs, &mut cache, kind, name)
            .unwrap_or_else(|e| panic!("{var} charge {name}: {e:#}"));
        let s = size(&m);
        println!(
            "{var} charge {name} ({kind:?}): {} parts, size {s:.2}, {}",
            m.parts.len(),
            ends(&m)
        );
        assert!(s.max_element() < 3.0, "{name}: {s}");
    }
    for name in STORES {
        let m = weapon_model(&vfs, &mut cache, WeaponKind::Store, name)
            .unwrap_or_else(|e| panic!("{var} store {name}: {e:#}"));
        let (lo, hi) = m.bounds().unwrap();
        println!(
            "{var} store {name}: {} parts, bounds {lo:.2} .. {hi:.2}, {}",
            m.parts.len(),
            ends(&m)
        );
        assert!((hi - lo).max_element() < 3.0, "{name}");
    }
    assert!(!classes.is_empty());
}

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_weapon_models_stock() {
    check_set("OPENSH_DATA");
}

#[test]
#[ignore = "needs OPENSH_DATA_OAE"]
fn real_weapon_models_oae() {
    check_set("OPENSH_DATA_OAE");
}

#[test]
#[ignore = "needs OPENSH_DATA_GWX"]
fn real_weapon_models_gwx() {
    check_set("OPENSH_DATA_GWX");
}
