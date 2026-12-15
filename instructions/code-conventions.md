# Code-writing conventions

How we write engine code: layering, modern techniques, readable code, performance. Reuse and
the table of shared building blocks: `shared-code.md`. Mechanics (workspace, lints, errors):
`rust-style.md`; tests: `testing.md`; rendering specifics: `rendering.md`.
**Keep this file current**: when a review, a refactor or a new crate establishes a pattern,
add it here in the same change; remove rules that no longer hold.

## Layering and boundaries
- Parsers (`opensh-formats`) are pure: byte slices in, raw file-level model out; no file I/O,
  no engine conventions, no global state.
- Conversion and interpretation happen once, in a single named place (`opensh-assets` for
  data → engine; `opensh-render` never sees original conventions: parsers output plain
  CPU-side structs, the renderer uploads them).
- Public APIs are small and typed: newtypes for ids and units (`ObjectId`, metres vs original
  units), enums instead of magic numbers or booleans, `Option` instead of sentinel values.
  Keep raw/unknown fields as `unknownNN`-style fields or `Raw` variants rather than guessing.
- Where code lives: `main.rs` only parses arguments and dispatches; the game crate (`opensh`)
  holds wiring and per-frame orchestration only; anything that turns simulation state into
  pictures, sound or text belongs in a library crate.
- Per-set differences (ADR 0019): lower crates never branch on the profile; the executable
  passes values down (`shared-code.md`, `profile`).
- Values the data carries are read from the data at load (through the mod layers), never
  copied into the code as constants, even when a note or the observer quotes the number: a
  mod pack or an edited file must change the game. Constants are only for values with no
  data source (our own or observed), named and listed in `documentation/open-values.md`.
  When touching code that holds a copy of a data value, switch it to the data.
- Video playback, multiplayer and the mission editor are not built unless the observer asks,
  but nothing may block them: the simulation stays deterministic with commands in and
  snapshots out (multiplayer), missions load as data through one path that a writer could
  share (editor), and menus and loading leave room for a video stage.

## Size limits (targets for new and changed code)
Existing oversized files are split by the structure refactor; do not add to them.
- A source file over about 800 non-test lines is split along its seams (one concept per module).
- Inline tests over about 150 lines move to a sibling `tests.rs` (`#[cfg(test)] mod tests;`),
  as in `hazards/tests.rs`, `weather/tests.rs`, `save/tests.rs`.
- A function over about 120 lines is split.
- More than 7 parameters: pass a context struct instead.
- Splitting a module: the parent keeps its state types and the tick; child files take one
  step each (`use super::*;`, `pub(super)` for what siblings call), and the parent
  re-exports them (`pub use child::*;`) so public paths stay. A long per-tick function
  becomes named steps sharing a small context struct (`physics/vertical_step.rs`,
  `sensors/acoustic/detection.rs`, `asw/escort/think.rs`); keep the evaluation order and
  the floating-point expressions unchanged.

## Camera state never feeds world state
The camera does not affect the world (the observer's rule): world state never depends on the
camera. What the sea, waves, foam, wakes, spray, caustics, the crew and the rooms show is a
function of game time and the game's state only; the camera chooses only perspective, level
of detail and what is culled. Pure presentation work may be skipped while nothing is seen,
provided what is shown is rebuilt from the game's state when it is seen.
- Procedural patterns are anchored to the world, never to the render origin (which follows
  the focused unit and the free camera) or the camera: hand the shader the origin's world
  position reduced in `f64` by the pattern's period (`ocean::cascade_offset`,
  `gpu::pattern_anchor`, `wake::flow_offset`) and make the noise repeat with that period
  (hash of the cell modulo the period). A hash of an unreduced camera-relative cell slides
  with the origin.
- Rasterised fields (the hull map) are anchored to what they describe (the hull), not
  snapped to the render frame.
- Anything recorded over time (trail samples, emission) sits on a lattice of game time, not
  on frames or snapshot arrivals: interpolate between the states around each lattice time.
  Particles are closed-form functions of game time and seeds.
- Figures and moving parts (crew, hanging items): what they show at a game time is a
  function of the game alone. Record the game's cues every frame cheaply (a comparison, a
  push on change; `CrewTimeline::record`, `InteriorPose::record_hull`) and do no animation
  work while unseen (no clip sampling, graph stepping, skinning or pendulum steps); when
  drawn, bring them up to the game's time on a fixed lattice of game time
  (`CrewTimeline::catch_up`, `InteriorPose::update`), so a thing drawn every frame and one
  drawn only now show the same. Nothing that advances them takes a camera, eye, zoom or
  view mode; the camera only chooses which are drawn. No cue from the camera (a man
  reacting to or looking at the eye); a room tilts about a fixed point of it, not the eye.
  Where catching up would cost too much (a long absence), rebuild from the game's state
  and the game clock (a clip's phase from the game time) and document the difference.
- Test it: the same game time from different cameras / render origins / snapshot rates
  gives the same world-space values (`gpu_sea_and_wake_do_not_move_with_the_render_origin`,
  `trails_do_not_depend_on_the_snapshot_rate`, `crew_poses_and_places_do_not_follow_the_camera`),
  and that unseen things do no work (`a_room_not_shown_does_no_animation_work`).

## Modern techniques (defaults)
- Data-oriented: contiguous `Vec`s of plain structs, indices/handles instead of pointer
  graphs or `Rc<RefCell<…>>`; lookups via `HashMap<Id, index>` built once.
- Borrow instead of copy when parsing (`&[u8]` slices, `Record<'a>`); copy only into the
  owned model that outlives the buffer.
- Iterators and `impl Iterator` returns over building temporary `Vec`s.
- Concurrency (ADR 0010): immutable data shared by `Arc`, work split into independent jobs,
  no locks on hot paths; anything stateful has a single observer thread; no global mutable
  state. Results must not depend on thread count.
- No process globals for per-set or per-session values (the profile, its rules, the optics,
  folders, the career desk): they are chosen once when the data is opened
  (`opensh::profile::SetRules`) and passed down to the owner that uses them (the world run,
  the event log, the view, the front end's data). The real-data tests open stock and the
  packs at once in one process; a global would let them see each other's values. Caches
  keyed by data set (`opensh_assets::shared`, `textures::data_key`) and process
  diagnostics (bench, perf, memory counters) are fine.
- Every long-lived cache is capped by bytes, not counts (`lru::ByteLru`).
- Per-frame models are handed over by value (`Hud::update(ui, model)`), not cloned; parts
  that rarely change are shared between frames (`SharedList`: a pointer plus a revision)
  and their text is formatted again only when the revision or value changed.
- Prefer current stable Rust features (let-chains, `impl Trait` in return position, edition
  2024 idioms) and the standard library over extra dependencies.

## Readable, testable code
- One concept per module; a module's doc comment says which note/ADR it implements.
- Every public item has a doc comment; confidence from the notes ("Likely") is repeated in
  docs where semantics are inferred.
- Pure functions for logic (easy unit tests); I/O and GPU at the edges.
- Controls are never inverted: dragging or moving left turns the view left, up turns it up
  (use `view::drag_turn`, `Orbit::drag`, `FlyCamera::drag`; `documentation/game/controls.md`).
- Layout names (buttons, pages, items) are matched once, when the page binds, into an enum
  (`opensh_ui::hud::MapTool::from_layout_name`); clicks and frames never match strings.
- Delete dead code instead of commenting it out; no speculative abstractions — generalise on
  the second real use.
- When sharing meshes or other data across models, key the cache on everything the shared
  data refers to by index (material indices, vertex layout), not on names alone.

## Performance
- Always consider performance in important processes: data loading and parsing, asset
  conversion, streaming, the simulation step, rendering a frame. Pick algorithms and data
  layouts with that in mind from the start.
- Don't micro-optimise unmeasured code; measure first (timings, a profiler), then optimise.
- Work that must stay the same to the bit (pictures compared byte for byte) is sped up
  without reordering floating-point sums: run independent sums side by side in fixed-size
  lanes (`[f32; 8]`, branch-free selects adding `0.0`), each in its original order, and
  the compiler vectorises them (`effects::particles::group_light`, several times faster); sort keys
  with an index tie-break instead of whole records with a stable sort.
- Work moved to the GPU keeps its CPU version as the tests' reference and a test reading
  the GPU's result back against it (`gpu_hull_map_matches_the_cpu_reference`); the CPU's
  own reads of the result evaluate the same function where asked (`hullwater::HullField`)
  instead of reading back.
- Per-frame and per-publish work does not allocate in a steady state: keep working lists in
  a scratch struct and clear them (`opensh-render` `FrameScratch`), refill owned copies of
  inputs in place (`refill`), and share data that changes rarely by `Arc` (a snapshot's unit
  texts, the career board's radio log) instead of cloning it each time.
- An optimisation keeps each system's input contract. Before narrowing what a system reads
  (for example only the events the step itself added, `events[first..]`), check what its
  callers and tests feed it: the damage and fire tests queue this tick's hits before the
  step, so those systems read every event of the tick. A behaviour-identity check (mission
  hashes) must also run the unit and integration tests, which set up states a mission
  never does.
- Per-tick and per-frame work spread over the cores goes to the shared worker pool
  (`opensh_core::parallel`), never to threads started per call: a start costs tens of
  microseconds, and on a loaded machine a started thread that waits for a core stalls the
  caller (the sensors' tick, `documentation/simulation/core.md`, "Performance"). Load-time
  work may still use `std::thread::scope`.
- Data derived from a fixed topology is derived once, not per write: an animated mesh keeps
  its submeshes' vertex order from the upload and gathers each pose into a reused list
  (`import::CrewInstances`), instead of rebuilding a whole mesh and compacting it again.
- Presentation work for what no view shows is skipped at its source, not culled after it
  was built: the bridge watch, the world's morphs, the effects and the harbour pieces
  while a room or a full-screen page covers the main view and no inset shows the world
  (`Scene3d::world_seen`), with the state still recorded ("Camera state never feeds world
  state"; the effects' boat exposures, `EffectsTracker::record_hidden`; the terrain stream
  keeps following the eye, so nothing pops in when the world shows again).
- Work that depends on a moving input is redone only when the input moved enough to
  change its result, with the bound worked out exactly (the terrain selection's margin,
  `select_tiles_with_margin`), not on a guessed step that changes the picture.
- Renderer buffer writes go through `ctx.queue` (`FrameQueue`: an upload ring copied in
  a command buffer ahead of the submission's own); `write_uniform` for blocks only the CPU
  writes skips bytes equal to the last write. Never mix it with a raw `wgpu::Queue`
  write to the same buffer (the two orders differ).
- Megabytes uploaded every frame or two go through upload buffers kept mapped and reused
  (`ocean::set::Staging`: filled on the producing thread, copied on the GPU, mapped again
  after the submission), not `queue.write_buffer`, whose staging is allocated per write and
  freed by the device's maintenance on the render thread.
- Measure before optimising: time the parts of a stage in a private copy first (the
  effects stage's cost was the sea sampling, not the wake trails it was blamed on).
- Profile the game with `--perf-log` in a window (per-stage CPU, per-pass GPU) before and
  after, alternating the two builds on the same scene, and compare the CPU work
  (`cpu_ms − present_ms − gpu_wait_ms`): in a window the present may wait for the display
  (`documentation/rendering/frame-cost.md`).
- Data read once per data set: a library, index or table derived from the data files
  (the library index, the clip and state-graph indexes, the ASW library, the radar sets)
  is read once and shared (`opensh_assets::model::shared_cell`, or kept in the state like
  `AswState::library`), never per unit, group or cache: the ASW library read per
  campaign group was 2 GB of reading in one career load. Check a change's `bench-io`
  lines (`tools/load_bench.py`, `game/load-benchmark/README.md`): files read again, megabytes.
- Lookups in data that can grow (a save's sections, the campaign layers) go through an
  index, never a scan per item: a repeated-key scan per key took 97 s on a large save.
- Measured costs and timing tests: `test-speed.md`.
