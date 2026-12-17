use super::*;

/// Area coverage of a shape per texel of a `w`×`h` grid (16×16 samples), as anti-aliased
/// art has it.
fn coverage(w: usize, h: usize, inside: impl Fn(f32, f32) -> bool) -> Vec<f32> {
    let mut a = Vec::with_capacity(w * h);
    for j in 0..h {
        for i in 0..w {
            let mut n = 0;
            for sj in 0..16 {
                for si in 0..16 {
                    let x = i as f32 + (si as f32 + 0.5) / 16.0;
                    let y = j as f32 + (sj as f32 + 0.5) / 16.0;
                    if inside(x, y) {
                        n += 1;
                    }
                }
            }
            // Stored in 8 bits, as the art is.
            a.push((n as f32 / 256.0 * 255.0).round() / 255.0);
        }
    }
    a
}

fn field_at(f: &RectField, w: usize, h: usize, x: f32, y: f32) -> f32 {
    let s = FIELD_SCALE as f32;
    sample(
        &f.rgb,
        w * FIELD_SCALE as usize,
        h * FIELD_SCALE as usize,
        x * s,
        y * s,
    )
}

#[test]
fn a_square_keeps_its_place_and_gets_sharp_corners() {
    let (w, h) = (12, 12);
    let a = coverage(w, h, |x, y| {
        (3.0..9.0).contains(&x) && (3.0..9.0).contains(&y)
    });
    let f = rect_field(&a, w, h).expect("a square gets a field");
    assert_eq!(f.stats.corners, 4, "{:?}", f.stats);
    assert!(f.stats.max_area <= MAX_AREA_DIFF, "{:?}", f.stats);
    assert!(
        f.stats.mean_1x < 8.0 && f.stats.max_1x < 40.0,
        "{:?}",
        f.stats
    );
    // The edges where the art has them.
    for &(x, y) in &[(6.0, 3.0), (9.0, 6.0), (6.0, 9.0), (3.0, 6.0)] {
        assert!(field_at(&f, w, h, x, y).abs() < 0.08, "edge at {x},{y}");
    }
    // Just inside each corner: inside the field, outside the bitmap's half-cut (which
    // cuts the corner off).
    for &(x, y) in &[(3.1, 3.1), (8.9, 3.1), (8.9, 8.9), (3.1, 8.9)] {
        assert!(field_at(&f, w, h, x, y) > 0.0, "corner at {x},{y}");
        assert!(bilinear(&a, w, h, x, y) < 0.5);
    }
    for &(x, y) in &[(2.9, 3.1), (3.1, 2.9), (9.1, 9.0)] {
        assert!(field_at(&f, w, h, x, y) < 0.0, "outside at {x},{y}");
    }
}

#[test]
fn a_disc_stays_round() {
    let (w, h) = (14, 14);
    let r = 4.5;
    let a = coverage(w, h, |x, y| (x - 7.0).hypot(y - 7.0) < r);
    let f = rect_field(&a, w, h).expect("a disc gets a field");
    assert!(f.stats.max_area <= MAX_AREA_DIFF, "{:?}", f.stats);
    for k in 0..16 {
        let t = k as f32 / 16.0 * std::f32::consts::TAU;
        let (x, y) = (7.0 + r * t.cos(), 7.0 + r * t.sin());
        assert!(field_at(&f, w, h, x, y).abs() < 0.15, "rim at angle {k}");
    }
    assert!(field_at(&f, w, h, 7.0, 7.0) >= FIELD_RANGE - 0.05);
}

#[test]
fn soft_art_and_plain_pictures_keep_their_bitmaps() {
    // A fade along x: partly covered texels away from any edge.
    let fade: Vec<f32> = (0..10 * 4).map(|k| (k % 10) as f32 / 9.0).collect();
    assert_eq!(rect_field(&fade, 10, 4).err(), Some(Verdict::Soft));
    // A see-through stroke (alpha 0.4 everywhere on it).
    let glass: Vec<f32> = (0..8 * 8)
        .map(|k| if (3..5).contains(&(k % 8)) { 0.4 } else { 0.0 })
        .collect();
    assert_eq!(rect_field(&glass, 8, 8).err(), Some(Verdict::Soft));
    // Fully opaque or empty: no outline.
    assert_eq!(rect_field(&[1.0; 16], 4, 4).err(), Some(Verdict::NoEdge));
    assert_eq!(rect_field(&[0.0; 16], 4, 4).err(), Some(Verdict::NoEdge));
}

#[test]
fn a_one_texel_stroke_survives() {
    let (w, h) = (7, 10);
    let a: Vec<f32> = (0..w * h)
        .map(|k| if k % w == 3 { 1.0 } else { 0.0 })
        .collect();
    let f = rect_field(&a, w, h).expect("a stroke gets a field");
    // Two field texels per texel: the middle of a one-texel stroke reads a quarter texel.
    assert!(field_at(&f, w, h, 3.5, 5.0) > 0.2);
    assert!(field_at(&f, w, h, 2.5, 5.0) < -0.3);
    assert!(field_at(&f, w, h, 3.0, 5.0).abs() < 0.1 && field_at(&f, w, h, 4.0, 5.0).abs() < 0.1);
}

/// A needle: a long thin point up to a tip, on a round hub (the dial's pivot).
fn needle(x: f32, y: f32) -> bool {
    let (cx, tip, base) = (6.0, 1.0, 22.0);
    let hub = (x - cx).hypot(y - 24.0) < 3.5;
    let t = (y - tip) / (base - tip);
    let point = (0.0..=1.0).contains(&t) && (x - cx).abs() < 0.6 + 1.0 * t;
    hub || point
}

#[test]
fn a_needle_keeps_its_shape_pivot_and_tip() {
    let (w, h) = (12, 30);
    let a = coverage(w, h, needle);
    let f = rect_field(&a, w, h).expect("the needle gets a field");
    assert!(f.stats.max_area <= MAX_AREA_DIFF, "{:?}", f.stats);
    // Centroid and area of the field's shape (8×8 samples per texel).
    let (mut fx, mut fy, mut fn_) = (0.0f64, 0.0f64, 0.0f64);
    let (mut ax, mut ay, mut an) = (0.0f64, 0.0f64, 0.0f64);
    let (mut bx, mut by, mut bn) = (0.0f64, 0.0f64, 0.0f64);
    for j in 0..h {
        for i in 0..w {
            for sj in 0..8 {
                for si in 0..8 {
                    let x = i as f32 + (si as f32 + 0.5) / 8.0;
                    let y = j as f32 + (sj as f32 + 0.5) / 8.0;
                    if needle(x, y) {
                        ax += f64::from(x);
                        ay += f64::from(y);
                        an += 1.0;
                    }
                    if bilinear(&a, w, h, x, y) > 0.5 {
                        bx += f64::from(x);
                        by += f64::from(y);
                        bn += 1.0;
                    }
                    if field_at(&f, w, h, x, y) > 0.0 {
                        fx += f64::from(x);
                        fy += f64::from(y);
                        fn_ += 1.0;
                    }
                }
            }
        }
    }
    let (fx, fy) = (fx / fn_, fy / fn_);
    let (ax, ay) = (ax / an, ay / an);
    let (bx, by) = (bx / bn, by / bn);
    // As the bitmap's own half-cut (what the GPU draws magnified without a field): the
    // same place to 1/20 texel, the same area to 2 %.
    assert!(
        (fx - bx).abs() < 0.05 && (fy - by).abs() < 0.05,
        "field {fx},{fy} cut {bx},{by}"
    );
    assert!((fn_ - bn).abs() / bn < 0.02, "area {fn_} against {bn}");
    // As the shape the art was drawn from: within a fifth of a texel (a cut of
    // anti-aliased coverage widens strokes thinner than two texels a little).
    assert!(
        (fx - ax).abs() < 0.2 && (fy - ay).abs() < 0.2,
        "field {fx},{fy} art {ax},{ay}"
    );
    // The hub's centre (the pivot) is the deepest point of the field there.
    assert!(field_at(&f, w, h, 6.0, 24.0) > 2.0 * FIELD_RANGE / 2.0 - 0.1);
    // The tip ends where the art's does (within half a texel).
    let top = (0..300)
        .map(|k| k as f32 * 0.1)
        .find(|&y| field_at(&f, w, h, 6.0, y) > 0.0)
        .expect("a tip");
    let art_top = (0..300)
        .map(|k| k as f32 * 0.1)
        .find(|&y| bilinear(&a, w, h, 6.0, y) > 0.5)
        .expect("a tip");
    assert!((top - art_top).abs() <= 0.5, "tip {top} art {art_top}");
}

#[test]
fn a_hair_thin_tip_keeps_its_faint_texels() {
    // A point narrowing to nothing: its last texels are faint, not edges; a field alone
    // would cut them off at half coverage, its outer layer keeps them.
    let (w, h) = (9, 20);
    let a = coverage(w, h, |x, y| {
        let t = (y - 1.0) / 18.0;
        (0.0..=1.0).contains(&t) && (x - 4.5).abs() < 2.0 * t
    });
    let f = rect_field(&a, w, h).expect("layers");
    assert!(
        f.stats.layered && f.stats.max_layer <= MAX_LAYER_DIFF,
        "{:?}",
        f.stats
    );
    // The faint tip (alpha under one half on the axis) is outside the outline and drawn
    // from the outer layer at the art's alpha.
    let tip = (0..h).find(|&j| a[j * w + 4] > 0.05).expect("tip");
    assert!(a[tip * w + 4] < 0.5);
    let (x, y) = (4.5, tip as f32 + 0.5);
    assert!(field_at(&f, w, h, x, y) < 0.0);
    let [_, outer] = layers_at(&f, w, h, x, y);
    assert!(
        (outer - a[tip * w + 4]).abs() < 0.1,
        "{outer} vs {}",
        a[tip * w + 4]
    );
}

#[test]
fn rectangles_from_sources() {
    let r = TexelRect::from_src(480.0, 93.0002, 30.0, 122.0, 512, 512).expect("whole texels");
    assert_eq!(
        r,
        TexelRect {
            x: 480,
            y: 93,
            w: 30,
            h: 122
        }
    );
    // Mirrored.
    let m = TexelRect::from_src(40.0, 0.0, -10.0, 8.0, 64, 64).expect("mirrored");
    assert_eq!(
        m,
        TexelRect {
            x: 30,
            y: 0,
            w: 10,
            h: 8
        }
    );
    assert!(TexelRect::from_src(1.5, 0.0, 4.0, 4.0, 64, 64).is_none());
    assert!(TexelRect::from_src(60.0, 0.0, 8.0, 4.0, 64, 64).is_none());
}

#[test]
fn a_texture_field_packs_its_rectangles_and_fills_empty_colours() {
    // 16×8 texture: a red square at 2..6 (in rect 0..8) and a fade in rect 8..16.
    let (w, h) = (16u32, 8u32);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let k = ((y * w + x) * 4) as usize;
            if x < 8 && (2..6).contains(&x) && (2..6).contains(&y) {
                rgba[k..k + 4].copy_from_slice(&[200, 10, 10, 255]);
            } else if x >= 8 {
                rgba[k..k + 4].copy_from_slice(&[0, 0, 0, ((x - 8) * 32) as u8]);
            }
        }
    }
    let mut field = ShapeField::default();
    let a = TexelRect {
        x: 0,
        y: 0,
        w: 8,
        h: 8,
    };
    let b = TexelRect {
        x: 8,
        y: 0,
        w: 8,
        h: 8,
    };
    field.add(&mut rgba, w, &[a, b]);
    assert!(field.verdict(&a).is_some_and(|v| v.is_field()));
    assert_eq!(field.verdict(&b), Some(Verdict::Soft));
    let atlas = field.atlas().expect("one field");
    assert_eq!(
        (atlas.width, atlas.height),
        (8 * FIELD_SCALE, 8 * FIELD_SCALE)
    );
    assert_eq!(
        atlas.rects,
        vec![AtlasRect {
            rect: a,
            at: [0, 0],
            layers: None
        }]
    );
    // The empty texel in the corner took the square's colour; its alpha stayed 0.
    assert_eq!(&rgba[0..4], &[200, 10, 10, 0]);
    // The fade's texels are untouched.
    assert_eq!(&rgba[(8 * 4)..(8 * 4 + 4)], &[0, 0, 0, 0]);
    // A crop of the same cell one texel narrower has a field of its own beside it.
    let a2 = TexelRect {
        x: 1,
        y: 0,
        w: 7,
        h: 8,
    };
    field.add(&mut rgba, w, &[a2]);
    assert!(field.verdict(&a2).is_some_and(|v| v.is_field()));
    let atlas = field.atlas().expect("two fields");
    assert_eq!(atlas.rects.len(), 2);
    let (r0, p0) = (atlas.rects[0].rect, atlas.rects[0].at);
    let (r1, p1) = (atlas.rects[1].rect, atlas.rects[1].at);
    let s = FIELD_SCALE;
    let apart = p0[0] + r0.w * s <= p1[0]
        || p1[0] + r1.w * s <= p0[0]
        || p0[1] + r0.h * s <= p1[1]
        || p1[1] + r1.h * s <= p0[1];
    assert!(apart, "{:?}", atlas.rects);
    assert!(atlas.width * atlas.height >= 15 * 8 * s * s);
}

fn layers_at(f: &RectField, w: usize, h: usize, x: f32, y: f32) -> [f32; 2] {
    let s = FIELD_SCALE as f32;
    sample_layers(
        &f.layers,
        w * FIELD_SCALE as usize,
        h * FIELD_SCALE as usize,
        x * s,
        y * s,
    )
}

/// A dial needle (the `needle` above) with a drop shadow: the needle's coverage moved by
/// (1.5, 1.5) texels and spread over 3×3 texels at 40 %, under the needle.
fn shadowed_needle(w: usize, h: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let core = coverage(w, h, needle);
    let moved = coverage(w, h, |x, y| needle(x - 1.5, y - 1.5));
    let at = |i: i64, j: i64| {
        if i < 0 || j < 0 || i >= w as i64 || j >= h as i64 {
            0.0
        } else {
            moved[j as usize * w + i as usize]
        }
    };
    let shadow: Vec<f32> = (0..w * h)
        .map(|k| {
            let (i, j) = ((k % w) as i64, (k / w) as i64);
            let sum: f32 = (-1..=1)
                .flat_map(|dj| (-1..=1).map(move |di| (di, dj)))
                .map(|(di, dj)| at(i + di, j + dj))
                .sum();
            0.4 * sum / 9.0
        })
        .collect();
    let alpha = core
        .iter()
        .zip(&shadow)
        .map(|(c, s)| ((c + (1.0 - c) * s) * 255.0).round() / 255.0)
        .collect();
    (alpha, core, shadow)
}

#[test]
fn a_shadowed_needle_gets_a_sharp_outline_and_keeps_its_shadow() {
    let (w, h) = (14, 32);
    let (a, core, shadow) = shadowed_needle(w, h);
    let f = rect_field(&a, w, h).expect("the shadowed needle gets a field");
    assert!(f.stats.layered, "{:?}", f.stats);
    assert!(f.stats.max_layer <= MAX_LAYER_DIFF, "{:?}", f.stats);
    // The outline is the needle's, not the shadow's: on the needle's sides at its middle
    // (half width 0.6 + t at row y, t = (y - 1) / 21).
    let y = 12.0;
    let half = 0.6 + (y - 1.0) / 21.0;
    for x in [6.0 - half, 6.0 + half] {
        assert!(
            field_at(&f, w, h, x, y).abs() < 0.2,
            "edge at {x}: {}",
            field_at(&f, w, h, x, y)
        );
    }
    // Inside the needle the inner layer is opaque; in the shadow beside it (right and
    // below, a texel or more from the needle) the outer layer is the shadow's alpha.
    let [inner, _] = layers_at(&f, w, h, 6.0, 24.0);
    assert!(inner > 0.95, "{inner}");
    let clear = |i: usize, j: usize| {
        (j.saturating_sub(1)..(j + 2).min(h))
            .all(|jj| (i.saturating_sub(1)..(i + 2).min(w)).all(|ii| core[jj * w + ii] == 0.0))
    };
    let mut checked = 0;
    for j in 0..h {
        for i in 0..w {
            let k = j * w + i;
            if clear(i, j) && shadow[k] > 0.15 {
                let [_, outer] = layers_at(&f, w, h, i as f32 + 0.5, j as f32 + 0.5);
                assert!(
                    (outer - shadow[k]).abs() < 0.08,
                    "{i},{j}: {outer} vs {}",
                    shadow[k]
                );
                checked += 1;
            }
        }
    }
    assert!(checked >= 5, "{checked}");
}

#[test]
fn a_fading_tail_stays_faded_and_sharp_along_its_sides() {
    // A bar 4 texels wide whose top 12 texels fade from opaque to nothing (a hand's tail).
    let (w, h) = (10, 30);
    let bar = coverage(w, h, |x, y| {
        (3.2..6.8).contains(&x) && (1.0..29.0).contains(&y)
    });
    let fade = |j: usize| ((j as f32 + 0.5 - 1.0) / 12.0).clamp(0.0, 1.0);
    let a: Vec<f32> = (0..w * h)
        .map(|k| (bar[k] * fade(k / w) * 255.0).round() / 255.0)
        .collect();
    let f = rect_field(&a, w, h).expect("the faded bar gets a field");
    assert!(
        f.stats.layered && f.stats.max_layer <= MAX_LAYER_DIFF,
        "{:?}",
        f.stats
    );
    // Along the tail the drawn alpha (inner inside the outline, outer outside) follows the
    // fade on the axis: no step where it crosses one half.
    let mut last = 0.0;
    for k in 0..60 {
        let y = 1.0 + k as f32 * 0.25;
        let [inner, outer] = layers_at(&f, w, h, 5.0, y);
        let drawn = if field_at(&f, w, h, 5.0, y) > 0.0 {
            inner
        } else {
            outer
        };
        assert!(drawn + 0.1 >= last, "at {y}: {drawn} after {last}");
        assert!(drawn - last < 0.15, "a step at {y}: {drawn} after {last}");
        last = drawn;
    }
    // Where the bar is opaque its sides are a sharp outline of it.
    for x in [3.2, 6.8] {
        assert!(field_at(&f, w, h, x, 20.0).abs() < 0.2, "side at {x}");
    }
}

#[test]
fn a_soft_texture_packs_its_layers_beside_its_field() {
    let (w, h) = (14u32, 32u32);
    let (a, _, _) = shadowed_needle(w as usize, h as usize);
    let mut rgba: Vec<u8> = a
        .iter()
        .flat_map(|&v| [30, 30, 30, (v * 255.0).round() as u8])
        .collect();
    let r = TexelRect { x: 0, y: 0, w, h };
    let mut field = ShapeField::default();
    field.add(&mut rgba, w, &[r]);
    let atlas = field.atlas().expect("a field");
    assert_eq!(atlas.rects.len(), 1);
    let ar = atlas.rects[0];
    let lat = ar.layers.expect("a layers block");
    let s = FIELD_SCALE;
    let apart = ar.at[0] + w * s <= lat[0]
        || lat[0] + w * s <= ar.at[0]
        || ar.at[1] + h * s <= lat[1]
        || lat[1] + h * s <= ar.at[1];
    assert!(apart, "{ar:?}");
    // The block's red is the inner layer at the hub (opaque).
    let (hx, hy) = (6 * s + 1, 24 * s + 1);
    let k = (((lat[1] + hy) * atlas.width + lat[0] + hx) * 4) as usize;
    assert!(atlas.pixels[k] > 240, "{}", atlas.pixels[k]);
    assert_eq!(field.bytes(), (w * h * s * s * 5) as usize);
    // Found by its source window as the GPU finds it.
    let view = field.find([0.0, 0.0, w as f32, h as f32]).expect("found");
    assert!(view.layers(6.0, 24.0).is_some());
    assert!(field.find([0.0, 0.0, w as f32 - 1.0, h as f32]).is_none());
}

/// The shadowed needle as a texture (`shadowed_needle`: light needle, black shadow) with
/// its field, drawn by the CPU raster.
fn shadowed_store() -> (crate::assets::TextureStore, crate::assets::TextureId) {
    let (w, h) = (14u32, 32u32);
    let (a, core, _) = shadowed_needle(w as usize, h as usize);
    let px: Vec<u8> = a
        .iter()
        .zip(&core)
        .flat_map(|(&v, &c)| {
            // The needle's colour where it covers, the shadow's black elsewhere (straight).
            let l = if c > 0.0 {
                (230.0 * c / v.max(1e-3)).min(230.0) as u8
            } else {
                0
            };
            [l, l, l, (v * 255.0).round() as u8]
        })
        .collect();
    let mut store = crate::assets::TextureStore::default();
    let id = store.insert(crate::assets::Texture::from_rgba("needle", w, h, px));
    store.add_fields(id, &[TexelRect { x: 0, y: 0, w, h }]);
    let r = TexelRect { x: 0, y: 0, w, h };
    assert!(
        store
            .field(id)
            .and_then(|f| f.verdict(&r))
            .is_some_and(|v| v.is_field())
    );
    (store, id)
}

fn raster(
    store: &crate::assets::TextureStore,
    id: crate::assets::TextureId,
    k: f32,
    crisp: bool,
) -> opensh_gfx::RgbaImage {
    use crate::draw::{DrawCmd, DrawList};
    use crate::tree::Rect;
    let list = DrawList {
        cmds: vec![DrawCmd::Image {
            texture: id,
            src: Rect::new(0.0, 0.0, 14.0, 32.0),
            dst: Rect::new(0.0, 0.0, 14.0 * k, 32.0 * k),
            tint: [255; 4],
            clip: None,
        }],
        ..DrawList::default()
    };
    let (w, h) = ((14.0 * k) as u32, (32.0 * k) as u32);
    crate::raster::rasterize_with(
        &list,
        store,
        w,
        h,
        [255, 255, 255, 255],
        crate::raster::RasterOptions { crisp },
    )
}

#[test]
fn the_cpu_raster_draws_soft_art_sharp_and_keeps_its_shadow() {
    let (store, id) = shadowed_store();
    // 1:1 the bitmap.
    assert_eq!(
        raster(&store, id, 1.0, true).pixels,
        raster(&store, id, 1.0, false).pixels
    );
    let k = 6.0;
    let with = raster(&store, id, k, true);
    let without = raster(&store, id, k, false);
    let luma = |img: &opensh_gfx::RgbaImage, x: u32, y: u32| img.pixel(x, y)[0];
    // Across the needle's left side at row 12 (no shadow there; the side at x = 6 - 0.6
    // - 11/21): the field's edge rises within two pixels, the bitmap's over several.
    let y = (12.5 * k) as u32;
    let ramp = |img: &opensh_gfx::RgbaImage| {
        (0..(14.0 * k) as u32)
            .filter(|&x| {
                let l = luma(img, x, y);
                (40..215).contains(&l)
            })
            .count()
    };
    // Over white, the needle (230) on its black shadow: the left side runs white to
    // needle with no shadow between, so partial pixels are the edge's ramp.
    let (rw, rb) = (ramp(&with), ramp(&without));
    assert!(rw < rb, "ramp {rw} vs {rb}");
    // Deep in the shadow (right of the hub, below the needle's point) both draw the same
    // grey: the shadow keeps the data's softness and darkness.
    let (sx, sy) = ((10.5 * k) as u32, (27.5 * k) as u32);
    let (gw, gb) = (luma(&with, sx, sy), luma(&without, sx, sy));
    assert!(
        gw < 250 && (i32::from(gw) - i32::from(gb)).abs() <= 12,
        "shadow {gw} vs {gb}"
    );
}
