//! Draw ordering and instancing (pure CPU logic).
//!
//! Opaque and masked draws are sorted by pipeline, material and mesh, and runs of the same
//! (pipeline, material, mesh) become one instanced draw. Blended draws are sorted back to
//! front by the distance of their origin to the eye and drawn one by one. Sorting is stable,
//! so equal input gives an identical draw order (determinism).

use std::ops::Range;

use glam::{Mat4, Vec3};

use crate::bounds::Aabb;
use crate::{MaterialHandle, MeshHandle};

/// Which part of the forward pass a draw belongs to (also the draw order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum PassKind {
    /// Alpha ignored.
    Opaque,
    /// Alpha-tested cut-out.
    Mask,
    /// Alpha-blended, after all depth-writing draws.
    Blend,
}

/// Everything that selects a render pipeline variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct PipelineKey {
    /// Pass part.
    pub pass: PassKind,
    /// No back-face culling.
    pub double_sided: bool,
}

/// One object to draw.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DrawItem {
    pub key: PipelineKey,
    pub material: MaterialHandle,
    pub mesh: MeshHandle,
    pub transform: Mat4,
    /// World bounds (the mesh's bounds through `transform`), for culling.
    pub bounds: Aabb,
    /// Drawn in the view (in its frustum and not too small).
    pub in_view: bool,
    /// May cast a shadow (opaque or masked, and not dropped for its size).
    pub casts: bool,
}

/// One draw call over a contiguous range of the instance array.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Batch {
    pub key: PipelineKey,
    pub material: MaterialHandle,
    pub mesh: MeshHandle,
    pub instances: Range<u32>,
}

/// The instance transforms in draw order and the batches indexing into them, rebuilt each
/// frame into the same lists: the view's batches first, then each shadow cascade's
/// (culled against that cascade), all in one instance array.
#[derive(Debug, Default)]
pub(crate) struct Batches {
    order: Vec<usize>,
    /// Instance transforms in draw order (the view's, then each cascade's).
    pub transforms: Vec<Mat4>,
    /// The view's draw calls over ranges of `transforms`.
    pub batches: Vec<Batch>,
    /// Each shadow cascade's draw calls (opaque and masked casters in its volume).
    pub shadow: Vec<Vec<Batch>>,
    /// The reflection pass's draw calls (opaque and masked instances in the mirrored
    /// view; `documentation/rendering/reflections.md`).
    pub reflection: Vec<Batch>,
    /// Nearby visible geometry for the camera's contact depth.
    pub contact: Vec<Batch>,
}

impl Batches {
    /// Orders `items` and groups those in view into [`Self::batches`], replacing the
    /// previous frame's lists (the cascades' lists are emptied).
    pub(crate) fn build(&mut self, items: &[DrawItem], eye: Vec3) {
        let Self {
            order,
            transforms,
            batches,
            shadow,
            reflection,
            contact,
        } = self;
        order.clear();
        order.extend(0..items.len());
        let dist = |i: usize| items[i].transform.w_axis.truncate().distance_squared(eye);
        order.sort_by(|&a, &b| {
            let (ia, ib) = (&items[a], &items[b]);
            ia.key.pass.cmp(&ib.key.pass).then_with(|| {
                if ia.key.pass == PassKind::Blend {
                    dist(b).total_cmp(&dist(a))
                } else {
                    (ia.key, ia.material, ia.mesh).cmp(&(ib.key, ib.material, ib.mesh))
                }
            })
        });
        transforms.clear();
        shadow.iter_mut().for_each(Vec::clear);
        reflection.clear();
        contact.clear();
        emit(order, items, transforms, batches, |it| it.in_view);
    }

    /// Include a margin beyond the 75 m fade for samples beside a receiver.
    pub(crate) fn build_contact(&mut self, items: &[DrawItem], eye: Vec3) {
        emit(
            &self.order,
            items,
            &mut self.transforms,
            &mut self.contact,
            |it| {
                it.in_view
                    && it.key.pass != PassKind::Blend
                    && !it.bounds.is_empty()
                    && eye
                        .clamp(it.bounds.min, it.bounds.max)
                        .distance_squared(eye)
                        < 80.0 * 80.0
            },
        );
    }

    /// Instances in the view's batches.
    pub(crate) fn batches_instances(&self) -> usize {
        self.batches.iter().map(|b| b.instances.len()).sum()
    }

    /// Groups the casters of each cascade (`keep(cascade, item)`) after the view's
    /// batches, in the order [`Self::build`] made. Returns the instances drawn into all
    /// cascades.
    pub(crate) fn build_shadows(
        &mut self,
        items: &[DrawItem],
        cascades: usize,
        keep: impl Fn(usize, &DrawItem) -> bool,
    ) -> u32 {
        let Self {
            order,
            transforms,
            shadow,
            ..
        } = self;
        if shadow.len() < cascades {
            shadow.resize_with(cascades, Vec::new);
        }
        let start = transforms.len();
        for (c, out) in shadow.iter_mut().enumerate().take(cascades) {
            emit(order, items, transforms, out, |it| {
                it.casts && it.key.pass != PassKind::Blend && keep(c, it)
            });
        }
        (transforms.len() - start) as u32
    }

    /// Groups the opaque and masked items the reflection pass draws (`keep`) after the
    /// view's and cascades' batches, in the order [`Self::build`] made. Items dropped for
    /// their size in the view (`casts` false) stay out. Returns the instances drawn.
    pub(crate) fn build_reflection(
        &mut self,
        items: &[DrawItem],
        keep: impl Fn(&DrawItem) -> bool,
    ) -> u32 {
        let Self {
            order,
            transforms,
            reflection,
            ..
        } = self;
        let start = transforms.len();
        emit(order, items, transforms, reflection, |it| {
            it.casts && it.key.pass != PassKind::Blend && keep(it)
        });
        (transforms.len() - start) as u32
    }
}

/// Appends the kept items, in `order`, to `transforms` and groups runs of equal
/// (pipeline, material, mesh) into `batches` (cleared first; blended draws stay single).
fn emit(
    order: &[usize],
    items: &[DrawItem],
    transforms: &mut Vec<Mat4>,
    batches: &mut Vec<Batch>,
    keep: impl Fn(&DrawItem) -> bool,
) {
    batches.clear();
    for &i in order {
        let it = &items[i];
        if !keep(it) {
            continue;
        }
        let n = transforms.len() as u32;
        transforms.push(it.transform);
        match batches.last_mut() {
            Some(b)
                if it.key.pass != PassKind::Blend
                    && b.key == it.key
                    && b.material == it.material
                    && b.mesh == it.mesh
                    && b.instances.end == n =>
            {
                b.instances.end = n + 1;
            }
            _ => batches.push(Batch {
                key: it.key,
                material: it.material,
                mesh: it.mesh,
                instances: n..n + 1,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handle::Slots;

    #[test]
    fn groups_and_orders() {
        let mut meshes: Slots<crate::MeshKind, ()> = Slots::default();
        let mut mats: Slots<crate::MaterialKind, ()> = Slots::default();
        let (m0, m1) = (meshes.insert(()), meshes.insert(()));
        let (a, b) = (mats.insert(()), mats.insert(()));
        let key = |pass| PipelineKey {
            pass,
            double_sided: false,
        };
        let item = |key, material, mesh, z: f32| DrawItem {
            key,
            material,
            mesh,
            transform: Mat4::from_translation(Vec3::new(0.0, 0.0, z)),
            bounds: Aabb::new(Vec3::new(-1.0, -1.0, z - 1.0), Vec3::new(1.0, 1.0, z + 1.0)),
            in_view: true,
            casts: true,
        };
        let items = [
            item(key(PassKind::Blend), b, m0, -1.0),
            item(key(PassKind::Opaque), a, m1, 0.0),
            item(key(PassKind::Blend), b, m0, -9.0),
            item(key(PassKind::Opaque), a, m0, 1.0),
            item(key(PassKind::Opaque), a, m1, 2.0),
            item(key(PassKind::Mask), a, m0, 3.0),
        ];
        let mut built = Batches::default();
        built.build(&items, Vec3::ZERO);
        let (t, batches) = (built.transforms, built.batches);
        assert_eq!(t.len(), 6);
        let summary: Vec<_> = batches
            .iter()
            .map(|b| (b.key.pass, b.mesh, b.instances.clone()))
            .collect();
        assert_eq!(
            summary,
            vec![
                (PassKind::Opaque, m0, 0..1),
                (PassKind::Opaque, m1, 1..3),
                (PassKind::Mask, m0, 3..4),
                (PassKind::Blend, m0, 4..5),
                (PassKind::Blend, m0, 5..6),
            ]
        );
        // Blended: far (z = −9) first.
        assert_eq!(t[4].w_axis.z, -9.0);
        // Opaque runs keep input order (stable).
        assert_eq!((t[1].w_axis.z, t[2].w_axis.z), (0.0, 2.0));
    }

    #[test]
    fn culled_items_are_left_out_and_cascades_follow_the_view() {
        let mut meshes: Slots<crate::MeshKind, ()> = Slots::default();
        let mut mats: Slots<crate::MaterialKind, ()> = Slots::default();
        let (m, a) = (meshes.insert(()), mats.insert(()));
        let key = PipelineKey {
            pass: PassKind::Opaque,
            double_sided: false,
        };
        let item = |z: f32, in_view| DrawItem {
            key,
            material: a,
            mesh: m,
            transform: Mat4::from_translation(Vec3::new(0.0, 0.0, z)),
            bounds: Aabb::new(Vec3::splat(z - 1.0), Vec3::splat(z + 1.0)),
            in_view,
            casts: true,
        };
        // Out of view between two in view: left out, the two in view join one draw.
        let items = [item(0.0, true), item(1.0, false), item(2.0, true)];
        let mut built = Batches::default();
        built.build(&items, Vec3::ZERO);
        assert_eq!(built.transforms.len(), 2);
        assert_eq!(built.batches.len(), 1);
        assert_eq!(built.batches[0].instances, 0..2);
        // Cascade 0 keeps the casters with z ≥ 1 (the one out of view too), cascade 1 none.
        let n = built.build_shadows(&items, 2, |c, it| c == 0 && it.bounds.max.z >= 2.0);
        assert_eq!(n, 2);
        assert_eq!(built.shadow[0].len(), 1);
        assert_eq!(built.shadow[0][0].instances, 2..4);
        assert!(built.shadow[1].is_empty());
        assert_eq!(built.transforms[2].w_axis.z, 1.0);
        // The reflection's draws follow the cascades'; a new frame clears them.
        let m = built.build_reflection(&items, |it| it.bounds.min.z < 0.5);
        assert_eq!(m, 2);
        assert_eq!(built.reflection.len(), 1);
        assert_eq!(built.reflection[0].instances.len(), 2);
        built.build(&items, Vec3::ZERO);
        assert!(built.reflection.is_empty());
    }
}
