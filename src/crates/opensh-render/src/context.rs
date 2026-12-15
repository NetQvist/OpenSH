//! GPU context: instance, adapter selection (Vulkan first, ADR 0001) and device.

use std::fmt;
use std::str::FromStr;

use crate::RenderError;
use crate::frame_queue::FrameQueue;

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

/// Options for [`GpuContext::new`].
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

/// wgpu instance, adapter, device and queue. Window-independent; surfaces are created from
/// it later.
#[derive(Debug)]
pub struct GpuContext {
    pub(crate) instance: wgpu::Instance,
    pub(crate) adapter: wgpu::Adapter,
    pub(crate) device: wgpu::Device,
    /// The queue, its buffer writes through an upload ring ([`FrameQueue`]).
    pub(crate) queue: FrameQueue,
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
                // which the process is charged for (`documentation/architecture.md`,
                // "Memory"); and short stalls, since a new block costs about 0.1 ms per MB
                // when first allocated (a 32–64 MB block stalled a scene upload step 3–6 ms;
                // `documentation/rendering/frame.md`, "Scene upload in steps").
                memory_hints: wgpu::MemoryHints::Manual {
                    suballocated_device_memory_block_size: (8 << 20)..(16 << 20),
                },
                ..Default::default()
            })
            .await?;
        let queue = FrameQueue::new(&device, queue);
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            summary,
        })
    }

    /// The adapter in use.
    pub fn adapter_summary(&self) -> &AdapterSummary {
        &self.summary
    }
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
}
