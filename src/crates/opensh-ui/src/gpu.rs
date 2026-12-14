//! GPU backend glue: uploads the [`TextureStore`] to the renderer and hands a
//! [`DrawList`] to [`Renderer::set_ui`] (`opensh_render::ui2d`), which draws it over the
//! tonemapped frame with the same sampling rules as the CPU [`crate::raster`].
//!
//! ```no_run
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! # let vfs = opensh_vfs::Vfs::new(["../assets/stock"])?;
//! use opensh_ui::{Ui, gpu::GpuUi, placement::Viewport, state::UiState, tree::CanvasPolicy};
//! let mut renderer = opensh_render::Renderer::new(Default::default())?;
//! let mut ui = Ui::load(vfs, "en", CanvasPolicy::Auto)?;
//! let page = ui.tree.find_page("main").unwrap();
//! let list = ui.draw(&[page], Viewport::new(1920, 1080), &UiState::default(), &Default::default());
//! let mut gpu = GpuUi::default();
//! gpu.set(&mut renderer, &list, &ui.textures, 1920, 1080)?;
//! let image = renderer.render_image(&opensh_render::ui2d::blank_frame(), 1920, 1080)?;
//! # Ok(()) }
//! ```

use opensh_render::{
    RenderError, Renderer, RgbaImage, UiCommand, UiFrame, UiRect, UiTextureHandle,
};

use crate::assets::{TextureId, TextureStore};
use crate::draw::{DrawCmd, DrawList};
use crate::tree::Rect;

fn rect(r: Rect) -> UiRect {
    UiRect::new(r.x, r.y, r.w, r.h)
}

/// The renderer-side copies of a [`TextureStore`] (index = `TextureId`). One per
/// renderer; textures are uploaded once (with their mips), when a draw list first needs
/// them. Turning items are turned by the GPU from that one copy.
#[derive(Debug, Default)]
pub struct GpuUi {
    /// Per texture: its copy (`None` if the renderer rejected it); `None` if not uploaded
    /// yet.
    slots: Vec<Option<Option<UiTextureHandle>>>,
    /// Bytes of the copies held (all mip levels).
    bytes: usize,
    commands: Vec<UiCommand>,
}

impl GpuUi {
    /// Uploads every texture of the store not uploaded yet. A texture the renderer
    /// rejects is logged and left out (its quads are skipped).
    pub fn upload(&mut self, renderer: &mut Renderer, textures: &TextureStore) {
        let _ = self.upload_ids(
            renderer,
            textures,
            (0..textures.len()).map(|i| TextureId(i as u32)),
        );
    }

    /// Like [`Self::upload`], only the textures in `ids` (those a draw list uses,
    /// [`textures_of`]). Returns the number of textures uploaded.
    pub fn upload_ids(
        &mut self,
        renderer: &mut Renderer,
        textures: &TextureStore,
        ids: impl IntoIterator<Item = TextureId>,
    ) -> usize {
        let mut count = 0;
        if self.slots.len() < textures.len() {
            self.slots.resize(textures.len(), None);
        }
        for id in ids {
            let Some(slot) = self.slots.get_mut(id.0 as usize) else {
                continue;
            };
            if slot.is_some() {
                continue;
            }
            let handle = textures.get(id).and_then(|t| {
                let handle = renderer
                    .add_ui_texture(&t.levels)
                    .inspect_err(|e| tracing::warn!(path = %t.path, %e, "ui: GPU upload failed"))
                    .ok();
                if let Some(h) = handle {
                    self.bytes += t.size_bytes();
                    if textures.is_text(id) {
                        renderer.set_ui_texture_text(h, true);
                    }
                }
                handle
            });
            *slot = Some(handle);
            count += 1;
        }
        count
    }

    /// True if the texture is on the GPU (or was rejected there): its CPU pixels are no
    /// longer needed for drawing.
    pub fn is_uploaded(&self, id: TextureId) -> bool {
        matches!(self.slots.get(id.0 as usize), Some(Some(_)))
    }

    /// Bytes of the GPU copies (all mip levels, RGBA8).
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    fn handle(&self, texture: TextureId) -> Option<UiTextureHandle> {
        (*self.slots.get(texture.0 as usize)?)?
    }

    /// Converts a draw list into renderer commands (textures must have been uploaded).
    pub fn commands(&self, list: &DrawList) -> Vec<UiCommand> {
        let mut out = Vec::with_capacity(list.cmds.len());
        self.convert(list, &mut out);
        out
    }

    fn convert(&self, list: &DrawList, out: &mut Vec<UiCommand>) {
        out.extend(list.cmds.iter().filter_map(|cmd| {
            Some(match *cmd {
                DrawCmd::Image {
                    texture,
                    src,
                    dst,
                    tint,
                    clip,
                } => UiCommand::Image {
                    texture: self.handle(texture)?,
                    src: rect(src),
                    dst: rect(dst),
                    tint,
                    clip: clip.map(rect),
                },
                DrawCmd::Rotated {
                    texture,
                    src,
                    dst,
                    pivot,
                    degrees,
                    tint,
                    clip,
                } => UiCommand::Rotated {
                    texture: self.handle(texture)?,
                    src: rect(src),
                    dst: rect(dst),
                    pivot,
                    degrees,
                    tint,
                    clip: clip.map(rect),
                },
                DrawCmd::Fill { dst, color } => UiCommand::Fill {
                    dst: rect(dst),
                    color,
                },
                DrawCmd::ExtendEdges { content } => UiCommand::ExtendEdges {
                    content: rect(content),
                },
            })
        }));
    }

    /// Uploads new textures and sets `list` as the renderer's interface layer for a
    /// `width`×`height` output (see [`Renderer::set_ui`]).
    pub fn set(
        &mut self,
        renderer: &mut Renderer,
        list: &DrawList,
        textures: &TextureStore,
        width: u32,
        height: u32,
    ) -> Result<(), RenderError> {
        self.set_over(renderer, list, textures, width, height, None)
    }

    /// Like [`Self::set`], with an opaque `background` (sRGB) filled under the list.
    pub fn set_over(
        &mut self,
        renderer: &mut Renderer,
        list: &DrawList,
        textures: &TextureStore,
        width: u32,
        height: u32,
        background: Option<[u8; 3]>,
    ) -> Result<(), RenderError> {
        self.upload(renderer, textures);
        let mut commands = std::mem::take(&mut self.commands);
        commands.clear();
        if let Some([r, g, b]) = background {
            commands.push(UiCommand::Fill {
                dst: UiRect::new(0.0, 0.0, width as f32, height as f32),
                color: [r, g, b, 255],
            });
        }
        self.convert(list, &mut commands);
        let result = renderer.set_ui(Some(&UiFrame {
            width,
            height,
            commands: &commands,
        }));
        self.commands = commands;
        result
    }
}

/// Renders `list` alone on the GPU over an opaque `background` (headless; the 3D frame
/// is [`opensh_render::ui2d::blank_frame`]). The GPU counterpart of
/// [`crate::raster::rasterize`].
pub fn render_image(
    renderer: &mut Renderer,
    gpu: &mut GpuUi,
    list: &DrawList,
    textures: &TextureStore,
    (width, height): (u32, u32),
    background: [u8; 3],
) -> Result<RgbaImage, RenderError> {
    gpu.set_over(renderer, list, textures, width, height, Some(background))?;
    renderer.render_image(&opensh_render::ui2d::blank_frame(), width, height)
}

/// The textures the image commands (plain and turned) of `cmds` draw (with repeats).
pub fn textures_of(cmds: &[DrawCmd]) -> impl Iterator<Item = TextureId> + '_ {
    cmds.iter().filter_map(|c| match c {
        DrawCmd::Image { texture, .. } | DrawCmd::Rotated { texture, .. } => Some(*texture),
        _ => None,
    })
}
