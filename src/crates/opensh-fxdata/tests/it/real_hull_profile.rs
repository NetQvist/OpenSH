//! Real-data test for the hull profiles (`opensh_fxdata::hull::hull_profile`): the Type VIIC
//! of stock and of GWX, whose towers and decks come from different parts (stock's tower
//! model carries the whole casing).

use std::path::PathBuf;
use std::time::Instant;

use opensh_assets::model::AssetCache;
use opensh_assets::{UnitOptions, load_unit};
use opensh_fxdata::hull::hull_profile;
use opensh_vfs::Vfs;

fn root(var: &str) -> Option<PathBuf> {
    opensh_testkit::data_root(var)
}

#[test]
#[ignore]
fn real_hull_profile_of_the_type_viic() {
    let mut seen = 0;
    for var in ["OPENSH_DATA", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            continue;
        };
        seen += 1;
        let vfs = Vfs::new([root]).expect("data root readable");
        let mut cache = AssetCache::default();
        let model = load_unit(
            &vfs,
            &mut cache,
            "data/Submarine/NSS_Uboat7c/NSS_Uboat7c.dat",
            &UnitOptions {
                date: Some(19410601),
                geometry_only: true,
                ..UnitOptions::default()
            },
        )
        .unwrap();
        let start = Instant::now();
        let p = hull_profile(&model).expect("a profile");
        let took = start.elapsed();
        eprintln!(
            "{var}: {:.2} ms, stem {:.2} stern {:.2} centre {:.2} tower {:?}",
            took.as_secs_f64() * 1e3,
            p.stem,
            p.stern,
            p.centre_x,
            p.tower
        );
        for (k, s) in p.slices.iter().enumerate().step_by(8) {
            eprintln!(
                "  z {:7.2} keel {:6.2} deck {:5.2} widest {:4.2} widths {:?}",
                p.slice_z(k),
                s.keel,
                s.deck,
                s.widest(),
                s.widths.map(|w| (w * 100.0).round() / 100.0)
            );
        }
        // A 67 m boat about 6 m across, her keel some 4.5 m under the waterline, her
        // casing 1–3 m over it, her tower amidships standing some 5 m over the waterline.
        assert!((p.length() - 67.4).abs() < 1.5, "{}", p.length());
        let mid = &p.slices[p.slices.len() / 2];
        assert!((-5.0..-3.5).contains(&mid.keel), "{mid:?}");
        assert!((0.8..3.0).contains(&mid.deck), "{mid:?}");
        assert!((2.5..3.3).contains(&mid.widest()), "{mid:?}");
        let t = p.tower.expect("a tower");
        assert!((4.0..6.5).contains(&t.top), "{t:?}");
        assert!(
            t.front > -12.0 && t.back < 12.0 && t.back - t.front > 4.0,
            "{t:?}"
        );
        // The ends taper: the stem's and stern's slices narrower than the middle's.
        assert!(p.slices[2].widest() < 0.6 * mid.widest());
        assert!(p.slices[p.slices.len() - 3].widest() < 0.6 * mid.widest());
        assert!(took.as_millis() < 200, "{took:?}");
    }
    assert!(seen > 0, "no data root set");
}
