use super::*;

/// Cascades whose Jacobian makes foam: all but the smallest, when there are several.
pub(crate) fn foam_cascades(count: usize) -> usize {
    if count > 1 { count - 1 } else { count }
}

/// Texture-coordinate offset of a cascade for a camera at world `(x, z)` = `camera`: the
/// shader samples at `(p − camera) / patch + offset` for a camera-relative reference point
/// `p − camera`. Reduced in `f64`, so it is exact anywhere in the world; includes the
/// half-texel shift between cell corners (the grid's reference points) and texel centres.
pub(crate) fn cascade_offset(camera: DVec2, patch_size: f64, resolution: u32) -> [f32; 2] {
    let p = camera.rem_euclid(DVec2::splat(patch_size)) / patch_size;
    let half = 0.5 / f64::from(resolution);
    [(p.x + half) as f32, (p.y + half) as f32]
}

/// Grid ring spacing: radial step over angular step at the same radius. Radial steps are
/// foreshortened by the grazing view, so they can be longer than the angular ones.
const RADIAL_ASPECT: f32 = 3.0;
/// Radius of the first ring around the centre vertex (metres).
pub(crate) const FIRST_RING: f32 = 0.25;

/// The camera-centred polar grid in the `(x, z)` plane, relative to the camera: a centre
/// vertex and rings of `segments` vertices whose radius grows geometrically from
/// [`FIRST_RING`] to at least `max_distance`, so cells keep a roughly constant size on
/// screen. Triangles wind counter-clockwise seen from above (+Y normal).
pub(crate) fn polar_grid(segments: u32, max_distance: f32) -> (Vec<[f32; 2]>, Vec<u32>) {
    let a = segments.max(3) as usize;
    let step = std::f32::consts::TAU / a as f32;
    let growth = 1.0 + RADIAL_ASPECT * step;
    let mut radii = vec![FIRST_RING];
    while *radii.last().expect("non-empty") < max_distance {
        let r = radii.last().expect("non-empty") * growth;
        radii.push(r.min(max_distance.max(FIRST_RING)));
        if r >= max_distance {
            break;
        }
    }
    let mut vertices = Vec::with_capacity(1 + radii.len() * a);
    vertices.push([0.0, 0.0]);
    for r in &radii {
        for j in 0..a {
            let (s, c) = (j as f32 * step).sin_cos();
            vertices.push([r * c, r * s]);
        }
    }
    let ring = |i: usize, j: usize| (1 + i * a + j % a) as u32;
    let mut indices = Vec::with_capacity(a * 3 * (1 + 2 * (radii.len() - 1)));
    for j in 0..a {
        indices.extend_from_slice(&[0, ring(0, j + 1), ring(0, j)]);
    }
    for i in 0..radii.len() - 1 {
        for j in 0..a {
            let (p, q) = (ring(i, j), ring(i, j + 1));
            let (r, s) = (ring(i + 1, j), ring(i + 1, j + 1));
            indices.extend_from_slice(&[p, q, r, q, s, r]);
        }
    }
    (vertices, indices)
}
