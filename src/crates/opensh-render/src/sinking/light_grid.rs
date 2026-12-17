//! The frame's point lights on the GPU (`documentation/rendering/lighting.md`, "Point
//! lights"): up to [`MAX_SHIP_LIGHTS`] lights (fires, flashes, flares, a room's lamps), each
//! with a reach beyond which its irradiance no longer shows, and two coarse grids over the
//! sea plane (world x, z) whose cells list the lights reaching them, so a fragment loops
//! over only those lights: one for surfaces (hulls, decks, soot), one with the wider reach of
//! the sea's glints. The grids span the bounding box of the lights' reach discs, so points
//! outside them get no light.

use bytemuck::{Pod, Zeroable};
use glam::Vec2;

use super::{FireLight, MAX_SHIP_LIGHTS};

/// Cells per side of each light grid (`frame.wgsl` `LIGHT_GRID`; a test keeps them equal).
pub const LIGHT_GRID: usize = 16;
/// Share of the frame's light below which a point light's irradiance no longer shows on a
/// surface: where it falls to this the light's reach ends (*our choice*: a thousandth of the
/// ambient is below one display step at any exposure).
pub const LIGHT_CUT: f32 = 1e-3;
/// Least light level of a frame (irradiance, the renderer's units; the noon sun gives about
/// 3): the dark-adapted night (`ocean.wgsl` `WATER_NIGHT_LIGHT`), so at night the lights
/// reach as far as the darkest exposure shows them.
pub const LIGHT_FLOOR: f32 = 0.009;
/// A light's reach on the sea's glints against its reach on surfaces: the sea's specular
/// peak gains up to about a hundred times the irradiance (GGX over the sea's slope variance
/// at grazing views), so its cut is a hundred times lower.
pub const GLINT_REACH: f32 = 10.0;

/// The frame's point lights (`frame.wgsl` `PointLights`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct LightUniforms {
    /// x: light count; y: 1 = the grids select the lights (0: every light reaches every
    /// point, unwindowed: rooms); z: (surface reach / glint reach)²; w unused.
    pub params: [f32; 4],
    /// Per grid (surfaces, sea glints): its corner (world x, z, render frame) and cells per
    /// metre along x and z.
    pub grids: [[f32; 4]; 2],
    /// Per light: (position, soot radius), (radiant intensity rgb, 1 / reach² on surfaces;
    /// 0 = no reach).
    pub lights: [[f32; 4]; 2 * MAX_SHIP_LIGHTS],
    /// Per cell, row-major with rows along z: the lights reaching it as bits over two
    /// words, xy on surfaces, zw for the sea's glints.
    pub cells: [[u32; 4]; LIGHT_GRID * LIGHT_GRID],
}

impl LightUniforms {
    /// No lights.
    pub fn none() -> Self {
        Self::zeroed()
    }

    /// Lights that reach every point at their full inverse square (a room's lamps: no grid,
    /// no reach).
    pub fn everywhere(lights: &[FireLight]) -> Self {
        let mut u = Self::zeroed();
        let n = lights.len().min(MAX_SHIP_LIGHTS);
        u.params[0] = n as f32;
        for (i, l) in lights.iter().take(n).enumerate() {
            u.lights[2 * i] = l.position.extend(l.soot_radius).to_array();
            u.lights[2 * i + 1] = l.color.extend(0.0).to_array();
        }
        u
    }

    /// Lights selected by the grids in a frame whose light level is `level` (irradiance,
    /// at least [`LIGHT_FLOOR`] counted): each reaches where its irradiance falls to
    /// [`LIGHT_CUT`] of it, smoothly windowed to nothing there (`frame.wgsl`
    /// `pl_window`).
    pub fn reaching(lights: &[FireLight], level: f32) -> Self {
        let mut u = Self::everywhere(lights);
        let n = lights.len().min(MAX_SHIP_LIGHTS);
        if n == 0 {
            return u;
        }
        let cut = LIGHT_CUT * level.max(LIGHT_FLOOR);
        let lights = &lights[..n];
        for (i, l) in lights.iter().enumerate() {
            u.lights[2 * i + 1][3] = 1.0 / (light_reach(l, cut) * light_reach(l, cut));
        }
        u.params[1] = 1.0;
        u.params[2] = 1.0 / (GLINT_REACH * GLINT_REACH);
        for (g, scale) in [1.0, GLINT_REACH].into_iter().enumerate() {
            build_grid(&mut u, lights, g, |l| scale * light_reach(l, cut));
        }
        u
    }

    /// The lights (of the first `n`) whose bit is set in the cell holding world point
    /// `(x, z)` of grid `g` (0 surfaces, 1 glints), as the shader finds them (tests).
    #[cfg(test)]
    pub fn reaching_at(&self, x: f32, z: f32, g: usize) -> Vec<usize> {
        let n = self.params[0] as usize;
        if self.params[1] < 0.5 {
            return (0..n).collect();
        }
        let grid = self.grids[g];
        let c = Vec2::new((x - grid[0]) * grid[2], (z - grid[1]) * grid[3]);
        let size = LIGHT_GRID as f32;
        if c.x < 0.0 || c.y < 0.0 || c.x >= size || c.y >= size {
            return Vec::new();
        }
        let cell = self.cells[c.y as usize * LIGHT_GRID + c.x as usize];
        (0..n)
            .filter(|&i| cell[2 * g + i / 32] & (1 << (i % 32)) != 0)
            .collect()
    }
}

/// Distance (m) at which a light's irradiance falls to `cut` (at least its soot radius and
/// 1 m, where the shader's inverse square stops growing).
pub(crate) fn light_reach(l: &FireLight, cut: f32) -> f32 {
    (l.color.max_element().max(0.0) / cut)
        .sqrt()
        .max(l.soot_radius)
        .max(1.0)
}

/// Grid `g` over the bounding box of the lights' reach discs (`reach` per light), each cell
/// listing the lights whose disc touches it.
fn build_grid(
    u: &mut LightUniforms,
    lights: &[FireLight],
    g: usize,
    reach: impl Fn(&FireLight) -> f32,
) {
    let xz = |l: &FireLight| Vec2::new(l.position.x, l.position.z);
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for l in lights {
        let r = reach(l);
        lo = lo.min(xz(l) - r);
        hi = hi.max(xz(l) + r);
    }
    let size = LIGHT_GRID as f32;
    let per_m = Vec2::splat(size) / (hi - lo).max(Vec2::splat(1e-3));
    u.grids[g] = [lo.x, lo.y, per_m.x, per_m.y];
    let last = (LIGHT_GRID - 1) as f32;
    let cell_of = |p: Vec2| {
        ((p - lo) * per_m)
            .floor()
            .clamp(Vec2::ZERO, Vec2::splat(last))
    };
    for (i, l) in lights.iter().enumerate() {
        let (c, r) = (xz(l), reach(l));
        let (a, b) = (cell_of(c - r), cell_of(c + r));
        // (A hair wider than the disc: the shader's cell of a point on a border may round
        // the other way.)
        let r2 = r * r * 1.0001;
        for z in a.y as usize..=b.y as usize {
            for x in a.x as usize..=b.x as usize {
                let min = lo + Vec2::new(x as f32, z as f32) / per_m;
                let max = min + Vec2::ONE / per_m;
                if c.clamp(min, max).distance_squared(c) > r2 {
                    continue;
                }
                u.cells[z * LIGHT_GRID + x][2 * g + i / 32] |= 1 << (i % 32);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn light(x: f32, z: f32, intensity: f32) -> FireLight {
        FireLight {
            position: Vec3::new(x, 5.0, z),
            color: Vec3::splat(intensity),
            soot_radius: 0.0,
        }
    }

    #[test]
    fn layout_matches_the_shader() {
        assert_eq!(
            std::mem::size_of::<LightUniforms>(),
            16 + 32 + 32 * MAX_SHIP_LIGHTS + 16 * LIGHT_GRID * LIGHT_GRID
        );
        let frame = include_str!("../../shaders/frame.wgsl");
        let line = format!("const LIGHT_GRID: u32 = {LIGHT_GRID}u;");
        assert!(frame.contains(&line), "frame.wgsl lacks `{line}`");
    }

    #[test]
    fn reach_follows_the_frame_light() {
        let l = light(0.0, 0.0, 100.0);
        // Night: the floor; day: a thousandth of the daylight.
        let night = light_reach(&l, LIGHT_CUT * LIGHT_FLOOR);
        let day = light_reach(&l, LIGHT_CUT * 3.0);
        assert!((night - (100.0 / 9e-6f32).sqrt()).abs() < 1.0, "{night}");
        assert!((day - (100.0 / 3e-3f32).sqrt()).abs() < 0.1, "{day}");
        // At least the soot sphere and a metre.
        let sooty = FireLight {
            soot_radius: 500.0,
            ..l
        };
        assert_eq!(light_reach(&sooty, 1.0), 500.0);
        assert_eq!(light_reach(&light(0.0, 0.0, 0.0), 1.0), 1.0);
    }

    #[test]
    fn every_light_is_listed_where_it_reaches_and_only_there() {
        // A convoy by day: 64 fires 400 m apart reach about 180 m on surfaces.
        let lights: Vec<FireLight> = (0..80)
            .map(|i| light(400.0 * (i % 8) as f32, -400.0 * (i / 8) as f32, 100.0))
            .collect();
        let u = LightUniforms::reaching(&lights, 3.0);
        assert_eq!(u.params[0], MAX_SHIP_LIGHTS as f32);
        let kept = &lights[..MAX_SHIP_LIGHTS];
        let cut = LIGHT_CUT * 3.0;
        for g in 0..2 {
            let scale = if g == 0 { 1.0 } else { GLINT_REACH };
            for (i, l) in kept.iter().enumerate() {
                let r = scale * light_reach(l, cut);
                // Points within the reach (round it and at its centre) list the light.
                for k in 0..16 {
                    let a = k as f32 * std::f32::consts::TAU / 16.0;
                    for f in [0.0, 0.5, 0.99] {
                        let (x, z) = (
                            l.position.x + f * r * a.cos(),
                            l.position.z + f * r * a.sin(),
                        );
                        assert!(u.reaching_at(x, z, g).contains(&i), "light {i} grid {g}");
                    }
                }
            }
        }
        // Surfaces: a cell lists only nearby lights (by day the reach is about a cell).
        let listed = u.reaching_at(0.0, 0.0, 0);
        assert!(!listed.is_empty() && listed.len() <= 8, "{listed:?}");
        // Far outside every reach: none.
        assert!(u.reaching_at(1.0e6, 0.0, 0).is_empty());
        assert!(u.reaching_at(0.0, 1.0e6, 1).is_empty());
    }

    #[test]
    fn rooms_and_empty_frames_take_every_light() {
        let lamps = [light(0.0, 0.0, 1.0), light(3.0, 0.0, 1.0)];
        let u = LightUniforms::everywhere(&lamps);
        assert_eq!((u.params[0], u.params[1]), (2.0, 0.0));
        assert_eq!(u.reaching_at(1.0e6, 1.0e6, 0), vec![0, 1]);
        // Unwindowed: no reach.
        assert_eq!(u.lights[1][3], 0.0);
        let none = LightUniforms::reaching(&[], 3.0);
        assert_eq!(none.params[0], 0.0);
        assert!(none.reaching_at(0.0, 0.0, 0).is_empty());
    }
}
