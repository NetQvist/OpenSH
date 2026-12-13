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
- Video playback, multiplayer and the mission editor are not built unless the owner asks,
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

## Modern techniques (defaults)
- Data-oriented: contiguous `Vec`s of plain structs, indices/handles instead of pointer
  graphs or `Rc<RefCell<…>>`; lookups via `HashMap<Id, index>` built once.
- Borrow instead of copy when parsing (`&[u8]` slices, `Record<'a>`); copy only into the
  owned model that outlives the buffer.
- Iterators and `impl Iterator` returns over building temporary `Vec`s.
- Concurrency (ADR 0010): immutable data shared by `Arc`, work split into independent jobs,
  no locks on hot paths; anything stateful has a single owner thread; no global mutable
  state. Results must not depend on thread count.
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
- Measured costs and timing tests: `test-speed.md`.
