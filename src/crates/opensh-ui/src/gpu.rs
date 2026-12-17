//! GPU backend glue: uploads the [`TextureStore`] to a [`UiBackend`] (the renderer,
//! `opensh_render::Renderer`) and hands a [`DrawList`] to [`UiBackend::set_ui`], which
//! draws it over the tonemapped frame with the same sampling rules as the CPU
//! [`crate::raster`]. The backend is a trait (`opensh_gfx::ui2d`), so this crate does not
//! depend on the renderer.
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

use opensh_gfx::RgbaImage;
use opensh_gfx::ui2d::{
    UiBackend, UiCommand, UiField, UiFieldRect, UiFrame, UiRect, UiTextureHandle,
};

use crate::assets::{TextureId, TextureStore};
use crate::draw::{DrawCmd, DrawList};
use crate::tree::Rect;

fn rect(r: Rect) -> UiRect {
    UiRect::new(r.x, r.y, r.w, r.h)
}

/// The renderer-side copies of a [`TextureStore`] (index = `TextureId`). One per
/// renderer; textures are uploaded once, when a draw list first needs them, with level 0
/// only: a texture gets its mip chain (made on the GPU, [`UiBackend::add_ui_mips`]) the first
/// time a list draws it smaller than its size, so art drawn at its size or larger (most of
/// the interface at 1080 lines and up) never holds mips. Turning items are turned by the
/// GPU from that one copy.
#[derive(Debug, Default)]
pub struct GpuUi {
    /// Per texture: its copy (`None` if the renderer rejected it); `None` if not uploaded
    /// yet.
    slots: Vec<Option<Option<Slot>>>,
    /// Bytes of the copies held (the levels on the GPU).
    bytes: usize,
    /// Upload every texture with its whole mip chain from the store (the behaviour before
    /// the chains were made on demand; for comparisons).
    full_chains: bool,
    /// Leave the shape fields out ([`Self::without_fields`]; for comparisons).
    no_fields: bool,
    commands: Vec<UiCommand>,
}

/// A texture on the GPU.
#[derive(Debug, Clone, Copy)]
struct Slot {
    handle: UiTextureHandle,
    /// It has its mip chain (or needs none).
    mipped: bool,
}

/// Source texels per screen pixel above which a quad's texture gets its mip chain. The
/// shader samples the mips only above 1 (a 1:1 quad never does); just above 1 it blends
/// level 1 in by `log2` of the footprint, under 0.04 of a step at this bound, so a texture
/// drawn no smaller than this looks the same without its chain. *Our choice.*
const MIP_FOOTPRINT: f32 = 1.0001;

/// Bytes of level 0 of a texture.
fn level0_bytes(t: &crate::assets::Texture) -> usize {
    t.width() as usize * t.height() as usize * 4
}

impl GpuUi {
    /// A backend that uploads every texture with its whole mip chain from the store, as
    /// before the chains were made on demand (for comparisons and tests).
    pub fn with_full_chains() -> Self {
        Self {
            full_chains: true,
            ..Self::default()
        }
    }

    /// A backend that uploads no shape fields ([`crate::field`]): magnified glyphs and
    /// needles drawn from their bitmaps alone (for comparisons).
    pub fn without_fields() -> Self {
        Self {
            no_fields: true,
            ..Self::default()
        }
    }

    /// Uploads every texture of the store not uploaded yet. A texture the renderer
    /// rejects is logged and left out (its quads are skipped).
    pub fn upload<B: UiBackend + ?Sized>(&mut self, renderer: &mut B, textures: &TextureStore) {
        let _ = self.upload_ids(
            renderer,
            textures,
            (0..textures.len()).map(|i| TextureId(i as u32)),
        );
    }

    /// Like [`Self::upload`], only the textures in `ids` (those a draw list uses,
    /// [`textures_of`]). Returns the number of textures uploaded.
    pub fn upload_ids<B: UiBackend + ?Sized>(
        &mut self,
        renderer: &mut B,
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
            let slot_now = textures.get(id).and_then(|t| {
                let levels = if self.full_chains {
                    &t.levels[..]
                } else {
                    &t.levels[..t.levels.len().min(1)]
                };
                let handle = renderer
                    .add_ui_texture(levels)
                    .inspect_err(|e| tracing::warn!(path = %t.path, %e, "ui: GPU upload failed"))
                    .ok()?;
                self.bytes += if levels.len() == t.levels.len() {
                    t.size_bytes()
                } else {
                    level0_bytes(t)
                };
                if textures.is_text(id) {
                    renderer.set_ui_texture_text(handle, true);
                }
                // The shape fields the store has for it when it is uploaded (fonts and
                // turning pieces get theirs when they load, before any draw).
                if let Some(atlas) = textures
                    .field(id)
                    .filter(|_| !self.no_fields)
                    .and_then(crate::field::ShapeField::atlas)
                {
                    let rects: Vec<UiFieldRect> = atlas
                        .rects
                        .iter()
                        .map(|a| UiFieldRect {
                            src: UiRect::new(
                                a.rect.x as f32,
                                a.rect.y as f32,
                                a.rect.w as f32,
                                a.rect.h as f32,
                            ),
                            at: a.at,
                            layers: a.layers,
                        })
                        .collect();
                    let ok = renderer.set_ui_texture_field(
                        handle,
                        &UiField {
                            size: (atlas.width, atlas.height),
                            scale: crate::field::FIELD_SCALE as f32,
                            range: crate::field::FIELD_RANGE,
                            pixels: &atlas.pixels,
                            rects: &rects,
                        },
                    );
                    if ok {
                        self.bytes += atlas.pixels.len();
                    }
                }
                Some(Slot {
                    handle,
                    mipped: levels.len() == t.levels.len(),
                })
            });
            *slot = Some(slot_now);
            count += 1;
        }
        count
    }

    /// Gives the uploaded textures that `cmds` draw smaller than their size their mip
    /// chains (once each; made on the GPU from level 0), so those quads sample the same
    /// levels as with chains uploaded from the store. Returns the number of chains made.
    pub fn add_mips<B: UiBackend + ?Sized>(
        &mut self,
        renderer: &mut B,
        textures: &TextureStore,
        cmds: &[DrawCmd],
    ) -> usize {
        let mut made = 0;
        for cmd in cmds {
            let (DrawCmd::Image {
                texture, src, dst, ..
            }
            | DrawCmd::Rotated {
                texture, src, dst, ..
            }) = *cmd
            else {
                continue;
            };
            if dst.w == 0.0 || dst.h == 0.0 {
                continue;
            }
            let footprint = (src.w / dst.w).abs().max((src.h / dst.h).abs());
            if footprint <= MIP_FOOTPRINT {
                continue;
            }
            let Some(Some(Some(slot))) = self.slots.get_mut(texture.0 as usize) else {
                continue;
            };
            if slot.mipped {
                continue;
            }
            slot.mipped = true;
            if renderer.add_ui_mips(slot.handle) {
                made += 1;
                if let Some(t) = textures.get(texture) {
                    self.bytes += t.size_bytes() - level0_bytes(t);
                }
            }
        }
        made
    }

    /// Bytes of texture `id`'s GPU copy (the levels it has there; 0 if not uploaded).
    pub fn texture_bytes(&self, id: TextureId, textures: &TextureStore) -> usize {
        match (self.slot(id), textures.get(id)) {
            (Some(s), Some(t)) if s.mipped => t.size_bytes(),
            (Some(_), Some(t)) => level0_bytes(t),
            _ => 0,
        }
    }

    fn slot(&self, id: TextureId) -> Option<Slot> {
        (*self.slots.get(id.0 as usize)?)?
    }

    /// Frees every texture's GPU copy; the next draw list uploads from the store again (a
    /// store started anew: the ids are not checked against the old textures).
    pub fn release_all<B: UiBackend + ?Sized>(&mut self, renderer: &mut B) {
        for slot in self.slots.drain(..).flatten().flatten() {
            renderer.remove_ui_texture(slot.handle);
        }
        self.bytes = 0;
    }

    /// True if the texture is on the GPU (or was rejected there): its CPU pixels are no
    /// longer needed for drawing.
    pub fn is_uploaded(&self, id: TextureId) -> bool {
        matches!(self.slots.get(id.0 as usize), Some(Some(_)))
    }

    /// Bytes of the GPU copies (the levels on the GPU, RGBA8).
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    fn handle(&self, texture: TextureId) -> Option<UiTextureHandle> {
        self.slot(texture).map(|s| s.handle)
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
    /// `width`×`height` output (see [`UiBackend::set_ui`]).
    pub fn set<B: UiBackend + ?Sized>(
        &mut self,
        renderer: &mut B,
        list: &DrawList,
        textures: &TextureStore,
        width: u32,
        height: u32,
    ) -> Result<(), B::Error> {
        self.set_over(renderer, list, textures, width, height, None)
    }

    /// Like [`Self::set`], with an opaque `background` (sRGB) filled under the list.
    pub fn set_over<B: UiBackend + ?Sized>(
        &mut self,
        renderer: &mut B,
        list: &DrawList,
        textures: &TextureStore,
        width: u32,
        height: u32,
        background: Option<[u8; 3]>,
    ) -> Result<(), B::Error> {
        self.upload(renderer, textures);
        self.add_mips(renderer, textures, &list.cmds);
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

/// Renders `list` alone on the GPU over an opaque `background` (headless; nothing in 3D,
/// [`UiBackend::render_ui_image`]). The GPU counterpart of [`crate::raster::rasterize`].
pub fn render_image<B: UiBackend + ?Sized>(
    renderer: &mut B,
    gpu: &mut GpuUi,
    list: &DrawList,
    textures: &TextureStore,
    (width, height): (u32, u32),
    background: [u8; 3],
) -> Result<RgbaImage, B::Error> {
    gpu.set_over(renderer, list, textures, width, height, Some(background))?;
    renderer.render_ui_image(width, height)
}

/// The textures the image commands (plain and turned) of `cmds` draw (with repeats).
pub fn textures_of(cmds: &[DrawCmd]) -> impl Iterator<Item = TextureId> + '_ {
    cmds.iter().filter_map(|c| match c {
        DrawCmd::Image { texture, .. } | DrawCmd::Rotated { texture, .. } => Some(*texture),
        _ => None,
    })
}
