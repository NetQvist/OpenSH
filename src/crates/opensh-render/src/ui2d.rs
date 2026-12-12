//! 2D interface layer (`documentation/rendering.md`, "2D interface"; ADR 0008): textured
//! quads, fills and side-area extension drawn at screen resolution into a linear,
//! premultiplied layer that the tonemap pass composites over the tonemapped frame (the
//! interface is not lit and not exposed).
//!
//! The input is renderer-neutral: [`UiCommand`]s in screen pixels referring to textures
//! uploaded with [`crate::Renderer::add_ui_texture`] (RGBA8 sRGB, straight alpha, with the
//! caller's mip chain). `opensh-ui` converts its draw list into these commands.
//!
//! Sampling matches the CPU reference (`opensh_ui::raster`): texels are fetched, not
//! hardware-filtered, so they can be premultiplied in linear light before filtering and
//! clamped to the quad's source rectangle at every mip level; magnification is
//! Catmull-Rom bicubic on level 0, minification trilinear over the mip chain; quad edges
//! get the pixel's area coverage.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use crate::camera::{Camera, DEFAULT_FOV_Y};
use crate::handle::Handle;
use crate::renderer::FrameDesc;
use crate::scene::{Background, Lighting};

/// Marker kind for 2D interface texture handles.
#[derive(Debug)]
pub enum UiTextureKind {}

/// Handle to a texture uploaded with [`crate::Renderer::add_ui_texture`].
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

/// A frame of 2D interface for [`crate::Renderer::set_ui`]: commands for a layer of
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

/// A frame with nothing in 3D: black background, no objects. For screens that are 2D
/// only (menus) and for headless UI rendering through [`crate::Renderer::render_image`]
/// (the tonemap maps black to black, so the layer shows unchanged).
pub fn blank_frame() -> FrameDesc<'static> {
    FrameDesc {
        camera: Camera::look_at(Vec3::Z, Vec3::ZERO, DEFAULT_FOV_Y, 0.1, 10.0),
        lighting: Lighting {
            sun_color: Vec3::ZERO,
            sky_color: Vec3::ZERO,
            ground_color: Vec3::ZERO,
            background: Background::Color(Vec3::ZERO),
            ..Lighting::default()
        },
        instances: &[],
        delta_time: None,
    }
}

/// Side band width in pixels averaged by [`UiCommand::ExtendEdges`] (as the CPU raster).
pub(crate) const EDGE_BAND: i32 = 6;

/// Instance data of one quad (`ui2d.wgsl`, `Quad`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, PartialEq)]
pub(crate) struct QuadRaw {
    /// Covered area after clipping: x0, y0, x1, y1 (pixels).
    pub area: [f32; 4],
    /// Destination x, y, w, h.
    pub dst: [f32; 4],
    /// Source x, y, w, h (level-0 texels, signed).
    pub src: [f32; 4],
    /// Image: linear tint rgb and alpha. Fill: premultiplied linear colour.
    pub color: [f32; 4],
    /// 0 = image, 1 = fill.
    pub mode: u32,
    pub _pad: [u32; 3],
}

/// Parameters of one side-area extension (`ui2d.wgsl`, `Edges`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, PartialEq, Eq)]
pub(crate) struct EdgeParams {
    /// Content pixels: x0, y0, x1, y1 (half-open).
    pub content: [i32; 4],
    /// Layer width, height, blur radius, band width.
    pub size: [i32; 4],
}

/// One step of the layer's recording.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Step {
    /// Instanced quads with one texture (`None`: fills only).
    Draw {
        texture: Option<UiTextureHandle>,
        instances: std::ops::Range<u32>,
    },
    /// Side-area extension with `EdgeParams` number `index`.
    Edges { index: u32 },
}

/// A frame converted for the GPU.
#[derive(Debug, Default)]
pub(crate) struct Packed {
    pub quads: Vec<QuadRaw>,
    pub edges: Vec<EdgeParams>,
    pub steps: Vec<Step>,
}

fn srgb_to_linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn premultiplied(c: [u8; 4]) -> [f32; 4] {
    let a = f32::from(c[3]) / 255.0;
    [
        srgb_to_linear(c[0]) * a,
        srgb_to_linear(c[1]) * a,
        srgb_to_linear(c[2]) * a,
        a,
    ]
}

/// Converts commands to instances and steps; consecutive quads share a draw while the
/// texture stays the same (fills join any draw). Images whose texture `is_live` rejects
/// are skipped, like degenerate or off-screen quads.
pub(crate) fn pack(frame: &UiFrame<'_>, is_live: impl Fn(UiTextureHandle) -> bool) -> Packed {
    let screen = UiRect::new(0.0, 0.0, frame.width as f32, frame.height as f32);
    let mut out = Packed::default();
    let push = |out: &mut Packed, texture: Option<UiTextureHandle>, quad: QuadRaw| {
        let n = out.quads.len() as u32;
        out.quads.push(quad);
        if let Some(Step::Draw {
            texture: t,
            instances,
        }) = out.steps.last_mut()
        {
            match (*t, texture) {
                (a, b) if a == b => {}
                (_, None) => {}
                (None, Some(b)) => *t = Some(b),
                _ => {
                    out.steps.push(Step::Draw {
                        texture,
                        instances: n..n + 1,
                    });
                    return;
                }
            }
            instances.end = n + 1;
        } else {
            out.steps.push(Step::Draw {
                texture,
                instances: n..n + 1,
            });
        }
    };
    let area_of = |r: UiRect| [r.x, r.y, r.right(), r.bottom()];
    for cmd in frame.commands {
        match *cmd {
            UiCommand::Image {
                texture,
                src,
                dst,
                tint,
                clip,
            } => {
                if dst.w <= 0.0 || dst.h <= 0.0 || src.w == 0.0 || src.h == 0.0 {
                    continue;
                }
                if !is_live(texture) {
                    continue;
                }
                let Some(mut area) = dst.intersect(&screen) else {
                    continue;
                };
                if let Some(c) = clip {
                    match area.intersect(&c) {
                        Some(a) => area = a,
                        None => continue,
                    }
                }
                let color = [
                    srgb_to_linear(tint[0]),
                    srgb_to_linear(tint[1]),
                    srgb_to_linear(tint[2]),
                    f32::from(tint[3]) / 255.0,
                ];
                push(
                    &mut out,
                    Some(texture),
                    QuadRaw {
                        area: area_of(area),
                        dst: [dst.x, dst.y, dst.w, dst.h],
                        src: [src.x, src.y, src.w, src.h],
                        color,
                        mode: 0,
                        _pad: [0; 3],
                    },
                );
            }
            UiCommand::Fill { dst, color } => {
                let Some(area) = dst.intersect(&screen) else {
                    continue;
                };
                push(
                    &mut out,
                    None,
                    QuadRaw {
                        area: area_of(area),
                        dst: [dst.x, dst.y, dst.w, dst.h],
                        src: [0.0; 4],
                        color: premultiplied(color),
                        mode: 1,
                        _pad: [0; 3],
                    },
                );
            }
            UiCommand::ExtendEdges { content } => {
                let (w, h) = (frame.width as i32, frame.height as i32);
                let cx0 = (content.x.ceil() as i32).clamp(0, w);
                let cx1 = (content.right().floor() as i32).clamp(0, w);
                let cy0 = (content.y.ceil() as i32).clamp(0, h);
                let cy1 = (content.bottom().floor() as i32).clamp(0, h);
                if cx1 <= cx0 || cy1 <= cy0 || (cx0 == 0 && cy0 == 0 && cx1 == w && cy1 == h) {
                    continue;
                }
                out.steps.push(Step::Edges {
                    index: out.edges.len() as u32,
                });
                out.edges.push(EdgeParams {
                    content: [cx0, cy0, cx1, cy1],
                    size: [w, h, (h.max(w) / 12).max(2), EDGE_BAND],
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handle::Slots;

    #[test]
    fn layout_sizes() {
        assert_eq!(std::mem::size_of::<QuadRaw>(), 80);
        assert_eq!(std::mem::size_of::<EdgeParams>(), 32);
    }

    #[test]
    fn batches_by_texture_and_skips_degenerate() {
        let mut slots: Slots<UiTextureKind, ()> = Slots::default();
        let a = slots.insert(());
        let b = slots.insert(());
        let dead = slots.insert(());
        slots.remove(dead);
        let img = |texture, x: f32| UiCommand::Image {
            texture,
            src: UiRect::new(0.0, 0.0, 4.0, 4.0),
            dst: UiRect::new(x, 0.0, 4.0, 4.0),
            tint: [255; 4],
            clip: None,
        };
        let fill = UiCommand::Fill {
            dst: UiRect::new(0.0, 0.0, 2.0, 2.0),
            color: [255, 255, 255, 128],
        };
        let cmds = [
            fill,
            img(a, 0.0),
            img(a, 4.0),
            fill,
            img(dead, 0.0),
            img(b, 0.0),
            img(b, 100.0), // off screen
            UiCommand::ExtendEdges {
                content: UiRect::new(4.0, 0.0, 8.0, 16.0),
            },
            img(a, 0.0),
        ];
        let p = pack(
            &UiFrame {
                width: 16,
                height: 16,
                commands: &cmds,
            },
            |h| slots.get(h).is_some(),
        );
        assert_eq!(p.quads.len(), 6);
        assert_eq!(
            p.steps,
            vec![
                Step::Draw {
                    texture: Some(a),
                    instances: 0..4
                },
                Step::Draw {
                    texture: Some(b),
                    instances: 4..5
                },
                Step::Edges { index: 0 },
                Step::Draw {
                    texture: Some(a),
                    instances: 5..6
                },
            ]
        );
        assert_eq!(p.edges[0].content, [4, 0, 12, 16]);
        assert_eq!(p.edges[0].size, [16, 16, 2, EDGE_BAND]);
        // Fill colour premultiplied in linear light: white at half alpha.
        assert!((p.quads[0].color[0] - 128.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn clip_shrinks_the_area_only() {
        let mut slots: Slots<UiTextureKind, ()> = Slots::default();
        let a = slots.insert(());
        let cmds = [UiCommand::Image {
            texture: a,
            src: UiRect::new(0.0, 0.0, 8.0, 8.0),
            dst: UiRect::new(-2.0, 1.0, 8.0, 8.0),
            tint: [255; 4],
            clip: Some(UiRect::new(0.0, 0.0, 4.0, 100.0)),
        }];
        let p = pack(
            &UiFrame {
                width: 16,
                height: 16,
                commands: &cmds,
            },
            |_| true,
        );
        assert_eq!(p.quads[0].area, [0.0, 1.0, 4.0, 9.0]);
        assert_eq!(p.quads[0].dst, [-2.0, 1.0, 8.0, 8.0]);
    }
}
