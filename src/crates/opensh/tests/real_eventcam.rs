//! The event camera's window from the data's layout (`documentation/game.md`, "Event
//! camera"): on the stock data the `Event cam` group lands where the original shows the
//! window at 1024×768 (observed x 4–228, y 486–630) with the close button inside its top
//! right; on the mods (which move the group and the button, placement not observed) the
//! window is on screen with its size; the torpedo icon loads everywhere. `#[ignore]`, reads `OPENSH_DATA`, `OPENSH_DATA_OAE`,
//! `OPENSH_DATA_GWX` (relative roots against `src/`), skipping unset ones; run with
//! `cargo test -p opensh --release --test real_eventcam -- --ignored --nocapture`.

use std::path::PathBuf;

use opensh::event_cam::{self, WindowLayout};
use opensh::game_hud::GameHud;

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

#[test]
#[ignore]
fn real_eventcam_layout() {
    let mut checked = 0;
    for var in ["OPENSH_DATA", "OPENSH_DATA_OAE", "OPENSH_DATA_GWX"] {
        let Some(data) = root(var) else {
            eprintln!("{var} unset: skipped");
            continue;
        };
        let mut hud = GameHud::load(&[data], "en").expect("HUD");
        let w: WindowLayout = hud.event_cam_window(1024, 768).expect("event camera page");
        let p = w.picture;
        println!("{var}: picture {p:?}, close {:?}", w.close);
        assert!(
            (p.w - 228.0).abs() < 1.0 && (p.h - 150.0).abs() < 1.0,
            "{p:?}"
        );
        assert_eq!(w.picture_size(), (228, 150));
        assert!(
            p.x >= 0.0 && p.y >= 0.0 && p.bottom() <= 768.0,
            "on screen: {p:?}"
        );
        assert!(!w.list.cmds.is_empty(), "border and button drawn");
        let c = w.close.expect("close button");
        if var == "OPENSH_DATA" {
            // Stock: exactly the observed window, the button inside its top right.
            assert!(
                (p.x - 2.0).abs() < 1.5 && (p.y - 484.0).abs() < 3.0,
                "{p:?}"
            );
            assert!(
                c.x > p.x + p.w / 2.0 && c.right() <= p.right() + 0.5,
                "{c:?}"
            );
            assert!(c.y >= p.y && c.bottom() < p.y + p.h / 2.0, "{c:?}");
            // Scaled with the screen height at 16:9, still at the left edge.
            let wide = hud.event_cam_window(1920, 1080).unwrap();
            assert!(wide.picture.x < 10.0 && (wide.picture.h - 150.0 * 1080.0 / 768.0).abs() < 2.0);
        }
        assert_eq!(
            hud.event_cam_icons(&[true, false], 768).len(),
            2,
            "icon texture {}",
            event_cam::ICON
        );
        checked += 1;
    }
    println!("{checked} data sets checked");
}
