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
fn a_hair_thin_tip_keeps_its_bitmap() {
    // A point narrowing to nothing: its last texels are faint, not edges; a field would cut
    // them off at half coverage.
    let (w, h) = (9, 20);
    let a = coverage(w, h, |x, y| {
        let t = (y - 1.0) / 18.0;
        (0.0..=1.0).contains(&t) && (x - 4.5).abs() < 2.0 * t
    });
    assert_eq!(rect_field(&a, w, h).err(), Some(Verdict::Soft));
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
    assert_eq!(atlas.rects, vec![(a, [0, 0])]);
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
    let (r0, p0) = atlas.rects[0];
    let (r1, p1) = atlas.rects[1];
    let s = FIELD_SCALE;
    let apart = p0[0] + r0.w * s <= p1[0]
        || p1[0] + r1.w * s <= p0[0]
        || p0[1] + r0.h * s <= p1[1]
        || p1[1] + r1.h * s <= p0[1];
    assert!(apart, "{:?}", atlas.rects);
    assert!(atlas.width * atlas.height >= 15 * 8 * s * s);
}
