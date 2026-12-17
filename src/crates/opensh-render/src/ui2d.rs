//! 2D interface layer (`documentation/rendering/ui-backend.md`, "2D interface"; ADR 0008): textured
//! quads, fills and side-area extension drawn at screen resolution into a premultiplied
//! layer of sRGB-encoded values that the tonemap pass composites over the tonemapped frame
//! in gamma space, as the original's 2D interface blended (the interface is not lit and not
//! exposed).
//!
//! The input is renderer-neutral: [`UiCommand`]s in screen pixels referring to textures
//! uploaded with [`crate::Renderer::add_ui_texture`] (RGBA8 sRGB, straight alpha, with the
//! caller's mip chain). `opensh-ui` converts its draw list into these commands. The input
//! types and [`UiBackend`] (which the renderer implements) live in `opensh_gfx::ui2d` and
//! are re-exported here.
//!
//! Sampling matches the CPU reference (`opensh_ui::raster`): texels are fetched, not
//! hardware-filtered, so they can be premultiplied in linear light before filtering (the
//! filtered sample is encoded before it is tinted and blended) and
//! clamped to the quad's source rectangle at every mip level; magnification is
//! Catmull-Rom bicubic on level 0, minification trilinear over the mip chain; quad edges
//! get the pixel's area coverage.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use crate::camera::{Camera, DEFAULT_FOV_Y};
use crate::renderer::FrameDesc;
use crate::scene::{Background, Lighting};

#[cfg(test)]
mod tests;

pub use opensh_gfx::ui2d::*;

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
    /// Rotated image: cos, sin of the clockwise turn, pivot x, y (pixels).
    pub rot: [f32; 4],
    /// 0 = image, 1 = fill, 2 = rotated image.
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

/// A fill colour for the layer: its sRGB (encoded) values premultiplied (the layer blends
/// in gamma space, `ui2d.wgsl`).
fn premultiplied(c: [u8; 4]) -> [f32; 4] {
    let a = f32::from(c[3]) / 255.0;
    [
        f32::from(c[0]) / 255.0 * a,
        f32::from(c[1]) / 255.0 * a,
        f32::from(c[2]) / 255.0 * a,
        a,
    ]
}

/// Adds `quad` to the draw in progress when it uses the same texture (fills join any draw),
/// else starts a new draw.
fn push_quad(out: &mut Packed, texture: Option<UiTextureHandle>, quad: QuadRaw) {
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
}

/// Adds the edge-extension step for the picture's `content` rectangle, unless it covers the
/// whole frame or nothing.
fn extend_edges(out: &mut Packed, frame: &UiFrame<'_>, content: UiRect) {
    let (w, h) = (frame.width as i32, frame.height as i32);
    let cx0 = (content.x.ceil() as i32).clamp(0, w);
    let cx1 = (content.right().floor() as i32).clamp(0, w);
    let cy0 = (content.y.ceil() as i32).clamp(0, h);
    let cy1 = (content.bottom().floor() as i32).clamp(0, h);
    if cx1 <= cx0 || cy1 <= cy0 || (cx0 == 0 && cy0 == 0 && cx1 == w && cy1 == h) {
        return;
    }
    out.steps.push(Step::Edges {
        index: out.edges.len() as u32,
    });
    out.edges.push(EdgeParams {
        content: [cx0, cy0, cx1, cy1],
        size: [w, h, (h.max(w) / 12).max(2), EDGE_BAND],
    });
}

/// Converts commands to instances and steps; consecutive quads share a draw while the
/// texture stays the same (fills join any draw). Images whose texture `kind` does not know
/// (`None`) are skipped, like degenerate or off-screen quads; unturned images of a text
/// atlas (`Some(true)`) get mode 3 (crisp text when the option is on).
pub(crate) fn pack(frame: &UiFrame<'_>, kind: impl Fn(UiTextureHandle) -> Option<bool>) -> Packed {
    let screen = UiRect::new(0.0, 0.0, frame.width as f32, frame.height as f32);
    let mut out = Packed::default();
    let area_of = |r: UiRect| [r.x, r.y, r.right(), r.bottom()];
    // Tints multiply the encoded sample (gamma space, `ui2d.wgsl`).
    let tint_of = |tint: [u8; 4]| tint.map(|c| f32::from(c) / 255.0);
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
                let Some(text) = kind(texture) else {
                    continue;
                };
                let Some(mut area) = dst.intersect(&screen) else {
                    continue;
                };
                if let Some(c) = clip {
                    match area.intersect(&c) {
                        Some(a) => area = a,
                        None => continue,
                    }
                }
                push_quad(
                    &mut out,
                    Some(texture),
                    QuadRaw {
                        area: area_of(area),
                        dst: [dst.x, dst.y, dst.w, dst.h],
                        src: [src.x, src.y, src.w, src.h],
                        color: tint_of(tint),
                        rot: [1.0, 0.0, 0.0, 0.0],
                        mode: if text { 3 } else { 0 },
                        _pad: [0; 3],
                    },
                );
            }
            UiCommand::Rotated {
                texture,
                src,
                dst,
                pivot,
                degrees,
                tint,
                clip,
            } => {
                if dst.w <= 0.0 || dst.h <= 0.0 || src.w == 0.0 || src.h == 0.0 {
                    continue;
                }
                if kind(texture).is_none() {
                    continue;
                }
                let bounds = rotated_bounds(dst, pivot, degrees);
                let Some(mut area) = bounds.intersect(&screen) else {
                    continue;
                };
                if let Some(c) = clip {
                    match area.intersect(&c) {
                        Some(a) => area = a,
                        None => continue,
                    }
                }
                let (sin, cos) = degrees.to_radians().sin_cos();
                push_quad(
                    &mut out,
                    Some(texture),
                    QuadRaw {
                        area: area_of(area),
                        dst: [dst.x, dst.y, dst.w, dst.h],
                        src: [src.x, src.y, src.w, src.h],
                        color: tint_of(tint),
                        rot: [cos, sin, pivot[0], pivot[1]],
                        mode: 2,
                        _pad: [0; 3],
                    },
                );
            }
            UiCommand::Fill { dst, color } => {
                let Some(area) = dst.intersect(&screen) else {
                    continue;
                };
                push_quad(
                    &mut out,
                    None,
                    QuadRaw {
                        area: area_of(area),
                        dst: [dst.x, dst.y, dst.w, dst.h],
                        src: [0.0; 4],
                        color: premultiplied(color),
                        rot: [1.0, 0.0, 0.0, 0.0],
                        mode: 1,
                        _pad: [0; 3],
                    },
                );
            }
            UiCommand::ExtendEdges { content } => extend_edges(&mut out, frame, content),
        }
    }
    out
}
