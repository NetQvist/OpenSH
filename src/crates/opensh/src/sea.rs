//! Stand-in sea: one large flat, dark-blue, slightly glossy and translucent plane at sea level that follows
//! the camera. Replaced by the ocean render pass (`opensh-ocean`, ADR 0015) later; nothing
//! else depends on it.

use anyhow::Result;
use glam::{DVec3, Mat4, Vec3, Vec4};
use opensh_render::primitives::quad;
use opensh_render::{AlphaMode, DrawInstance, MaterialDesc, MaterialHandle, MeshHandle, Renderer};

/// Half the plane's edge in metres (beyond the horizon from any eye height used).
pub const HALF_SIZE: f32 = 40_000.0;

/// Opacity of the plane (a stand-in for water absorption).
pub const SEA_ALPHA: f32 = 0.85;

/// The uploaded plane.
#[derive(Debug, Clone, Copy)]
pub struct Sea {
    mesh: MeshHandle,
    material: MaterialHandle,
}

impl Sea {
    /// Uploads the plane mesh and its material.
    pub fn new(renderer: &mut Renderer) -> Result<Self> {
        let mut mesh = quad(
            Vec3::ZERO,
            Vec3::X * HALF_SIZE,
            Vec3::NEG_Z * HALF_SIZE,
            1.0,
        );
        mesh.label = "sea plane".into();
        let mesh = renderer.add_mesh(&mesh)?;
        let material = renderer.add_material(&MaterialDesc {
            label: "sea".into(),
            // Slightly translucent so torpedoes and boats just below the surface show.
            base_color_factor: Vec4::new(0.015, 0.04, 0.07, SEA_ALPHA),
            alpha_mode: AlphaMode::Blend,
            roughness: 0.25,
            // Seen from below when the camera is under water.
            double_sided: true,
            ..MaterialDesc::default()
        })?;
        Ok(Self { mesh, material })
    }

    /// The plane under `eye` (render coordinates) for a frame with `origin`.
    pub fn instance(&self, origin: DVec3, eye: Vec3) -> DrawInstance {
        DrawInstance {
            mesh: self.mesh,
            material: self.material,
            transform: Mat4::from_translation(Vec3::new(eye.x, (-origin.y) as f32, eye.z)),
        }
    }
}
