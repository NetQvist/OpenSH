//! Temporal state of a view (`documentation/rendering/temporal.md`): the jitter sequence,
//! the previous frame's camera and instance transforms (for the motion vectors) and the
//! targets the motion vectors and the temporal history live in. One per view: the main
//! view and the secondary view (the event camera's inset) each keep their own history.
//!
//! Instances carry no identity across frames, so an instance's previous transform is the
//! one of the same mesh and material at the same place in the previous frame's list (the
//! n-th instance of a mesh and material this frame matches the n-th of the previous one).
//! The game builds its list in a stable order; a mismatch only gives one frame of wrong
//! motion, which the history's clipping hides.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, Mat4, Vec2, Vec3};

use crate::camera::Camera;
use crate::renderer::{DrawInstance, MaterialHandle, MeshHandle};

/// The history's format (display-encoded values; above 1 only for HDR outputs).
pub(crate) const HISTORY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// The motion vectors' format (rg: motion in uv, b: depth, a: own motion: 1 an object's,
/// 0.5 the sea's waves, 0 the camera's only).
pub(crate) const MOTION_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// The temporal mask's format, at the render size (r: how much the sun's visibility changed
/// since the previous frame at the surface seen then, for the history's rejection where a
/// shadow moved; g: the particles' coverage, the reactive mask).
pub(crate) const MASK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;
/// The sun's visibility at each pixel's surface and that surface's depth (r, g), kept for
/// the next frame's shadow change.
pub(crate) const SUN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Float;
/// Blend weight of a new frame whose samples lie at the pixels' centres (about the last
/// ten frames count).
pub(crate) const BLEND: f32 = 0.1;
/// The clipping box's half size in standard deviations of the neighbourhood at full
/// resolution; times the upscaling ratio per axis (thin features that the coarser image
/// samples only now and then would otherwise be clipped away, flickering).
pub(crate) const CLIP_SIGMA: f32 = 1.5;
/// A camera moving farther than this in one frame (metres) is a cut: the history starts
/// again.
pub(crate) const CUT_DISTANCE: f64 = 50.0;
/// A camera turning more than this in one frame (cosine of 30°) is a cut.
pub(crate) const CUT_COS: f32 = 0.866;
/// Jitter phases at full resolution (Halton 2, 3); more when upscaling (8 × the ratio of
/// the pixel counts, as FSR 2 publishes), so every output pixel gets samples near it.
pub(crate) const BASE_PHASES: u32 = 8;

/// The radical inverse of `index` in `base` (the Halton sequence), in [0, 1).
pub(crate) fn halton(mut index: u32, base: u32) -> f32 {
    let mut f = 1.0;
    let mut r = 0.0;
    while index > 0 {
        f /= base as f32;
        r += f * (index % base) as f32;
        index /= base;
    }
    r
}

/// The jitter of frame `n` in pixels (x right, y down), each axis in (−0.5, 0.5).
pub(crate) fn jitter(n: u32, phases: u32) -> Vec2 {
    let i = n % phases.max(1) + 1;
    Vec2::new(halton(i, 2) - 0.5, halton(i, 3) - 0.5)
}

/// Jitter phases for a render size drawn to an output size.
pub(crate) fn phase_count(render: (u32, u32), output: (u32, u32)) -> u32 {
    let ratio = (output.0 as f32 * output.1 as f32) / (render.0 as f32 * render.1 as f32);
    ((BASE_PHASES as f32 * ratio.max(1.0)).round() as u32).clamp(BASE_PHASES, 64)
}

/// The output's size over the render size, per axis (at least 1).
pub(crate) fn upscale_ratio(render: (u32, u32), output: (u32, u32)) -> f32 {
    (output.1 as f32 / render.1.max(1) as f32).max(1.0)
}

/// The clip-space shift that moves the image by `jitter` pixels of a `size` image (applied
/// on the left of a view-projection).
pub(crate) fn jitter_matrix(jitter: Vec2, size: (u32, u32)) -> Mat4 {
    Mat4::from_translation(Vec3::new(
        2.0 * jitter.x / size.0.max(1) as f32,
        -2.0 * jitter.y / size.1.max(1) as f32,
        0.0,
    ))
}

/// `Params` uniform in `velocity.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct VelocityUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub current: [[f32; 4]; 4],
    pub previous: [[f32; 4]; 4],
    pub reproject: [[f32; 4]; 4],
    /// This frame's unjittered clip space → render space (the inverse of `current`).
    pub inv_current: [[f32; 4]; 4],
    /// The previous frame's unjittered clip space → this frame's render space (for points
    /// fixed in the world).
    pub unproject_previous: [[f32; 4]; 4],
    pub jitter: [f32; 4],
}

/// One moved instance for the motion vectors: this frame's and the previous frame's
/// object → world.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct MovingRaw {
    pub current: [[f32; 4]; 4],
    pub previous: [[f32; 4]; 4],
}

impl MovingRaw {
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
        4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4,
        8 => Float32x4, 9 => Float32x4, 10 => Float32x4, 11 => Float32x4
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<MovingRaw>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

/// `Params` uniform in `taa.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct TaaUniforms {
    pub size: [f32; 4],
    pub jitter: [f32; 4],
    pub clip: [f32; 4],
}

/// The previous frame of a view.
#[derive(Debug, Clone, Copy)]
struct Previous {
    view_proj: Mat4,
    origin: DVec3,
    eye: DVec3,
    forward: Vec3,
    render: (u32, u32),
    output: (u32, u32),
}

/// A view's motion vectors and history textures.
#[derive(Debug)]
pub(crate) struct TemporalTargets {
    render: (u32, u32),
    output: (u32, u32),
    /// Motion vectors at the render size.
    pub motion: wgpu::TextureView,
    /// The temporal mask at the render size (`MASK_FORMAT`), written by the motion vectors
    /// and the particles.
    pub mask: wgpu::TextureView,
    /// The sun's visibility and depth per pixel (`SUN_FORMAT`): this frame's and the
    /// previous frame's, swapped every frame.
    sun: [wgpu::TextureView; 2],
    /// The tonemapped image the temporal pass reads, when the view has no compose source
    /// of its own (the secondary view).
    pub source: Option<wgpu::TextureView>,
    /// Two histories at the output size: one read, one written, swapped every frame.
    history: Option<[wgpu::TextureView; 2]>,
}

/// What a view's frame needs from its temporal state.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TemporalFrame {
    /// The view-projection with the jitter (the 3D passes' own).
    pub jittered: Mat4,
    pub velocity: VelocityUniforms,
    pub taa: TaaUniforms,
}

/// An instance's mesh and material: instances are matched with the previous frame's by
/// this and their place among those of the same key.
type InstanceKey = (MeshHandle, MaterialHandle);

/// One frame's instances in list order.
#[derive(Debug, Default)]
struct InstanceList {
    keys: Vec<InstanceKey>,
    transforms: Vec<Mat4>,
}

/// The temporal state of one view.
#[derive(Debug, Default)]
pub(crate) struct TemporalView {
    frame: u32,
    previous: Option<Previous>,
    /// The previous frame's instances in list order: their mesh and material, and their
    /// transforms.
    before: InstanceList,
    /// This frame's (swapped with `before`).
    now: InstanceList,
    /// From the first instance whose mesh and material differ from the previous frame's
    /// at the same place in the list: the previous frame's transforms from there on by
    /// mesh and material in list order, and how many of each this frame has had there.
    rest_before: HashMap<InstanceKey, Vec<Mat4>>,
    rest_seen: HashMap<InstanceKey, usize>,
    targets: Option<TemporalTargets>,
    /// The history written last (index into the two).
    written: usize,
    /// The sun's visibility written this frame (index into the two).
    sun: usize,
    /// The history holds a picture of this view.
    valid: bool,
}

/// Two transforms equal within the precision of render space (a millimetre, 1e-5 of
/// rotation and scale).
fn same_place(a: &Mat4, b: &Mat4) -> bool {
    let (a, b) = (a.to_cols_array(), b.to_cols_array());
    a.iter().zip(&b).enumerate().all(|(i, (x, y))| {
        let tolerance = if (12..15).contains(&i) { 1e-3 } else { 1e-5 };
        (x - y).abs() <= tolerance
    })
}

impl TemporalView {
    /// Forgets the history and the previous frame (a cut: the next frame starts again).
    pub fn reset(&mut self) {
        self.previous = None;
        self.before.keys.clear();
        self.before.transforms.clear();
        self.valid = false;
    }

    /// Makes the targets for a render size drawn to an output size: the motion vectors,
    /// the histories when `history`, a source for the tonemap when `source`.
    pub fn ensure_targets(
        &mut self,
        device: &wgpu::Device,
        render: (u32, u32),
        output: (u32, u32),
        history: bool,
        source: Option<wgpu::TextureFormat>,
    ) {
        if let Some(t) = &self.targets
            && t.render == render
            && t.output == output
            && t.history.is_some() == history
            && t.source.is_some() == source.is_some()
        {
            return;
        }
        let make = |label, (width, height): (u32, u32), format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default())
        };
        self.targets = Some(TemporalTargets {
            render,
            output,
            motion: make("motion vectors", render, MOTION_FORMAT),
            mask: make("temporal mask", render, MASK_FORMAT),
            sun: [
                make("sun visibility", render, SUN_FORMAT),
                make("sun visibility", render, SUN_FORMAT),
            ],
            source: source.map(|f| make("temporal source", render, f)),
            history: history.then(|| {
                [
                    make("temporal history", output, HISTORY_FORMAT),
                    make("temporal history", output, HISTORY_FORMAT),
                ]
            }),
        });
        self.valid = false;
    }

    /// The targets ([`Self::ensure_targets`] ran).
    pub fn targets(&self) -> Option<&TemporalTargets> {
        self.targets.as_ref()
    }

    /// The history to read and the one to write this frame.
    pub fn histories(&self) -> Option<(&wgpu::TextureView, &wgpu::TextureView)> {
        let h = self.targets.as_ref()?.history.as_ref()?;
        Some((&h[self.written], &h[1 - self.written]))
    }

    /// The sun's visibility to write this frame and the previous frame's.
    pub fn sun(&self) -> Option<(&wgpu::TextureView, &wgpu::TextureView)> {
        let s = &self.targets.as_ref()?.sun;
        Some((&s[self.sun], &s[1 - self.sun]))
    }

    /// After the temporal pass ran: the written history becomes the one to read.
    pub fn finish(&mut self) {
        self.written = 1 - self.written;
        self.valid = true;
    }

    /// Prepares a frame of `camera` (relative to the render `origin`) drawn at `render`
    /// pixels to `output` pixels: the jitter (when `jittered`), the motion vectors'
    /// uniforms and the instances that moved since the previous frame (into `moving`,
    /// sorted by mesh; every instance of a mesh in `morphed`, whose vertices changed), the
    /// temporal pass's uniforms (`peak`: the largest colour value).
    #[allow(clippy::too_many_arguments)]
    pub fn begin(
        &mut self,
        camera: &Camera,
        origin: DVec3,
        (render, output): ((u32, u32), (u32, u32)),
        jittered: bool,
        peak: f32,
        instances: &[DrawInstance],
        morphed: &std::collections::HashSet<MeshHandle>,
        moving: &mut Vec<(MeshHandle, MovingRaw)>,
    ) -> TemporalFrame {
        let aspect = render.0 as f32 / render.1.max(1) as f32;
        let current = camera.view_projection(aspect);
        let eye = origin + camera.position.as_dvec3();
        let forward = camera.forward();
        let previous = self.previous.filter(|p| {
            p.render == render
                && p.output == output
                && (p.eye - eye).length() <= CUT_DISTANCE
                && p.forward.dot(forward) >= CUT_COS
        });
        let j = if jittered {
            jitter(self.frame, phase_count(render, output))
        } else {
            Vec2::ZERO
        };
        self.frame = self.frame.wrapping_add(1);
        self.sun = 1 - self.sun;
        let view_proj = jitter_matrix(j, render) * current;
        let current_f64 = DMat4::from_cols_array(&current.to_cols_array().map(f64::from));
        let (before_vp, reproject, unproject) = match previous {
            Some(p) => {
                // A point fixed in the world: this frame's render space → the previous one's
                // (the origin moved by `origin − p.origin`), then the previous projection.
                let before = DMat4::from_cols_array(&p.view_proj.to_cols_array().map(f64::from))
                    * DMat4::from_translation(origin - p.origin);
                let m = before * current_f64.inverse();
                (p.view_proj, m.as_mat4(), before.inverse().as_mat4())
            }
            None => (current, Mat4::IDENTITY, current.inverse()),
        };
        moving.clear();
        let Self {
            before,
            now,
            rest_before,
            rest_seen,
            ..
        } = self;
        now.keys.clear();
        now.transforms.clear();
        // Static in the world: last frame's transform moved by the origin's shift.
        let shift = previous.map(|p| Mat4::from_translation((p.origin - origin).as_vec3()));
        // An instance's previous transform is that of the previous frame's instance with
        // the same mesh and material and as many of them before it. While the lists agree
        // place by place (the usual frame), that is the instance at the same place; from
        // the first place they differ, the rest of the previous list is looked up by key
        // (the places before hold as many of each key in both lists).
        let mut same_so_far = true;
        for (i, inst) in instances.iter().enumerate() {
            let key = (inst.mesh, inst.material);
            now.keys.push(key);
            now.transforms.push(inst.transform);
            let Some(shift) = shift else {
                continue;
            };
            if same_so_far && before.keys.get(i) != Some(&key) {
                same_so_far = false;
                for list in rest_before.values_mut() {
                    list.clear();
                }
                rest_seen.clear();
                let rest = before.keys[i.min(before.keys.len())..]
                    .iter()
                    .zip(&before.transforms[i.min(before.keys.len())..]);
                for (k, t) in rest {
                    rest_before.entry(*k).or_default().push(*t);
                }
            }
            let prev = if same_so_far {
                before.transforms.get(i)
            } else {
                let n = rest_seen.entry(key).or_default();
                let prev = rest_before.get(&key).and_then(|v| v.get(*n));
                *n += 1;
                prev
            };
            let morphs = !morphed.is_empty() && morphed.contains(&inst.mesh);
            let previous = match prev {
                Some(prev) if morphs || !same_place(&(shift * *prev), &inst.transform) => *prev,
                // A new instance of a morphed mesh: still in the world.
                None if morphs => shift.inverse() * inst.transform,
                _ => continue,
            };
            moving.push((
                inst.mesh,
                MovingRaw {
                    current: inst.transform.to_cols_array_2d(),
                    previous: previous.to_cols_array_2d(),
                },
            ));
        }
        rest_before.retain(|_, v| !v.is_empty());
        std::mem::swap(before, now);
        moving.sort_by_key(|m| m.0);
        let fresh = previous.is_none() || !self.valid;
        self.previous = Some(Previous {
            view_proj: current,
            origin,
            eye,
            forward,
            render,
            output,
        });
        TemporalFrame {
            jittered: view_proj,
            velocity: VelocityUniforms {
                view_proj: view_proj.to_cols_array_2d(),
                current: current.to_cols_array_2d(),
                previous: before_vp.to_cols_array_2d(),
                reproject: reproject.to_cols_array_2d(),
                inv_current: current_f64.inverse().as_mat4().to_cols_array_2d(),
                unproject_previous: unproject.to_cols_array_2d(),
                jitter: [j.x, j.y, render.0 as f32, render.1 as f32],
            },
            taa: TaaUniforms {
                size: [
                    render.0 as f32,
                    render.1 as f32,
                    output.0 as f32,
                    output.1 as f32,
                ],
                jitter: [j.x, j.y, BLEND, if fresh { 1.0 } else { 0.0 }],
                clip: [CLIP_SIGMA * upscale_ratio(render, output), peak, 0.0, 0.0],
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halton_jitter_is_centred_and_covers_the_pixel() {
        assert_eq!(halton(1, 2), 0.5);
        assert_eq!(halton(2, 2), 0.25);
        assert!((halton(1, 3) - 1.0 / 3.0).abs() < 1e-6);
        let n = 8;
        let mean = (0..n).map(|i| jitter(i, n)).sum::<Vec2>() / n as f32;
        assert!(mean.length() < 0.1, "{mean}");
        for i in 0..64 {
            let j = jitter(i, 16);
            assert!(j.x.abs() < 0.5 && j.y.abs() < 0.5);
        }
        assert_eq!(jitter(3, 8), jitter(11, 8));
        assert_eq!(phase_count((1920, 1080), (1920, 1080)), 8);
        assert_eq!(phase_count((960, 540), (1920, 1080)), 32);
    }

    #[test]
    fn jitter_matrix_moves_the_image_by_pixels() {
        let m = jitter_matrix(Vec2::new(0.5, 0.25), (100, 50));
        let p = m * glam::Vec4::new(0.0, 0.0, 0.5, 2.0);
        // Half a pixel right is 0.01 in NDC, a quarter pixel down −0.01 (times w).
        assert!((p.x / p.w - 0.01).abs() < 1e-6 && (p.y / p.w + 0.01).abs() < 1e-6);
    }

    #[test]
    fn instances_match_by_mesh_and_order_when_the_list_changes() {
        use crate::handle::Slots;
        use crate::renderer::{MaterialKind, MeshKind};
        let mut meshes = Slots::<MeshKind, ()>::default();
        let (m1, m2) = (meshes.insert(()), meshes.insert(()));
        let material = Slots::<MaterialKind, ()>::default().insert(());
        let at = |mesh, x: f32| DrawInstance {
            mesh,
            material,
            transform: Mat4::from_translation(Vec3::new(x, 0.0, 0.0)),
        };
        let camera = Camera::look_at(Vec3::new(0.0, 2.0, 10.0), Vec3::ZERO, 0.8, 0.1, 1e4);
        let mut t = TemporalView::default();
        let mut moving = Vec::new();
        let none = std::collections::HashSet::new();
        let mut frame = |list: &[DrawInstance]| {
            t.begin(
                &camera,
                DVec3::ZERO,
                ((64, 32), (64, 32)),
                true,
                1.0,
                list,
                &none,
                &mut moving,
            );
            moving.iter().map(|m| m.1.current[3][0]).collect::<Vec<_>>()
        };
        frame(&[at(m1, 1.0), at(m1, 2.0), at(m2, 3.0)]);
        // The same list: nothing moves.
        assert!(frame(&[at(m1, 1.0), at(m1, 2.0), at(m2, 3.0)]).is_empty());
        // Reordered, one more and one moved: each matched with the previous instance of its
        // mesh with as many before it; the new one has no previous (not moving).
        let moved = frame(&[at(m2, 3.0), at(m1, 1.0), at(m1, 2.5), at(m1, 9.0)]);
        assert_eq!(moved, vec![2.5]);
        // Shorter, the same up to its end.
        assert!(frame(&[at(m2, 3.0), at(m1, 1.0)]).is_empty());
    }

    #[test]
    fn moving_instances_and_cuts() {
        use crate::handle::Slots;
        use crate::renderer::{MaterialKind, MeshKind};
        let mesh = Slots::<MeshKind, ()>::default().insert(());
        let material = Slots::<MaterialKind, ()>::default().insert(());
        let camera = Camera::look_at(Vec3::new(0.0, 2.0, 10.0), Vec3::ZERO, 0.8, 0.1, 1e4);
        let still = DrawInstance {
            mesh,
            material,
            transform: Mat4::from_translation(Vec3::new(5.0, 0.0, 0.0)),
        };
        let mut t = TemporalView::default();
        let mut moving = Vec::new();
        let none = std::collections::HashSet::new();
        let size = ((64, 32), (64, 32));
        let f = t.begin(
            &camera,
            DVec3::ZERO,
            size,
            true,
            1.0,
            &[still],
            &none,
            &mut moving,
        );
        assert!(moving.is_empty());
        assert_eq!(f.taa.jitter[3], 1.0, "no history yet");
        // The origin moves 3 m along x; the static instance's render transform moves back
        // by as much: still not moving. A second instance moves on its own.
        let origin = DVec3::new(3.0, 0.0, 0.0);
        let shifted = DrawInstance {
            transform: Mat4::from_translation(Vec3::new(2.0, 0.0, 0.0)),
            ..still
        };
        let f = t.begin(
            &camera,
            origin,
            size,
            true,
            1.0,
            &[shifted],
            &none,
            &mut moving,
        );
        assert!(moving.is_empty(), "{moving:?}");
        // The reprojection takes this frame's clip space to the previous: a world point.
        let world = DVec3::new(4.0, 1.0, -2.0);
        let aspect = 2.0;
        let cur = camera.view_projection(aspect) * (world - origin).as_vec3().extend(1.0);
        let prev = camera.view_projection(aspect) * world.as_vec3().extend(1.0);
        let back = Mat4::from_cols_array_2d(&f.velocity.reproject) * (cur / cur.w);
        assert!(
            ((back / back.w) - (prev / prev.w)).length() < 1e-4,
            "{back} {prev}"
        );
        let moved = DrawInstance {
            transform: Mat4::from_translation(Vec3::new(2.5, 0.0, 0.0)),
            ..still
        };
        t.begin(
            &camera,
            origin,
            size,
            true,
            1.0,
            &[moved],
            &none,
            &mut moving,
        );
        assert_eq!(moving.len(), 1);
        // Still again, but its mesh changed shape (a morph): drawn for its vertices' motion.
        t.begin(
            &camera,
            origin,
            size,
            true,
            1.0,
            &[moved],
            &none,
            &mut moving,
        );
        assert!(moving.is_empty());
        let morphed = std::collections::HashSet::from([mesh]);
        t.begin(
            &camera,
            origin,
            size,
            true,
            1.0,
            &[moved],
            &morphed,
            &mut moving,
        );
        assert_eq!(moving.len(), 1);
        assert_eq!(moving[0].1.current, moving[0].1.previous);
        // A jump of the camera is a cut.
        let far = Camera {
            position: Vec3::new(0.0, 2.0, 500.0),
            ..camera
        };
        let f = t.begin(&far, origin, size, true, 1.0, &[moved], &none, &mut moving);
        assert!(moving.is_empty());
        assert_eq!(f.velocity.reproject, Mat4::IDENTITY.to_cols_array_2d());
    }
}
