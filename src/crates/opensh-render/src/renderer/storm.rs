//! The storm's inputs (`crate::storm`): lightning, the lens's drops, their textures.

use super::*;
use crate::storm::{LensDroplets, LightningFrame};
use glam::Vec3;

impl Renderer {
    /// Sets the lightning textures (the data's bolts and glows; layers addressed by
    /// [`crate::FlashSprite::texture`] in the given order). Uploads once.
    pub fn set_lightning_textures(&mut self, textures: &[TextureData]) {
        self.precip.set_flash_textures(&self.ctx, textures);
    }

    /// Sets (or with `None` clears) this frame's lightning flash: its sprites and its light
    /// on the scene and the clouds (`documentation/rendering/storm.md`, "Lightning"). Call
    /// it each frame; a flash lasts only while it is set. Drawn only under weather.
    pub fn set_lightning(&mut self, flash: Option<&LightningFrame<'_>>) {
        self.storm.sprites.clear();
        if let Some(f) = flash {
            self.storm
                .sprites
                .extend(f.sprites.iter().take(crate::storm::MAX_FLASH_SPRITES));
            self.weather.flash = f.light.max(Vec3::ZERO);
        } else {
            self.weather.flash = Vec3::ZERO;
        }
    }

    /// Sets the data's droplet normal map for the lens's drops (R, G: the shift through a
    /// drop around 0.5; A: where there is water, 1 without alpha). Uploads once.
    pub fn set_droplet_texture(&mut self, texture: &TextureData) {
        self.storm.droplets = Self::upload_data_texture_view(&self.ctx, texture);
        if let Some(t) = &self.targets {
            let bg = self.tonemap_bind_group(&t.hdr, t.bloom.as_ref().map(|b| &b.views[0]));
            self.targets.as_mut().expect("checked").tonemap_bind_group = bg;
        }
        self.compose.invalidate();
    }

    /// Sets (or with `None` clears) the water drops on the lens of every following main
    /// frame (`documentation/rendering/storm.md`, "Lens droplets"): an optic or the
    /// bridge camera, wet by rain or the sea (`wetness`, also 0). Spray coming near the eye
    /// adds its own water ([`Self::set_lens_spray_reach`]). Call it each frame with the
    /// clock; `None` where no lens is looked through.
    pub fn set_lens_droplets(&mut self, drops: Option<&LensDroplets>) {
        self.storm.lens = drops.copied();
    }

    /// Sets how near spray must come to the eye to wet the lens (the data's proximity
    /// distances; [`crate::LensSprayReach::DEFAULT`] until set).
    pub fn set_lens_spray_reach(&mut self, reach: crate::LensSprayReach) {
        self.storm.lens_reach = reach;
    }
}
