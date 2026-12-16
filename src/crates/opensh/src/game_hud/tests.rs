use super::*;

#[test]
fn changed_rows_finds_and_merges_the_bands_that_differ() {
    let (w, h) = (3usize, 40usize);
    let old = vec![0u8; w * 4 * h];
    let mut new = old.clone();
    assert!(changed_rows(&old, &new, w * 4, 16).is_empty());
    // A pixel in row 2 and one in row 17: the first two bands, merged.
    new[2 * w * 4 + 1] = 9;
    new[17 * w * 4] = 9;
    assert_eq!(changed_rows(&old, &new, w * 4, 16), vec![0..32]);
    // Only the last, short band (rows 32..40).
    let mut last = old.clone();
    last[39 * w * 4 + 5] = 1;
    assert_eq!(changed_rows(&old, &last, w * 4, 16), vec![32..40]);
    // Two bands apart stay apart.
    let mut apart = old.clone();
    apart[0] = 1;
    apart[33 * w * 4] = 1;
    assert_eq!(changed_rows(&old, &apart, w * 4, 16), vec![0..16, 32..40]);
}
#[test]
fn mask_is_open_inside() {
    let m = circle_mask(64);
    let at = |x: u32, y: u32| m.pixels[((y * 64 + x) * 4 + 3) as usize];
    assert_eq!(at(32, 32), 0);
    assert_eq!(at(0, 0), 255);
}
