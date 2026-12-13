//! GPU backend against the CPU reference on real pages (ADR 0004). Ignored by default; run
//! with `cargo test -p opensh-ui --release -- --ignored --nocapture real_ui_gpu`. Writes
//! both images of every page to `tools/local/ui-gpu/` for inspection.

use crate::common;

use std::path::{Path, PathBuf};

use opensh_ui::gpu::{GpuUi, render_image};
use opensh_ui::placement::Viewport;
use opensh_ui::state::UiState;
use opensh_ui::tree::CanvasPolicy;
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

/// Pages compared: (file stem, pages bottom to top).
const SCREENS: &[(&str, &[&str])] = &[
    ("main-menu", &["background", "main"]),
    ("attack-periscope", &["attack periscope"]),
    ("tdc", &["tdc"]),
];

/// Main menu, attack periscope and TDC at 16:9 and 4:3: GPU within a small mean
/// difference of the CPU raster.
#[test]
#[ignore]
fn real_ui_gpu_matches_cpu() {
    let Some(mut renderer) = common::renderer() else {
        return;
    };
    let out_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tools/local/ui-gpu");
    std::fs::create_dir_all(&out_dir).expect("output folder");
    for (label, vfs) in data_sets() {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        let mut gpu_ui = GpuUi::default();
        for &(stem, names) in SCREENS {
            let Some(pages) = names
                .iter()
                .map(|n| ui.tree.find_page(n))
                .collect::<Option<Vec<_>>>()
            else {
                panic!("[{label}] page missing for {stem}");
            };
            for (w, h) in [(1920u32, 1080u32), (1440, 1080)] {
                let mut state = UiState::default();
                for &p in &pages {
                    state.hide_modal_groups(&ui.tree, p);
                }
                let list = ui.draw(&pages, Viewport::new(w, h), &state, &Default::default());
                let cpu = raster::rasterize(&list, &ui.textures, w, h, [0, 0, 0, 255]);
                let gpu = render_image(
                    &mut renderer,
                    &mut gpu_ui,
                    &list,
                    &ui.textures,
                    (w, h),
                    [0, 0, 0],
                )
                .expect("gpu render");
                let d = common::diff(&cpu, &gpu);
                println!(
                    "[{label}] {stem} {w}x{h}: {} cmds, {} draw calls; mean {:.3}, max {}, \
                     {:.3} % off by >2, PSNR {:.1} dB",
                    list.cmds.len(),
                    renderer.last_frame_stats().ui_draw_calls,
                    d.mean,
                    d.max,
                    d.off * 100.0,
                    d.psnr
                );
                for (kind, img) in [("cpu", &cpu), ("gpu", &gpu)] {
                    let path = out_dir.join(format!("{label}-{stem}-{w}x{h}-{kind}.png"));
                    opensh_app::image_io::save_image(&path, img).expect("save");
                }
                assert!(d.mean < 0.5, "[{label}] {stem} {w}x{h}: {d:?}");
                assert!(
                    d.psnr > 40.0 && d.off < 0.02,
                    "[{label}] {stem} {w}x{h}: {d:?}"
                );
            }
        }
    }
}
