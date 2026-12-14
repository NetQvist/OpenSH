//! GPU backend against the CPU reference on real pages (ADR 0004). Ignored by default; run
//! with `cargo test -p opensh-ui --release -- --ignored --nocapture real_ui_gpu`. Writes
//! both images of every page to `tools/local/ui-gpu/` for inspection.

use crate::common;

use std::path::Path;

use crate::common::data::data_sets;
use opensh_ui::gpu::{GpuUi, render_image};
use opensh_ui::placement::Viewport;
use opensh_ui::state::UiState;
use opensh_ui::tree::CanvasPolicy;
use opensh_ui::{Ui, raster};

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

/// The pages drawn with mip chains made on the GPU when first minified (the game's way)
/// look as with every chain uploaded from the store, at a size that magnifies the art and
/// one that minifies it; the GPU memory each way is printed.
#[test]
#[ignore]
fn real_ui_gpu_mips_on_demand() {
    let Some(mut renderer) = common::renderer() else {
        return;
    };
    for (label, vfs) in data_sets() {
        let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto).expect("layout");
        for &(stem, names) in SCREENS {
            let pages: Vec<_> = names
                .iter()
                .map(|n| ui.tree.find_page(n).expect("page"))
                .collect();
            for (w, h) in [(1920u32, 1080u32), (1280, 720)] {
                let mut state = UiState::default();
                for &p in &pages {
                    state.hide_modal_groups(&ui.tree, p);
                }
                let list = ui.draw(&pages, Viewport::new(w, h), &state, &Default::default());
                let mut full = GpuUi::with_full_chains();
                let reference = render_image(
                    &mut renderer,
                    &mut full,
                    &list,
                    &ui.textures,
                    (w, h),
                    [0; 3],
                )
                .expect("gpu render");
                let mut lazy = GpuUi::default();
                let image = render_image(
                    &mut renderer,
                    &mut lazy,
                    &list,
                    &ui.textures,
                    (w, h),
                    [0; 3],
                )
                .expect("gpu render");
                let d = common::diff(&reference, &image);
                println!(
                    "[{label}] {stem} {w}x{h}: {d:?}; GPU {:.1} -> {:.1} MB",
                    full.bytes() as f64 / 1e6,
                    lazy.bytes() as f64 / 1e6
                );
                assert!(d.max <= 1, "[{label}] {stem} {w}x{h}: {d:?}");
                assert!(lazy.bytes() <= full.bytes());
                full.release_all(&mut renderer);
                lazy.release_all(&mut renderer);
            }
        }
    }
}
