//! GPU context: instance, adapter selection (Vulkan first) and device, with the device's
//! error handler and loss watch ([`GpuHealth`]; `documentation/rendering/gpu.md`, "Errors
//! and device loss").

use std::fmt;
use std::str::FromStr;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::RenderError;
use crate::frame_queue::FrameQueue;
use crate::scene::ColorSpace;

/// Requested graphics backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackendChoice {
    /// `WGPU_BACKEND` if set (e.g. `vulkan`, `dx12`, `gl`), otherwise Vulkan.
    #[default]
    Auto,
    /// Vulkan.
    Vulkan,
    /// Direct3D 12 (debugging fallback).
    Dx12,
    /// OpenGL / GLES (debugging fallback).
    Gl,
    /// Metal.
    Metal,
}

impl FromStr for BackendChoice {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "vulkan" | "vk" => Ok(Self::Vulkan),
            "dx12" | "d3d12" => Ok(Self::Dx12),
            "gl" | "gles" | "opengl" => Ok(Self::Gl),
            "metal" | "mtl" => Ok(Self::Metal),
            other => Err(format!(
                "unknown backend {other:?} (auto, vulkan, dx12, gl, metal)"
            )),
        }
    }
}

impl BackendChoice {
    fn backends(self) -> wgpu::Backends {
        match self {
            Self::Auto => wgpu::Backends::from_env().unwrap_or(wgpu::Backends::VULKAN),
            Self::Vulkan => wgpu::Backends::VULKAN,
            Self::Dx12 => wgpu::Backends::DX12,
            Self::Gl => wgpu::Backends::GL,
            Self::Metal => wgpu::Backends::METAL,
        }
    }
}

/// Options for `GpuContext::new`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextOptions {
    /// Preferred backend.
    pub backend: BackendChoice,
    /// If the preferred backend has no adapter, use any available one (logged warning).
    pub allow_fallback: bool,
}

impl Default for ContextOptions {
    fn default() -> Self {
        Self {
            backend: BackendChoice::Auto,
            allow_fallback: true,
        }
    }
}

/// Human-readable description of the adapter in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterSummary {
    /// Adapter (GPU) name.
    pub name: String,
    /// Backend name (`Vulkan`, `Dx12`, …).
    pub backend: String,
    /// Device type (`DiscreteGpu`, `Cpu`, …).
    pub device_type: String,
    /// Driver name and version info.
    pub driver: String,
}

impl fmt::Display for AdapterSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} ({}, {}, {})",
            self.name, self.backend, self.device_type, self.driver
        )
    }
}

/// The timestamp features the GPU timer needs, if the adapter has both.
fn timestamp_features(adapter: &wgpu::Adapter) -> wgpu::Features {
    let both = wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    if adapter.features().contains(both) {
        both
    } else {
        wgpu::Features::empty()
    }
}

/// GPU errors logged in full before the rest are only counted (a broken draw repeats its
/// error every frame). *Our choice.*
const LOGGED_ERRORS: u64 = 32;

/// What the device reports outside an error scope: its uncaptured errors (logged, never a
/// panic) and its loss. Shared with the device's callbacks, which may run on any thread.
#[derive(Debug, Default)]
pub(crate) struct GpuHealth {
    /// Uncaptured errors since the device was created.
    errors: AtomicU64,
    /// Why the device was lost, once it is.
    lost: Mutex<Option<String>>,
    /// Allocations still to fail as if out of memory (tests only set it,
    /// [`GpuHealth::inject_out_of_memory`]).
    injected_oom: AtomicU32,
}

impl GpuHealth {
    /// Notes an uncaptured error and logs it, the first [`LOGGED_ERRORS`] in full (after a
    /// device loss only counted: they echo the loss). Returns whether it was logged.
    pub(crate) fn record_error(&self, error: &wgpu::Error) -> bool {
        let n = self.errors.fetch_add(1, Ordering::Relaxed) + 1;
        if self.loss().is_some() || n > LOGGED_ERRORS {
            return false;
        }
        match error {
            wgpu::Error::OutOfMemory { .. } => {
                tracing::warn!("GPU out of memory outside an allocation check");
            }
            wgpu::Error::Validation { description, .. } => {
                tracing::error!("GPU validation error: {description}");
            }
            wgpu::Error::Internal { description, .. } => {
                tracing::error!("GPU internal error: {description}");
            }
        }
        if n == LOGGED_ERRORS {
            tracing::warn!("further GPU errors are counted, not logged");
        }
        true
    }

    /// Notes the device's loss (the first report wins) and logs it.
    pub(crate) fn record_loss(&self, reason: wgpu::DeviceLostReason, message: &str) {
        let why = match (reason, message.trim()) {
            (wgpu::DeviceLostReason::Destroyed, "") => "device destroyed".to_owned(),
            (wgpu::DeviceLostReason::Destroyed, m) => format!("device destroyed: {m}"),
            (wgpu::DeviceLostReason::Unknown, "") => "device lost".to_owned(),
            (wgpu::DeviceLostReason::Unknown, m) => format!("device lost: {m}"),
        };
        let mut lost = self
            .lost
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if lost.is_none() {
            tracing::error!("GPU {why}");
            *lost = Some(why);
        }
    }

    /// Why the device was lost, once it is.
    pub(crate) fn loss(&self) -> Option<String> {
        self.lost
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Uncaptured errors since the device was created.
    pub(crate) fn errors(&self) -> u64 {
        self.errors.load(Ordering::Relaxed)
    }

    /// Takes one injected allocation failure, if any is left.
    pub(crate) fn take_injected_failure(&self) -> bool {
        self.injected_oom
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
            .is_ok()
    }

    /// Makes the next `n` checked allocations fail as if out of memory.
    #[cfg(test)]
    pub(crate) fn inject_out_of_memory(&self, n: u32) {
        self.injected_oom.store(n, Ordering::Relaxed);
    }

    /// Registers the error handler and the loss callback on `device`.
    fn watch(device: &wgpu::Device) -> Arc<Self> {
        let health = Arc::new(Self::default());
        let h = Arc::clone(&health);
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            h.record_error(&e);
        }));
        let h = Arc::clone(&health);
        device.set_device_lost_callback(move |reason, message| h.record_loss(reason, &message));
        health
    }
}

/// wgpu instance, adapter, device and queue. Window-independent; surfaces are created from
/// it later.
#[derive(Debug)]
pub struct GpuContext {
    pub(crate) instance: wgpu::Instance,
    pub(crate) adapter: wgpu::Adapter,
    pub(crate) device: wgpu::Device,
    /// The queue, its buffer writes through an upload ring ([`FrameQueue`]).
    pub(crate) queue: FrameQueue,
    /// The device's uncaptured errors and loss.
    pub(crate) health: Arc<GpuHealth>,
    /// One-texel textures that stand in for a texture the GPU had no memory for
    /// (`upload::upload_texture_guarded`), by colour space ([`GpuContext::placeholder`]).
    placeholders: Placeholders,
    summary: AdapterSummary,
}

fn rank(t: wgpu::DeviceType) -> u8 {
    match t {
        wgpu::DeviceType::DiscreteGpu => 0,
        wgpu::DeviceType::IntegratedGpu => 1,
        wgpu::DeviceType::VirtualGpu => 2,
        wgpu::DeviceType::Other => 3,
        wgpu::DeviceType::Cpu => 4,
    }
}

/// Wakes the thread that is blocked in [`block_on`].
struct ThreadWaker(std::thread::Thread);

impl std::task::Wake for ThreadWaker {
    fn wake(self: std::sync::Arc<Self>) {
        self.0.unpark();
    }
}

/// Runs a future to completion on the calling thread (park until woken).
pub(crate) fn block_on<F: std::future::Future>(fut: F) -> F::Output {
    let mut fut = std::pin::pin!(fut);
    let waker = std::task::Waker::from(std::sync::Arc::new(ThreadWaker(std::thread::current())));
    let mut cx = std::task::Context::from_waker(&waker);
    loop {
        if let std::task::Poll::Ready(v) = fut.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park();
    }
}

impl GpuContext {
    /// Creates the context, blocking until the device is ready.
    pub fn new(options: ContextOptions) -> Result<Self, RenderError> {
        block_on(Self::new_async(options))
    }

    async fn pick(instance: &wgpu::Instance, backends: wgpu::Backends) -> Option<wgpu::Adapter> {
        let mut adapters = instance.enumerate_adapters(backends).await;
        // Stable sort: best device type first, enumeration order among equals.
        adapters.sort_by_key(|a| rank(a.get_info().device_type));
        adapters.into_iter().next()
    }

    async fn new_async(options: ContextOptions) -> Result<Self, RenderError> {
        let wanted = options.backend.backends();
        let make_instance = |backends| {
            wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            })
        };
        // Initialise only the wanted backends (faster start-up); all of them on fallback.
        let mut instance = make_instance(wanted);
        let adapter = match Self::pick(&instance, wanted).await {
            Some(a) => a,
            None if options.allow_fallback => {
                instance = make_instance(wgpu::Backends::all());
                let a = Self::pick(&instance, wgpu::Backends::all())
                    .await
                    .ok_or_else(|| RenderError::NoAdapter(format!("requested {wanted:?}")))?;
                tracing::warn!(
                    "no adapter for {wanted:?}; falling back to {:?}",
                    a.get_info().backend
                );
                a
            }
            None => return Err(RenderError::NoAdapter(format!("requested {wanted:?}"))),
        };
        let info = adapter.get_info();
        let summary = AdapterSummary {
            name: info.name.clone(),
            backend: format!("{:?}", info.backend),
            device_type: format!("{:?}", info.device_type),
            driver: format!("{} {}", info.driver, info.driver_info)
                .trim()
                .to_owned(),
        };
        tracing::info!("GPU adapter: {summary}");
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("opensh device"),
                // Optional: filtered `Rgba32Float` ocean grids (else `Rgba16Float`); GPU
                // pass timing (`gpu_timer`, both timestamp features or neither); the
                // adapter's own format features (MSAA 2x and 8x besides the guaranteed 4x).
                required_features: adapter.features()
                    & (wgpu::Features::FLOAT32_FILTERABLE
                        | wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES
                        | timestamp_features(&adapter)),
                required_limits: adapter.limits(),
                // Small memory blocks (8–16 MB device, 4–8 MB host and staging instead of
                // the default 128–256 / 64–128 MB): far less memory reserved but unused,
                // which the process is charged for (`documentation/game/memory.md`,
                // "Rules"); and short stalls, since a new block costs about 0.1 ms per MB
                // when first allocated (a 32–64 MB block stalled a scene upload step 3–6 ms;
                // `documentation/rendering/gpu.md`, "GPU memory").
                memory_hints: wgpu::MemoryHints::Manual {
                    suballocated_device_memory_block_size: (8 << 20)..(16 << 20),
                },
                ..Default::default()
            })
            .await?;
        let health = GpuHealth::watch(&device);
        let queue = FrameQueue::new(&device, queue);
        let placeholders = Placeholders::new(&device, &queue);
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            health,
            placeholders,
            summary,
        })
    }

    /// The adapter in use.
    pub fn adapter_summary(&self) -> &AdapterSummary {
        &self.summary
    }

    /// `Err(RenderError::DeviceLost)` once the device is lost: nothing more can be drawn
    /// with it, and the caller shuts down with the reason.
    pub(crate) fn check_device(&self) -> Result<(), RenderError> {
        match self.health.loss() {
            Some(why) => Err(RenderError::DeviceLost(why)),
            None => Ok(()),
        }
    }

    /// The one-texel stand-in for a texture of `color_space` the GPU had no memory for:
    /// opaque white for a colour (sRGB) texture, so the material looks untextured; opaque
    /// mid grey for a linear data texture, the neutral value of the data maps (a crew
    /// normal map then reads flat, a caustics map even). *Our choice.*
    pub(crate) fn placeholder(&self, color_space: ColorSpace) -> wgpu::TextureView {
        match color_space {
            ColorSpace::Srgb => self.placeholders.srgb.clone(),
            ColorSpace::Linear => self.placeholders.linear.clone(),
        }
    }
}

/// The textures of [`GpuContext::placeholder`].
#[derive(Debug)]
struct Placeholders {
    srgb: wgpu::TextureView,
    linear: wgpu::TextureView,
}

impl Placeholders {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        Self {
            srgb: texel(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb, [255; 4]),
            linear: texel(
                device,
                queue,
                wgpu::TextureFormat::Rgba8Unorm,
                [128, 128, 128, 255],
            ),
        }
    }
}

/// A one-texel texture of `format` holding `rgba`.
fn texel(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    rgba: [u8; 4],
) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width: 1,
        height: 1,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("missing texture"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    queue.write_texture(
        texture.as_image_copy(),
        &rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_backend() {
        assert_eq!("VK".parse::<BackendChoice>(), Ok(BackendChoice::Vulkan));
        assert_eq!("dx12".parse::<BackendChoice>(), Ok(BackendChoice::Dx12));
        assert_eq!("opengl".parse::<BackendChoice>(), Ok(BackendChoice::Gl));
        assert!("glide".parse::<BackendChoice>().is_err());
    }

    fn validation(text: &str) -> wgpu::Error {
        wgpu::Error::Validation {
            source: Box::new(std::io::Error::other(text.to_owned())),
            description: text.to_owned(),
        }
    }

    #[test]
    fn uncaptured_errors_are_logged_then_counted_never_a_panic() {
        let health = GpuHealth::default();
        let oom = wgpu::Error::OutOfMemory {
            source: Box::new(std::io::Error::other("no memory")),
        };
        assert!(health.record_error(&oom));
        let logged = (1..100)
            .filter(|i| health.record_error(&validation(&format!("bad draw {i}"))))
            .count();
        assert_eq!(logged as u64, LOGGED_ERRORS - 1);
        assert_eq!(health.errors(), 100);
    }

    #[test]
    fn simulated_device_loss_is_reported_once_and_stops_drawing() {
        let health = GpuHealth::default();
        assert_eq!(health.loss(), None);
        health.record_loss(wgpu::DeviceLostReason::Unknown, "driver reset");
        health.record_loss(wgpu::DeviceLostReason::Destroyed, "");
        assert_eq!(health.loss().as_deref(), Some("device lost: driver reset"));
        // Errors after the loss echo it: counted, not logged.
        assert!(!health.record_error(&validation("parent device is lost")));
        assert_eq!(health.errors(), 1);
    }

    #[test]
    fn injected_allocation_failures_run_out() {
        let health = GpuHealth::default();
        health.inject_out_of_memory(2);
        assert!(health.take_injected_failure());
        assert!(health.take_injected_failure());
        assert!(!health.take_injected_failure());
    }

    /// A real device loss (the device destroyed) reaches the loss callback; the context
    /// then refuses to draw with the reason, and nothing panics.
    #[test]
    fn gpu_device_loss_is_caught() {
        let ctx = match GpuContext::new(ContextOptions::default()) {
            Ok(c) => c,
            Err(RenderError::NoAdapter(why)) => {
                eprintln!("skipping GPU test: {why}");
                return;
            }
            Err(e) => panic!("context setup failed: {e}"),
        };
        assert!(ctx.check_device().is_ok());
        ctx.device.destroy();
        let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
        match ctx.check_device() {
            Err(RenderError::DeviceLost(why)) => assert!(why.contains("destroyed"), "{why}"),
            other => panic!("expected a device loss, got {other:?}"),
        }
        // Work on the lost device is an error for the handler, not a panic.
        let _ = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("after loss"),
            size: 256,
            usage: wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
    }
}
