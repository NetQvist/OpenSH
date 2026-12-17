//! The night sky's stars for the sky pass (`shaders/sky_stars.wgsl`): the stars of
//! `opensh_core::stars::night_sky_stars` as unit directions in the celestial frame, sorted
//! into cells of a cube around the sky so a pixel tests only the stars of its own cell
//! (`documentation/rendering/sky.md`, "Stars"). A star goes into every cell that comes
//! within its reach ([`STAR_REACH_DEG`], wider for the few with a glow), so a pixel near a
//! cell's edge still sees the stars just across it.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

/// Cells along a cube face's edge (`sky_stars.wgsl` `SKY_STAR_CELLS`): 6 × 32² cells of
/// about 2.8°.
pub(crate) const STAR_CELLS_PER_EDGE: u32 = 32;
/// How far from a star (degrees) a pixel may still take its light: a faint star's, and a
/// star with a glow's (brighter than `sky_stars.wgsl` `SKY_STAR_GLOW_MAG`). The shader's
/// reach in pixels stays inside it down to a pixel of about 0.1° (a 1280 px wide view of
/// 120°).
pub(crate) const STAR_REACH_DEG: (f32, f32) = (0.5, 2.5);
/// Magnitude below which a star has a glow (`sky_stars.wgsl` `SKY_STAR_GLOW_MAG`).
const GLOW_MAG: f32 = 1.5;

/// One star as the shader reads it (`sky_stars.wgsl` `SkyStar`): unit direction in the
/// celestial frame (x: RA 0 h, y: RA 6 h, z: north pole) and [`pack_star`]'s word.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct GpuStar {
    pub dir: [f32; 3],
    pub packed: u32,
}

/// The stars sorted by cell (a star near a cell's edge is in each cell it reaches) and
/// each cell's first entry, with one more entry for the end.
#[derive(Debug, Clone)]
pub(crate) struct StarGrid {
    pub stars: Vec<GpuStar>,
    pub cell_starts: Vec<u32>,
}

/// The star's catalogue index (bits 0-15, the shimmer's seed), its magnitude ((m + 2) ×
/// 25, bits 16-23: -2 to 8.2 in 0.04 steps) and B-V ((B-V + 0.5) × 100, bits 24-31).
pub(crate) fn pack_star(index: usize, mag: f32, bv: f32) -> u32 {
    let m = ((mag + 2.0) * 25.0).round().clamp(0.0, 255.0) as u32;
    let c = ((bv + 0.5) * 100.0).round().clamp(0.0, 255.0) as u32;
    (index as u32 & 0xffff) | (m << 16) | (c << 24)
}

/// The cell of unit direction `d` (`sky_stars.wgsl` `sky_star_cell`, the same arithmetic):
/// the cube face of its largest component, the face's two other components over it
/// mapped by the arc tangent so the cells are of nearly equal angle.
pub(crate) fn star_cell(d: Vec3) -> u32 {
    let a = d.abs();
    let (face, uv) = if a.x >= a.y && a.x >= a.z {
        (
            if d.x > 0.0 { 0 } else { 1 },
            glam::Vec2::new(d.y, d.z) / a.x,
        )
    } else if a.y >= a.z {
        (
            if d.y > 0.0 { 2 } else { 3 },
            glam::Vec2::new(d.x, d.z) / a.y,
        )
    } else {
        (
            if d.z > 0.0 { 4 } else { 5 },
            glam::Vec2::new(d.x, d.y) / a.z,
        )
    };
    let n = STAR_CELLS_PER_EDGE as f32;
    let t = glam::Vec2::new(uv.x.atan(), uv.y.atan()) * (4.0 / std::f32::consts::PI);
    let ij = ((t * 0.5 + 0.5) * n)
        .floor()
        .clamp(glam::Vec2::ZERO, glam::Vec2::splat(n - 1.0));
    face * STAR_CELLS_PER_EDGE * STAR_CELLS_PER_EDGE
        + ij.y as u32 * STAR_CELLS_PER_EDGE
        + ij.x as u32
}

/// The cells within `reach` (radians) of unit direction `d`: its own and those met by two
/// rings of points around it (cells are about 2.8° across, so no cell slips between them).
fn cells_near(d: Vec3, reach: f32, out: &mut Vec<u32>) {
    out.clear();
    out.push(star_cell(d));
    let (e1, e2) = d.any_orthonormal_pair();
    for ring in [0.5, 1.0] {
        let (s, c) = (reach * ring).sin_cos();
        for k in 0..24 {
            let (sa, ca) = (k as f32 * std::f32::consts::TAU / 24.0).sin_cos();
            out.push(star_cell(d * c + (e1 * ca + e2 * sa) * s));
        }
    }
    out.sort_unstable();
    out.dedup();
}

/// The grid of the night sky's stars.
pub(crate) fn star_grid() -> StarGrid {
    let cells = (6 * STAR_CELLS_PER_EDGE * STAR_CELLS_PER_EDGE) as usize;
    let mut entries: Vec<(u32, GpuStar)> = Vec::new();
    let mut near = Vec::new();
    for (i, s) in opensh_core::stars::night_sky_stars().iter().enumerate() {
        let (a, d) = (s.0.to_radians(), s.1.to_radians());
        let dir = Vec3::new(d.cos() * a.cos(), d.cos() * a.sin(), d.sin());
        let reach = if s.2 < GLOW_MAG {
            STAR_REACH_DEG.1
        } else {
            STAR_REACH_DEG.0
        };
        cells_near(dir, reach.to_radians(), &mut near);
        let star = GpuStar {
            dir: dir.to_array(),
            packed: pack_star(i, s.2, s.3),
        };
        entries.extend(near.iter().map(|&c| (c, star)));
    }
    entries.sort_by_key(|e| e.0);
    let mut cell_starts = Vec::with_capacity(cells + 1);
    let mut at = 0;
    for c in 0..cells as u32 {
        cell_starts.push(at as u32);
        while at < entries.len() && entries[at].0 == c {
            at += 1;
        }
    }
    cell_starts.push(entries.len() as u32);
    StarGrid {
        stars: entries.into_iter().map(|e| e.1).collect(),
        cell_starts,
    }
}
