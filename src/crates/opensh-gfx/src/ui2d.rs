//! The 2D interface layer's input (`documentation/rendering/ui-backend.md`, "2D interface";
//! ADR 0008): textured quads, fills and side-area extension in screen pixels, referring to
//! textures uploaded through a [`UiBackend`] (RGBA8 sRGB, straight alpha, with the
//! caller's mip chain). `opensh-ui` converts its draw list into these commands; the
//! renderer (`opensh_render::Renderer`) implements [`UiBackend`] and draws them over the
//! tonemapped frame. `opensh_render::ui2d` re-exports this module.

use crate::RgbaImage;
use crate::handle::Handle;
use crate::mipmap::MipLevel;

/// Marker kind for 2D interface texture handles.
#[derive(Debug)]
pub enum UiTextureKind {}

/// Handle to a texture uploaded with [`UiBackend::add_ui_texture`].
pub type UiTextureHandle = Handle<UiTextureKind>;

/// A rectangle in pixels (screen) or texels (texture), top-left origin.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UiRect {
    /// Left.
    pub x: f32,
    /// Top.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl UiRect {
    /// A rectangle from position and size.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> UiRect {
        UiRect { x, y, w, h }
    }

    /// Right edge.
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    /// Bottom edge.
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// The overlap of two rectangles, `None` when empty.
    pub fn intersect(&self, o: &UiRect) -> Option<UiRect> {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = self.right().min(o.right());
        let y1 = self.bottom().min(o.bottom());
        (x1 > x0 && y1 > y0).then(|| UiRect::new(x0, y0, x1 - x0, y1 - y0))
    }
}

/// One drawing command of the 2D layer, in draw order. Colours are sRGB, straight alpha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UiCommand {
    /// A textured quad: `src` (level-0 texels; a negative width or height mirrors, `src.x`
    /// is then the texel edge drawn at `dst.x`) mapped onto `dst`, multiplied by `tint`.
    /// Sampling never reads outside `src`.
    Image {
        /// Texture.
        texture: UiTextureHandle,
        /// Source rectangle in level-0 texels.
        src: UiRect,
        /// Destination in screen pixels.
        dst: UiRect,
        /// Multiplier (sRGB colour, straight alpha).
        tint: [u8; 4],
        /// Optional screen clip.
        clip: Option<UiRect>,
    },
    /// A textured quad turned on the GPU: like [`UiCommand::Image`] (`src` mapped onto
    /// `dst`, same sampling and source clamp), then turned `degrees` clockwise about
    /// `pivot` (screen pixels). The mip level follows the `src`/`dst` scale, which a
    /// rotation does not change; edges get an area-coverage estimate in the quad's own
    /// frame. `clip` (axis-aligned) applies after the turn. The CPU twin is
    /// `opensh_ui::raster` (`DrawCmd::Rotated`).
    Rotated {
        /// Texture.
        texture: UiTextureHandle,
        /// Source rectangle in level-0 texels.
        src: UiRect,
        /// Destination in screen pixels before the turn.
        dst: UiRect,
        /// Centre of the turn in screen pixels.
        pivot: [f32; 2],
        /// Clockwise turn in degrees (screen y points down).
        degrees: f32,
        /// Multiplier (sRGB colour, straight alpha).
        tint: [u8; 4],
        /// Optional screen clip.
        clip: Option<UiRect>,
    },
    /// A solid rectangle.
    Fill {
        /// Destination in screen pixels.
        dst: UiRect,
        /// Colour (sRGB, straight alpha).
        color: [u8; 4],
    },
    /// Fills the layer outside `content` with an opaque, darkened and blurred continuation
    /// of the pixels drawn so far along `content`'s edges (ADR 0008 side areas; same rule
    /// as `opensh_ui::raster::extend_edges`).
    ExtendEdges {
        /// The centred page's screen rectangle.
        content: UiRect,
    },
}

/// Most source rectangles one texture's shape field can serve (the shader's table).
pub const MAX_UI_FIELD_RECTS: usize = 256;

/// One source rectangle of a texture with a shape field: where its field lies in the
/// field atlas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiFieldRect {
    /// The source rectangle in level-0 texels of the texture (a quad uses the field when its
    /// source is this rectangle, mirrored or not, to 0.02 texel).
    pub src: UiRect,
    /// Field texel of the atlas at the rectangle's top-left corner; the field covers
    /// `src` scaled by [`UiField::scale`].
    pub at: [u32; 2],
    /// Art drawn soft: the atlas texel at the top-left corner of its layers block (the
    /// field's size; red the alpha inside the outline, green outside it).
    pub layers: Option<[u32; 2]>,
}

/// Shape fields of a 2D interface texture ([`UiBackend::set_ui_texture_field`];
/// `documentation/rendering/ui-scaling.md`, "Shape fields"): multi-channel signed distance
/// fields of outlines in the texture, which replace the coverage of the texture's magnified
/// quads (colour still sampled from the texture) when crisp text is on.
#[derive(Debug, Clone, Copy)]
pub struct UiField<'a> {
    /// Atlas size in field texels.
    pub size: (u32, u32),
    /// Field texels per texture texel.
    pub scale: f32,
    /// Distance in texture texels from the outline (0.5) to either end of a channel (0, 1).
    pub range: f32,
    /// RGBA8, linear: three distance channels (their median is the distance); in a
    /// layers block ([`UiFieldRect::layers`]) the inner and outer alpha.
    pub pixels: &'a [u8],
    /// The rectangles with a field (at most [`MAX_UI_FIELD_RECTS`]; more are ignored).
    pub rects: &'a [UiFieldRect],
}

/// A frame of 2D interface for [`UiBackend::set_ui`]: commands for a layer of
/// `width`×`height` pixels aligned to the output's top-left corner.
#[derive(Debug, Clone, Copy)]
pub struct UiFrame<'a> {
    /// Layer width (normally the output width).
    pub width: u32,
    /// Layer height.
    pub height: u32,
    /// Commands in draw order.
    pub commands: &'a [UiCommand],
}

/// What draws the 2D interface layer: holds its textures and the frame's commands. The
/// renderer implements it (`opensh_render::Renderer`, whose methods of the same names it
/// forwards to); `opensh_ui::gpu::GpuUi` drives it, so the interface crate needs no GPU
/// code of its own.
pub trait UiBackend {
    /// The backend's error.
    type Error: std::fmt::Display;

    /// Uploads a texture: `levels[0]` is the full image, then its mip chain (possibly
    /// none; [`Self::add_ui_mips`] can make it later).
    fn add_ui_texture(&mut self, levels: &[MipLevel]) -> Result<UiTextureHandle, Self::Error>;

    /// Gives a texture uploaded with level 0 only its mip chain; `false` if the handle is
    /// stale or the texture has its chain already.
    fn add_ui_mips(&mut self, handle: UiTextureHandle) -> bool;

    /// Marks a texture as a font atlas (or not); `false` if the handle is stale.
    fn set_ui_texture_text(&mut self, handle: UiTextureHandle, text: bool) -> bool;

    /// Gives a texture shape fields (or replaces them); `false` if they were refused.
    fn set_ui_texture_field(&mut self, handle: UiTextureHandle, field: &UiField<'_>) -> bool;

    /// Frees a texture; `false` if the handle is stale.
    fn remove_ui_texture(&mut self, handle: UiTextureHandle) -> bool;

    /// Sets (or with `None` clears) the 2D interface drawn over every following frame.
    fn set_ui(&mut self, frame: Option<&UiFrame<'_>>) -> Result<(), Self::Error>;

    /// Renders the interface layer alone, `width`×`height`, over a black frame with
    /// nothing in 3D (headless; the layer shows unchanged).
    fn render_ui_image(&mut self, width: u32, height: u32) -> Result<RgbaImage, Self::Error>;
}

impl<T: UiBackend + ?Sized> UiBackend for &mut T {
    type Error = T::Error;

    fn add_ui_texture(&mut self, levels: &[MipLevel]) -> Result<UiTextureHandle, Self::Error> {
        (**self).add_ui_texture(levels)
    }

    fn add_ui_mips(&mut self, handle: UiTextureHandle) -> bool {
        (**self).add_ui_mips(handle)
    }

    fn set_ui_texture_text(&mut self, handle: UiTextureHandle, text: bool) -> bool {
        (**self).set_ui_texture_text(handle, text)
    }

    fn set_ui_texture_field(&mut self, handle: UiTextureHandle, field: &UiField<'_>) -> bool {
        (**self).set_ui_texture_field(handle, field)
    }

    fn remove_ui_texture(&mut self, handle: UiTextureHandle) -> bool {
        (**self).remove_ui_texture(handle)
    }

    fn set_ui(&mut self, frame: Option<&UiFrame<'_>>) -> Result<(), Self::Error> {
        (**self).set_ui(frame)
    }

    fn render_ui_image(&mut self, width: u32, height: u32) -> Result<RgbaImage, Self::Error> {
        (**self).render_ui_image(width, height)
    }
}

/// The axis-aligned bounds of `dst` turned `degrees` clockwise (screen y down) about
/// `pivot`: what a [`UiCommand::Rotated`] can touch.
pub fn rotated_bounds(dst: UiRect, pivot: [f32; 2], degrees: f32) -> UiRect {
    let (s, c) = degrees.to_radians().sin_cos();
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (x, y) in [
        (dst.x, dst.y),
        (dst.right(), dst.y),
        (dst.x, dst.bottom()),
        (dst.right(), dst.bottom()),
    ] {
        let p = rotate_point([x, y], pivot, s, c);
        x0 = x0.min(p[0]);
        y0 = y0.min(p[1]);
        x1 = x1.max(p[0]);
        y1 = y1.max(p[1]);
    }
    UiRect::new(x0, y0, x1 - x0, y1 - y0)
}

/// `p` turned clockwise (screen y down) about `pivot` by the angle of `sin`, `cos`; the
/// inverse turn is `-sin`.
pub fn rotate_point(p: [f32; 2], pivot: [f32; 2], sin: f32, cos: f32) -> [f32; 2] {
    let (dx, dy) = (p[0] - pivot[0], p[1] - pivot[1]);
    [
        pivot[0] + dx * cos - dy * sin,
        pivot[1] + dx * sin + dy * cos,
    ]
}
