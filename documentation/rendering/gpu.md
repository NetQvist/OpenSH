# Rendering: backends, GPU memory, GPU timing

## Backends and adapters

`BackendChoice::Auto` uses `WGPU_BACKEND` if set, else Vulkan (ADR 0001); `--backend
vulkan|dx12|gl|metal` overrides. Only the wanted backends are initialised. Adapters are
ranked discrete > integrated > virtual > other > CPU. If the wanted backend has no adapter,
any backend is tried with a logged warning (`ContextOptions::allow_fallback`); with none at
all, `RenderError::NoAdapter` (GPU tests skip on it). Vulkan-only features: none in v1.
DX12 renders the same frame as Vulkan; it needs the larger main-thread stack on Windows
(`building.md`, "Main-thread stack").

## GPU memory

The device asks wgpu for `MemoryHints::MemoryUsage` (smaller allocator blocks: 8–64 MB on the
device, 4–32 MB in host memory, instead of 128–256 / 64–128 MB), which cut the game's reserved
GPU memory from 738 to 495 MB on an OAE patrol at no measurable frame cost.
`Renderer::gpu_memory` returns wgpu's allocated and reserved bytes and `gpu_allocations` the
allocations by resource label (both `None` where the backend has no report);
`game/memory.md` has the budget.

## GPU timing

`gpu_timer.rs`: GPU time per pass of the main frame (the game's performance overlay,
`game/performance-overlay.md`). The device requests `TIMESTAMP_QUERY` and `TIMESTAMP_QUERY_INSIDE_ENCODERS`
when the adapter has both (else neither, and `Renderer::set_gpu_timing(true)` returns
`false`; the overlay then says so). Off by default: no query is written. On,
`encode_frame` writes a timestamp before the shadow pass and after each pass of the frame
graph (`GPU_PASSES`: shadow, reflect (`reflections.md`), forward with terrain, ocean and
sky, effects (with the motion vectors before the particles), precip, exposure, bloom, ui,
tonemap, compose (the temporal pass and the compose pass), `temporal.md`), resolves the 11 stamps into one of 3 readback buffers and
maps it after the submission; a later frame reads it after a non-blocking poll
(`Renderer::gpu_times`, a frame or two old). The poll runs the device's maintenance
(freeing what finished submissions used, the queued writes' staging), which otherwise runs
in the next submit: with timing on it shows in the `encode` stage, not in `present`
(`frame-cost.md`). Not timed: the compute work recorded before the shadow pass (the sea's
blend, the hull map) and the morphs' own submission; except in window frames, whose shadow
and reflection passes are a command buffer of their own (`frame.md`, "Command buffers"):
there the stamp after the reflection is the main command buffer's first, after that
compute work, so the reflection's time holds it and the forward pass's stays its own. A frame with no free buffer is not timed;
secondary views are not timed. `FrameStats::acquire_micros` (waiting for the swap-chain
image) and `present_micros` (submit and present) complete `cpu_micros` for window frames.
