//! Animated material textures (`documentation/rendering/texture-animation.md`): the
//! materials uploaded with a [`TextureAnimation`] and the world clock that steps them.
//!
//! Every material carries a UV scale and offset per texture in its uniforms (identity for
//! the still ones, applied in the vertex shaders). Each frame the renderer asks
//! [`AnimatedMaterials::update`] which animated materials show another tile than the last
//! frame and rewrites only those 16 bytes; with no animated material nothing runs.

use glam::Vec4;
use opensh_assets::texanim::{TexUnit, TextureAnimation};

use crate::MaterialHandle;

/// Which tile transform of a material's uniforms an animation steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    /// The base texture's (`uv0`).
    Base,
    /// The light map's (`uv1`).
    Second,
    /// The caustics picture's frame (`caustic_tile`; `opensh_assets::caustics`).
    Caustics,
}

impl From<TexUnit> for Slot {
    fn from(unit: TexUnit) -> Self {
        match unit {
            TexUnit::Base => Slot::Base,
            TexUnit::Second => Slot::Second,
        }
    }
}

/// One animated material.
#[derive(Debug)]
struct Entry {
    material: MaterialHandle,
    animation: TextureAnimation,
    slot: Slot,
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
    /// Registers an uploaded material whose `slot` follows `animation`; its uniforms
    /// start at `written`.
    pub fn add(
        &mut self,
        material: MaterialHandle,
        animation: TextureAnimation,
        slot: Slot,
        written: Vec4,
    ) {
        self.entries.push(Entry {
            material,
            animation,
            slot,
            written,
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

    /// Calls `write(material, slot, transform)` for every material whose tile changed
    /// since the last call. A material's texture shifts by whole tiles
    /// (`TextureAnimation::uv_transform`; the model builder animates only meshes laid out
    /// on one tile, so a whole picture is never shifted); the caustics picture's band is
    /// also scaled into view (`TextureAnimation::sheet_transform`). The tiles follow the
    /// clock evenly however long it runs.
    pub fn update(&mut self, mut write: impl FnMut(MaterialHandle, Slot, Vec4)) {
        for e in &mut self.entries {
            let t = match e.slot {
                Slot::Caustics => e.animation.sheet_transform(self.clock),
                Slot::Base | Slot::Second => e.animation.uv_transform(self.clock),
            };
            if t != e.written {
                write(e.material, e.slot, t);
                e.written = t;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handle::Slots;
    use opensh_assets::texanim::{IDENTITY, PlayMode};

    fn flag() -> TextureAnimation {
        TextureAnimation {
            tiles: [2, 2],
            frames: 4,
            speed: 1.0,
            mode: PlayMode::Loop,
            start_delay_s: 0.0,
            reverse_delay_s: 0.0,
            unit: TexUnit::Base,
        }
    }

    #[test]
    fn writes_only_when_the_tile_changes() {
        let mut slots: Slots<crate::renderer::MaterialKind, ()> = Slots::default();
        let h = slots.insert(());
        let mut a = AnimatedMaterials::default();
        a.add(h, flag(), Slot::Base, IDENTITY);
        let mut writes = Vec::new();
        for t in [0.1, 0.2, 0.3, 1.1, 1.2, 2.5] {
            a.set_clock(t);
            a.update(|m, u, x| writes.push((m, u, x)));
        }
        // The first tile is the identity shift: nothing to write until the second.
        let offsets: Vec<[f32; 2]> = writes.iter().map(|w| [w.2.z, w.2.w]).collect();
        assert_eq!(offsets, [[0.5, 0.0], [0.0, 0.5]]);
        // Translation only: the scale stays 1.
        assert!(writes.iter().all(|w| w.2.x == 1.0 && w.2.y == 1.0));
        assert!(writes.iter().all(|w| w.0 == h && w.1 == Slot::Base));
        a.remove(h);
        assert_eq!(a.len(), 0);
    }

    /// Two months into the game a sheet still writes one tile a second, in order.
    #[test]
    fn long_clocks_step_evenly() {
        let mut slots: Slots<crate::renderer::MaterialKind, ()> = Slots::default();
        let h = slots.insert(());
        let mut a = AnimatedMaterials::default();
        a.add(h, flag(), Slot::Base, IDENTITY);
        let start = f64::from(61 * 86_400);
        let mut writes = Vec::new();
        for k in 0..40 {
            a.set_clock(start + f64::from(k) * 0.25 + 0.1);
            a.update(|_, _, x| writes.push([x.z, x.w]));
        }
        // Ten seconds: tiles 1, 2, 3, 0, … (the first, tile 0, is already written).
        let tile = |k: usize| [[0.0, 0.0], [0.5, 0.0], [0.0, 0.5], [0.5, 0.5]][k % 4];
        let want: Vec<[f32; 2]> = (1..10).map(tile).collect();
        assert_eq!(writes, want);
    }

    /// A caustics flip-book steps its frame band at the controller's rate, starting from
    /// the first frame written at upload.
    #[test]
    fn caustics_step_their_frames() {
        let mut slots: Slots<crate::renderer::MaterialKind, ()> = Slots::default();
        let h = slots.insert(());
        let c = opensh_assets::caustics::Caustics {
            scale: [0.0, -0.5, 1.0],
            offset_y: 0.5,
            fps: 16.0,
        };
        let book = c.flip_book();
        let mut a = AnimatedMaterials::default();
        a.add(h, book, Slot::Caustics, book.sheet_transform(0.0));
        let mut writes = Vec::new();
        for t in [0.01, 0.07, 0.13, 0.2, 0.26] {
            a.set_clock(t);
            a.update(|m, s, x| writes.push((m, s, x.w)));
        }
        assert_eq!(
            writes,
            [
                (h, Slot::Caustics, 0.25),
                (h, Slot::Caustics, 0.5),
                (h, Slot::Caustics, 0.75),
                (h, Slot::Caustics, 0.0)
            ]
        );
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
