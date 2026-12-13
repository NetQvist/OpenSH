//! Cascaded shadow maps for the sun: settings and the CPU-side cascade fit
//! (`documentation/rendering/lighting.md`, "Shadows").
//!
//! The view range up to the shadow distance is split into cascades (a blend of logarithmic
//! and uniform splits). Each cascade is fitted to the **bounding sphere** of its slice of
//! the view frustum, so its size does not change when the camera turns, and its centre is
//! snapped to whole shadow-map texels in light space, so shadow edges do not shimmer when
//! the camera moves. The depth range reaches towards the sun far enough to include every
//! caster.

use glam::{Mat4, Vec3};

use crate::bounds::Aabb;
use crate::camera::Camera;

/// Most cascades supported (the shader's array size).
pub const MAX_CASCADES: usize = 4;

/// Sun shadow quality. `cascades == 0` turns shadows off (no shadow passes at all).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowSettings {
    /// Number of cascades, 0 (off) to [`MAX_CASCADES`].
    pub cascades: u32,
    /// Edge length of each cascade's depth map in texels.
    pub resolution: u32,
    /// Shadows end at this view depth in metres (also limited by the camera's far plane
    /// and the farthest caster); they fade out over the last part of it.
    pub distance: f32,
    /// Split distribution: 0 = uniform, 1 = logarithmic.
    pub split_lambda: f32,
}

impl Default for ShadowSettings {
    fn default() -> Self {
        Self {
            cascades: 4,
            resolution: 2048,
            distance: 400.0,
            split_lambda: 0.75,
        }
    }
}

impl ShadowSettings {
    /// Shadows off.
    pub const OFF: Self = Self {
        cascades: 0,
        resolution: 1,
        distance: 0.0,
        split_lambda: 0.75,
    };

    /// The settings with the cascade count and resolution clamped to what is supported.
    pub fn clamped(self) -> Self {
        Self {
            cascades: self.cascades.min(MAX_CASCADES as u32),
            resolution: self.resolution.clamp(1, 8192),
            ..self
        }
    }

    /// `true` if shadow maps are rendered.
    pub fn enabled(&self) -> bool {
        self.cascades > 0 && self.distance > 0.0
    }
}

/// One fitted cascade.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cascade {
    /// World → shadow clip space (orthographic, depth 0 nearest the sun).
    pub view_proj: Mat4,
    /// View depth (metres along the camera's forward axis) where this cascade ends.
    pub far: f32,
    /// World size of one shadow-map texel.
    pub texel: f32,
}

/// View depths bounding the cascades: `n + 1` values from `near` to `far`.
pub(crate) fn split_depths(near: f32, far: f32, n: usize, lambda: f32) -> Vec<f32> {
    (0..=n)
        .map(|i| {
            let x = i as f32 / n as f32;
            let log = near * (far / near).powf(x);
            let uniform = near + (far - near) * x;
            lambda * log + (1.0 - lambda) * uniform
        })
        .collect()
}

/// Smallest sphere enclosing the slice [`near`, `far`] of a symmetric frustum whose corner
/// rays have slope `k` (half diagonal over depth). Returns (centre depth, radius).
fn slice_sphere(near: f32, far: f32, k: f32) -> (f32, f32) {
    let k2 = k * k;
    if k2 >= (far - near) / (far + near) {
        (far, far * k)
    } else {
        let z = 0.5 * (far + near) * (1.0 + k2);
        let r = 0.5
            * ((far - near).powi(2)
                + 2.0 * (far * far + near * near) * k2
                + (far + near).powi(2) * k2 * k2)
                .sqrt();
        (z, r)
    }
}

/// Fits the cascades for `camera` (output `aspect`) and a sun along unit
/// `direction_to_sun`, covering `casters` (world bounds of everything that casts). Empty
/// when shadows are off or there is nothing to cast.
pub(crate) fn fit_cascades(
    camera: &Camera,
    aspect: f32,
    direction_to_sun: Vec3,
    settings: &ShadowSettings,
    casters: Aabb,
) -> Vec<Cascade> {
    let settings = settings.clamped();
    let Some(sun) = direction_to_sun.try_normalize() else {
        return Vec::new();
    };
    if !settings.enabled() || casters.is_empty() {
        return Vec::new();
    }
    // Nothing beyond the farthest caster needs shadow-map coverage.
    let farthest = (casters.center() - camera.position).length() + casters.radius();
    let near = camera.near.max(0.01);
    let far = settings.distance.min(camera.far).min(farthest);
    if far <= near {
        return Vec::new();
    }
    let n = settings.cascades as usize;
    let depths = split_depths(near, far, n, settings.split_lambda);
    let k = (camera.fov_y * 0.5).tan() * (1.0 + aspect * aspect).sqrt();
    let forward = camera.forward();
    // Light space: looking from the sun along −sun; any up not parallel to it.
    let up = if sun.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    let light_view = glam::camera::rh::view::look_to_mat4(Vec3::ZERO, -sun, up);
    let caster_corners = corners(casters).map(|c| light_view.transform_point3(c).z);
    let caster_top = caster_corners.into_iter().fold(f32::NEG_INFINITY, f32::max);
    let res = settings.resolution as f32;

    (0..n)
        .map(|i| {
            let (z, radius) = slice_sphere(depths[i], depths[i + 1], k);
            let center = light_view.transform_point3(camera.position + forward * z);
            let texel = 2.0 * radius / res;
            let cx = (center.x / texel).round() * texel;
            let cy = (center.y / texel).round() * texel;
            // Light-space z grows towards the sun; casters above the sphere are included.
            let top = caster_top.max(center.z + radius) + texel;
            let bottom = center.z - radius;
            let proj = glam::camera::rh::proj::directx::orthographic(
                cx - radius,
                cx + radius,
                cy - radius,
                cy + radius,
                -top,
                -bottom,
            );
            Cascade {
                view_proj: proj * light_view,
                far: depths[i + 1],
                texel,
            }
        })
        .collect()
}

fn corners(b: Aabb) -> [Vec3; 8] {
    std::array::from_fn(|i| {
        Vec3::new(
            if i & 1 == 0 { b.min.x } else { b.max.x },
            if i & 2 == 0 { b.min.y } else { b.max.y },
            if i & 4 == 0 { b.min.z } else { b.max.z },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Camera {
        Camera::look_at(Vec3::new(0.0, 5.0, 30.0), Vec3::ZERO, 0.8, 0.1, 1000.0)
    }

    #[test]
    fn splits_are_monotonic_and_span_the_range() {
        let d = split_depths(0.1, 400.0, 4, 0.75);
        assert_eq!(d.len(), 5);
        assert!((d[0] - 0.1).abs() < 1e-5 && (d[4] - 400.0).abs() < 1e-2);
        assert!(d.windows(2).all(|w| w[1] > w[0]));
    }

    #[test]
    fn slice_sphere_contains_the_slice_corners() {
        for (near, far, k) in [(0.1, 10.0, 0.9), (10.0, 12.0, 0.5), (50.0, 400.0, 1.2)] {
            let (z, r) = slice_sphere(near, far, k);
            for (d, s) in [(near, k * near), (far, k * far)] {
                let dist = ((d - z).powi(2) + s * s).sqrt();
                assert!(dist <= r * 1.0001, "{near}..{far} k {k}: {dist} > {r}");
            }
        }
    }

    #[test]
    fn cascades_cover_receivers_and_casters() {
        let cam = camera();
        let casters = Aabb::new(Vec3::new(-20.0, -1.0, -20.0), Vec3::new(20.0, 8.0, 20.0));
        let sun = Vec3::new(-0.4, 0.8, 0.3).normalize();
        let c = fit_cascades(&cam, 16.0 / 9.0, sun, &ShadowSettings::default(), casters);
        assert_eq!(c.len(), 4);
        assert!(
            c.windows(2)
                .all(|w| w[1].far > w[0].far && w[1].texel >= w[0].texel)
        );
        // The point the camera looks at falls inside some cascade, at a depth in [0, 1].
        let p = c
            .iter()
            .map(|c| c.view_proj.project_point3(Vec3::ZERO))
            .find(|p| p.x.abs() <= 1.0 && p.y.abs() <= 1.0)
            .expect("covered");
        assert!((0.0..=1.0).contains(&p.z), "{p}");
        // Every caster corner lies in the depth range of the last cascade.
        for corner in corners(casters) {
            let z = c[3].view_proj.project_point3(corner).z;
            assert!(z >= 0.0, "caster cut off by the near plane: {z}");
        }
    }

    #[test]
    fn cascade_size_is_stable_under_camera_rotation() {
        let casters = Aabb::new(Vec3::splat(-50.0), Vec3::splat(50.0));
        let sun = Vec3::new(0.3, 0.9, 0.1).normalize();
        let s = ShadowSettings::default();
        let a = fit_cascades(&camera(), 1.5, sun, &s, casters);
        let mut turned = camera();
        turned.rotation = glam::Quat::from_rotation_y(0.7) * turned.rotation;
        let b = fit_cascades(&turned, 1.5, sun, &s, casters);
        for (a, b) in a.iter().zip(&b) {
            assert!((a.texel - b.texel).abs() < 1e-6);
        }
    }

    #[test]
    fn off_or_empty_gives_no_cascades() {
        let cam = camera();
        let b = Aabb::new(Vec3::splat(-1.0), Vec3::splat(1.0));
        assert!(fit_cascades(&cam, 1.0, Vec3::Y, &ShadowSettings::OFF, b).is_empty());
        assert!(
            fit_cascades(&cam, 1.0, Vec3::Y, &ShadowSettings::default(), Aabb::EMPTY).is_empty()
        );
    }
}
