//! Draw ordering and instancing (pure CPU logic).
//!
//! Opaque and masked draws are sorted by pipeline, material and mesh, and runs of the same
//! (pipeline, material, mesh) become one instanced draw. Blended draws are sorted back to
//! front by the distance of their origin to the eye and drawn one by one. Sorting is stable,
//! so equal input gives an identical draw order (determinism).

use std::ops::Range;

use glam::{Mat4, Vec3};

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
/// frame into the same lists ([`Batches::build`]).
#[derive(Debug, Default)]
pub(crate) struct Batches {
    order: Vec<usize>,
    /// Instance transforms in draw order.
    pub transforms: Vec<Mat4>,
    /// Draw calls over ranges of `transforms`.
    pub batches: Vec<Batch>,
}

impl Batches {
    /// Orders `items` and groups them, replacing the previous frame's lists.
    pub(crate) fn build(&mut self, items: &[DrawItem], eye: Vec3) {
        let Self {
            order,
            transforms,
            batches,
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
        batches.clear();
        for &i in order.iter() {
            let it = &items[i];
            let n = transforms.len() as u32;
            transforms.push(it.transform);
            match batches.last_mut() {
                Some(b)
                    if it.key.pass != PassKind::Blend
                        && b.key == it.key
                        && b.material == it.material
                        && b.mesh == it.mesh =>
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
        let at = |z: f32| Mat4::from_translation(Vec3::new(0.0, 0.0, z));
        let items = [
            DrawItem {
                key: key(PassKind::Blend),
                material: b,
                mesh: m0,
                transform: at(-1.0),
            },
            DrawItem {
                key: key(PassKind::Opaque),
                material: a,
                mesh: m1,
                transform: at(0.0),
            },
            DrawItem {
                key: key(PassKind::Blend),
                material: b,
                mesh: m0,
                transform: at(-9.0),
            },
            DrawItem {
                key: key(PassKind::Opaque),
                material: a,
                mesh: m0,
                transform: at(1.0),
            },
            DrawItem {
                key: key(PassKind::Opaque),
                material: a,
                mesh: m1,
                transform: at(2.0),
            },
            DrawItem {
                key: key(PassKind::Mask),
                material: a,
                mesh: m0,
                transform: at(3.0),
            },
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
}
