# Performance

How we keep loading, the simulation step and the frame fast, and how we measure. The shared
building blocks named here are described in `shared-code/README.md`; measured test costs:
`test-speed.md`; build speed: `documentation/building.md`.

## Principles
- Always consider performance in important processes: data loading and parsing, asset
  conversion, streaming, the simulation step, rendering a frame. Pick algorithms and data
  layouts with that in mind from the start.
- Don't micro-optimise unmeasured code; measure first (timings, a profiler), then optimise.
- When there is no other work, measure and improve performance.
- An optimisation keeps each system's input contract. Before narrowing what a system reads
  (for example only the events the step itself added, `events[first..]`), check what its
  callers and tests feed it: the damage and fire tests queue this tick's hits before the
  step, so those systems read every event of the tick. A behaviour-identity check (mission
  hashes) must also run the unit and integration tests, which set up states a mission
  never does.

## Loading
- Keep the full preload of a mission's stations (HUD pages, rooms, deck crews, pipeline
  variants) behind the loading screen: nothing is loaded on first use during play.
- Data read once per data set: a library, index or table derived from the data files
  (the library index, the clip and state-graph indexes, the ASW library, the radar sets)
  is read once and shared (`opensh_assets::model::shared_cell`, or kept in the state like
  `AswState::library`), never per unit, group or cache: the ASW library read per
  campaign group was 2 GB of reading in one career load. Check a change's `bench-io`
  lines (`tools/load_bench.py`, `documentation/game/load-benchmark/README.md`): files read again, megabytes.
- Models built on several threads fork one warmed cache per worker (`AssetCache::fork`),
  never a fresh cache each.
- A value several readers derive from one unit's files (a boat's assembled model) is built
  once per load through `opensh_assets::shared`, never once per reader; a loader takes its
  own `shared::hold`, so tests and tools share what the game's loading screen shares, and
  a catalogue that serves many loads keeps what it read (classes, fits, the set's tables;
  `documentation/simulation/performance.md`, "Mission loading").
- Lookups in data that can grow (a save's sections, the campaign layers) go through an
  index, never a scan per item: a repeated-key scan per key took 97 s on a large save.

## Per tick and per frame
- Per-tick and per-frame work spread over the cores goes to the shared worker pool
  (`opensh_core::parallel`), never to threads started per call: a start costs tens of
  microseconds, and on a loaded machine a started thread that waits for a core stalls the
  caller (`documentation/simulation/performance.md`). Load-time work may still use
  `std::thread::scope`.
- Per-frame and per-publish work does not allocate in a steady state: keep working lists in
  a scratch struct and clear them (`FrameScratch`, the simulation's `scratch`), refill owned
  copies of inputs in place (`refill`), and share data that changes rarely by `Arc` (a
  snapshot's unit texts, the career board's radio log) instead of cloning it each time.
- Data derived from a fixed topology is derived once, not per write: an animated mesh keeps
  its submeshes' vertex order from the upload and gathers each pose into a reused list
  (`import::CrewInstances`), instead of rebuilding a whole mesh and compacting it again.
- Presentation work for what no view shows is skipped at its source, not culled after it
  was built: the bridge watch, the world's morphs, the effects and the harbour pieces
  while a room or a full-screen page covers the main view and no inset shows the world
  (`Scene3d::world_seen`), with the state still recorded (`code-conventions.md`, "Camera
  state never feeds world state"; `EffectsTracker::record_hidden`; the terrain stream
  keeps following the eye, so nothing pops in when the world shows again).
- Work that depends on a moving input is redone only when the input moved enough to
  change its result, with the bound worked out exactly (the terrain selection's margin,
  `select_tiles_with_margin`), not on a guessed step that changes the picture.
- Work that must stay the same to the bit (pictures compared byte for byte) is sped up
  without reordering floating-point sums: run independent sums side by side in fixed-size
  lanes (`[f32; 8]`, branch-free selects adding `0.0`), each in its original order, and
  the compiler vectorises them (`effects::particles::group_light`, several times faster);
  sort keys with an index tie-break instead of whole records with a stable sort.

## Renderer
- Renderer buffer writes go through `ctx.queue` (`FrameQueue`, `shared-code/render.md`);
  never mix it with a raw `wgpu::Queue` write to the same buffer (the two orders differ).
- Megabytes uploaded every frame or two go through upload buffers kept mapped and reused
  (`ocean::set::Staging`), not `queue.write_buffer`, whose staging is allocated per write and
  freed by the device's maintenance on the render thread.
- A window-sized CPU image redrawn often with little on it (debug panels) is kept, cleared
  and uploaded only where it was drawn or cleared (`OverlayCanvas::{restart, take_changed}`
  + `Renderer::update_overlay`), never allocated and written whole each redraw.
- Work moved to the GPU keeps its CPU version as the tests' reference and a test reading
  the GPU's result back against it (`gpu_hull_map_matches_the_cpu_reference`); the CPU's
  own reads of the result evaluate the same function where asked (`hullwater::HullField`)
  instead of reading back.

## Measuring
- Time the parts of a stage in a private copy first (the effects stage's cost was the sea
  sampling, not the wake trails it was blamed on).
- Time one call per column, and check where a column starts and ends before ranking by it:
  a "submit" time once was mostly `encoder.finish()`, which does wgpu's encoding.
- Profile the game with `--perf-log` in a window (per-stage CPU, per-pass GPU) before and
  after, alternating the two builds on the same scene, and compare the CPU work
  (`cpu_ms − present_ms − gpu_wait_ms`): in a window the present may wait for the display
  (`documentation/rendering/frame-cost.md`).
- Timing on the shared machine (the bench lock, A/B runs, baselines): `test-speed.md`.
