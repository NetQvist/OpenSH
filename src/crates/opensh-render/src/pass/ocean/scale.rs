use super::*;

/// The shader's scale parameters: the camera's position in the lattice (cells from the
/// block's first corner, worked out in `f64`), 1 / cell size, corners per side.
pub(super) fn sea_scale_params(
    scale: &opensh_core::sea_scale::SeaScale,
    camera_world: DVec2,
) -> [f32; 4] {
    let q = scale.lattice_position(camera_world);
    [
        q.x as f32,
        q.y as f32,
        (1.0 / opensh_core::sea_scale::SPACING_M) as f32,
        opensh_core::sea_scale::SIDE as f32,
    ]
}

/// The scale block's values packed four to a `vec4`.
pub(super) fn sea_scale_grid(scale: &opensh_core::sea_scale::SeaScale) -> [[f32; 4]; SCALE_VEC4S] {
    let mut out = [[1.0; 4]; SCALE_VEC4S];
    for (k, v) in scale.values().iter().enumerate() {
        out[k / 4][k % 4] = *v;
    }
    out
}

/// `vec4`s holding the scale block (`opensh_core::sea_scale::SIDE`² values).
pub(crate) const SCALE_VEC4S: usize =
    opensh_core::sea_scale::SIDE * opensh_core::sea_scale::SIDE / 4;

/// Wave-length levels in the uniform (`opensh_core::sea_scale::LEVEL_RANGE`, both ends).
const LEVEL_COUNT: usize =
    (opensh_core::sea_scale::LEVEL_RANGE.1 - opensh_core::sea_scale::LEVEL_RANGE.0 + 1) as usize;

/// `vec4`s holding the levels' offsets (three per level).
pub(crate) const LEVEL_VEC4S: usize = 3 * LEVEL_COUNT;

/// The shader's rows for level `k` (`OceanUniforms::levels`): the camera's texture offset
/// in each cascade sampled at `p / length` and in the turned copy, worked out in `f64`
/// from the camera's world position divided by the length (so each level is anchored to
/// the world as the field is), and 1 / length.
pub(super) fn level_offsets_at(
    patches: &[f64],
    camera_world: DVec2,
    n: u32,
    k: i32,
) -> [[f32; 4]; 3] {
    let l = opensh_core::sea_scale::level_length(k);
    let at = camera_world / l;
    let mut rows = [[0.0f32; 4]; 3];
    for (c, &patch) in patches.iter().enumerate().take(MAX_OCEAN_CASCADES) {
        let [ox, oz] = cascade_offset(at, patch, n);
        rows[c / 2][2 * (c % 2)] = ox;
        rows[c / 2][2 * (c % 2) + 1] = oz;
    }
    if let Some(&smallest) = patches.last() {
        let [dx, dz] = detail_offset(at, smallest, n);
        rows[2] = [dx, dz, (1.0 / l) as f32, 0.0];
    }
    rows
}

/// [`level_offsets_at`] for every level, lowest first.
pub(super) fn level_offsets(
    patches: &[f64],
    camera_world: DVec2,
    n: u32,
) -> [[f32; 4]; LEVEL_VEC4S] {
    let mut out = [[0.0f32; 4]; LEVEL_VEC4S];
    let (lo, hi) = opensh_core::sea_scale::LEVEL_RANGE;
    for (i, k) in (lo..=hi).enumerate() {
        out[3 * i..3 * i + 3].copy_from_slice(&level_offsets_at(patches, camera_world, n, k));
    }
    out
}
