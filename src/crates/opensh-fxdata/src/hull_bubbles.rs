//! The boats' hull bubbles from the data (`documentation/rendering/propeller-wash.md`, "Hull
//! bubbles"; format: `notes/formats/controllers/dat-effects.md`, "Torpedo bubbles", "Hull"):
//! the nodes of a boat's model that carry a `ParticleGenerator` seen under water
//! (`VisibleUnderWater` `Under`), along the casing and the tower. Every boat of the three
//! sets has them (15 to 17 a model); the packs' other submersibles none.
//!
//! [`read`] takes a class's nodes from its model and registers their generators with the
//! hull sprays ([`crate::ship_spray::HullSprayBook`], as the packs' stream sets are); the
//! game hands the renderer each node's place every frame
//! (`opensh_render::Renderer::set_hull_bubbles`).

use glam::{Quat, Vec3};
use opensh_assets::frame::UNIT_METRES;
use opensh_assets::particle_gen::{self, ParticleGen};
use opensh_vfs::Vfs;

/// One bubble node of a boat's model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BubbleNode {
    /// The node's place and turn in the model (engine frame, the waterline lift taken off).
    pub position: Vec3,
    pub rotation: Quat,
    /// Its generator in the set.
    pub emitter: u16,
}

/// A class's hull bubbles: its generators as a registered hull spray and its nodes.
#[derive(Debug, Clone, PartialEq)]
pub struct BubbleSet {
    pub spray: opensh_render::HullSprayId,
    pub nodes: Vec<BubbleNode>,
}

/// The renderer's emitter of a hull bubble generator `p` (its bitmaps' sprites registered
/// with `sprite`): the data's values in metres and seconds as the data effects read them
/// (`crate::data_effects::data_bitmap`), but the bubbles' speeds in metres a second as the
/// data has them (*our reading*, as the torpedo trails' bubbles,
/// `crate::torpedo_bubbles::bubble_speeds`: in the data's 10 m unit they shot up 1 m/s at
/// once). No speed or height window: the data gives none (`RunMode` 1 repeats).
pub fn emitter(
    p: &ParticleGen,
    sprite: &mut dyn FnMut(&particle_gen::GenBitmap) -> Option<u16>,
) -> opensh_render::HullEmitter {
    let bitmaps = p
        .bitmaps
        .iter()
        .map(|b| {
            let mut out = crate::data_effects::data_bitmap(b, &p.global, sprite(b));
            out.full_density = !p.density_modifier;
            out.speed /= UNIT_METRES;
            out.speed_variation /= UNIT_METRES;
            out
        })
        .collect();
    opensh_render::HullEmitter {
        part: opensh_render::HullPart::Stern,
        radius: p.emission_area[0] * UNIT_METRES,
        cone: p.emission_area[1].to_radians(),
        life: if p.life_time > 0.0 { p.life_time } else { 1.0 },
        bitmaps,
        ..opensh_render::HullEmitter::default()
    }
}

/// Reads the hull bubble nodes of the boat whose model is `dat_path`: every
/// `ParticleGenerator` of the model on a node seen under water. Equal generators are
/// registered once (a set holds a model's two or three kinds). `None` without any.
pub fn read(
    vfs: &Vfs,
    dat_path: &str,
    book: &mut crate::ship_spray::HullSprayBook,
) -> Option<BubbleSet> {
    let dat = opensh_assets::shared::unit_scene(vfs, dat_path).ok()?;
    let lift = opensh_assets::unit::waterline_lift(&dat);
    let mut emitters: Vec<opensh_render::HullEmitter> = Vec::new();
    let mut nodes = Vec::new();
    for c in dat
        .controllers
        .iter()
        .filter(|c| c.class == "ParticleGenerator")
    {
        if !particle_gen::under_water(&dat, c.target) {
            continue;
        }
        let Some(p) = ParticleGen::of_controller(c) else {
            continue;
        };
        let Some(world) = crate::ship_spray::node_world(&dat, &dat, c.target) else {
            continue;
        };
        let e = emitter(&p, &mut |b| {
            let mode = crate::data_effects::sprite_mode(b);
            b.material
                .and_then(|m| book.sprite(vfs, &dat, dat_path, m, mode))
        });
        let index = match emitters.iter().position(|x| *x == e) {
            Some(i) => i,
            None => {
                emitters.push(e);
                emitters.len() - 1
            }
        };
        let (_, rotation, translation) = world.to_scale_rotation_translation();
        nodes.push(BubbleNode {
            position: translation - Vec3::Y * lift,
            rotation,
            emitter: index as u16,
        });
    }
    tracing::debug!(
        "hull bubbles of {dat_path}: {} nodes, {} generators",
        nodes.len(),
        emitters.len()
    );
    if nodes.is_empty() {
        return None;
    }
    let spray = book.add_set(opensh_render::HullSpray { emitters })?;
    Some(BubbleSet { spray, nodes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensh_assets::particle_gen::{GenBitmap, GlobalScale};

    #[test]
    fn a_node_generator_becomes_an_emitter_in_metres() {
        // The VIIC's casing generator: 0.01 wide, 0.1 up, life 2 × 1.5, rate 20 × 0.8.
        let p = ParticleGen {
            life_time: 10.0,
            run_mode: 1,
            emission_area: [0.05, 2.0],
            global: GlobalScale {
                life: 1.5,
                density: 0.8,
                ..GlobalScale::default()
            },
            bitmaps: vec![GenBitmap {
                max_particles: 20,
                life: [2.0, 0.0],
                rate: 20.0,
                size: 0.01,
                direction: Vec3::Y,
                speed: 0.1,
                weight: -0.2,
                opacity: 0.9,
                ..GenBitmap::default()
            }],
            ..ParticleGen::default()
        };
        let e = emitter(&p, &mut |_| None);
        let b = &e.bitmaps[0];
        assert!((b.size - 0.1).abs() < 1e-6, "0.1 m bubbles: {}", b.size);
        assert!((b.speed - 0.1).abs() < 1e-6, "0.1 m/s: {}", b.speed);
        assert!((b.life - 3.0).abs() < 1e-6 && (b.rate - 16.0).abs() < 1e-5);
        assert!((e.radius - 0.5).abs() < 1e-6 && e.life == 10.0);
        assert!(e.speeds.is_none() && e.heights.is_none());
    }
}
