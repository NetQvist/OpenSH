//! Fog patches drawn (`documentation/rendering/weather.md`, "Fog patches"): the fog layer
//! thickens and thins by position with exactly `opensh_core::fog_patches` (the field the
//! simulation's sighting ranges read), anchored to the world.
//!
//! The CPU fills a grid of the patch value (−1 thin .. 1 thick, before the patchiness) on
//! a square lattice of [`SPACING_M`] in the pattern's own coordinates (world less the
//! pattern's drift), so a drifting pattern needs no refill and a refill never changes a
//! value: the grid is refilled only when the camera has moved [`RECENTRE_TEXELS`] from its
//! middle or the scenario's pattern (seed, anchor) changed. The shader reads the grid
//! bilinearly (`weather.wgsl`, `wx_patch_value`) and multiplies the fog layer's extinction
//! by `factor(reference) / factor(p)`: the fog drawn at the reference point (the player's
//! boat, where `Weather::visibility_m` holds) is the weather's visibility; elsewhere it is
//! that visibility times the patches' ratio. The patchiness and the reference factor are
//! two scalars of the uniform, so they follow every frame without a refill.

use bytemuck::{Pod, Zeroable};
use glam::DVec2;
use opensh_core::fog_patches::{FogPatches, SPREAD, raw};

/// Lattice points per side of the grid.
pub(crate) const SIDE: usize = 48;
/// Spacing of the grid's lattice (m): 48 points span ±29 km round the camera, past the
/// distance any patchy fog lets one see. *Our choice*: half the finer octave's cell
/// (`opensh_core::fog_patches::FINE_CELL_M`), so the bilinear grid follows the smooth
/// noise within a few per cent.
pub(crate) const SPACING_M: f64 = 1_250.0;
/// The grid is re-centred on the camera once it is this many lattice cells from the
/// middle. *Our choice*.
pub(crate) const RECENTRE_TEXELS: f64 = 6.0;
/// `vec4`s holding the grid's values.
pub(crate) const GRID_VEC4S: usize = SIDE * SIDE / 4;

/// `FogPatches` block of the frame uniform (`frame.wgsl`, `FogPatchGrid`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct FogPatchUniforms {
    /// xy: the render origin's position in the grid (lattice cells from its first point,
    /// worked out in `f64`), z: 1 / spacing (1/m), w: 1 = patches drawn.
    pub params: [f32; 4],
    /// x: patchiness × ln [`SPREAD`] (the exponent per unit patch value), y: ln of the
    /// factor at the reference point; zw unused.
    pub scale: [f32; 4],
    /// The patch values, row-major (rows along z of [`SIDE`] values along x).
    pub grid: [[f32; 4]; GRID_VEC4S],
}

/// The grid and what it was filled for.
#[derive(Debug, Clone, Default)]
pub(crate) struct FogPatchGrid {
    /// Seed, anchor bits and the first lattice point (pattern lattice indices).
    key: Option<(u64, u64, [i64; 2])>,
    values: Vec<[f32; 4]>,
}

impl FogPatchGrid {
    /// The uniform for `patches` drawn relative to world `reference` (x/z, where the
    /// weather's visibility holds), seen from world `camera` (x/z) through a render frame
    /// whose origin is world `origin`. Off (`params.w` 0) when `on` is false or the
    /// patches are flat.
    pub fn uniforms(
        &mut self,
        patches: &FogPatches,
        reference: DVec2,
        origin: DVec2,
        camera: DVec2,
        on: bool,
    ) -> FogPatchUniforms {
        let mut u = FogPatchUniforms::zeroed();
        if !on || patches.is_flat() {
            return u;
        }
        // Pattern coordinates: the world less the drift.
        let at = camera - patches.offset;
        let middle = (SIDE / 2) as i64;
        let corner = match self.key {
            Some((seed, anchor, c))
                if seed == patches.seed
                    && anchor == patches.anchor.to_bits()
                    && (at / SPACING_M - lattice(c) - DVec2::splat(middle as f64 - 0.5))
                        .abs()
                        .max_element()
                        <= RECENTRE_TEXELS =>
            {
                c
            }
            _ => {
                let q = (at / SPACING_M).floor();
                let c = [q.x as i64 - middle + 1, q.y as i64 - middle + 1];
                self.fill(patches, c);
                c
            }
        };
        let q = (origin - patches.offset) / SPACING_M - lattice(corner);
        let k = patches.strength.min(1.0) * SPREAD.ln();
        u.params = [q.x as f32, q.y as f32, (1.0 / SPACING_M) as f32, 1.0];
        u.scale = [k as f32, patches.factor(reference).ln() as f32, 0.0, 0.0];
        u.grid.copy_from_slice(&self.values);
        u
    }

    /// Fills the values for the grid whose first lattice point is `corner`.
    fn fill(&mut self, patches: &FogPatches, corner: [i64; 2]) {
        self.values = vec![[0.0; 4]; GRID_VEC4S];
        for k in 0..SIDE * SIDE {
            let (i, j) = ((k % SIDE) as i64, (k / SIDE) as i64);
            let u = lattice([corner[0] + i, corner[1] + j]) * SPACING_M;
            let v = (raw(patches.seed, u) - patches.anchor).clamp(-1.0, 1.0);
            self.values[k / 4][k % 4] = v as f32;
        }
        self.key = Some((patches.seed, patches.anchor.to_bits(), corner));
    }
}

/// The lattice point (`i`, `j`) in cells.
fn lattice(c: [i64; 2]) -> DVec2 {
    DVec2::new(c[0] as f64, c[1] as f64)
}

/// The fog's extinction multiplier the shader draws at render-frame position `xz` from
/// uniform `u` (the shader's `wx_patch_value` and its use, for tests).
#[cfg(test)]
fn drawn_multiplier(u: &FogPatchUniforms, xz: DVec2) -> f64 {
    let top = (SIDE - 1) as f64;
    let q = (DVec2::new(f64::from(u.params[0]), f64::from(u.params[1]))
        + xz * f64::from(u.params[2]))
    .clamp(DVec2::ZERO, DVec2::splat(top));
    let (i, j) = (
        (q.x.floor() as usize).min(SIDE - 2),
        (q.y.floor() as usize).min(SIDE - 2),
    );
    let t = q - DVec2::new(i as f64, j as f64);
    let v = |di: usize, dj: usize| {
        let k = (j + dj) * SIDE + i + di;
        f64::from(u.grid[k / 4][k % 4])
    };
    let a = v(0, 0) + (v(1, 0) - v(0, 0)) * t.x;
    let b = v(0, 1) + (v(1, 1) - v(0, 1)) * t.x;
    (f64::from(u.scale[1]) + f64::from(u.scale[0]) * (a + (b - a) * t.y)).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patches() -> FogPatches {
        let start = DVec2::new(2_500_000.0, -700_000.0);
        let offset = DVec2::new(1_234.0, -567.0);
        FogPatches {
            seed: 77,
            offset,
            anchor: raw(77, start - offset),
            strength: 1.0,
        }
    }

    #[test]
    fn the_grid_draws_the_patches_relative_to_the_reference() {
        let p = patches();
        let reference = DVec2::new(2_503_000.0, -701_500.0);
        let origin = DVec2::new(2_502_000.0, -700_000.0);
        let mut g = FogPatchGrid::default();
        let u = g.uniforms(&p, reference, origin, origin, true);
        assert_eq!(u.params[3], 1.0);
        // At the reference the drawn fog is the weather's (multiplier 1); elsewhere the
        // multiplier is factor(reference) / factor(p), within the bilinear grid's error.
        let at_ref = drawn_multiplier(&u, reference - origin);
        assert!((at_ref - 1.0).abs() < 0.06, "{at_ref}");
        let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
        for k in 0..60 {
            let w = origin
                + DVec2::new(
                    k as f64 * 613.0 - 18_000.0,
                    (k % 7) as f64 * 3_100.0 - 9_000.0,
                );
            let exact = p.factor(reference) / p.factor(w);
            let drawn = drawn_multiplier(&u, w - origin);
            assert!((drawn / exact - 1.0).abs() < 0.08, "{w}: {drawn} {exact}");
            lo = lo.min(exact);
            hi = hi.max(exact);
        }
        assert!(hi / lo > 1.5, "the test field should vary: {lo} {hi}");
        // Flat patches or off: nothing drawn.
        assert_eq!(
            g.uniforms(&FogPatches::NONE, reference, origin, origin, true)
                .params[3],
            0.0
        );
        assert_eq!(
            g.uniforms(&p, reference, origin, origin, false).params[3],
            0.0
        );
    }

    #[test]
    fn the_drawn_fog_does_not_move_with_the_render_origin_or_the_drift() {
        let p = patches();
        let reference = DVec2::new(2_500_500.0, -700_200.0);
        let world = DVec2::new(2_507_321.0, -703_456.0);
        let mut g = FogPatchGrid::default();
        let a = {
            let o = DVec2::new(2_500_000.0, -700_000.0);
            drawn_multiplier(&g.uniforms(&p, reference, o, o, true), world - o)
        };
        // Another render origin (and a camera far enough to re-centre the grid).
        let o = DVec2::new(2_509_876.5, -695_432.25);
        let b = drawn_multiplier(&g.uniforms(&p, reference, o, o, true), world - o);
        assert!((a - b).abs() < 1e-4, "{a} {b}");
        // The pattern drifts: the drawn fog moves with it, not with the origin.
        let drift = DVec2::new(800.0, 300.0);
        let moved = FogPatches {
            offset: p.offset + drift,
            ..p
        };
        let c = drawn_multiplier(
            &g.uniforms(&moved, reference + drift, o, o, true),
            world + drift - o,
        );
        assert!((a - c).abs() < 1e-4, "{a} {c}");
    }
}
