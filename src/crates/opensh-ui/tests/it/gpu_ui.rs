//! GPU backend against the CPU reference on synthetic textures (`instructions/testing.md`,
//! tier "gpu"; skips without an adapter). With `OPENSH_UI_GPU_OUT=tools/local/ui-gpu`
//! (relative to the repository root) both images are saved.

use crate::common;

use opensh_ui::assets::{Texture, TextureStore};
use opensh_ui::draw::{DrawCmd, DrawList};
use opensh_ui::gpu::{GpuUi, render_image};
use opensh_ui::raster;
use opensh_ui::tree::Rect;

/// A 64x64 sheet: four 32x32 cells of different colour, with a gradient, a checker and a
/// soft transparent edge, so bleeding between cells and filtering errors show.
fn sheet() -> Texture {
    let mut px = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64u32 {
        for x in 0..64u32 {
            let cell = (x / 32) + 2 * (y / 32);
            let (cx, cy) = (x % 32, y % 32);
            let checker = ((cx / 4 + cy / 4) % 2) as u8 * 60;
            let base: [u8; 3] = match cell {
                0 => [220, 40 + (cx * 6) as u8, 30],
                1 => [30, 200, 40 + (cy * 6) as u8],
                2 => [20 + checker, 40 + checker, 230],
                _ => [250, 250, 250 - checker],
            };
            let edge = cx.min(cy).min(31 - cx).min(31 - cy);
            let a = if cell == 3 {
                (edge * 40).min(255) as u8
            } else {
                255
            };
            px.extend_from_slice(&[base[0], base[1], base[2], a]);
        }
    }
    Texture::from_rgba("sheet", 64, 64, px)
}

#[test]
fn gpu_ui_matches_cpu_raster() {
    let Some(mut renderer) = common::renderer() else {
        return;
    };
    let mut store = TextureStore::default();
    let tex = store.insert(sheet());
    let (w, h) = (320u32, 200u32);
    let img = |src: Rect, dst: Rect, tint: [u8; 4], clip: Option<Rect>| DrawCmd::Image {
        texture: tex,
        src,
        dst,
        tint,
        clip,
    };
    // Turned about `pivot`, else about the quad's centre.
    let rot = |src: Rect,
               dst: Rect,
               pivot: Option<[f32; 2]>,
               degrees: f32,
               tint: [u8; 4],
               clip: Option<Rect>| DrawCmd::Rotated {
        texture: tex,
        src,
        dst,
        pivot: pivot.unwrap_or(opensh_ui::draw::rotation_pivot(dst)),
        degrees,
        tint,
        clip,
    };
    let list = DrawList {
        cmds: vec![
            // Backdrop of the "page" in the middle, then its sides extended.
            img(
                Rect::new(32.0, 32.0, 32.0, 32.0),
                Rect::new(60.3, 0.0, 200.0, 200.0),
                [255; 4],
                None,
            ),
            DrawCmd::ExtendEdges {
                content: Rect::new(60.3, 0.0, 200.0, 200.0),
            },
            // Magnified cell at a fractional position (bicubic, crop clamp).
            img(
                Rect::new(0.0, 0.0, 32.0, 32.0),
                Rect::new(70.5, 10.25, 90.0, 70.0),
                [255; 4],
                None,
            ),
            // Minified whole sheet (trilinear), tinted and half transparent.
            img(
                Rect::new(0.0, 0.0, 64.0, 64.0),
                Rect::new(170.0, 12.0, 23.0, 17.0),
                [200, 255, 120, 160],
                None,
            ),
            // Mirrored cell, clipped.
            img(
                Rect::new(64.0, 0.0, -32.0, 32.0),
                Rect::new(70.0, 100.0, 60.0, 60.0),
                [255; 4],
                Some(Rect::new(0.0, 110.0, 120.0, 40.0)),
            ),
            // Soft-edged cell 1:1 and scaled up (alpha edges, premultiplied).
            img(
                Rect::new(32.0, 32.0, 32.0, 32.0),
                Rect::new(150.0, 100.0, 32.0, 32.0),
                [255; 4],
                None,
            ),
            img(
                Rect::new(32.0, 32.0, 32.0, 32.0),
                Rect::new(190.0, 90.0, 64.7, 100.0),
                [255, 255, 255, 200],
                None,
            ),
            // Turned quads (needles, bearing rings) at several angles: magnified and
            // minified, mirrored, tinted, clipped, about their centre and off it.
            rot(
                Rect::new(0.0, 0.0, 32.0, 8.0),
                Rect::new(20.0, 20.0, 60.0, 9.0),
                None,
                0.25,
                [255; 4],
                None,
            ),
            rot(
                Rect::new(0.0, 0.0, 32.0, 8.0),
                Rect::new(20.0, 40.0, 60.0, 9.0),
                None,
                37.0,
                [255; 4],
                None,
            ),
            rot(
                Rect::new(32.0, 0.0, 32.0, 32.0),
                Rect::new(230.0, 20.0, 50.0, 50.0),
                None,
                90.0,
                [255; 4],
                None,
            ),
            rot(
                Rect::new(0.0, 32.0, 32.0, 32.0),
                Rect::new(270.0, 120.0, 40.3, 30.7),
                Some([275.0, 130.0]),
                200.5,
                [255, 230, 200, 210],
                None,
            ),
            rot(
                Rect::new(0.0, 0.0, 64.0, 64.0),
                Rect::new(20.0, 150.0, 21.0, 21.0),
                None,
                123.0,
                [255; 4],
                None,
            ),
            rot(
                Rect::new(64.0, 32.0, -32.0, 32.0),
                Rect::new(200.0, 140.0, 45.0, 45.0),
                None,
                300.0,
                [255; 4],
                Some(Rect::new(190.0, 150.0, 40.0, 30.0)),
            ),
            rot(
                Rect::new(32.0, 32.0, 32.0, 32.0),
                Rect::new(110.0, 120.0, 30.0, 30.0),
                None,
                270.0,
                [255; 4],
                None,
            ),
            // Anti-aliased fill.
            DrawCmd::Fill {
                dst: Rect::new(100.4, 170.6, 50.5, 9.3),
                color: [255, 200, 0, 180],
            },
        ],
        ..DrawList::default()
    };
    let background = [20, 30, 40];
    let cpu = raster::rasterize(&list, &store, w, h, [20, 30, 40, 255]);
    let mut gpu_ui = GpuUi::default();
    let gpu = render_image(
        &mut renderer,
        &mut gpu_ui,
        &list,
        &store,
        (w, h),
        background,
    )
    .expect("gpu render");
    let d = common::diff(&cpu, &gpu);
    eprintln!("synthetic: {d:?}");
    if let Some(dir) = std::env::var_os("OPENSH_UI_GPU_OUT") {
        // Relative to the repository root (tests run in the crate folder).
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join(dir);
        std::fs::create_dir_all(&dir).unwrap();
        opensh_app::image_io::save_image(&dir.join("synthetic-cpu.png"), &cpu).unwrap();
        opensh_app::image_io::save_image(&dir.join("synthetic-gpu.png"), &gpu).unwrap();
    }
    assert!(d.mean < 0.25, "{d:?}");
    assert!(d.max <= 4, "{d:?}");
    assert!(d.off < 0.01 && d.psnr > 45.0, "{d:?}");
    // Drawn once, then reused: a second frame redraws nothing.
    renderer
        .render_image(&opensh_render::ui2d::blank_frame(), w, h)
        .unwrap();
    assert_eq!(renderer.last_frame_stats().ui_draw_calls, 0);
}

/// Four mirrored quarter pieces of an opaque picture (the stock binoculars' frame) meeting
/// on whole pixels, magnified by a fractional scale, cover their seams on the GPU as on
/// the CPU: the background shows nowhere along the shared edges (before, the CPU showed
/// 1-px seams there; the pieces now snap to whole pixels and keep sub-texel crops whole).
#[test]
fn gpu_mirrored_pieces_meet_without_a_seam() {
    let Some(mut renderer) = common::renderer() else {
        return;
    };
    let mut store = TextureStore::default();
    let px: Vec<u8> = (0..32 * 32)
        .flat_map(|i| [(i % 32 * 8) as u8, (i / 32 * 8) as u8, 90, 255])
        .collect();
    let tex = store.insert(Texture::from_rgba("quarter", 32, 32, px));
    let (w, h) = (120u32, 100u32);
    // Seams at x 57 and y 45 (whole pixels after snapping); 32 texels over 45 px.
    let piece = |src: Rect, dst: Rect| DrawCmd::Image {
        texture: tex,
        src,
        dst,
        tint: [255; 4],
        clip: None,
    };
    let list = DrawList {
        cmds: vec![
            piece(
                Rect::new(0.0, 0.0, 32.0, 32.0),
                Rect::new(12.0, 0.0, 45.0, 45.0),
            ),
            piece(
                Rect::new(32.0, 0.0, -32.0, 32.0),
                Rect::new(57.0, 0.0, 45.0, 45.0),
            ),
            piece(
                Rect::new(0.0, 32.0, 32.0, -32.0),
                Rect::new(12.0, 45.0, 45.0, 52.0),
            ),
            piece(
                Rect::new(32.0, 32.0, -32.0, -32.0),
                Rect::new(57.0, 45.0, 45.0, 52.0),
            ),
        ],
        ..DrawList::default()
    };
    let background = [255, 0, 255];
    let cpu = raster::rasterize(&list, &store, w, h, [255, 0, 255, 255]);
    let mut gpu_ui = GpuUi::default();
    let gpu = render_image(
        &mut renderer,
        &mut gpu_ui,
        &list,
        &store,
        (w, h),
        background,
    )
    .expect("gpu render");
    for (name, img) in [("cpu", &cpu), ("gpu", &gpu)] {
        let px = |x: u32, y: u32| {
            let k = ((y * w + x) * 4) as usize;
            [img.pixels[k], img.pixels[k + 1], img.pixels[k + 2]]
        };
        // The picture's blue is 90 everywhere; the background's shows as more.
        let magenta = |[_, _, b]: [u8; 3]| b > 120;
        for y in 1..96 {
            for x in [55, 56, 57, 58] {
                assert!(
                    !magenta(px(x, y)),
                    "{name}: seam at {x},{y}: {:?}",
                    px(x, y)
                );
            }
        }
        for x in 13..101 {
            for y in [43, 44, 45, 46] {
                assert!(
                    !magenta(px(x, y)),
                    "{name}: seam at {x},{y}: {:?}",
                    px(x, y)
                );
            }
        }
    }
}

/// An odd-sized sheet (odd edges at every level) of hashed colours and alphas, with fully
/// transparent and opaque runs.
fn odd_sheet() -> Texture {
    let (w, h) = (75u32, 41u32);
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let n = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663))
                .wrapping_mul(2_654_435_761);
            let a = match (x / 9 + y / 7) % 4 {
                0 => 0,
                1 => 255,
                _ => (n >> 24) as u8,
            };
            px.extend_from_slice(&[n as u8, (n >> 8) as u8, (n >> 16) as u8, a]);
        }
    }
    Texture::from_rgba("odd", w, h, px)
}

/// Mip chains made on the GPU when a quad first minifies a texture (`GpuUi::add_mips`)
/// draw as the chains uploaded from the store: the same image within one step, identical
/// where nothing is minified, and only the minified texture holds a chain.
#[test]
fn gpu_mips_on_demand_match_uploaded_chains() {
    let Some(mut renderer) = common::renderer() else {
        return;
    };
    let mut store = TextureStore::default();
    let odd = store.insert(odd_sheet());
    let sheet = store.insert(sheet());
    let (w, h) = (300u32, 160u32);
    let img = |texture, src: Rect, dst: Rect| DrawCmd::Image {
        texture,
        src,
        dst,
        tint: [255; 4],
        clip: None,
    };
    let magnified = DrawList {
        cmds: vec![
            img(
                odd,
                Rect::new(0.0, 0.0, 75.0, 41.0),
                Rect::new(5.0, 5.0, 75.0, 41.0),
            ),
            img(
                odd,
                Rect::new(3.0, 2.0, 40.0, 30.0),
                Rect::new(90.0, 5.0, 130.0, 97.5),
            ),
            img(
                sheet,
                Rect::new(0.0, 0.0, 64.0, 64.0),
                Rect::new(230.0, 10.0, 64.0, 64.0),
            ),
        ],
        ..DrawList::default()
    };
    let mut minified = magnified.clone();
    minified.cmds.extend([
        img(
            odd,
            Rect::new(0.0, 0.0, 75.0, 41.0),
            Rect::new(10.0, 110.0, 60.0, 33.0),
        ),
        img(
            odd,
            Rect::new(0.0, 0.0, 75.0, 41.0),
            Rect::new(80.0, 110.0, 21.0, 11.0),
        ),
        img(
            odd,
            Rect::new(75.0, 0.0, -75.0, 41.0),
            Rect::new(110.0, 110.0, 7.3, 4.1),
        ),
        DrawCmd::Rotated {
            texture: odd,
            src: Rect::new(0.0, 0.0, 75.0, 41.0),
            dst: Rect::new(150.0, 110.0, 30.0, 16.0),
            pivot: [165.0, 118.0],
            degrees: 33.0,
            tint: [255, 220, 200, 230],
            clip: None,
        },
    ]);
    for (name, list) in [("magnified", &magnified), ("minified", &minified)] {
        let mut full = GpuUi::with_full_chains();
        let reference = render_image(&mut renderer, &mut full, list, &store, (w, h), [9, 9, 9])
            .expect("gpu render");
        let mut lazy = GpuUi::default();
        let image = render_image(&mut renderer, &mut lazy, list, &store, (w, h), [9, 9, 9])
            .expect("gpu render");
        let d = common::diff(&reference, &image);
        eprintln!(
            "{name}: {d:?}; GPU bytes {} -> {}",
            full.bytes(),
            lazy.bytes()
        );
        let level0 = (75 * 41 + 64 * 64) * 4;
        if name == "magnified" {
            assert_eq!(reference.pixels, image.pixels, "{d:?}");
            assert_eq!(lazy.bytes(), level0);
        } else {
            assert!(d.max <= 1, "{d:?}");
            let odd_chain = store.get(odd).unwrap().size_bytes();
            assert_eq!(lazy.bytes(), odd_chain + 64 * 64 * 4);
        }
        assert!(full.bytes() > lazy.bytes() || name == "minified");
        full.release_all(&mut renderer);
        lazy.release_all(&mut renderer);
    }
}
