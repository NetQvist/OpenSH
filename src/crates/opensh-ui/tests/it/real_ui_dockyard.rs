//! The dockyard's pictures over the boat on real data: the fitted guns of each tower's
//! `conning_barracks_<tower>.cfg` (every gun each file names resolves to a picture that
//! exists, at its place on the 768 canvas). Ignored by default; run with
//! `cargo test -p opensh-ui --release --test it real_ui_dockyard -- --ignored`.

use crate::common::data;

use opensh_formats::ini::{Comments, Ini};
use opensh_ui::screens::career_desk::gun_pictures;

/// The gun positions of the tower files and the items that show them.
const POSITIONS: [(&str, &str); 6] = [
    ("M01", "M1"),
    ("A01", "A01"),
    ("A02", "A01_1"),
    ("S01", "37"),
    ("S02", "37_1"),
    ("S03", "37_2"),
];

#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_dockyard_gun_pictures() {
    data::par_data_sets(|label, vfs| {
        // The 1939 IIA's tower (0) with its twin 2 cm flak (gun 6): drawn right of the
        // tower as observed, nothing on the other positions.
        let pics = gun_pictures(&vfs, Some(0), &[("A01".into(), 6)]);
        let shown: Vec<_> = pics.iter().filter(|p| p.1.is_some()).collect();
        assert_eq!(shown.len(), 1, "[{label}] {pics:?}");
        let (name, Some((path, crop, rect))) = shown[0] else {
            unreachable!()
        };
        assert_eq!(*name, "A01", "[{label}]");
        assert!(
            path.to_ascii_lowercase().ends_with("guns.tga"),
            "[{label}] {path}"
        );
        assert!(crop[2] < 0.0, "[{label}] the file's mirrored crop kept");
        assert_eq!(
            (rect.x, rect.y, rect.w, rect.h),
            (562.0, 768.0 - 584.0, 26.0, 23.0),
            "[{label}]"
        );
        // No tower, no pictures.
        assert!(
            gun_pictures(&vfs, None, &[("A01".into(), 6)])
                .iter()
                .all(|p| p.1.is_none())
        );
        // Every gun each tower file names shows, its picture in the data.
        let mut n = 0;
        for tower in 0..32u32 {
            let path = format!("data/Menu/cfg/game/conning_barracks_{tower}.cfg");
            let Ok(bytes) = vfs.read(&path) else {
                continue;
            };
            let ini = Ini::parse(&bytes, Comments::Inline);
            for (pos, item) in POSITIONS {
                let Some(s) = ini.section(pos) else { continue };
                for k in 0..16 {
                    let Some(gun) = s
                        .get(&format!("GunIdx{k}"))
                        .and_then(|v| v.trim().parse::<u32>().ok())
                    else {
                        continue;
                    };
                    let pics = gun_pictures(&vfs, Some(tower), &[(pos.to_string(), gun)]);
                    let (_, pic) = pics.iter().find(|p| p.0 == item).expect("the item");
                    // A gun the tower's picture carries (the XXI's turrets) has no
                    // picture of its own (`Mat<k> 0` empty).
                    let own = s
                        .get(&format!("Mat{k} 0"))
                        .is_some_and(|m| !m.trim().is_empty());
                    assert_eq!(
                        pic.is_some(),
                        own,
                        "[{label}] tower {tower} {pos} gun {gun}"
                    );
                    let Some((mat, _, r)) = pic else { continue };
                    assert!(vfs.exists(mat), "[{label}] {mat}");
                    assert!(r.w > 0.0 && r.y > 0.0 && r.y < 768.0, "[{label}] {r:?}");
                    n += 1;
                }
            }
        }
        println!("[{label}] {n} gun pictures over the boat");
        assert!(n > 50, "[{label}] {n}");
    });
}

/// The canvas of the dockyard page's tower picture items in each set (the height the
/// pictures' y-up positions flip with); prints it.
#[test]
#[ignore = "needs OPENSH_DATA"]
fn real_ui_dockyard_canvas() {
    use opensh_ui::Ui;
    use opensh_ui::tree::CanvasPolicy;
    for (label, vfs) in crate::common::data::data_sets() {
        let ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let page = ui.tree.find_page("Page Uboat").expect("dockyard page");
        let c = ui.tree.canvas(page);
        println!("[{label}] dockyard canvas {}x{}", c.width, c.height);
        let tower = ui
            .tree
            .layout
            .items
            .iter()
            .position(|i| i.name.as_deref() == Some("ConningT"));
        if let Some(i) = tower {
            let c = ui.tree.canvas(i);
            println!("[{label}] ConningT canvas {}x{}", c.width, c.height);
        }
    }
}
