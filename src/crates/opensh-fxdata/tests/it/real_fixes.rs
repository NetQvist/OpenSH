//! Real-data group `real_fixes`: the presentation faults OpenSH must never have that the data's
//! effects decide (`documentation/game/fixes-world-and-interface.md`, the rows naming these
//! tests): the ships' fires (flames and smoke) are carried by the wind, and the bow spray of
//! every hull with a speed window grows with speed and is not full at the window's low end. How
//! the renderer applies both is held by `opensh-render`'s own tests
//! (`effects::data_effect::tests::a_ship_fire_drifts_with_the_wind_whichever_way_it_blows`,
//! `effects::hull_spray::tests::the_bow_spray_is_faint_at_the_low_end_of_its_window_and_full_at_the_top`).
//! `#[ignore]`; roots from `OPENSH_DATA`, `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (each set
//! skipped if unset). Run from `src/` with `cargo test -p opensh-fxdata --profile realtest
//! --test it -- --ignored real_fixes --nocapture`.

use opensh_assets::AssetCache;
use opensh_fxdata::data_effects::DataEffectSet;
use opensh_fxdata::ship_spray::HullSprayBook;
use opensh_render::HullPart;
use opensh_testkit::par_sets;
use opensh_vfs::Vfs;

/// The small and the big ship fire of every set carry their particles on the wind: each
/// has a generator bitmap with a wind share above nothing.
#[test]
#[ignore]
fn real_fixes_ship_fires_smoke_and_flames_drift_with_the_wind() {
    par_sets(|set, vfs| {
        let mut cache = AssetCache::new();
        let effects = DataEffectSet::load(vfs, &mut cache);
        let fires = [
            ("small", effects.ship_fire.small),
            ("big", effects.ship_fire.big),
        ];
        for (what, id) in fires {
            let id = id.unwrap_or_else(|| panic!("{set}: no {what} ship fire"));
            let (name, effect) = &effects.effects[usize::from(id.0)];
            let winds: Vec<f32> = effect
                .emitters
                .iter()
                .flat_map(|e| e.bitmaps.iter().map(|b| b.wind))
                .collect();
            println!("{set}: {what} fire {name}: bitmaps' wind shares {winds:?}");
            assert!(
                winds.iter().any(|&w| w > 0.0),
                "{set}: the {what} fire's particles ignore the wind"
            );
        }
    });
}

/// The `.dat` of every boat and surface class of a set that has a spray file.
fn hulls(vfs: &Vfs) -> Vec<String> {
    vfs.files_with_extension("val")
        .into_iter()
        .filter_map(|e| {
            let lower = e.path.to_ascii_lowercase();
            if !(lower.starts_with("data/sea/") || lower.starts_with("data/submarine/"))
                || lower.matches('/').count() != 3
            {
                return None;
            }
            let dat = format!("{}.dat", &e.path[..e.path.len() - 4]);
            vfs.exists(&dat).then_some(dat)
        })
        .collect()
}

/// Every hull's bow spray with a speed window starts at its low end (0 ≤ low < full) and
/// is fainter there than at the top: some of its scales at the low end are below one.
#[test]
#[ignore]
fn real_fixes_the_bow_spray_ramps_with_speed_and_is_not_full_at_low_speed() {
    par_sets(|set, vfs| {
        let mut book = HullSprayBook::default();
        let (mut hulls_seen, mut windows, mut open) = (0, 0, Vec::new());
        for dat in hulls(vfs) {
            let Some(id) = book.add(vfs, &dat) else {
                continue;
            };
            hulls_seen += 1;
            for e in book.sprays[usize::from(id.0)]
                .emitters
                .iter()
                .filter(|e| e.part == HullPart::Bow)
            {
                let Some([lo, hi]) = e.speeds else {
                    open.push(dat.clone());
                    continue;
                };
                windows += 1;
                assert!(
                    lo >= 0.0 && hi > lo,
                    "{set} {dat}: bow spray window {lo}..{hi} m/s"
                );
                let l = e.low;
                let least = [l.opacity, l.density, l.size, l.velocity, l.life]
                    .into_iter()
                    .fold(f32::INFINITY, f32::min);
                assert!(
                    least < 1.0,
                    "{set} {dat}: the bow spray is full at {lo} m/s: {l:?}"
                );
            }
        }
        open.sort();
        open.dedup();
        println!(
            "{set}: {hulls_seen} hulls, {windows} bow generators with a speed window, {} hulls with a bow generator full at any speed",
            open.len()
        );
        assert!(windows > 0, "{set}: no bow spray has a speed window");
    });
}
