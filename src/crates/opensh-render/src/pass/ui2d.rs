//! 2D interface pass (`documentation/rendering/ui-backend.md`, "2D interface"): draws the
//! [`crate::ui2d`] commands into a screen-sized premultiplied layer of sRGB-encoded values
//! (blended in gamma space), which the tonemap pass composites over the tonemapped frame.
//!
//! The layer is redrawn only after a [`Ui2dPass::set`] whose packed frame (quads, edge
//! parameters, steps, size) differs from the one drawn, or after [`Ui2dPass::touch`];
//! frames in between reuse it. The edge bind groups are built with the layer (and again
//! when the edge buffer grows), not per `set`. Quads
//! with the same texture are one instanced draw (`ui2d.wgsl`, `vs_quad`/`fs_quad`); a side
//! extension (`ExtendEdges`) ends the layer pass, averages the content's edge bands into a
//! small texture, box-blurs it and writes the side areas, then quads continue.

use super::uniform_entry;
use crate::RenderError;
use crate::graphics::UiFilter;
use crate::handle::Slots;
use crate::mipmap::MipLevel;
use crate::renderer::FrameStats;
use crate::scene::{MAX_TEXTURE_SIZE, SceneError};

/// The 2D shader with the common include (kept here: the macro's paths are relative to the
/// file that expands it).
const SHADER_SOURCE: &str = with_common!("ui2d.wgsl");

mod build;
mod frame;
mod helpers;
use helpers::*;
mod textures;
use crate::ui2d::{
    EdgeParams, MAX_UI_FIELD_RECTS, Packed, QuadRaw, Step, UiCommand, UiField, UiFrame,
    UiTextureHandle, UiTextureKind,
};

/// The layer's format: premultiplied sRGB-encoded values, blendable.
pub(crate) const LAYER_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Edge band averages and their blur (one row per side).
const EDGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
/// Stride of the per-extension parameters in the uniform buffer.
const EDGE_STRIDE: u64 = 256;

/// The layer and the edge textures of one size.
#[derive(Debug)]
struct Layer {
    size: (u32, u32),
    view: wgpu::TextureView,
    band: wgpu::TextureView,
    blur: wgpu::TextureView,
    /// Edge bind groups reading the layer, the band and the blur (built on the first
    /// `set` with edges after the layer or the edge buffer was (re)created).
    edge_groups: Option<[wgpu::BindGroup; 3]>,
}

/// An interface texture: its bind group, and for an uploaded one the texture itself (to
/// write new pixels into, [`Ui2dPass::write_texture`], or make its mips from,
/// [`Ui2dPass::add_mips`]).
#[derive(Debug)]
struct UiTexture {
    group: wgpu::BindGroup,
    /// The uploaded texture; `None` for a rendered view.
    uploaded: Option<wgpu::Texture>,
    /// A font atlas: its glyphs get crisp text ([`Ui2dPass::set_text`]).
    text: bool,
    /// Its shape field ([`Ui2dPass::set_field`]).
    field: Option<FieldBinding>,
}

/// The pass: pipelines, uploaded textures, the layer and the prepared frame.
#[derive(Debug)]
pub(crate) struct Ui2dPass {
    screen_buffer: wgpu::Buffer,
    screen_group: wgpu::BindGroup,
    texture_layout: wgpu::BindGroupLayout,
    edge_layout: wgpu::BindGroupLayout,
    quad_pipeline: wgpu::RenderPipeline,
    band_pipeline: wgpu::RenderPipeline,
    blur_pipeline: wgpu::RenderPipeline,
    sides_pipeline: wgpu::RenderPipeline,
    mips: super::ui2d_mips::UiMips,
    textures: Slots<UiTextureKind, UiTexture>,
    /// Bound for draws of fills only.
    blank: wgpu::BindGroup,
    /// The empty field bound with textures that have none.
    no_field: FieldBinding,
    /// Stands in for the layer in the tonemap pass when no interface is set.
    placeholder: wgpu::TextureView,
    layer: Option<Layer>,
    instances: wgpu::Buffer,
    edge_buffer: wgpu::Buffer,
    steps: Vec<Step>,
    /// The quads and edge parameters in the buffers (with [`Self::steps`], the packed
    /// frame last set: an equal one changes nothing).
    quads: Vec<QuadRaw>,
    edges: Vec<EdgeParams>,
    /// An interface is set (the tonemap composites the layer).
    active: bool,
    /// The layer must be redrawn.
    dirty: bool,
    max_edge_len: u32,
    /// The last frame given to [`Self::set`] (size and commands), kept so that the top
    /// commands can be changed without it.
    base: Option<(u32, u32, Vec<UiCommand>)>,
    /// Commands drawn after the base frame's ([`Self::set_top`]; diagnostics panels).
    top: Vec<UiCommand>,
    /// The size of a layer of top commands alone (no base frame set).
    top_size: (u32, u32),
    /// The magnifying filter and crisp text in the shader's `Screen` uniform (z, w).
    options: [f32; 2],
}

impl Ui2dPass {
    /// Redraws the layer on the next recording even without a new [`Self::set`] (a
    /// texture it shows was redrawn by the renderer).
    pub fn touch(&mut self) {
        if self.active {
            self.dirty = true;
        }
    }

    /// Marks a texture as a font atlas (or not): its unturned quads get crisp text when
    /// that option is on. `false` if the handle was stale.
    pub fn set_text(&mut self, handle: UiTextureHandle, text: bool) -> bool {
        let Some(t) = self.textures.get_mut(handle) else {
            return false;
        };
        if t.text != text {
            t.text = text;
            // The packed quads' modes change with it.
            self.quads.clear();
            self.touch();
        }
        true
    }

    /// Gives an uploaded texture its shape field (replacing any it had) and redraws the
    /// layer on the next recording. `false` (nothing done) for a stale handle, a rendered
    /// view, an empty or oversized field or pixels of another size.
    pub fn set_field(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        handle: UiTextureHandle,
        field: &UiField<'_>,
    ) -> bool {
        let (w, h) = field.size;
        if w == 0
            || h == 0
            || w > self.max_edge_len
            || h > self.max_edge_len
            || field.pixels.len() != w as usize * h as usize * 4
            || field.scale <= 0.0
            || field.range <= 0.0
            || field.rects.is_empty()
        {
            return false;
        }
        let Some(t) = self.textures.get_mut(handle) else {
            return false;
        };
        let Some(texture) = t.uploaded.as_ref() else {
            return false;
        };
        let rects = &field.rects[..field.rects.len().min(MAX_UI_FIELD_RECTS)];
        let mut table = vec![[rects.len() as f32, field.scale, field.range, 0.0]];
        for r in rects {
            let src = r.src;
            // Normalised (mirrored quads compare by their window).
            let (x, y) = (src.x.min(src.x + src.w), src.y.min(src.y + src.h));
            table.push([x, y, src.w.abs(), src.h.abs()]);
            // The layers block of soft art, -1 for none.
            let [lx, ly] = r.layers.map_or([-1.0; 2], |l| l.map(|v| v as f32));
            table.push([r.at[0] as f32, r.at[1] as f32, lx, ly]);
        }
        let binding = FieldBinding::new(device, queue, (w, h), field.pixels, &table);
        t.group = texture_group(
            device,
            &self.texture_layout,
            "ui2d texture",
            &texture.create_view(&Default::default()),
            &binding,
        );
        t.field = Some(binding);
        self.touch();
        true
    }

    /// Sets the magnifying filter and crisp text; a change redraws the layer on the next
    /// recording.
    #[expect(clippy::float_cmp, reason = "any change at all redraws")]
    pub fn set_options(
        &mut self,
        queue: &crate::frame_queue::FrameQueue,
        filter: UiFilter,
        crisp_text: bool,
    ) {
        let options = [
            crate::graphics::ui_filter_shader_value(filter),
            if crisp_text { 1.0 } else { 0.0 },
        ];
        if options != self.options {
            self.options = options;
            queue.write_buffer(&self.screen_buffer, 8, bytemuck::cast_slice(&options));
            self.touch();
        }
    }

    /// Frees a texture; `false` if the handle was stale.
    pub fn remove_texture(&mut self, handle: UiTextureHandle) -> bool {
        self.textures.remove(handle).is_some()
    }

    /// The view the tonemap pass composites (the layer, or a placeholder).
    pub fn layer_view(&self) -> &wgpu::TextureView {
        self.layer.as_ref().map_or(&self.placeholder, |l| &l.view)
    }

    /// The composited layer size ((0, 0) = nothing to composite).
    pub fn layer_size(&self) -> (u32, u32) {
        match &self.layer {
            Some(l) if self.active => l.size,
            _ => (0, 0),
        }
    }
}
