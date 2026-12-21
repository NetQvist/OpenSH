# Rendering: backends, GPU memory, errors and device loss, GPU timing

## Backends and adapters

`BackendChoice::Auto` uses `WGPU_BACKEND` if set, else Vulkan; `--backend
vulkan|dx12|gl|metal` overrides. Only the wanted backends are initialised. Adapters are
ranked discrete > integrated > virtual > other > CPU. If the wanted backend has no adapter,
any backend is tried with a logged warning (`ContextOptions::allow_fallback`); with none at
all, `RenderError::NoAdapter` (GPU tests skip on it). Vulkan-only features: none in v1.
DX12 renders the same frame as Vulkan; it needs the larger main-thread stack on Windows
(`building.md`, "Main-thread stack").

## GPU memory

The device asks wgpu for small allocator blocks (`MemoryHints::Manual`: 8–16 MB on the
device, instead of wgpu's default 128–256 MB), so little memory is reserved but unused, and a
new block stalls an upload step only briefly (`context.rs`).
`Renderer::gpu_memory` returns wgpu's allocated and reserved bytes and `gpu_allocations` the
allocations by resource label (both `None` where the backend has no report);
`game/memory.md` has the budget.

## Errors and device loss

`context.rs`, `upload.rs`. Nothing the GPU reports panics:

- **Error handler.** The device has an uncaptured-error handler (`GpuHealth`): each error
  outside an error scope is counted (`Renderer::gpu_errors`) and logged (out of memory as a
  warning, validation and internal errors as errors), the first 32 in full and the rest only
  counted (*our choice*: a broken draw repeats its error every frame). After a device loss
  the errors echo the loss and are only counted.
- **Out of memory.** Material and data textures (`upload_texture_guarded`: scene textures,
  the sky picture, the cloud map, the one-texel defaults) are created inside an
  out-of-memory error scope. On failure the texture is tried again without its largest mip
  level, then the next, down to the smallest level alone; if none fits, or writing the
  pixels runs out of memory, a one-texel placeholder stands in (*our choice*): opaque white
  for a colour texture, so the material looks untextured; opaque mid grey for a linear data
  texture, the data maps' neutral value (a crew normal map reads flat). One warning per
  texture names it, its size and what it got
  (the size it loaded at, or the placeholder). Other textures and buffers are not checked:
  out of memory there is an uncaptured error, logged.
- **Device loss.** A loss callback records why the device was lost (a driver reset, the GPU
  removed, the device destroyed; `Renderer::device_lost`). From then on
  `render_to_surface` and `render_image` return `RenderError::DeviceLost` with the reason.
  The simulation thread is unharmed, so the shell first writes the emergency patrol save of
  a running game (`crash::emergency_save_now`, the crash reports' save, `game/diagnostics.md`,
  "Emergency save") and logs its path, or why it failed, next to the reason
  (`window/shell/events.rs`, `Shell::redraw_failed`); then the program shuts down with the
  loss in the log and on the console. The device and its resources are not re-created. Losing the window surface (outdated, lost) is not a device
  loss: the surface is reconfigured and the frame skipped (`surface.rs`).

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
