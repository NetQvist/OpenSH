//! Reading back the buffers behind the last main frame
//! (`documentation/rendering/frame-capture.md`).

use super::*;
use crate::bloom::level_size;
use crate::capture::{BufferKind, CapturedBuffer, FrameCapture};
use crate::pass::capture::{CapturePass, CaptureSource};

impl Renderer {
    /// Keeps the following main frames' depth for [`Self::capture_frame`]: the forward pass
    /// throws it away when no later pass reads it. The picture stays the same.
    pub fn set_frame_capture(&mut self, on: bool) {
        self.capture = on;
    }

    /// The buffers the last main frame drew, read back one after another (blocking; tools
    /// and tests, never per frame): the scene's radiance after every pass but the tonemap
    /// (`hdr`), its `depth` (under [`Self::set_frame_capture`]), the largest `bloom` level, the sea's `reflection`, the shadow
    /// cascades (`shadow-0` …) and, under temporal anti-aliasing or motion blur, the
    /// `motion` vectors and the temporal `mask`. What the frame did not draw is left out;
    /// before the first frame, or with the 3D view hidden, there is nothing.
    pub fn capture_frame(&self) -> Result<FrameCapture, RenderError> {
        self.ctx.check_device()?;
        let mut buffers = Vec::new();
        let Some(t) = self.targets.as_ref().filter(|_| !self.world_hidden) else {
            return Ok(FrameCapture { buffers });
        };
        let pass = CapturePass::new(&self.ctx.device);
        let mut take = |name: String, kind, view: &wgpu::TextureView, source, size: (u32, u32)| {
            let texels = pass.read(&self.ctx.device, &self.ctx.queue, view, source, size)?;
            buffers.push(CapturedBuffer {
                name,
                kind,
                width: size.0,
                height: size.1,
                texels,
            });
            Ok::<(), RenderError>(())
        };
        let size = (t.width, t.height);
        let (layers, edge) = self.shadow.layers();
        let drawn = self.stats.shadow_cascades as usize;
        for (i, layer) in layers.iter().take(drawn).enumerate() {
            let name = format!("shadow-{i}");
            let source = CaptureSource::Depth;
            take(name, BufferKind::SunDepth, layer, source, (edge, edge))?;
        }
        let color = CaptureSource::Color;
        if self.stats.reflection_draw_calls > 0
            && let Some((view, size)) = self.reflection.picture(ReflectionSlot::Main)
        {
            take("reflection".into(), BufferKind::Radiance, view, color, size)?;
        }
        let depth = if self.samples > 1 {
            CaptureSource::DepthMsaa
        } else {
            CaptureSource::Depth
        };
        if self.capture {
            take("depth".into(), BufferKind::ViewDepth, &t.depth, depth, size)?;
        }
        if let Some(m) = self
            .temporal
            .targets()
            .filter(|_| self.graphics.motion_vectors())
        {
            take("motion".into(), BufferKind::Motion, &m.motion, color, size)?;
            take("mask".into(), BufferKind::Mask, &m.mask, color, size)?;
        }
        take("hdr".into(), BufferKind::Radiance, &t.hdr, color, size)?;
        if self.stats.bloom_levels > 0
            && let Some(view) = t.bloom.as_ref().and_then(|b| b.views.first())
        {
            let size = level_size(size.0, size.1, 0);
            take("bloom".into(), BufferKind::Radiance, view, color, size)?;
        }
        Ok(FrameCapture { buffers })
    }
}
