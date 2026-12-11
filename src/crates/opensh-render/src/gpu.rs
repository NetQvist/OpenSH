//! CPU-side layouts of GPU buffers (`#[repr(C)]` + `bytemuck`), matching the WGSL structs
//! in `shaders/`.

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Mat4, Vec4};

use crate::scene::{Lighting, MeshData};

/// Interleaved vertex (40 bytes): position, normal, uv0, uv1.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv0: [f32; 2],
    pub uv1: [f32; 2],
}

impl Vertex {
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x2];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// Interleaves a validated mesh (uv1 falls back to uv0).
pub(crate) fn interleave(mesh: &MeshData) -> Vec<Vertex> {
    let uv1 = mesh.uv1.as_ref().unwrap_or(&mesh.uv0);
    (0..mesh.positions.len())
        .map(|i| Vertex {
            position: mesh.positions[i].to_array(),
            normal: mesh.normals[i].to_array(),
            uv0: mesh.uv0[i].to_array(),
            uv1: uv1[i].to_array(),
        })
        .collect()
}

/// Per-instance data (112 bytes): model matrix and normal matrix (columns padded to vec4).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct InstanceRaw {
    pub model: [[f32; 4]; 4],
    pub normal: [[f32; 4]; 3],
}

impl InstanceRaw {
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
        4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4,
        8 => Float32x4, 9 => Float32x4, 10 => Float32x4
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<InstanceRaw>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }

    pub fn new(model: Mat4) -> Self {
        let m3 = Mat3::from_mat4(model);
        let normal = if m3.determinant().abs() > 1e-12 {
            m3.inverse().transpose()
        } else {
            m3
        };
        Self {
            model: model.to_cols_array_2d(),
            normal: [
                normal.x_axis.extend(0.0).to_array(),
                normal.y_axis.extend(0.0).to_array(),
                normal.z_axis.extend(0.0).to_array(),
            ],
        }
    }
}

/// `Frame` uniform in `forward.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct FrameUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub camera_pos: [f32; 4],
    pub sun_dir: [f32; 4],
    pub sun_color: [f32; 4],
    pub sky_color: [f32; 4],
    pub ground_color: [f32; 4],
}

impl FrameUniforms {
    pub fn new(view_proj: Mat4, eye: glam::Vec3, l: &Lighting) -> Self {
        let sun = l.direction_to_sun.try_normalize().unwrap_or(glam::Vec3::Y);
        Self {
            view_proj: view_proj.to_cols_array_2d(),
            camera_pos: eye.extend(1.0).to_array(),
            sun_dir: sun.extend(0.0).to_array(),
            sun_color: l.sun_color.extend(0.0).to_array(),
            sky_color: l.sky_color.extend(0.0).to_array(),
            ground_color: l.ground_color.extend(0.0).to_array(),
        }
    }
}

/// `Material` uniform in `forward.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct MaterialUniforms {
    pub base_color: [f32; 4],
    /// roughness, metallic, alpha cutoff, unused.
    pub params: [f32; 4],
}

/// `Params` uniform in `tonemap.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct TonemapUniforms {
    pub values: [f32; 4],
}

impl TonemapUniforms {
    /// `overlay` is the overlay image size in pixels ((0, 0) = no overlay).
    pub fn new(exposure: f32, overlay: (u32, u32)) -> Self {
        Self {
            values: Vec4::new(exposure, overlay.0 as f32, overlay.1 as f32, 0.0).to_array(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn sizes_match_wgsl() {
        assert_eq!(std::mem::size_of::<Vertex>(), 40);
        assert_eq!(std::mem::size_of::<InstanceRaw>(), 112);
        assert_eq!(std::mem::size_of::<FrameUniforms>(), 144);
        assert_eq!(std::mem::size_of::<MaterialUniforms>(), 32);
    }

    #[test]
    fn normal_matrix_handles_non_uniform_scale() {
        let m = Mat4::from_scale(Vec3::new(2.0, 1.0, 1.0));
        let r = InstanceRaw::new(m);
        // A normal of a 45° slope in XY must stay perpendicular to the scaled surface.
        let n = Mat3::from_cols(
            Vec3::from_slice(&r.normal[0][..3]),
            Vec3::from_slice(&r.normal[1][..3]),
            Vec3::from_slice(&r.normal[2][..3]),
        ) * Vec3::new(1.0, 1.0, 0.0);
        let tangent = m.transform_vector3(Vec3::new(1.0, -1.0, 0.0));
        assert!(n.dot(tangent).abs() < 1e-6);
    }
}
