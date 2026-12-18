//! The fixed resources [`Renderer::new`] creates: the render passes and the stand-in textures
//! that stay until the data's own are set.

use super::*;

/// The picture of one texel (a stand-in texture).
pub(super) fn flat_texel(label: &str, pixels: [u8; 4], color_space: ColorSpace) -> TextureData {
    TextureData {
        label: label.into(),
        width: 1,
        height: 1,
        pixels: pixels.to_vec(),
        color_space,
    }
}

/// The passes created first, in the order `Renderer::new` makes them.
pub(super) struct CorePasses {
    pub(super) forward: ForwardPass,
    pub(super) shadow: ShadowPass,
    pub(super) bloom_pass: BloomPass,
    pub(super) exposure_pass: ExposurePass,
    pub(super) tonemap: TonemapPass,
    pub(super) ui: Ui2dPass,
    pub(super) reflection: ReflectionPass,
    pub(super) ocean: OceanPass,
    pub(super) terrain: TerrainPass,
    pub(super) effects_pass: EffectsPass,
    pub(super) precip: PrecipPass,
    pub(super) velocity: crate::pass::velocity::VelocityPass,
    /// The adapter runs compute shaders.
    pub(super) compute: bool,
}

impl CorePasses {
    pub(super) fn new(
        ctx: &GpuContext,
        samples: u32,
        graphics: &GraphicsSettings,
        shadows: ShadowSettings,
    ) -> Self {
        let device = &ctx.device;
        let forward = ForwardPass::new(device, samples);
        let shadow = ShadowPass::new(device, forward.material_layout(), shadows);
        let bloom_pass = BloomPass::new(device);
        let compute = ctx
            .adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::COMPUTE_SHADERS);
        let exposure_pass = ExposurePass::new(device, compute);
        let tonemap = TonemapPass::new(device);
        let mut ui = Ui2dPass::new(device, &ctx.queue);
        ui.set_options(&ctx.queue, graphics.ui_filter, graphics.crisp_text);
        let reflection = ReflectionPass::new(
            device,
            &ctx.queue,
            forward.frame_layout(),
            forward.material_layout(),
        );
        let ocean = OceanPass::new(
            device,
            &ctx.queue,
            forward.frame_layout(),
            reflection.layout(),
            forward.sky_banks_layout(),
            samples,
        );
        let terrain = TerrainPass::new(device, &ctx.queue, forward.frame_layout(), samples);
        let effects_pass = EffectsPass::new(device, &ctx.queue, forward.frame_layout(), samples);
        let precip = PrecipPass::new(ctx, forward.frame_layout(), samples);
        let velocity = crate::pass::velocity::VelocityPass::new(
            device,
            forward.frame_layout(),
            samples,
            morph::supported(&ctx.adapter, device)
                && ctx
                    .adapter
                    .get_downlevel_capabilities()
                    .flags
                    .contains(wgpu::DownlevelFlags::VERTEX_STORAGE),
        );
        Self {
            forward,
            shadow,
            bloom_pass,
            exposure_pass,
            tonemap,
            ui,
            reflection,
            ocean,
            terrain,
            effects_pass,
            precip,
            velocity,
            compute,
        }
    }
}

/// The textures and sampler of the data-driven sky, caustics and lens drops before the data
/// sets them: a default cloud map, no wipe, flat grey caustics, a flat drop map.
pub(super) struct Standins {
    pub(super) cloud_view: wgpu::TextureView,
    pub(super) cloud_sampler: wgpu::Sampler,
    pub(super) cloud_wipe: wgpu::TextureView,
    pub(super) cloud_thin: wgpu::TextureView,
    pub(super) caustics_texture: wgpu::TextureView,
    pub(super) storm: crate::storm::StormState,
}

impl Standins {
    pub(super) fn new(ctx: &GpuContext) -> Self {
        let device = &ctx.device;
        let cloud_view = Renderer::upload_data_texture_view(ctx, &cloud_map(None, None));
        let cloud_sampler = create_sampler(device, wgpu::AddressMode::Repeat, 16);
        let cloud_wipe = Renderer::upload_data_texture_view(
            ctx,
            &flat_texel("cloud transition (none)", [255; 4], ColorSpace::Linear),
        );
        let cloud_thin = Renderer::upload_cloud_layers(ctx, &[None, None, None]);
        let caustics_texture = Renderer::upload_data_texture_view(
            ctx,
            &flat_texel("caustics (none)", [128, 128, 128, 255], ColorSpace::Linear),
        );
        // A flat drop map (no shift, no water) until the data's is set.
        let storm = crate::storm::StormState::new(
            Renderer::upload_data_texture_view(
                ctx,
                &flat_texel(
                    "lens droplets (none)",
                    [128, 128, 128, 0],
                    ColorSpace::Linear,
                ),
            ),
            device,
        );
        Self {
            cloud_view,
            cloud_sampler,
            cloud_wipe,
            cloud_thin,
            caustics_texture,
            storm,
        }
    }
}

/// The frame uniform buffer, the sky tables and the bind groups of the main and the
/// reflection view over them.
pub(super) struct FrameBinds {
    pub(super) frame_buffer: wgpu::Buffer,
    pub(super) sky_luts: SkyLuts,
    pub(super) frame_bind_group: wgpu::BindGroup,
    pub(super) reflection_frame_bind_group: wgpu::BindGroup,
}

impl FrameBinds {
    pub(super) fn new(
        ctx: &GpuContext,
        passes: &CorePasses,
        standins: &Standins,
        sky_textures: &SkyTextures,
        mark_textures: &MarkTextures,
        clouds: &crate::pass::clouds::CloudsPass,
    ) -> Self {
        let device = &ctx.device;
        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame uniforms"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sky_luts = SkyLuts::new(ctx);
        let bound = (
            &standins.cloud_view,
            &standins.cloud_wipe,
            &standins.caustics_texture,
            &standins.cloud_sampler,
            &standins.cloud_thin,
        );
        let frame_bind_group = Renderer::frame_bind_group(
            device,
            passes.forward.frame_layout(),
            &frame_buffer,
            &passes.shadow,
            &sky_luts,
            bound,
            (sky_textures, mark_textures, clouds.volume_views()),
        );
        let reflection_frame_bind_group = Renderer::frame_bind_group(
            device,
            passes.forward.frame_layout(),
            passes.reflection.frame_buffer(),
            &passes.shadow,
            &sky_luts,
            bound,
            (sky_textures, mark_textures, clouds.volume_views()),
        );
        Self {
            frame_buffer,
            sky_luts,
            frame_bind_group,
            reflection_frame_bind_group,
        }
    }
}
