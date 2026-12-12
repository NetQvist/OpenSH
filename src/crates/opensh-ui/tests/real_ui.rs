//! Real-data tests for the 2D interface (ADR 0004). Ignored by default; run with
//! `cargo test -p opensh-ui --release -- --ignored --nocapture real_ui`.

use std::path::{Path, PathBuf};

use opensh_ui::placement::{PageMode, Viewport, has_backdrop};
use opensh_ui::state::UiState;
use opensh_ui::tree::{Canvas, CanvasPolicy};
use opensh_ui::{Ui, raster};
use opensh_vfs::Vfs;

/// The configured data sets as (label, VFS). Empty (with a message) if none is set.
fn data_sets() -> Vec<(&'static str, Vfs)> {
    let mut out = Vec::new();
    for (label, var) in [
        ("stock", "OPENSH_DATA"),
        ("oae", "OPENSH_DATA_OAE"),
        ("gwx", "OPENSH_DATA_GWX"),
    ] {
        if let Some(root) = std::env::var_os(var) {
            let mut root = PathBuf::from(root);
            if root.is_relative() {
                root = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../..")
                    .join(root);
            }
            out.push((label, Vfs::new([root]).expect("data root readable")));
        }
    }
    if out.is_empty() {
        eprintln!("skipped: set OPENSH_DATA (and optionally OPENSH_DATA_OAE/_GWX)");
    }
    out
}

/// Every listed page lays out and draws at 16:9 and 4:3; counts canvases and modes.
#[test]
#[ignore]
fn real_ui_all_pages() {
    for (label, vfs) in data_sets() {
        let t = std::time::Instant::now();
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let pages: Vec<usize> = ui.tree.page_list().map(|(n, _)| n).collect();
        let wide = pages
            .iter()
            .filter(|&&p| ui.tree.canvas(p) == Canvas::WIDE)
            .count();
        let hud = pages
            .iter()
            .filter(|&&p| PageMode::for_page(&ui.tree, p) == PageMode::Hud)
            .count();
        let backdrops = pages.iter().filter(|&&p| has_backdrop(&ui.tree, p)).count();
        let (mut cmds, mut placed) = (0, 0);
        for &p in &pages {
            for vp in [Viewport::new(1920, 1080), Viewport::new(1024, 768)] {
                let list = ui.draw(&[p], vp, &UiState::default(), &Default::default());
                cmds += list.cmds.len();
                placed += list.placed.len();
                for c in &list.placed {
                    assert!(c.rect.w.is_finite() && c.rect.h.is_finite(), "[{label}]");
                }
            }
        }
        println!(
            "[{label}] {} pages: {wide} on 1920x1080, {hud} HUD, {backdrops} with backdrop; \
             {cmds} draw commands, {placed} placed items, {:?}",
            pages.len(),
            t.elapsed()
        );
        assert_eq!(pages.len(), 87, "[{label}]");
        assert_eq!(hud, 8, "[{label}] HUD page names resolve");
        let expected_wide = match label {
            "stock" => 0,
            "oae" => 63,
            _ => 59,
        };
        assert_eq!(wide, expected_wide, "[{label}]");
        // The main menu draws text and its background page draws a bitmap.
        let main = ui.tree.find_page("main").unwrap();
        let bg = ui.tree.find_page("background").unwrap();
        let list = ui.draw(
            &[bg, main],
            Viewport::new(640, 360),
            &UiState::default(),
            &Default::default(),
        );
        let img = raster::rasterize(&list, &ui.textures, 640, 360, [0, 0, 0, 255]);
        let lit = img.pixels.chunks_exact(4).filter(|p| p[0] > 40).count();
        assert!(lit > 640 * 360 / 10, "[{label}] main menu renders");
    }
}
