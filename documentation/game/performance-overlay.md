# Game: performance overlay

## Performance overlay

`perf.rs`; for the player to see what is heavy when the game lags, and to send a log.
Ctrl+Shift+F12 (window, menus included) or `--perf-overlay` shows a small panel at the top
right (8×8 text, doubled from 1440 lines up; 40 columns, so it fits 4:3 to 21:9), redrawn
four times a second:

- **FPS and frame time** (start to start of the window frames): mean, 95th percentile and
  worst over the last 5 s, and a graph of the last frames (one bar each, newest right,
  0–50 ms; lines at 60 and 30 FPS; green, yellow above 16.9 ms, red above 34.5 ms).
- **CPU frame by stage**, mean and worst over the last 2 s (`perf::Stage`, exclusive:
  nested stages are not counted in their parent, and the stages add up to the frame):
  `sim` (taking the simulation's snapshots and events, script orders), `hud_build` (the
  HUD's draw list), `audio`, `world` (unit models, ships, guns, crews, draw list),
  `land` (terrain and harbours), `effects`, `sea` (wave grids to the GPU), `hud_upload`
  (the HUD and the screens under it to the renderer), `map` (the map image, while a map
  is open), `render` (split into `gpu wait`: waiting for the swap-chain image, i.e. the GPU
  or the display's refresh; `encode`: recording the frame; `present`: submitting and
  presenting), `other` (everything else on the main thread).
- **GPU frame** and time per pass (shadow, reflect, forward, effects, precip, exposure, bloom, ui,
  tonemap) from timestamp queries, a frame or two old; "no timestamp queries" where the
  device lacks them (`rendering/gpu.md`, "GPU timing").
- **Simulation**: mean tick time and ticks per second on the simulation thread, snapshot
  capture time, the time compression asked for and achieved (or "paused").
- **Draws**: draw calls, instances, triangles, shadow draw calls, interface draw calls,
  particles of the last frame.
- **Memory (MB)**, sampled once a second: private bytes, the HUD's images on the GPU,
  wgpu's allocated / reserved GPU memory, and in a `memtrack` build the heap and its six
  largest subsystems (`architecture.md`, "Memory").

`--perf-log <file.csv>` writes one row per window frame (also with the overlay hidden),
times in ms and memory in MB: `time_s, frame_ms, cpu_ms`, one `<stage>_ms` column per
stage, `gpu_wait_ms, encode_ms, present_ms, submit_ms` (`submit_ms`: the `queue.submit`
part of `present_ms`), `gpu_<pass>_ms` per pass and `gpu_total_ms`
(empty without timestamp queries), `draw_calls, instances, triangles, shadow_draw_calls,
ui_draw_calls, particles`, `sim_tick_ms, sim_ticks_per_s, sim_snapshot_ms` (per panel
interval), `compression, effective, paused`, `private_mb, gpu_allocated_mb,
gpu_reserved_mb, hud_textures_mb` (per second), then `finish_ms` (the `encoder.finish`
part of `present_ms`, before the submission: wgpu encodes the recorded passes there),
`reflection_draw_calls, terrain_tiles`, `allocs, alloc_kb` (heap allocations on the main
thread in the frame; a `memtrack` build, else 0), `wgpu_writes, wgpu_buffers,
wgpu_textures, wgpu_bind_groups, wgpu_pipelines, wgpu_shaders, wgpu_create_ms,
wgpu_maintain_ms` (wgpu's queued writes, resources created and the time creating them, its
maintenance; a `spans` build, else 0: `perf::spans` counts wgpu's profiling spans) and one
`<stage>_allocs` column per stage (`memtrack`). `tools/frame_bench.py` runs scenes with the
log and summarises it (`rendering/frame-cost.md`, "Benchmark"). Example:

```
cargo run --release -p opensh -- --data ../assets/oae --campaign --perf-overlay --perf-log ../../opensh-perf.csv
```

Cost: off, each stage boundary is one relaxed atomic load and nothing is recorded; on,
two clock reads per boundary, a 400 × 300 panel drawn and uploaded four times a second
and the timestamp queries.
