use super::*;

#[test]
fn level_zero_is_the_field_and_levels_are_anchored_to_the_world() {
    let patches = [500.0, 120.0, 37.5];
    let camera = DVec2::new(2_512_345.25, -701_234.5);
    // Level 0: the cascades' own offsets and the turned copy's, to the bit.
    let rows = level_offsets_at(&patches, camera, 256, 0);
    for (c, &patch) in patches.iter().enumerate() {
        let o = cascade_offset(camera, patch, 256);
        assert_eq!(&rows[c / 2][2 * (c % 2)..2 * (c % 2) + 2], &o[..]);
    }
    let d = detail_offset(camera, 37.5, 256);
    assert_eq!(rows[2], [d[0], d[1], 1.0, 0.0]);
    // A level samples the field at world p / length: moving the camera by a whole
    // patch times the length leaves its offset unchanged.
    let k = 3;
    let l = opensh_core::sea_scale::level_length(k);
    let a = level_offsets_at(&patches, camera, 256, k);
    let b = level_offsets_at(&patches, camera + DVec2::new(500.0 * l, 0.0), 256, k);
    assert!((a[0][0] - b[0][0]).abs() < 1e-5, "{a:?} {b:?}");
    assert!((a[2][2] - (1.0 / l) as f32).abs() < 1e-7);
    // Every level is in the table, lowest first.
    let all = level_offsets(&patches, camera, 256);
    let i = 3 * (k - opensh_core::sea_scale::LEVEL_RANGE.0) as usize;
    assert_eq!(&all[i..i + 3], &a[..]);
}
