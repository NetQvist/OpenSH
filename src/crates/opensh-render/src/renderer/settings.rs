//! Quality settings and looks of the renderer: shadows, bloom, exposure, ocean, terrain,
//! effects and weather settings, sprites and cloud maps, GPU timing and frame counters.

use super::*;

impl Renderer {
    /// Sun shadow settings in use (clamped to what is supported).
    pub fn shadow_settings(&self) -> ShadowSettings {
        self.shadow.settings()
    }

    /// Changes the sun shadow quality; reallocates the shadow map when its size or cascade
    /// count changes.
    pub fn set_shadow_settings(&mut self, settings: ShadowSettings) {
        if self.shadow.set_settings(&self.ctx.device, settings) {
            self.rebuild_frame_bind_group();
        }
    }

    pub(super) fn rebuild_frame_bind_group(&mut self) {
        self.frame_bind_group = Self::frame_bind_group(
            &self.ctx.device,
            self.forward.frame_layout(),
            &self.frame_buffer,
            &self.shadow,
            &self.sky_luts,
            (
                &self.cloud_map,
                &self.cloud_wipe,
                &self.caustics_texture,
                &self.cloud_sampler,
                &self.cloud_thin,
            ),
            (
                &self.sky_textures,
                &self.mark_textures,
                self.clouds.volume_views(),
            ),
        );
        self.reflection_frame_bind_group = Self::frame_bind_group(
            &self.ctx.device,
            self.forward.frame_layout(),
            self.reflection.frame_buffer(),
            &self.shadow,
            &self.sky_luts,
            (
                &self.cloud_map,
                &self.cloud_wipe,
                &self.caustics_texture,
                &self.cloud_sampler,
                &self.cloud_thin,
            ),
            (
                &self.sky_textures,
                &self.mark_textures,
                self.clouds.volume_views(),
            ),
        );
    }

    pub(super) fn frame_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        frame_buffer: &wgpu::Buffer,
        shadow: &ShadowPass,
        sky: &SkyLuts,
        (clouds, wipe, caustics, cloud_sampler, thin): (
            &wgpu::TextureView,
            &wgpu::TextureView,
            &wgpu::TextureView,
            &wgpu::Sampler,
            &wgpu::TextureView,
        ),
        (data_sky, marks, (cloud_shadow, cloud_pano)): (
            &SkyTextures,
            &MarkTextures,
            (&wgpu::TextureView, &wgpu::TextureView),
        ),
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: frame_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(shadow.array_view()),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(shadow.sampler()),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&sky.transmittance),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&sky.multi_scattering),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&sky.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(clouds),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::Sampler(cloud_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(&data_sky.picture),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: wgpu::BindingResource::TextureView(thin),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: wgpu::BindingResource::Sampler(&data_sky.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: wgpu::BindingResource::TextureView(&marks.masks),
                },
                wgpu::BindGroupEntry {
                    binding: 12,
                    resource: wgpu::BindingResource::TextureView(&marks.dirt),
                },
                wgpu::BindGroupEntry {
                    binding: 13,
                    resource: wgpu::BindingResource::Sampler(&marks.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 14,
                    resource: wgpu::BindingResource::TextureView(wipe),
                },
                wgpu::BindGroupEntry {
                    binding: 15,
                    resource: wgpu::BindingResource::TextureView(caustics),
                },
                wgpu::BindGroupEntry {
                    binding: 16,
                    resource: wgpu::BindingResource::TextureView(cloud_shadow),
                },
                wgpu::BindGroupEntry {
                    binding: 17,
                    resource: wgpu::BindingResource::TextureView(cloud_pano),
                },
            ],
        })
    }

    /// Bloom settings in use.
    pub fn bloom_settings(&self) -> BloomSettings {
        self.bloom
    }

    /// Changes the bloom; the chain is rebuilt on the next frame when its level count
    /// changes.
    pub fn set_bloom_settings(&mut self, settings: BloomSettings) {
        self.bloom = settings;
    }

    /// Blurs the 3D scene (not the interface layer or overlay) by this radius in pixels
    /// (0 = off): the periscope view in motion.
    pub fn set_scene_blur(&mut self, radius: f32) {
        self.scene_blur = radius.max(0.0);
    }

    /// The scene's blur radius in pixels set for this frame ([`Self::set_scene_blur`]).
    pub fn scene_blur(&self) -> f32 {
        self.scene_blur
    }

    /// Darkens the main view's 3D picture toward black by this share (0 = none, 1 = black;
    /// clamped), under the interface layer and overlay: the fade of a near blast. Set it
    /// every frame.
    pub fn set_screen_fade(&mut self, share: f32) {
        self.screen_fade = if share.is_finite() {
            share.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    /// Ease very dark water in the main view, leaving the meter and secondary views alone.
    pub fn set_underwater_visibility(&mut self, enabled: bool) {
        self.underwater_visibility = enabled;
    }

    /// Whether an opaque full-screen page hides the main view's 3D scene (a map): the
    /// main frames then draw only the interface layer and overlay over black, with no 3D
    /// preparation or passes (secondary views are drawn as usual); the auto-exposure keeps
    /// its value meanwhile. Set it every frame.
    pub fn set_world_hidden(&mut self, hidden: bool) {
        self.world_hidden = hidden;
    }

    /// The local tone step in use (default [`crate::LocalTone::DEFAULT`]).
    pub fn local_tone(&self) -> crate::LocalTone {
        self.local_tone
    }

    /// Changes the local tone step ([`crate::LocalTone`]; [`crate::LocalTone::OFF`] turns it
    /// off).
    pub fn set_local_tone(&mut self, tone: crate::LocalTone) {
        let finite = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        self.local_tone = crate::LocalTone {
            strength: finite(tone.strength).min(1.0),
            dark_dead_ev: finite(tone.dark_dead_ev),
            bright_dead_ev: finite(tone.bright_dead_ev),
            max_ev: finite(tone.max_ev),
        };
    }

    /// Exposure settings in use (sanitized; `Manual` if auto-exposure is unsupported).
    pub fn exposure_settings(&self) -> ExposureSettings {
        self.exposure
    }

    /// Changes the exposure control (default: [`ExposureSettings::default`], auto). Without
    /// compute shaders on the adapter, auto falls back to manual with a warning. Switching
    /// the mode forgets the adapted exposure (the next auto frame snaps).
    pub fn set_exposure_settings(&mut self, settings: ExposureSettings) {
        let mut s = settings.sanitized();
        if s.is_auto() && !self.exposure_pass.supported() {
            tracing::warn!("auto-exposure needs compute shaders; using manual exposure");
            s.mode = crate::exposure::ExposureMode::Manual;
        }
        if s.mode != self.exposure.mode {
            self.exposure_pass.reset(&self.ctx.queue);
        }
        self.exposure = s;
    }

    /// Forgets the adapted exposure, so the next auto frame snaps to its target (after a
    /// cut or a scene change).
    pub fn reset_exposure(&mut self) {
        self.exposure_pass.reset(&self.ctx.queue);
    }

    /// The auto-exposure state after the last frame (blocking GPU readback: for tests and
    /// tools, not per frame). `None` in manual mode or before the first auto frame. The
    /// values are for the scene's own radiance: an under-water frame's pre-exposure
    /// (`UnderwaterLook::eye_gain`), which the state on the GPU counts from, is taken out.
    pub fn read_exposure(&self) -> Result<Option<ExposureReading>, RenderError> {
        if !self.exposure.is_auto() {
            return Ok(None);
        }
        let state = self.exposure_pass.read(&self.ctx.device, &self.ctx.queue)?;
        Ok(state.map(|s| s.rebased(-self.metered_eye_gain.log2())))
    }

    /// Ocean quality in use.
    pub fn ocean_settings(&self) -> OceanSettings {
        self.ocean.settings()
    }

    /// Changes the ocean quality (clamped; the grid is rebuilt on the next frame).
    pub fn set_ocean_settings(&mut self, settings: OceanSettings) {
        self.ocean.set_settings(settings);
    }

    /// The data's whitecap foam constants in use.
    pub fn whitecap_foam(&self) -> crate::WhitecapFoam {
        self.ocean.whitecap()
    }

    /// Sets how the sea's whitecaps build and look from the data's `EnvSim.SeaFoam`
    /// (clamped; `documentation/rendering/ocean/shading.md`, "Whitecaps"); kept until changed.
    pub fn set_whitecap_foam(&mut self, foam: crate::WhitecapFoam) {
        self.ocean.set_whitecap(foam);
    }

    /// Water colours and reflectance in use.
    pub fn water_look(&self) -> WaterLook {
        self.ocean.look()
    }

    /// Sets the sea's colours and reflectance (clamped; `documentation/rendering/ocean/water-look.md`,
    /// "Ocean", "Water look"); kept until changed. The game sets them from the data's
    /// environment tables as the sun moves.
    pub fn set_water_look(&mut self, look: WaterLook) {
        // The fog takes the haze colour's hue (`weather::haze_light`).
        self.weather.haze = Some(look.haze);
        // Outdoor models' fill light takes the ambient colour's hue (`weather::fill_hue`).
        self.weather.ambient = Some(look.ambient);
        // A low sun takes the sunlight colour's hue (`weather::low_sun_hue`).
        self.weather.sun_light = Some(look.sun);
        // The cloud deck takes the cloud colour's hue (`weather::cloud_hue`).
        self.weather.clouds = Some(look.clouds);
        self.ocean.set_look(look);
    }

    /// Texel format of the ocean grids on the GPU (`Rgba32Float` when the adapter filters
    /// it, else `Rgba16Float`).
    pub fn ocean_texture_format(&self) -> wgpu::TextureFormat {
        self.ocean.texture_format()
    }

    /// Sets the terrain's ground textures and type table (replaces the flat default).
    pub fn set_terrain_look(&mut self, look: &TerrainLook) -> Result<(), RenderError> {
        self.terrain
            .set_look(&self.ctx.device, &self.ctx.queue, look)
            .map_err(RenderError::from)
    }

    /// Terrain quality in use.
    pub fn terrain_settings(&self) -> TerrainSettings {
        self.terrain.settings()
    }

    /// Changes the terrain quality (clamped).
    pub fn set_terrain_settings(&mut self, settings: TerrainSettings) {
        self.terrain.set_settings(&self.ctx.queue, settings);
    }

    /// Effects quality in use.
    pub fn effects_settings(&self) -> EffectsSettings {
        self.effects_settings
    }

    /// Changes the effects quality (clamped). [`EffectsSettings::OFF`] draws frames exactly
    /// as without effects.
    pub fn set_effects_settings(&mut self, settings: EffectsSettings) {
        self.effects_settings = settings.sanitized();
    }

    /// Sets how funnel smoke looks (the data's funnel smoke generator; sanitised), kept
    /// until changed.
    pub fn set_funnel_smoke(&mut self, look: crate::effects::FunnelSmokeLook) {
        self.effects.funnel = look.sanitized();
    }

    /// Sets how water columns look (the data's splash and torpedo explosion generators;
    /// sanitised), kept until changed.
    pub fn set_splash_look(&mut self, look: crate::effects::SplashLook) {
        self.effects.splash = look.sanitized();
    }

    /// Replaces a particle sprite with a texture (e.g. the data's smoke, flame or bubble
    /// textures; any size, resampled to 128²), `mode` telling how its pixels give the
    /// coverage; `None` restores the procedural sprite.
    pub fn set_effect_sprite(
        &mut self,
        sprite: EffectSprite,
        texture: Option<(&TextureData, SpriteAlpha)>,
    ) {
        let pixels = texture.map(|(t, mode)| {
            crate::effects::sprites::sprite_from_texture(t.width, t.height, &t.pixels, mode)
        });
        self.effects_pass
            .set_sprite(&self.ctx.queue, sprite.layer(), pixels.as_deref());
    }

    /// Registers the data's particle effects (`effects::data_effect`; each sanitised) and
    /// their sprite textures (`DataBitmap::sprite` indexes `sprites`; at most
    /// `DATA_SPRITES` are kept, a bitmap naming one past them is drawn with a procedural
    /// sprite). Replaces any earlier set; [`DataEffectId`](crate::DataEffectId)`(i)` names
    /// `effects[i]`.
    pub fn set_data_effects(
        &mut self,
        effects: Vec<crate::DataEffect>,
        sprites: &[(&TextureData, SpriteAlpha)],
    ) {
        use crate::effects::data_effect::{DATA_SPRITES, DataEffects};
        use crate::effects::sprites::SpriteLayer;
        let mut layers = Vec::new();
        for (i, (t, mode)) in sprites.iter().take(DATA_SPRITES).enumerate() {
            let layer = SpriteLayer::Data(i as u8);
            let pixels =
                crate::effects::sprites::sprite_from_texture(t.width, t.height, &t.pixels, *mode);
            self.effects_pass
                .set_sprite(&self.ctx.queue, layer.slot(), Some(&pixels));
            layers.push(layer);
        }
        self.effects.data = std::sync::Arc::new(DataEffects {
            effects: effects
                .into_iter()
                .map(crate::DataEffect::sanitized)
                .collect(),
            layers,
            slick: self.effects.data.slick,
            ship_fire: self.effects.data.ship_fire,
        });
    }

    /// The registered data effects a burning ship plays at each fire (the damage zones'
    /// small and big fire effects, `documentation/rendering/sinking.md`, "Fire"); without
    /// them OpenSH's own flames and column are drawn.
    pub fn set_ship_fire_effects(&mut self, effects: crate::ShipFireEffects) {
        std::sync::Arc::make_mut(&mut self.effects.data).ship_fire = effects;
    }

    /// Registers the classes' hull sprays (`effects::hull_spray`; each sanitised; the spray
    /// generators of each class's `.val`, `documentation/rendering/effects/particles.md`,
    /// "Hull spray") and their sprite textures (`DataBitmap::sprite` indexes `sprites`; at
    /// most `HULL_SPRITES` are kept, a bitmap naming one past them draws the spray sprite).
    /// Replaces any earlier set (call again when a class is added);
    /// [`HullSprayId`](crate::HullSprayId)`(i)` names `sprays[i]`.
    pub fn set_hull_sprays(
        &mut self,
        sprays: Vec<crate::HullSpray>,
        sprites: &[(&TextureData, SpriteAlpha)],
    ) {
        use crate::effects::hull_spray::{HULL_SPRITES, HullSprays};
        use crate::effects::sprites::SpriteLayer;
        let mut layers = Vec::new();
        for (i, (t, mode)) in sprites.iter().take(HULL_SPRITES).enumerate() {
            let layer = SpriteLayer::Hull(i as u8);
            let pixels =
                crate::effects::sprites::sprite_from_texture(t.width, t.height, &t.pixels, *mode);
            self.effects_pass
                .set_sprite(&self.ctx.queue, layer.slot(), Some(&pixels));
            layers.push(layer);
        }
        self.effects.hull = std::sync::Arc::new(HullSprays {
            sprays: sprays
                .into_iter()
                .map(crate::HullSpray::sanitized)
                .collect(),
            layers,
        });
    }

    /// The registered data effect drawn on the sinking ships' oil slicks (the particle
    /// library's oil spots, `documentation/rendering/sinking.md`, "Oil"); `None` draws the
    /// slick as the sea's dark film alone.
    pub fn set_slick_effect(&mut self, effect: Option<crate::DataEffectId>) {
        std::sync::Arc::make_mut(&mut self.effects.data).slick = effect;
    }

    /// Replaces the foam pattern of wakes with a texture (e.g. a foam texture from the
    /// user's data; it tiles about every 9 m and the mean of RGB × alpha is the pattern), or
    /// with `None` restores the procedural one. One frame: the foam does not play
    /// ([`Renderer::set_wake_foam_frames`]).
    pub fn set_wake_foam_texture(
        &mut self,
        texture: Option<&TextureData>,
    ) -> Result<(), RenderError> {
        self.set_wake_foam_frames(texture.map(std::slice::from_ref).unwrap_or_default())
    }

    /// Replaces the foam pattern of wakes with the frames of its animation (the data's
    /// `foam01..12`, one size; at most 16 are kept), played at about 10 frames a second in
    /// four layers (`documentation/rendering/effects/wake-foam-trail.md`, "Soft foam");
    /// empty restores the
    /// procedural pattern.
    pub fn set_wake_foam_frames(&mut self, frames: &[TextureData]) -> Result<(), RenderError> {
        self.ocean
            .set_foam_frames(&self.ctx.device, &self.ctx.queue, frames)
            .map_err(RenderError::from)
    }

    /// Sets the layers the wake foam's frames play in: the data's wake strip's sizes,
    /// frame rates and texture scroll (`documentation/rendering/effects/wake-foam-trail.md`,
    /// "Soft foam"); invalid values are ignored. Default: the stock hull strips'.
    pub fn set_wake_foam_layers(&mut self, layers: crate::effects::WakeFoamLayers) {
        self.ocean.set_foam_layers(layers);
    }

    /// Weather quality in use.
    pub fn weather_settings(&self) -> WeatherSettings {
        self.weather.settings
    }

    /// Sets the data set's cloud banks on the sky (`None`: none;
    /// `documentation/rendering/sky-banks.md`), uploading their textures.
    pub fn set_sky_banks(&mut self, banks: Option<&crate::SkyBanks>) {
        self.sky_banks.set(&self.ctx.device, &self.ctx.queue, banks);
    }

    /// Sets the strength of the sky scene's aurora object this frame (`light` the multiple
    /// of its colour, `opacity` its puffs' opacity; 0: not drawn;
    /// `documentation/rendering/sky-banks.md`, "Northern lights").
    pub fn set_sky_aurora(&mut self, light: f32, opacity: f32) {
        self.sky_banks.set_aurora(light, opacity);
    }

    /// Whether the data set's cloud banks are set.
    pub fn has_sky_banks(&self) -> bool {
        self.sky_banks.has_banks()
    }

    /// Changes the weather quality (clamped).
    pub fn set_weather_settings(&mut self, settings: WeatherSettings) {
        self.weather.set_settings(settings);
    }

    /// Replaces the cloud map with `map`, one [`crate::weather::cloud_map`] built (on any
    /// thread, e.g. while the renderer starts): what [`Self::set_cloud_textures`] does with
    /// the map built here.
    pub fn set_cloud_map(&mut self, map: &TextureData) -> Result<(), RenderError> {
        map.validate()?;
        self.cloud_map = Self::upload_data_texture_view(&self.ctx, map);
        self.rebuild_frame_bind_group();
        Ok(())
    }

    /// Sets the data's caustics picture (`data/Misc/caustics.tga`, a 1 × 4 flip-book;
    /// `documentation/rendering/under-water/surfaces-and-caustics.md`, "Caustics"), drawn on the materials that
    /// carry the data's `Caustics` ([`crate::MaterialDesc::caustics`]). Until set, a flat
    /// mid-grey leaves them as they are.
    pub fn set_caustics_texture(&mut self, picture: &TextureData) -> Result<(), RenderError> {
        picture.validate()?;
        self.caustics_texture = Self::upload_data_texture_view(&self.ctx, picture);
        self.rebuild_frame_bind_group();
        Ok(())
    }

    /// Sets the data's cloud textures (the sky scene's `CloudTextures`, one per weather
    /// type: clear, broken, overcast; `documentation/rendering/weather.md`, "Clouds from the
    /// data"): under the data's sky the weather type's texture is drawn on the cloud dome
    /// as stored; under the model sky the clear-weather one is drawn at the deck's height
    /// and tiling by its alpha while the weather is clear (cover below a half). `None` (or
    /// a texture with no alpha anywhere, as stock's clear one) draws no clouds of that type.
    pub fn set_cloud_layers(
        &mut self,
        layers: &[Option<&TextureData>; 3],
    ) -> Result<(), RenderError> {
        for t in layers.iter().flatten() {
            t.validate()?;
        }
        let means = layers.map(|l| l.and_then(crate::weather::thin_cloud_mean));
        self.weather.thin_clouds = means[0];
        self.weather.layer_means = Some(means.map(|m| m.unwrap_or(0.0)));
        self.cloud_thin = Self::upload_cloud_layers(&self.ctx, layers);
        self.clouds.invalidate();
        self.rebuild_frame_bind_group();
        Ok(())
    }

    /// The cloud textures as one texture array of three layers (`weather::cloud_layers`).
    pub(super) fn upload_cloud_layers(
        ctx: &GpuContext,
        layers: &[Option<&TextureData>; 3],
    ) -> wgpu::TextureView {
        let (edge, pixels) = crate::weather::cloud_layers(layers);
        upload_array(ctx, "cloud layers", edge, &pixels, ColorSpace::Srgb)
    }

    /// Sets the data's cloud transition mask (the sky scene's `CloudsTransitionTextureName`,
    /// `documentation/rendering/storm.md`, "Cloud transition"): a change of the deck's
    /// cloud texture then sweeps across the sky as the mask's alpha has it, laid over
    /// `span_m` metres around the eye along the wind; `None` blends the whole deck at once.
    pub fn set_cloud_transition(
        &mut self,
        mask: Option<(&TextureData, f32)>,
    ) -> Result<(), RenderError> {
        match mask {
            Some((t, span)) => {
                t.validate()?;
                self.cloud_wipe = Self::upload_data_texture_view(&self.ctx, t);
                self.weather.cloud_wipe_span_m = (span > 0.0 && span.is_finite()).then_some(span);
            }
            None => self.weather.cloud_wipe_span_m = None,
        }
        self.rebuild_frame_bind_group();
        Ok(())
    }

    /// Replaces the procedural cloud map with one built from the data's cloud textures
    /// (`weather::cloud_map`: the broken-cloud texture's alpha is the density, the
    /// overcast one's brightness the detail); `None` for either keeps that part procedural.
    pub fn set_cloud_textures(
        &mut self,
        broken: Option<&TextureData>,
        overcast: Option<&TextureData>,
    ) -> Result<(), RenderError> {
        for t in [broken, overcast].into_iter().flatten() {
            t.validate()?;
        }
        self.cloud_map = Self::upload_data_texture_view(&self.ctx, &cloud_map(broken, overcast));
        self.rebuild_frame_bind_group();
        Ok(())
    }

    /// Sets the hull damage marks' textures (`documentation/rendering/hull-marks.md`): the
    /// data's masks and dirt textures, each list one texture array (at most
    /// [`crate::hull_marks::MAX_MARK_TEXTURES`], resampled to one square size); a
    /// [`crate::MarkStyle`] names its layers by their index here. Kept until changed;
    /// empty lists draw no marks.
    pub fn set_hull_mark_textures(
        &mut self,
        masks: &[TextureData],
        dirt: &[TextureData],
    ) -> Result<(), RenderError> {
        for t in masks.iter().chain(dirt) {
            t.validate()?;
        }
        self.mark_textures = MarkTextures::new(&self.ctx, masks, dirt);
        self.rebuild_frame_bind_group();
        Ok(())
    }

    /// Sets the data's sky pictures (`data_sky`, `documentation/rendering/sky.md`, "Sky from
    /// the data"), kept until changed; `None` returns to the atmosphere model's sky. The
    /// look by sun height comes with [`Self::set_sky_look`].
    pub fn set_sky_images(
        &mut self,
        images: Option<&crate::data_sky::SkyImages>,
    ) -> Result<(), RenderError> {
        if let Some(i) = images {
            i.picture.validate()?;
            for t in [i.sun.as_ref(), i.halo.as_ref()].into_iter().flatten() {
                t.validate()?;
            }
        }
        self.sky_textures = SkyTextures::new(&self.ctx, images);
        self.glare.set_halo(
            &self.ctx.device,
            &self.ctx.queue,
            images.and_then(|i| i.halo.as_ref()),
        );
        self.data_sky.set_images(images);
        self.clouds.invalidate();
        self.rebuild_frame_bind_group();
        Ok(())
    }

    /// Sets the data sky's look for this frame (tiles, sun size, colours by sun height and
    /// weather; `None`: the atmosphere model's sky). Without [`Self::set_sky_images`] it has
    /// no effect.
    pub fn set_sky_look(&mut self, look: Option<crate::data_sky::SkyLook>) {
        self.data_sky.look = look;
    }

    /// Sets the length (m) one repeat of the cloud map covers (the data's cloud dome:
    /// `documentation/rendering/weather.md`, "Clouds"); `None` returns to the deck kinds'
    /// own (7 / 12 km). Non-finite or non-positive values count as `None`.
    pub fn set_cloud_tile(&mut self, metres: Option<f32>) {
        self.weather.cloud_tile_m = metres.filter(|m| m.is_finite() && *m > 0.0);
    }

    /// Bloom chain levels for an output size under the current settings (0 = off).
    pub(super) fn bloom_levels(&self, width: u32, height: u32) -> u32 {
        if self.bloom.enabled() {
            chain_levels(width, height, self.bloom.levels)
        } else {
            0
        }
    }

    /// Sets how instances are culled (frustum, small parts far away; frame.md,
    /// "Culling"). [`crate::CullSettings::OFF`] draws everything.
    pub fn set_cull_settings(&mut self, settings: crate::cull::CullSettings) {
        self.cull = settings;
    }

    /// The culling in use.
    pub fn cull_settings(&self) -> crate::cull::CullSettings {
        self.cull
    }

    /// Sets the sun shafts under water (`documentation/rendering/under-water/shafts-and-checks.md`, "Sun
    /// shafts"); [`crate::SunShaftSettings::OFF`] draws none.
    pub fn set_sun_shaft_settings(&mut self, settings: crate::SunShaftSettings) {
        self.sun_shafts.set_settings(settings);
    }

    /// The sun shafts' settings in use.
    pub fn sun_shaft_settings(&self) -> crate::SunShaftSettings {
        self.sun_shafts.settings()
    }

    /// Counters of the last frame.
    pub fn last_frame_stats(&self) -> FrameStats {
        self.stats
    }

    /// Turns GPU timing of the main frame's passes on or off (`gpu_timer`); `false` when
    /// asked on but the device has no timestamp queries (nothing is timed then).
    pub fn set_gpu_timing(&mut self, on: bool) -> bool {
        self.gpu_timer.enable(&self.ctx.device, &self.ctx.queue, on)
    }

    /// The newest GPU pass times (a frame or two old), while GPU timing is on.
    pub fn gpu_times(&self) -> Option<crate::gpu_timer::GpuTimes> {
        self.gpu_timer.latest().filter(|_| self.gpu_timer.enabled())
    }
}
