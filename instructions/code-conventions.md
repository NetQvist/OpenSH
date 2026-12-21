# Code-writing conventions

How we write engine code: layering, values from the data, camera and world state, size
limits, modern techniques, readable code. Reuse and the tables of shared building blocks:
`shared-code/README.md`. Performance: `performance.md`. Mechanics (workspace, lints, errors):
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
- Per-set differences: lower crates never branch on the profile; the executable
  passes values down (`shared-code/ui-app.md`, `profile`).
- Values the data carries are read from the data at load (through the mod layers), never
  copied into the code as constants, even when a note or the user quotes the number: a
  mod pack or an edited file must change the game. Constants are only for values with no
  data source (our own or tuned), named and listed in `documentation/open-values/`.
  When touching code that holds a copy of a data value, switch it to the data. This is the
  home of the main rule (`CLAUDE.md`, hard rule 5).
- Reading a value "from the first item that has it": check what the first item is in each
  set (a crop of the whole sheet once became the row height of every icon).
- Positions given y-up are flipped with their own page's canvas height (`Tree::canvas`),
  never the stock 768: the packs put pages on a 1920 × 1080 canvas.
- Keep the data's original 2D art. Replace a bitmap only by an exact replica that is better
  (sharper, scalable); otherwise draw the data's bitmap.
- Multiplayer is in scope: a basic implementation exists (`documentation/game/multiplayer.md`)
  and keeps the simulation deterministic with commands in and snapshots out. It is not tested
  for now: changes to it compile and pass clippy, but no multiplayer test runs unless the
  user asks.
- Video playback and the mission editor are not built unless the user asks, but nothing
  may block them: missions load as data through one path that a writer could share (editor),
  and menus and loading leave room for a video stage.

## Size limits (targets for new and changed code)
Every file is inside the limits below and must stay so: split before a change pushes one over.
- A source file over about 800 non-test lines is split along its seams (one concept per module).
- Inline tests over about 150 lines move to a sibling `tests.rs` (`#[cfg(test)] mod tests;`),
  as in `hazards/tests.rs`, `weather/tests.rs`, `save/tests.rs`.
- A function over about 120 lines is split.
- More than 7 parameters: pass a context struct instead.
- Splitting a module: the parent keeps its state types and the tick; child files take one
  step each (`use super::*;`, `pub(super)` for what siblings call), and the parent
  re-exports them (`pub use child::*;`) so public paths stay. A long per-tick function
  becomes named steps sharing a small context struct (`physics/vertical_step.rs`, `sensors/pass.rs` + `observer.rs`, `effects/build.rs` in opensh-present, `damage/repair/work.rs`,
  `sensors/acoustic/detection.rs`, `asw/escort/think.rs`); keep the evaluation order and
  the floating-point expressions unchanged.

## Camera state never feeds world state
The camera does not affect the world: world state never depends on the
camera. What the sea, waves, foam, wakes, spray, caustics, the crew and the rooms show is a
function of game time and the game's state only; the camera chooses only perspective, level
of detail and what is culled. Pure presentation work may be skipped while nothing is seen,
provided what is shown is rebuilt from the game's state when it is seen.
- Procedural patterns are anchored to the world, never to the render origin (which follows
  the focused unit and the free camera) or the camera: hand the shader the origin's world
  position reduced in `f64` by the pattern's period (`ocean::cascade_offset`,
  `gpu::pattern_anchor`, `wake::flow_offset`) and make the noise repeat with that period
  (hash of the cell modulo the period). A hash of an unreduced camera-relative cell slides
  with the origin. What is laid out in a box round the eye (rain, splashes) wraps at world
  positions. Heights over the sea come from `eye_height` / `sea_height` (`frame.wgsl`), never
  from a local y: the origin's height moves with the view too.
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
  One exception, presentation only: the viewer attention (the men's eyes on the view and
  the crew graphs' `Camera` condition, the setting `[Video] CrewLook`;
  `documentation/rendering/crew-life.md`). It is set per drawn frame, never recorded in
  `CrewTimeline`, and never reaches the simulation, saves or replays
  (`attention_is_not_recorded_and_the_setting_turns_it_off`); the camera-independence test
  runs with it off.
  Where catching up would cost too much (a long absence), rebuild from the game's state
  and the game clock (a clip's phase from the game time) and document the difference.
- Test it: the same game time from different cameras / render origins / snapshot rates
  gives the same world-space values. Add every new effect to the anchor test; never leave
  one out as "drawn round the camera" (`gpu_sea_and_wake_do_not_move_with_the_render_origin`,
  `trails_do_not_depend_on_the_snapshot_rate`, `crew_poses_and_places_do_not_follow_the_camera`),
  and that unseen things do no work (`a_room_not_shown_does_no_animation_work`).

## Modern techniques (defaults)
- Data-oriented: contiguous `Vec`s of plain structs, indices/handles instead of pointer
  graphs or `Rc<RefCell<…>>`; lookups via `HashMap<Id, index>` built once.
- Borrow instead of copy when parsing (`&[u8]` slices, `Record<'a>`); copy only into the
  owned model that outlives the buffer.
- Iterators and `impl Iterator` returns over building temporary `Vec`s.
- Concurrency: immutable data shared by `Arc`, work split into independent jobs,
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
- Memory: there is no RAM budget; improve use as we go. Assets in memory are not compressed
  to save space.
- Per-frame models are handed over by value (`Hud::update(ui, model)`), not cloned; parts
  that rarely change are shared between frames (`SharedList`: a pointer plus a revision)
  and their text is formatted again only when the revision or value changed.
- Prefer current stable Rust features (let-chains, `impl Trait` in return position, edition
  2024 idioms) and the standard library over extra dependencies.

## Readable, testable code
- One concept per module; a module's doc comment says which note it implements.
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

## Close enough
- A fit that is inside its tolerances and looks right is done: move on, don't chase an exact
  match. How to make a fit in the first place: `provenance.md`, "Fitting to targets".
