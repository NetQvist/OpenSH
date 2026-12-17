//! Shape fields on the GPU (`opensh_ui::field`, `documentation/ui/pipeline.md`, "Shape
//! fields") on synthetic art: drawn 1:1 nothing changes; magnified the outline is sharp and
//! in the same place, turned or not. Writes the magnified images to
//! `tools/local/msdf/gpu-fields-*.png`.

use crate::common;

use opensh_render::{GraphicsSettings, RgbaImage, UiFilter};
use opensh_ui::assets::{Texture, TextureId, TextureStore};
use opensh_ui::draw::{DrawCmd, DrawList};
use opensh_ui::field::TexelRect;
use opensh_ui::gpu::{GpuUi, render_image};
use opensh_ui::tree::Rect;

/// Area coverage (16×16 samples) of a shape in texel `(x, y)`.
fn cover(x: u32, y: u32, inside: &impl Fn(f32, f32) -> bool) -> u8 {
    let mut n = 0u32;
    for sj in 0..16 {
        for si in 0..16 {
            if inside(
                x as f32 + (si as f32 + 0.5) / 16.0,
                y as f32 + (sj as f32 + 0.5) / 16.0,
            ) {
                n += 1;
            }
        }
    }
    ((n as f32 / 256.0) * 255.0).round() as u8
}

const SQUARE: TexelRect = TexelRect {
    x: 0,
    y: 0,
    w: 16,
    h: 16,
};
const NEEDLE: TexelRect = TexelRect {
    x: 16,
    y: 0,
    w: 12,
    h: 30,
};

/// A 32×32 texture: a light square with sharp corners (texels 4–12) and a two-tone needle
/// on a hub (pivot at 22, 24), both anti-aliased, with their shape fields.
fn store() -> (TextureStore, TextureId) {
    let (w, h) = (32u32, 32u32);
    let square = |x: f32, y: f32| (4.0..12.0).contains(&x) && (4.0..12.0).contains(&y);
    let needle = |x: f32, y: f32| {
        let t = (y - 1.0) / 21.0;
        let point = (0.0..=1.0).contains(&t) && (x - 22.0).abs() < 0.6 + t;
        point || (x - 22.0).hypot(y - 24.0) < 3.5
    };
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let k = ((y * w + x) * 4) as usize;
            let (rgb, a) = if x < 16 {
                ([230, 220, 190], cover(x, y, &square))
            } else if y < 20 {
                ([200, 40, 30], cover(x, y, &needle))
            } else {
                ([40, 40, 40], cover(x, y, &needle))
            };
            pixels[k..k + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], a]);
        }
    }
    let mut textures = TextureStore::default();
    let id = textures.insert(Texture::from_rgba("synthetic", w, h, pixels));
    textures.add_fields(id, &[SQUARE, NEEDLE]);
    let f = textures.field(id).expect("fields");
    assert!(f.verdict(&SQUARE).is_some_and(|v| v.is_field()));
    assert!(f.verdict(&NEEDLE).is_some_and(|v| v.is_field()));
    (textures, id)
}

fn src(r: TexelRect) -> Rect {
    Rect::new(r.x as f32, r.y as f32, r.w as f32, r.h as f32)
}

/// Light pixels' centroid and total (luma over black, 0–1).
fn centroid(img: &RgbaImage) -> (f64, f64, f64) {
    let (mut x, mut y, mut n) = (0.0, 0.0, 0.0);
    for (k, p) in img.pixels.chunks_exact(4).enumerate() {
        let l = f64::from(p[0].max(p[1]).max(p[2])) / 255.0;
        x += l * (k as u32 % img.width) as f64;
        y += l * (k as u32 / img.width) as f64;
        n += l;
    }
    (x / n, y / n, n)
}

/// Pixels on a soft rim: brighter than the background, darker than `full` (below the
/// art's darkest colour).
fn soft(img: &RgbaImage, full: u8) -> usize {
    img.pixels
        .chunks_exact(4)
        .filter(|p| {
            let l = p[0].max(p[1]).max(p[2]);
            l > 6 && l < full
        })
        .count()
}

fn draw(
    textures: &TextureStore,
    cmds: Vec<DrawCmd>,
    fields: bool,
    size: (u32, u32),
    filter: UiFilter,
) -> Option<RgbaImage> {
    let mut r = common::renderer()?;
    r.set_graphics(GraphicsSettings {
        crisp_text: true,
        ui_filter: filter,
        ..GraphicsSettings::default()
    });
    let mut gpu = if fields {
        GpuUi::default()
    } else {
        GpuUi::without_fields()
    };
    let list = DrawList {
        cmds,
        placed: Vec::new(),
    };
    Some(render_image(&mut r, &mut gpu, &list, textures, size, [0, 0, 0]).expect("render"))
}

fn save(img: &RgbaImage, name: &str) {
    let dir = common::data::repo_root().join("tools/local/msdf");
    std::fs::create_dir_all(&dir).expect("output folder");
    crate::common::save_image(&dir.join(name), img).expect("png");
}

#[test]
fn gpu_fields_change_nothing_at_one_to_one() {
    let (textures, id) = store();
    let cmds = vec![
        DrawCmd::Image {
            texture: id,
            src: src(SQUARE),
            dst: Rect::new(3.0, 5.0, 16.0, 16.0),
            tint: [255; 4],
            clip: None,
        },
        DrawCmd::Image {
            texture: id,
            src: src(NEEDLE),
            dst: Rect::new(24.0, 2.0, 12.0, 30.0),
            tint: [255; 4],
            clip: None,
        },
    ];
    for filter in [UiFilter::Smooth, UiFilter::Edges] {
        let Some(with) = draw(&textures, cmds.clone(), true, (40, 36), filter) else {
            return;
        };
        let without = draw(&textures, cmds.clone(), false, (40, 36), filter).expect("gpu");
        let d = common::diff(&with, &without);
        assert_eq!(d.max, 0, "{filter:?}: 1:1 is the bitmap ({d:?})");
    }
}

#[test]
fn gpu_fields_sharpen_magnified_art_in_place() {
    let (textures, id) = store();
    let k = 6.0;
    let square = vec![DrawCmd::Image {
        texture: id,
        src: src(SQUARE),
        dst: Rect::new(4.0, 4.0, 16.0 * k, 16.0 * k),
        tint: [255; 4],
        clip: None,
    }];
    let Some(with) = draw(&textures, square.clone(), true, (104, 104), UiFilter::Edges) else {
        return;
    };
    let without = draw(&textures, square, false, (104, 104), UiFilter::Edges).expect("gpu");
    save(&with, "gpu-fields-square-field.png");
    save(&without, "gpu-fields-square-bitmap.png");
    let (cw, cb) = (centroid(&with), centroid(&without));
    assert!(
        (cw.0 - cb.0).abs() < 0.25 && (cw.1 - cb.1).abs() < 0.25,
        "{cw:?} {cb:?}"
    );
    assert!((cw.2 - cb.2).abs() / cb.2 < 0.03, "light {cw:?} {cb:?}");
    let (sw, sb) = (soft(&with, 180), soft(&without, 180));
    assert!(sw * 3 < sb, "rim {sw} vs {sb}");
    // The square's corner: texel (4, 4)'s corner lies at 4 + 4·6 = 28 on screen; the pixel
    // just inside is lit with the field, the bitmap rounds it off.
    let at = |img: &RgbaImage, x: u32, y: u32| img.pixels[((y * img.width + x) * 4) as usize];
    assert!(at(&with, 28, 28) > 200, "corner {}", at(&with, 28, 28));
    assert!(at(&without, 28, 28) < at(&with, 28, 28));

    // The needle turned 30° about its hub, magnified 4×.
    let k = 4.0;
    let dst = Rect::new(20.0, 4.0, 12.0 * k, 30.0 * k);
    let pivot = [dst.x + 6.0 * k, dst.y + 24.0 * k];
    let needle = vec![DrawCmd::Rotated {
        texture: id,
        src: src(NEEDLE),
        dst,
        pivot,
        degrees: 30.0,
        tint: [255; 4],
        clip: None,
    }];
    let with = draw(&textures, needle.clone(), true, (128, 128), UiFilter::Edges).expect("gpu");
    let without = draw(&textures, needle, false, (128, 128), UiFilter::Edges).expect("gpu");
    save(&with, "gpu-fields-needle-field.png");
    save(&without, "gpu-fields-needle-bitmap.png");
    let (cw, cb) = (centroid(&with), centroid(&without));
    // Within an eighth of a texel (the bitmap's blur spreads the faint tip's light).
    assert!(
        (cw.0 - cb.0).abs() < 0.5 && (cw.1 - cb.1).abs() < 0.5,
        "{cw:?} {cb:?}"
    );
    assert!((cw.2 - cb.2).abs() / cb.2 < 0.04, "light {cw:?} {cb:?}");
    // The hub is 40 at its darkest.
    let (sw, sb) = (soft(&with, 36), soft(&without, 36));
    assert!(sw * 2 < sb, "rim {sw} vs {sb}");
    // Colours stay the art's: the red point stays red, the dark hub dark.
    let reddest = with
        .pixels
        .chunks_exact(4)
        .filter(|p| p[0] > 150)
        .map(|p| (p[1], p[2]))
        .max();
    assert!(
        reddest.is_some_and(|(g, b)| g < 70 && b < 60),
        "{reddest:?}"
    );
}

const SOFT: TexelRect = TexelRect {
    x: 0,
    y: 0,
    w: 16,
    h: 40,
};

/// A needle drawn soft (`documentation/ui/pipeline.md`, "Soft art"): a light point on a
/// hub with a fading tail below the hub and a 40 % black drop shadow moved by (1.5, 1.5)
/// texels and spread over 3×3, with its field and layers.
fn soft_store() -> (TextureStore, TextureId) {
    let (w, h) = (SOFT.w, SOFT.h);
    let shape = |x: f32, y: f32| {
        let t = (y - 1.0) / 21.0;
        let point = (0.0..=1.0).contains(&t) && (x - 7.0).abs() < 0.6 + t;
        let tail = (24.0..38.0).contains(&y) && (x - 7.0).abs() < 1.2;
        point || tail || (x - 7.0).hypot(y - 24.0) < 3.5
    };
    // The tail fades out from the hub down.
    let fade = |y: u32| (1.0 - (y as f32 + 0.5 - 27.0) / 11.0).clamp(0.0, 1.0);
    let core: Vec<f32> = (0..w * h)
        .map(|k| f32::from(cover(k % w, k / w, &shape)) / 255.0 * fade(k / w))
        .collect();
    let moved: Vec<f32> = (0..w * h)
        .map(|k| f32::from(cover(k % w, k / w, &|x, y| shape(x - 1.5, y - 1.5))) / 255.0)
        .collect();
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for k in 0..(w * h) as i64 {
        let (i, j) = (k % i64::from(w), k / i64::from(w));
        let mut sum = 0.0;
        for dj in -1..=1 {
            for di in -1..=1 {
                let (x, y) = (i + di, j + dj);
                if x >= 0 && y >= 0 && x < i64::from(w) && y < i64::from(h) {
                    sum += moved[(y * i64::from(w) + x) as usize];
                }
            }
        }
        let shadow = 0.4 * sum / 9.0;
        let c = core[k as usize];
        let a = c + (1.0 - c) * shadow;
        // Straight colour: the needle's light mixed with the shadow's black by coverage.
        let l = if a > 0.0 { (230.0 * c / a) as u8 } else { 0 };
        pixels.extend_from_slice(&[l, l, l.saturating_sub(20), (a * 255.0).round() as u8]);
    }
    let mut textures = TextureStore::default();
    let id = textures.insert(Texture::from_rgba("soft", w, h, pixels));
    textures.add_fields(id, &[SOFT]);
    let v = textures.field(id).and_then(|f| f.verdict(&SOFT));
    assert!(
        matches!(v, Some(opensh_ui::field::Verdict::Field(s)) if s.layered),
        "{v:?}"
    );
    (textures, id)
}

/// The soft needle magnified and turned: the GPU draws it as the CPU raster does with
/// crisp on (both from the field and layers), sharper than the bitmap at its sides, with
/// the shadow and the tail's fade kept.
#[test]
fn gpu_soft_art_matches_the_cpu_raster() {
    let (textures, id) = soft_store();
    let k = 4.0;
    let dst = Rect::new(30.0, 6.0, 16.0 * k, 40.0 * k);
    let pivot = [dst.x + 7.0 * k, dst.y + 24.0 * k];
    let cmds = vec![DrawCmd::Rotated {
        texture: id,
        src: src(SOFT),
        dst,
        pivot,
        degrees: 20.0,
        tint: [255; 4],
        clip: None,
    }];
    let size = (140u32, 180u32);
    let Some(gpu) = draw(&textures, cmds.clone(), true, size, UiFilter::Smooth) else {
        return;
    };
    let bitmap = draw(&textures, cmds.clone(), false, size, UiFilter::Smooth).expect("gpu");
    let list = DrawList {
        cmds,
        placed: Vec::new(),
    };
    let cpu = opensh_ui::raster::rasterize_with(
        &list,
        &textures,
        size.0,
        size.1,
        [0, 0, 0, 255],
        opensh_ui::raster::RasterOptions { crisp: true },
    );
    save(&gpu, "gpu-fields-soft-field.png");
    save(&bitmap, "gpu-fields-soft-bitmap.png");
    save(&cpu, "gpu-fields-soft-cpu.png");
    let d = common::diff(&cpu, &gpu);
    eprintln!("soft cpu/gpu: {d:?}");
    assert!(d.mean < 0.3 && d.max <= 8, "{d:?}");
    // Sharper than the bitmap: fewer pixels on a soft rim (between the shadow's darkest,
    // 40 % of the light at most, and the needle's light).
    let (sw, sb) = (soft(&gpu, 200), soft(&bitmap, 200));
    assert!(sw < sb, "rim {sw} vs {sb}");
    // The same light in all: the shadow and the tail keep their alpha.
    let (cw, cb) = (centroid(&gpu), centroid(&bitmap));
    assert!((cw.2 - cb.2).abs() / cb.2 < 0.05, "light {cw:?} {cb:?}");
}
