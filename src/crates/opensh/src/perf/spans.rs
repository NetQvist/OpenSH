//! wgpu's own work per frame, from its profiling spans (the `spans` feature;
//! `documentation/rendering/frame-cost.md`, "Measuring").
//!
//! With the feature, wgpu's `profiling` scopes become `tracing` spans; [`Layer`] counts
//! the ones that matter for the frame's cost and its spikes (queued writes, resources,
//! bind groups, pipelines and shaders created, the device's maintenance) on the thread
//! that draws the frames, and [`take`] hands the frame's totals to the performance log.
//! Spans on other threads (loading workers) are not counted.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use tracing::span::Id;
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;

/// One frame's counts and times of wgpu's work.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Totals {
    /// Queued writes (`Queue::write_buffer`, `write_texture`, `write_staging_buffer`):
    /// each takes a new staging buffer of the device.
    pub writes: u32,
    /// Buffers created.
    pub buffers: u32,
    /// Textures created.
    pub textures: u32,
    /// Bind groups created.
    pub bind_groups: u32,
    /// Render and compute pipelines created.
    pub pipelines: u32,
    /// Shader modules created.
    pub shaders: u32,
    /// Time in the creation calls above, ms.
    pub create_ms: f32,
    /// Time in the device's maintenance (`Device::maintain`: freeing what finished
    /// submissions used), ms.
    pub maintain_ms: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Write,
    Buffer,
    Texture,
    BindGroup,
    Pipeline,
    Shader,
    Maintain,
}

fn kind(name: &str) -> Option<Kind> {
    Some(match name {
        "Queue::write_buffer" | "Queue::write_texture" | "Queue::write_staging_buffer" => {
            Kind::Write
        }
        "Device::create_buffer" => Kind::Buffer,
        "Device::create_texture" => Kind::Texture,
        "Device::create_bind_group" => Kind::BindGroup,
        "Device::create_render_pipeline" | "Device::create_compute_pipeline" => Kind::Pipeline,
        "Device::create_shader_module" => Kind::Shader,
        "Device::maintain" => Kind::Maintain,
        _ => return None,
    })
}

thread_local! {
    static FRAME_THREAD: Cell<bool> = const { Cell::new(false) };
    static OPEN: RefCell<Vec<(Kind, Instant)>> = const { RefCell::new(Vec::new()) };
    static TOTALS: Cell<Totals> = Cell::new(Totals::default());
}

/// The calling thread draws the frames (its spans are counted from now on).
pub fn mark_frame_thread() {
    FRAME_THREAD.with(|f| f.set(true));
}

/// The totals since the last call (on the frame thread).
pub fn take() -> Totals {
    TOTALS.with(|t| t.take())
}

/// The `tracing` layer that counts wgpu's spans (installed by `main` with the feature).
#[derive(Debug, Clone, Copy, Default)]
pub struct Layer;

impl<S> tracing_subscriber::Layer<S> for Layer
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_enter(&self, id: &Id, ctx: Context<'_, S>) {
        if !FRAME_THREAD.with(Cell::get) {
            return;
        }
        if let Some(k) = ctx.metadata(id).and_then(|m| kind(m.name())) {
            OPEN.with_borrow_mut(|o| o.push((k, Instant::now())));
        }
    }

    fn on_exit(&self, id: &Id, ctx: Context<'_, S>) {
        if !FRAME_THREAD.with(Cell::get) {
            return;
        }
        let Some(k) = ctx.metadata(id).and_then(|m| kind(m.name())) else {
            return;
        };
        let Some((open, start)) = OPEN.with_borrow_mut(Vec::pop) else {
            return;
        };
        debug_assert_eq!(open, k);
        let ms = start.elapsed().as_secs_f32() * 1e3;
        TOTALS.with(|t| {
            let mut v = t.get();
            match k {
                Kind::Write => v.writes += 1,
                Kind::Buffer => v.buffers += 1,
                Kind::Texture => v.textures += 1,
                Kind::BindGroup => v.bind_groups += 1,
                Kind::Pipeline => v.pipelines += 1,
                Kind::Shader => v.shaders += 1,
                Kind::Maintain => v.maintain_ms += ms,
            }
            if !matches!(k, Kind::Write | Kind::Maintain) {
                v.create_ms += ms;
            }
            t.set(v);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wgpu_span_names_are_classified() {
        assert_eq!(kind("Queue::write_buffer"), Some(Kind::Write));
        assert_eq!(kind("Device::create_render_pipeline"), Some(Kind::Pipeline));
        assert_eq!(kind("Device::maintain"), Some(Kind::Maintain));
        assert_eq!(kind("CommandEncoder::finish"), None);
    }
}
