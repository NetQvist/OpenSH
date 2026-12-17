//! The bubbles rising off a boat's hull under water (`documentation/rendering/
//! propeller-wash.md`, "Hull bubbles"; format: `notes/formats/controllers/dat-effects.md`,
//! "Torpedo bubbles", "Hull"): the boats' models carry nodes along the casing whose
//! `ParticleGenerator` (`RunMode` 1, `VisibleUnderWater` `Under`) lets single small bubbles
//! rise from them. The game registers each class's generators with the hull sprays
//! ([`crate::Renderer::set_hull_sprays`]) and hands their nodes every frame
//! ([`crate::Renderer::set_hull_bubbles`]).
//!
//! Stateless like the other hull effects: each node emits continuously on a lattice of the
//! simulation time ([`super::data_effect::emit_along`]); a bubble starts where its node was
//! at its birth (the data's `InertiaCoef` 0: left in the water as the boat moves on), rises
//! by the data's speed and weight and is kept under the sea (gone within a metre below the
//! surface; a node above the sea shows nothing).

use glam::{Mat3, Quat, Vec3};

use super::data_effect::{self, DataBitmap};
use super::hull_spray::{HullSprayId, HullSprays, SprayFrame};
use super::particles::{Particle, ParticleGroups};
use super::sprites::SpriteLayer;

/// One hull bubble node this frame ([`crate::Renderer::set_hull_bubbles`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HullBubble {
    /// The registered set (a [`crate::HullSpray`] of the classes' hull sprays) and the
    /// generator in it.
    pub spray: HullSprayId,
    pub emitter: u16,
    /// The node now (render frame).
    pub position: Vec3,
    /// The node's frame (the data's directions and its emission disc) → render frame.
    pub basis: Mat3,
    /// The hull's velocity (render frame, m/s): the bubbles stay where the water was.
    pub velocity: Vec3,
    /// Picks the random variation (fixed per node).
    pub seed: u32,
}

impl HullBubble {
    fn ok(&self) -> bool {
        self.position.is_finite() && self.basis.is_finite() && self.velocity.is_finite()
    }
}

/// Farthest node drawn (m; *our choice*: the 0.1 m bubbles are under a pixel beyond, and
/// the water hides them long before).
pub const RANGE: f32 = 250.0;
/// Most particles of all hull bubbles in a frame (*our choice*; the nearest nodes first).
const BUDGET: usize = 6_000;
/// Narrowest sprite (pixels; wider and as much fainter below it, as the hull streams').
const PIXELS_MIN: f32 = 1.5;

/// Particles drawn this frame by the hull bubbles (counts for the report).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct BubbleCount {
    pub nodes: u32,
    pub particles: u32,
}

/// The particles of every hull bubble node within [`RANGE`] as one particle group into
/// `out`; `near` is a reused working list.
pub(crate) fn bubbles(
    list: &[HullBubble],
    data: &HullSprays,
    frame: SprayFrame<'_>,
    out: &mut ParticleGroups,
    near: &mut Vec<(usize, f32)>,
) -> BubbleCount {
    let mut count = BubbleCount::default();
    near.clear();
    near.extend(list.iter().enumerate().filter_map(|(i, b)| {
        let d = b.position.distance(frame.camera);
        (b.ok() && d < RANGE).then_some((i, d))
    }));
    near.sort_unstable_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    let group = out.start();
    for &(i, _) in near.iter() {
        if group.len() >= BUDGET {
            break;
        }
        let before = group.len();
        node(&list[i], data, frame, group);
        count.nodes += u32::from(group.len() > before);
    }
    count.particles = group.len() as u32;
    out.finish();
    count
}

/// The bubbles of node `b`.
fn node(b: &HullBubble, data: &HullSprays, frame: SprayFrame<'_>, out: &mut Vec<Particle>) {
    let Some(e) = data
        .sprays
        .get(usize::from(b.spray.0))
        .and_then(|set| set.emitters.get(usize::from(b.emitter)))
    else {
        return;
    };
    let surface = (frame.surface)(b.position.x, b.position.z);
    let path = |a: f32| b.position - b.velocity * a;
    let along = data_effect::Along {
        now: frame.time,
        // Running all along (`RunMode` 1 repeats; the data gives no window): a node above
        // the sea makes bubbles that are never seen.
        start: f64::NEG_INFINITY,
        path: &path,
        rotation: Quat::from_mat3(&b.basis),
        seed: b.seed ^ 0x6875_6c62,
        density: frame.density,
        wind: Vec3::ZERO,
        ceiling: Some(surface),
        under_water: true,
        split: 1,
        // Small-scale mixing beside the casing, metres per square root second.
        spread: 0.19,
    };
    let layer = |d: &DataBitmap| {
        d.sprite
            .and_then(|s| data.layers.get(usize::from(s)).copied())
            .unwrap_or(SpriteLayer::Bubble)
    };
    let start = out.len();
    data_effect::emit_along(
        u32::from(b.emitter),
        Vec3::ZERO,
        e.radius,
        e.cone,
        &e.bitmaps,
        &layer,
        &along,
        out,
    );
    for p in &mut out[start..] {
        // Single gas bubble. The shader resolves the reflecting rim over the
        // generator's bitmap, including when a pack supplies opaque corners.
        p.forward = -1.0;
        let dist = p.pos.distance(frame.camera);
        let floor = PIXELS_MIN * frame.per_px.max(1e-5) * dist.max(1.0);
        if p.size < floor {
            p.opacity *= (p.size / floor).powi(2);
            p.size = floor;
        }
    }
    // Faded to nothing by the pixel floor: dropped (the earlier groups' particles kept).
    let mut kept = start;
    for i in start..out.len() {
        if out[i].opacity > 2e-3 {
            out.swap(kept, i);
            kept += 1;
        }
    }
    out.truncate(kept);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::{HullEmitter, HullPart, HullSpray};

    /// A node generator like the data's: one bitmap of 0.1 m bubbles, 3 s life, 20 alive at
    /// most, rising.
    fn data() -> HullSprays {
        let bitmap = DataBitmap {
            max: 20,
            life: 3.0,
            rate: 16.0,
            size: 0.1,
            direction: Vec3::Y,
            speed: 0.1,
            weight: -0.2,
            opacity: 0.9,
            ..DataBitmap::default()
        };
        HullSprays {
            sprays: vec![HullSpray {
                emitters: vec![HullEmitter {
                    part: HullPart::Stern,
                    life: 10.0,
                    radius: 0.5,
                    cone: 0.03,
                    bitmaps: vec![bitmap],
                    ..HullEmitter::default()
                }],
            }],
            layers: Vec::new(),
        }
    }

    fn at(y: f32, velocity: Vec3, time: f64) -> Vec<Particle> {
        let sea = |_: f32, _: f32| 0.0;
        let frame = SprayFrame {
            time,
            density: 1.0,
            tint: Vec3::ONE,
            wind: Vec3::ZERO,
            camera: Vec3::new(10.0, -10.0, 0.0),
            per_px: 1e-3,
            sea: true,
            surface: &sea,
        };
        let node = HullBubble {
            spray: HullSprayId(0),
            emitter: 0,
            position: Vec3::new(0.0, y, 0.0),
            basis: Mat3::IDENTITY,
            velocity,
            seed: 9,
        };
        let mut out = ParticleGroups::default();
        bubbles(&[node], &data(), frame, &mut out, &mut Vec::new());
        out.as_slice().iter().flatten().copied().collect()
    }

    #[test]
    fn rising_bubbles_expand_more_in_shallow_water() {
        let shallow = at(-12.0, Vec3::ZERO, 50.0);
        let deep = at(-60.0, Vec3::ZERO, 50.0);
        assert_eq!(shallow.len(), deep.len());
        let mut risen = 0;
        for (a, b) in shallow.iter().zip(&deep) {
            if a.pos.y > -10.0 {
                assert!(a.size > b.size && b.size > 0.1);
                risen += 1;
            }
        }
        assert!(risen > 0);
    }

    #[test]
    fn bubbles_rise_off_a_dived_node_and_stay_under_the_sea() {
        let p = at(-12.0, Vec3::ZERO, 50.0);
        // At most 20 alive (the data's cap), all under the sea, risen from the node.
        assert!((10..=20).contains(&p.len()), "{}", p.len());
        assert!(p.iter().all(|q| q.pos.y <= 0.0 && q.pos.y >= -12.6));
        assert!(p.iter().any(|q| q.pos.y > -10.0));
        // Under way the bubbles are left behind the node (the boat runs along −z).
        let moving = at(-12.0, Vec3::new(0.0, 0.0, -4.0), 50.0);
        let mean = moving.iter().map(|q| q.pos.z).sum::<f32>() / moving.len() as f32;
        assert!(mean > 2.0, "{mean}");
        // A node out of the sea shows none.
        assert!(at(1.0, Vec3::ZERO, 50.0).is_empty());
        // The same moment gives the same bubbles.
        let again = at(-12.0, Vec3::ZERO, 50.0);
        assert!(p.iter().zip(&again).all(|(a, b)| a.pos == b.pos));
    }
}
