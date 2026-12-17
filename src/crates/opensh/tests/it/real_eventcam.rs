//! The event camera's window from the data's layout (`documentation/game/event-camera.md`, "Event
//! camera"). The picture fills the window's frame exactly, on each data set's canvas: on
//! stock the `Event cam` group (= its `Border`) where the original shows the window at
//! 1024×768 (observed x 4–228, y 486–630) with the close button inside its top right; on
//! the mods the page shares their 1920×1080 HUD canvas and the picture fills the larger
//! `Border` frame (OAE 340×255 of its 363×258 item, GWX 356×265) with the close button
//! inside its top right. Checked at the canvas size and on a 4:3 and an ultra-wide
//! screen; the torpedo icon loads everywhere. `#[ignore]`, reads `OPENSH_DATA`,
//! `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` (relative roots against `src/`), skipping unset
//! ones; run with `cargo test -p opensh --release --test it real_eventcam:: -- --ignored
//! --nocapture`.

use std::path::PathBuf;

use opensh_hud::event_cam::{self, WindowLayout};
use opensh_hud::game_hud::GameHud;
use opensh_ui::tree::Rect;

fn root(var: &str) -> Option<PathBuf> {
    opensh_testkit::data_root(var)
}

fn near(r: Rect, x: f32, y: f32, w: f32, h: f32) -> bool {
    (r.x - x).abs() < 1.5 && (r.y - y).abs() < 1.5 && (r.w - w).abs() < 1.5 && (r.h - h).abs() < 1.5
}

/// On screen, the button inside the picture's top right quarter, the size whole pixels.
fn check_window(w: &WindowLayout, width: f32, height: f32) {
    let p = w.picture;
    assert!(
        p.x >= 0.0 && p.y >= 0.0 && p.right() <= width && p.bottom() <= height,
        "on screen: {p:?}"
    );
    assert!(!w.list.cmds.is_empty(), "border and button drawn");
    let c = w.close.expect("close button");
    assert!(
        c.x > p.x + p.w / 2.0 && c.right() <= p.right() + 0.5,
        "button at the right: {c:?} in {p:?}"
    );
    assert!(
        c.y >= p.y && c.bottom() < p.y + p.h / 2.0,
        "button at the top: {c:?} in {p:?}"
    );
    let (pw, ph) = w.picture_size();
    assert_eq!((pw, ph), (p.w.round() as u32, p.h.round() as u32));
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
        // Each set at its canvas size: the picture's rectangle in canvas pixels.
        let (cw, ch, expected) = match var {
            "OPENSH_DATA" => (1024, 768, (2.0, 484.0, 228.0, 150.0)),
            "OPENSH_DATA_OAE" => (1920, 1080, (2.0, 197.0, 340.0, 255.0)),
            _ => (1920, 1080, (9.0, 748.0, 356.0, 265.0)),
        };
        let w = hud.event_cam_window(cw, ch).expect("event camera page");
        println!("{var}: picture {:?}, close {:?}", w.picture, w.close);
        let (x, y, pw, ph) = expected;
        assert!(near(w.picture, x, y, pw, ph), "{var}: {:?}", w.picture);
        check_window(&w, cw as f32, ch as f32);
        // Other screens: scaled with the height, at the left edge, still the frame.
        for (sw, sh) in [(1024u32, 768u32), (1920, 1080), (2576, 1022)] {
            let w = hud.event_cam_window(sw, sh).unwrap();
            println!("  {sw}x{sh}: picture {:?}", w.picture);
            check_window(&w, sw as f32, sh as f32);
            assert!(
                w.picture.x < 12.0 * sh as f32 / ch as f32 + 1.0,
                "{:?}",
                w.picture
            );
            let aspect = w.picture.w / w.picture.h;
            assert!((aspect - pw / ph).abs() < 0.02, "aspect {aspect}");
        }
        let icons = hud.event_cam_icons(&[true, false, true], 768);
        assert_eq!(icons.len(), 3, "icon texture {}", event_cam::ICON);
        // One sprite row each (19 of the sheet's 256 texels), one step apart: not the whole
        // sheet per torpedo (the optics' whole-sheet crops once gave the row height, and
        // the running torpedoes piled the sheet up at the top left).
        for (i, c) in icons.iter().enumerate() {
            let opensh_ui::draw::DrawCmd::Image { src, dst, .. } = c else {
                panic!("an icon is an image: {c:?}");
            };
            assert!(
                src.h <= 20.0 && dst.h <= 20.0,
                "{var}: one row: {src:?} {dst:?}"
            );
            let y = event_cam::ICON_AT.1 + event_cam::ICON_STEP * i as f32;
            assert!((dst.y - y).abs() < 0.5, "{var}: icon {i} at {dst:?}");
        }
        checked += 1;
    }
    println!("{checked} data sets checked");
}
