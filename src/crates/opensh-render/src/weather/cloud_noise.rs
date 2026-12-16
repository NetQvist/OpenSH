/// Replaces values by their rank (0 … 1): a uniform distribution, so a threshold at `1 − c`
/// keeps the share `c`.
#[expect(clippy::float_cmp, reason = "ties are exactly equal values")]
pub(super) fn equalize(v: &mut [f32]) {
    // Sorted by value (total order), ties by index: the order a stable sort by value
    // gives, as plain integers (much faster than comparing through the indices).
    let key = |x: f32| {
        let b = x.to_bits();
        if b >> 31 == 1 { !b } else { b | 0x8000_0000 }
    };
    let mut keyed: Vec<u64> = v
        .iter()
        .enumerate()
        .map(|(i, &x)| (u64::from(key(x)) << 32) | i as u64)
        .collect();
    keyed.sort_unstable();
    let order: Vec<u32> = keyed.into_iter().map(|k| k as u32).collect();
    let n = (v.len().max(2) - 1) as f32;
    let mut ranked = vec![0.0; v.len()];
    let mut i = 0;
    while i < order.len() {
        // Ties share their mean rank.
        let mut j = i;
        while j + 1 < order.len() && v[order[j + 1] as usize] == v[order[i] as usize] {
            j += 1;
        }
        let rank = (i + j) as f32 * 0.5 / n;
        for &k in &order[i..=j] {
            ranked[k as usize] = rank;
        }
        i = j + 1;
    }
    v.copy_from_slice(&ranked);
}

/// Stretches the 2nd … 98th percentile range to 0 … 1.
pub(super) fn normalize_percentiles(v: &mut [f32]) {
    let mut sorted = v.to_vec();
    sorted.sort_by(f32::total_cmp);
    let at = |p: f32| sorted[((sorted.len() - 1) as f32 * p) as usize];
    let (lo, hi) = (at(0.02), at(0.98));
    let span = (hi - lo).max(1e-6);
    for x in v.iter_mut() {
        *x = ((*x - lo) / span).clamp(0.0, 1.0);
    }
}

/// Integer hash (PCG-style) to 0 … 1.
pub(super) fn hash_pair(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x
        .wrapping_mul(0x8da6_b343)
        .wrapping_add(y.wrapping_mul(0xd816_3841))
        .wrapping_add(seed.wrapping_mul(0xcb1a_b31f));
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    opensh_core::rng::unit_f32_of_u32(h)
}

/// Tiling fractal value noise on a `size`² grid: octaves from `base` cells per edge up,
/// each with `gain` of the previous amplitude.
pub(super) fn fbm(size: u32, seed: u32, base: u32, gain: f32) -> Vec<f32> {
    let mut out = vec![0.0f32; (size * size) as usize];
    let mut cells = base.max(1);
    let mut amp = 1.0;
    while cells <= size / 2 {
        for y in 0..size {
            let fy = y as f32 * cells as f32 / size as f32;
            let (y0, ty) = (fy.floor() as u32, fy.fract());
            for x in 0..size {
                let fx = x as f32 * cells as f32 / size as f32;
                let (x0, tx) = (fx.floor() as u32, fx.fract());
                let h = |i: u32, j: u32| hash_pair(i % cells, j % cells, seed ^ cells);
                let s = |t: f32| t * t * (3.0 - 2.0 * t);
                let (sx, sy) = (s(tx), s(ty));
                let top = h(x0, y0) + (h(x0 + 1, y0) - h(x0, y0)) * sx;
                let bottom = h(x0, y0 + 1) + (h(x0 + 1, y0 + 1) - h(x0, y0 + 1)) * sx;
                out[(y * size + x) as usize] += amp * (top + (bottom - top) * sy);
            }
        }
        cells *= 2;
        amp *= gain;
    }
    out
}
