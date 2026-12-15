//! Animated material textures (`documentation/rendering/texture-animation.md`): the
//! materials uploaded with a [`TextureAnimation`] and the world clock that steps them.
//!
//! Every material carries a UV scale and offset per texture in its uniforms (identity for
//! the still ones, applied in the vertex shaders). Each frame the renderer asks
//! [`AnimatedMaterials::update`] which animated materials show another tile than the last
//! frame and rewrites only those 16 bytes; with no animated material nothing runs.

use glam::Vec4;
use opensh_assets::texanim::{IDENTITY, TexUnit, TextureAnimation};

use crate::MaterialHandle;

/// One animated material.
#[derive(Debug)]
struct Entry {
    material: MaterialHandle,
    animation: TextureAnimation,
    /// The transform in the material's uniforms.
    written: Vec4,
}

/// The animated materials and the clock they follow.
#[derive(Debug, Default)]
pub(crate) struct AnimatedMaterials {
    entries: Vec<Entry>,
    /// World clock (s) of the following frames.
    clock: f64,
}

impl AnimatedMaterials {
    /// Registers an uploaded material; its uniforms start at the identity transform.
    pub fn add(&mut self, material: MaterialHandle, animation: TextureAnimation) {
        self.entries.push(Entry {
            material,
            animation,
            written: IDENTITY,
        });
    }

    /// Forgets a removed material.
    pub fn remove(&mut self, material: MaterialHandle) {
        self.entries.retain(|e| e.material != material);
    }

    /// Sets the world clock of the following frames.
    pub fn set_clock(&mut self, seconds: f64) {
        self.clock = seconds;
    }

    /// The world clock in use.
    pub fn clock(&self) -> f64 {
        self.clock
    }

    /// Number of animated materials.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Calls `write(material, unit, transform)` for every material whose tile changed
    /// since the last call.
    pub fn update(&mut self, mut write: impl FnMut(MaterialHandle, TexUnit, Vec4)) {
        for e in &mut self.entries {
            let t = e.animation.uv_transform(self.clock);
            if t != e.written {
                write(e.material, e.animation.unit, t);
                e.written = t;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handle::Slots;
    use opensh_assets::texanim::PlayMode;

    fn flag() -> TextureAnimation {
        TextureAnimation {
            tiles: [2, 2],
            frames: 4,
            speed_per_ms: 0.001,
            mode: PlayMode::Loop,
            start_delay_ms: 0.0,
            reverse_delay_ms: 0.0,
            unit: TexUnit::Base,
        }
    }

    #[test]
    fn writes_only_when_the_tile_changes() {
        let mut slots: Slots<crate::renderer::MaterialKind, ()> = Slots::default();
        let h = slots.insert(());
        let mut a = AnimatedMaterials::default();
        a.add(h, flag());
        let mut writes = Vec::new();
        for t in [0.1, 0.2, 0.3, 1.1, 1.2, 2.5] {
            a.set_clock(t);
            a.update(|m, u, x| writes.push((m, u, x)));
        }
        let offsets: Vec<[f32; 2]> = writes.iter().map(|w| [w.2.z, w.2.w]).collect();
        assert_eq!(offsets, [[0.0, 0.0], [0.5, 0.0], [0.0, 0.5]]);
        assert!(writes.iter().all(|w| w.0 == h && w.1 == TexUnit::Base));
        a.remove(h);
        assert_eq!(a.len(), 0);
    }

    #[test]
    fn nothing_to_do_without_animated_materials() {
        let mut a = AnimatedMaterials::default();
        a.set_clock(12.5);
        let mut calls = 0;
        a.update(|_, _, _| calls += 1);
        assert_eq!(calls, 0);
    }
}
