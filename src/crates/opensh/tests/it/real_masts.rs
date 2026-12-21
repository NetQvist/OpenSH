//! Periscope masts of the boats of the stock, OAE and GWX data (`#[ignore]`, `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX`; each set skipped if unset).
//!
//! - Every German boat's model at two dates: at most one attack and one observation mast,
//!   rising straight up, the housed head no higher than the model's top, raised by the
//!   mast's own data travel (`world::masts`; the list is printed).
//! - The simulation's figures (`sensors::periscope::load_masts`, the class's last tower)
//!   match the data table per set (travel m / full time s, attack and observation): stock
//!   every boat 5/10 both; OAE VIIC and IIA 5/10 both, IXB/IXC/IXD2 attack 5/10 and
//!   observation 5.5/10; GWX VIIC attack 5/16.7 and observation 2.5/8.3, IIA 5/16.7 and
//!   3/8.3, IXB/IXC/IXD2 5/16.7 both. The housed head is the model's, 3.5–6.5 m above the
//!   reference point on every boat (the type II's too, its model lowered to its waterline).
//! - The snorkel mast per boat and set on 1944-06-01 (`opensh_assets::masts::snorkel_mast`,
//!   the renderer's rig): the XXI's own stands upright and rises 5 m in 10 s; the VII's and
//!   IX's equipment on the `SNK` point lies along the casing and swings up to vertical over
//!   its foot in 10 s (stock VII/IX; OAE VIIC, VIIC/41, VIIF, IXB, IXC, IXD2; GWX VIIC/41
//!   and VIIF); a boat without a snorkel, or whose snorkel equipment carries no
//!   `obj_Snorkel` (GWX VIIC and the IX), has none; on 1939-09-01 only the XXI has one.
//! - A career VIIC on 1942-06-01 (stock, OAE): with the snorkel bought its `SNK` point
//!   carries the snorkel rig (`opensh_sim::fit::snorkel_mount`, the fit's link in place of
//!   the dated one), without it the cover and no snorkel mast; by its dates the `.eqp`
//!   mounts no snorkel then, so a boat without a fit cannot snorkel
//!   (`UnitInfo::snorkel_dated_out`).

use std::path::PathBuf;

use opensh::world::masts::MastRig;
use opensh_assets::{AssetCache, UnitOptions, load_unit};
use opensh_sim::sensors::periscope::load_masts;
use opensh_vfs::Vfs;

fn root(var: &str) -> Option<PathBuf> {
    opensh_testkit::data_root(var)
}

/// (folder, attack (travel, time), observation (travel, time)) per data set.
type Row = (&'static str, (f64, f64), (f64, f64));

fn table(var: &str) -> Vec<Row> {
    let all = |v: (f64, f64), w: (f64, f64), boats: &[&'static str]| -> Vec<Row> {
        boats.iter().map(|b| (*b, v, w)).collect()
    };
    match var {
        "OPENSH_DATA" => all(
            (5.0, 10.0),
            (5.0, 10.0),
            &[
                "NSS_Uboat2A",
                "NSS_Uboat2D",
                "NSS_Uboat7b",
                "NSS_Uboat7c",
                "NSS_Uboat9b",
                "NSS_Uboat9c",
                "NSS_Uboat9d2",
                "NSS_Uboat21",
            ],
        ),
        "OPENSH_DATA_OAE" => [
            all((5.0, 10.0), (5.0, 10.0), &["NSS_Uboat7c", "NSS_Uboat2A"]),
            all(
                (5.0, 10.0),
                (5.5, 10.0),
                &["NSS_Uboat9b", "NSS_Uboat9c", "NSS_Uboat9d2"],
            ),
        ]
        .concat(),
        _ => [
            all((5.0, 16.7), (2.5, 8.3), &["NSS_Uboat7c"]),
            all((5.0, 16.7), (3.0, 8.3), &["NSS_Uboat2A"]),
            all(
                (5.0, 16.7),
                (5.0, 16.7),
                &["NSS_Uboat9b", "NSS_Uboat9c", "NSS_Uboat9d2"],
            ),
        ]
        .concat(),
    }
}

#[test]
#[ignore = "needs OPENSH_DATA / OPENSH_DATA_OAE / OPENSH_DATA_GWX"]
fn real_periscope_masts_follow_the_tower_data() {
    let mut checked = 0;
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            eprintln!("{var} not set; skipped");
            continue;
        };
        let vfs = Vfs::new([root]).unwrap();
        let mut cache = AssetCache::new();
        let boats: Vec<String> = vfs
            .files_with_extension("dat")
            .into_iter()
            .map(|e| e.path.clone())
            .filter(|p| {
                let l = p.to_ascii_lowercase();
                l.starts_with("data/submarine/nss_uboat") && l.matches('/').count() == 3
            })
            .collect();
        for path in &boats {
            for date in [19390901, 19440601] {
                let options = UnitOptions {
                    date: Some(date),
                    geometry_only: true,
                    ..UnitOptions::default()
                };
                let Ok(model) = load_unit(&vfs, &mut cache, path, &options) else {
                    continue;
                };
                // One scene instance per part is enough for the rigs' bookkeeping.
                let parts: Vec<_> = (0..model.parts.len()).map(|i| i..i + 1).collect();
                let rigs = MastRig::of(&model, &parts);
                let opensh_core::bounds::Aabb {
                    min: bottom,
                    max: top,
                } = model.bounds().unwrap();
                for r in &rigs {
                    let (Some(scope), Some(g)) = (r.scope(), r.periscope()) else {
                        continue;
                    };
                    println!(
                        "{var} {path} {date}: {scope:?} {} m / {} s, head {:.2}{} (model y {:.2}..{:.2})",
                        g.travel,
                        g.ext_time,
                        r.head(),
                        if g.drop > 0.0 {
                            format!(", modelled {:.2} m raised", g.drop)
                        } else {
                            String::new()
                        },
                        bottom.y,
                        top.y
                    );
                    assert!(g.axis.y > 0.99, "{path}: axis {}", g.axis);
                    assert!(r.head().y <= top.y + 1e-3, "{path}: head above the model");
                    assert!((r.head_at(1.0).y - r.head().y - g.travel).abs() < 1e-3);
                    assert_eq!(r.head_at(0.0), r.head());
                }
                let periscopes: Vec<_> = rigs.iter().filter_map(|r| r.scope()).collect();
                if periscopes.is_empty() {
                    println!("{var} {path} {date}: no periscope masts");
                }
                for (i, s) in periscopes.iter().enumerate() {
                    assert!(!periscopes[..i].contains(s), "{path}");
                }
                checked += periscopes.len();
            }
        }
        for (folder, attack, obs) in table(var) {
            let path = boats
                .iter()
                .find(|p| p.split('/').nth(2) == Some(folder))
                .unwrap_or_else(|| panic!("{var}: no {folder}"));
            let specs = load_masts(&vfs, path);
            for (spec, want, name) in [(specs[0], attack, "attack"), (specs[1], obs, "obs")] {
                let s = spec.unwrap_or_else(|| panic!("{var} {folder}: no {name} data"));
                println!(
                    "{var} {folder} {name}: {} m / {} s, housed head {:.2}",
                    s.travel,
                    s.ext_time,
                    s.housed_head.unwrap_or(f64::NAN)
                );
                assert!(
                    (s.travel - want.0).abs() < 1e-3 && (s.ext_time - want.1).abs() < 0.05,
                    "{var} {folder} {name}: {s:?}, want {want:?}"
                );
                // At the top of the tower of a boat sitting at its waterline (the type II
                // too, lowered to it: `waterline_lift`): stock, OAE, GWX 4.2..5.6 m.
                assert!(s.housed_head.is_some_and(|h| h > 3.5 && h < 6.5), "{s:?}");
            }
        }
    }
    println!("{checked} masts checked");
}

/// The boats (folder names) with a snorkel mast on 1944-06-01 per data set: (vertical,
/// hinged).
fn snorkels(var: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match var {
        "OPENSH_DATA" => (
            &["NSS_Uboat21"],
            &[
                "NSS_Uboat7b",
                "NSS_Uboat7c",
                "NSS_Uboat9b",
                "NSS_Uboat9c",
                "NSS_Uboat9d2",
            ],
        ),
        "OPENSH_DATA_OAE" => (
            &["NSS_Uboat21"],
            &[
                "NSS_Uboat7c",
                "NSS_Uboat7c41",
                "NSS_Uboat7f",
                "NSS_Uboat9b",
                "NSS_Uboat9c",
                "NSS_Uboat9d2",
            ],
        ),
        _ => (&["NSS_Uboat21"], &["NSS_Uboat7c41", "NSS_Uboat7f"]),
    }
}

#[test]
#[ignore = "needs OPENSH_DATA / OPENSH_DATA_OAE / OPENSH_DATA_GWX"]
fn real_snorkel_masts_by_boat_and_set() {
    use opensh_assets::masts::SnorkelKind;
    let mut checked = 0;
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(root) = root(var) else {
            eprintln!("{var} not set; skipped");
            continue;
        };
        let vfs = Vfs::new([root]).unwrap();
        let mut cache = AssetCache::new();
        let (vertical, hinged) = snorkels(var);
        let boats: Vec<String> = vfs
            .files_with_extension("dat")
            .into_iter()
            .map(|e| e.path.clone())
            .filter(|p| {
                let l = p.to_ascii_lowercase();
                l.starts_with("data/submarine/nss_uboat") && l.matches('/').count() == 3
            })
            .collect();
        for path in &boats {
            let folder = path.split('/').nth(2).unwrap_or_default();
            for date in [19390901, 19440601] {
                let options = UnitOptions {
                    date: Some(date),
                    geometry_only: true,
                    ..UnitOptions::default()
                };
                let Ok(model) = load_unit(&vfs, &mut cache, path, &options) else {
                    continue;
                };
                let parts: Vec<_> = (0..model.parts.len()).map(|i| i..i + 1).collect();
                let rig = MastRig::of(&model, &parts)
                    .into_iter()
                    .find(|r| r.snorkel().is_some());
                let want = if folder == "NSS_Uboat21" || date > 19390901 {
                    if vertical.contains(&folder) {
                        Some(SnorkelKind::Vertical)
                    } else if hinged.contains(&folder) {
                        Some(SnorkelKind::Hinged)
                    } else {
                        None
                    }
                } else {
                    None
                };
                let Some(r) = rig else {
                    println!("{var} {folder} {date}: no snorkel mast");
                    assert_eq!(want, None, "{var} {folder} {date}: no snorkel mast");
                    continue;
                };
                let s = r.snorkel().unwrap();
                println!(
                    "{var} {folder} {date}: {:?} {} m / {} s, head {:.2} stowed, {:.2} raised",
                    s.kind,
                    s.travel,
                    s.ext_time,
                    r.head().y,
                    r.head_at(1.0).y
                );
                assert_eq!(Some(s.kind), want, "{var} {folder} {date}");
                assert!((s.ext_time - 10.0).abs() < 1e-3, "{var} {folder}: {s:?}");
                let (stowed, raised) = (r.head(), r.head_at(1.0));
                match s.kind {
                    SnorkelKind::Vertical => {
                        assert!((s.travel - 5.0).abs() < 1e-3, "{var} {folder}: {s:?}");
                        assert!((raised.y - stowed.y - 5.0).abs() < 1e-3);
                    }
                    SnorkelKind::Hinged => {
                        // Stowed along the casing, raised upright over its foot.
                        assert!(stowed.y < 2.5, "{var} {folder}: {stowed}");
                        let over = raised - s.pivot;
                        assert!(over.x.abs() < 1e-3 && over.z.abs() < 1e-3, "{over}");
                        assert!(raised.y > 7.0 && raised.y < 11.0, "{raised}");
                    }
                }
                checked += 1;
            }
        }
    }
    println!("{checked} snorkel masts checked");
}

#[test]
#[ignore = "needs OPENSH_DATA / OPENSH_DATA_OAE"]
fn real_snorkel_follows_the_career_fit_not_the_date() {
    let date = 19420601;
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE"] {
        let Some(root) = root(var) else {
            eprintln!("{var} not set; skipped");
            continue;
        };
        let vfs = Vfs::new([root]).unwrap();
        let mut cache = AssetCache::new();
        let path = vfs
            .files_with_extension("dat")
            .into_iter()
            .map(|e| e.path.clone())
            .find(|p| p.split('/').nth(2) == Some("NSS_Uboat7c") && p.matches('/').count() == 3)
            .expect("the VIIC's model");
        let eqp = vfs.read(&opensh_vfs::sibling(&path, "eqp")).unwrap();
        let mount = opensh_sim::fit::snorkel_mount(&eqp).expect("a dated SNK point");
        assert!(
            !mount.snorkel.holds(date),
            "{var}: no snorkel by the dates in 1942"
        );
        for bought in [true, false] {
            let options = UnitOptions {
                date: Some(date),
                geometry_only: true,
                fitted: vec![mount.link(bought)],
                ..UnitOptions::default()
            };
            let model = load_unit(&vfs, &mut cache, &path, &options).unwrap();
            let parts: Vec<_> = (0..model.parts.len()).map(|i| i..i + 1).collect();
            let rig = MastRig::of(&model, &parts)
                .into_iter()
                .find(|r| r.snorkel().is_some());
            println!(
                "{var} 1942 VIIC, snorkel bought {bought}: rig {}",
                rig.is_some()
            );
            assert_eq!(rig.is_some(), bought, "{var}: snorkel bought {bought}");
        }
    }
}
