# Diagnostics

The game's performance overlay and log (`opensh/src/perf.rs`; keys, flags and what it shows
in `game/performance-overlay.md`, "Performance overlay"):

- **Stage timers**: `perf::scope(Stage::…)` guards at the stage boundaries of the window
  frame (`window/frame.rs` and `window/scene.rs`, one line per stage); a guard charges the time since the last boundary
  to the running stage, so nested stages are exclusive and the stages add up to the CPU
  frame. Thread-local clock on the main thread; off, a guard is one relaxed atomic load.
- **Simulation thread**: `perf::sim_clock` / `sim_ticks` / `sim_snapshot` add the tick and
  snapshot times to atomics (`sim_thread.rs`), read by the panel four times a second.
- **Frames**: a fixed-capacity ring buffer (`perf::Ring`, 2048 frames) of per-frame samples
  (interval, CPU time, stages, the renderer's wait / encode / present times), summarized
  as mean / 95th percentile / worst (`perf::summarize`).
- **Renderer**: `FrameStats` (draw counts, `acquire_micros`, `cpu_micros`,
  `present_micros`), GPU pass times from timestamp queries (`Renderer::set_gpu_timing`,
  `gpu_times`; `rendering/gpu.md`, "GPU timing"), `gpu_memory`.
- **Memory**: private bytes and the heap by subsystem from `opensh-memtrack` (see
  `memory.md`), the HUD's GPU images (`GameHud::texture_bytes`).
- **Drawing**: the panel is drawn on the CPU with `OverlayCanvas` (8×8 font), uploaded as
  one interface texture and shown with `Renderer::set_ui_top` over whatever interface the
  screen sets (menus, HUD, interim HUD); `--perf-log` writes the same per frame as CSV.
