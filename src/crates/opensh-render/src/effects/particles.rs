//! Effect particles on the CPU (`documentation/rendering/effects/particles.md`, "Effects", "Particles"):
//! explosions, water columns, splashes, funnel smoke and fires as camera-facing
//! billboards.
//!
//! **Stateless**: a particle's state is a closed-form function of its age and of seeded
//! random numbers (`rand3(seed, particle, attribute)`), never integrated frame by frame.
//! Continuous emitters number their puffs by emission slot `k = ⌊time / interval⌋ − i`, so
//! a puff keeps its random values for its whole life while time advances. Same inputs,
//! same particles, on any machine and after any history.
//!
//! Motion models (our choices, tuned by eye): spray is ballistic with a slower fall (air
//! drag on drops); smoke rises with an exponentially decaying buoyant speed and its
//! horizontal velocity relaxes from the source's velocity to the wind
//! (`x(a) = x_e + w·a + (v − w)·τ·(1 − e^(−a/τ))`), with a √age random spread
//! (turbulent diffusion). Lighting inputs: each group (one effect or emitter) shades
//! itself towards the sun and the sky by summing the coverage of the puffs in between (a
//! cheap self-shadow, in the spirit of "Opacity shadow maps", Kim and Neumann 2001); the
//! sky's aerial perspective is evaluated per group (at its centre) with the CPU
//! atmosphere model.

use std::f32::consts::TAU;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use opensh_core::math::smoothstep;

use super::sprites::SpriteLayer;
use super::{
    EffectsState, FunnelSmokeLook, PointEffect, PointEffectKind, SmokeEmitter, SmokeKind,
    SplashLook, rand3,
};
use crate::scene::{Background, Lighting};
use crate::sinking::ShipParticles;

mod buffers;
pub(crate) use buffers::*;
mod bursts;
pub(crate) use bursts::*;
mod emitters;
pub use emitters::*;
mod groups;
pub use groups::*;
#[cfg(test)]
mod tests;

/// Most particles drawn in one frame (the farthest are dropped beyond it).
pub(crate) const MAX_PARTICLES: usize = 16_384;
pub(crate) const G: f32 = 9.81;
/// Occluders per group for the self-shadow sum.
const MAX_OCCLUDERS: usize = 64;

/// One billboard in the effects pass's instance buffer (`shaders/effects.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct ParticleRaw {
    /// xyz: centre (render frame); w: diameter (m).
    pub center_size: [f32; 4],
    /// rgb: albedo (linear); a: opacity.
    pub albedo_opacity: [f32; 4],
    /// rgb: emitted radiance; a: rotation (radians).
    pub emissive_rotation: [f32; 4],
    /// rgb: transmittance of the air to the camera; a: sprite layer.
    pub through_layer: [f32; 4],
    /// rgb: in-scattered light of the air in front; a: soft-depth distance (m).
    pub inscatter_soft: [f32; 4],
    /// x: sun transmittance through the group, y: sky visibility, z: forward scattering
    /// (0 … 1), w: occlusion (1 = "over", 0 = additive).
    pub light: [f32; 4],
    /// xyz: half-length vector of a stretched billboard (tracers, falling bombs, propeller
    /// wedges, hull wash: the quad runs along it and `size` is its width); zero = a round
    /// billboard. w: edge-on fade (0 … 1; the share of opacity lost as the line of sight
    /// turns along the axis).
    pub streak: [f32; 4],
    /// xyz: half-height vector of a sheet fixed in the world (spanned with `streak`; the
    /// hull wash); zero = the quad faces the camera.
    pub sheet: [f32; 4],
}

impl ParticleRaw {
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
        0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4,
        5 => Float32x4, 6 => Float32x4, 7 => Float32x4
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// A particle before lighting and packing.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Particle {
    pub pos: Vec3,
    pub size: f32,
    pub albedo: Vec3,
    pub opacity: f32,
    pub emissive: Vec3,
    pub rotation: f32,
    pub layer: SpriteLayer,
    /// Strength of forward (silver-lining) scattering: spray and thin mist.
    pub forward: f32,
    pub occlusion: f32,
    /// How strongly it shadows the rest of its group (optical depth per unit coverage):
    /// white spray scatters most light on (weak), black smoke absorbs (strong).
    pub extinction: f32,
    /// Half-length vector of a stretched billboard (zero: round).
    pub streak: Vec3,
    /// How much a stretched billboard fades when seen along its axis (0: not at all, 1:
    /// gone end-on; flat sheets of white water, not tracers).
    pub edge_fade: f32,
    /// Half-height vector of a sheet fixed in the world, spanned with `streak` (zero: the
    /// quad faces the camera). Nothing of it turns with the view: white water on the sea.
    pub sheet: Vec3,
}

impl Particle {
    pub fn new(pos: Vec3, size: f32, layer: SpriteLayer) -> Self {
        Self {
            pos,
            size,
            albedo: Vec3::splat(0.5),
            opacity: 1.0,
            emissive: Vec3::ZERO,
            rotation: 0.0,
            layer,
            forward: 0.0,
            occlusion: 1.0,
            extinction: 0.6,
            streak: Vec3::ZERO,
            edge_fade: 0.0,
            sheet: Vec3::ZERO,
        }
    }
}

/// Colour of glowing gas from hot (1) to cooling (0): white-yellow, orange, dark red
/// (a hand-made ramp along the black-body colours).
pub(crate) fn fire_color(heat: f32) -> Vec3 {
    let h = heat.clamp(0.0, 1.0);
    let red = Vec3::new(1.0, 0.22, 0.03);
    let orange = Vec3::new(1.0, 0.52, 0.15);
    let white = Vec3::new(1.0, 0.86, 0.62);
    if h < 0.5 {
        red.lerp(orange, h * 2.0)
    } else {
        orange.lerp(white, h * 2.0 - 1.0)
    }
}

/// Uniform random direction on the unit sphere.
pub(crate) fn random_dir(seed: u32, j: u32, k: u32) -> Vec3 {
    let z = 2.0 * rand3(seed, j, k) - 1.0;
    let phi = TAU * rand3(seed, j, k + 1);
    let s = (1.0 - z * z).max(0.0).sqrt();
    Vec3::new(s * phi.cos(), z, s * phi.sin())
}

pub(crate) fn horizontal(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

pub(crate) fn scaled(n: u32, density: f32) -> u32 {
    ((n as f32 * density).ceil() as u32).max(1)
}

/// Horizontal (x, z) of a vector (tests).
#[cfg(test)]
fn xz(v: Vec3) -> glam::Vec2 {
    glam::Vec2::new(v.x, v.z)
}
