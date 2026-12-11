# Continue: OpenSH state for the next agent

Hand-off note, 2026-12-11. Not part of the documentation; update or remove it as work moves on.

## Read first

1. `CLAUDE.md`: the hard rules. In short:
   - Never name the original game.
   - No decompilation, disassembly or binary-code analysis of the original, and no
     community docs.
   - `assets/` and `$OPENSH_GAME` are read-only.
   - Paths are relative or come from environment variables.
   - Update docs, notes, instructions and `mistakes.md` in the same change as the code.
2. `mistakes.md` (no open entries now), then the instruction files the task needs:
   - always: `instructions/code-conventions.md` and `instructions/testing.md`;
   - often: `instructions/agents.md`, `instructions/git.md`, `instructions/rendering.md`.
3. `documentation/status.md`: progress and next steps. `documentation/roadmap.md`: the
   phases.
4. `documentation/architecture.md`: the crates. `documentation/rendering.md`: the
   renderer and viewer.

## Where we are

- **Phase 1 milestone is done.** The stock Type VIIC renders from the original data.
  - Crate chain: `opensh-vfs` → `opensh-formats` → `opensh-assets` → `opensh-render` →
    `opensh-viewer`.
  - Mounted parts: tower, deck gun and flak.
  - Numbers: 39,650 triangles; scene build 0.69 s; frame 1.2 ms.
  - Screenshots are in `tools/local/render/` (gitignored).
- **Viewer:**
  - Cameras: orbit, and a first-person fly mode (`Tab`).
  - Help: F1 lists every control.
  - Model search: `Ctrl+F` or `/` searches every `.dat`; `Enter` swaps the model in.
  - Overlay: an 8×8 text overlay (`font8x8`, ADR 0011).
  - Model loading for swaps runs on a worker thread, with results posted as winit user events.
  - Tried interactively by the user: everything works.
  - Light: sun keys `[`/`]` and `-`/`=`, `B` sky or flat background, `H` shadows, `G`
    glare; flags `--sun-azimuth`, `--sun-elevation`, `--sun-radius`, `--no-sky`,
    `--exposure`, `--bloom`, `--shadows`, `--shadow-resolution`, `--shadow-distance`.
- **Renderer v2:** cascaded sun shadows (`opensh-render/src/shadow.rs`) and a physically
  based sky (`sky.rs` + `shaders/sky.wgsl`, one model in two copies that must stay in step)
  with `Lighting::daylight`, bloom (`bloom.rs`, `shaders/bloom.wgsl`) and an apparent sun
  disc about twice the real size. Details in `documentation/rendering.md` ("Shadows",
  "Bloom", "Sky"). Possible art tuning: the user compares the sun's size and glare with the
  original.
- **Formats:** every file of stock, OAE and GWX parses.
  - The typed controller reader decodes everything; all 12,328 stock property trees match
    the notes exactly.
  - Font, RL and raw-map parsers exist.
- **Decisions:** 0001–0013 in `documentation/decisions/`.
  - 0011: dependencies and the engine frame (right-handed, +Y up, metres; conversion only in
    `opensh-assets::frame`).
  - 0012: historical sources (`notes/history/`).
  - 0013: simulation math: `f64` world positions with origin-relative `f32` hot math, fixed
    step with integer ticks, reproducible results, no fast-math.
- **Git:** `main` equals `origin/main`. History was rewritten and force-pushed today, so
  re-clone or reset any older copy.

## Next steps (from `documentation/status.md`)

1. Auto-exposure (histogram compute pass): with the physical sky, shaded sides are dark at
   exposure 1 (`--exposure` is the stand-in). Add the small frame graph first: there are
   four passes now (design notes in `rendering.md`, "Path to ADR 0009").
2. Shadow polish when needed: cascade blending, per-cascade culling.
3. Node animation from the controller tracks (`opensh_formats::controllers`, `notes/formats/anm.md`).
4. Phase 2: world. Terrain, coastlines, ocean, sky and weather, world coordinates
   (`notes/content/world.md`), following ADR 0013.

## Working rules that bit us

- **Running binaries on data:** use `cargo run -p <crate> -- --data ../assets/stock ...`
  from `src/`. The guard hook blocks a direct `./target/...` run that is given an assets
  path.
- **Real-data tests:**
  - Command: `OPENSH_DATA=../assets/stock OPENSH_DATA_OAE=../assets/oae
    OPENSH_DATA_GWX=../assets/gwx cargo test --release -p <crate> -- --ignored`.
  - Run them from the main session; the hook has blocked them in subagents.
  - Full suites only at milestones (`instructions/testing.md`).
- **Commit messages** that mention the assets folder can trip the hook. Write the message
  to `tools/local/` and use `git commit -F`.
- **Staging:** stage named files only, never `git add -A`, while other agents work in the
  tree.
- **Commit trailers:** end commits with the session's `Co-Authored-By` lines.
- **Push:** only when the user asks.
- **Agents:** structural choices (APIs, module layout, data models) are Opus's. Cheaper
  models are for mechanical work. The coding brief for agents is
  `tools/local/analysis/brief-code.md`.
- **Before each commit:** run `python tools/name_check.py --all`, which must exit 0.
- **Lint and test:** `cd src && cargo fmt --check && cargo clippy --workspace --all-targets
  -- -D warnings && cargo test --workspace`.

## Useful commands

```
cd src
cargo run --release -p opensh-viewer -- --data ../assets/stock            # window, search open
cargo run --release -p opensh-viewer -- --data ../assets/stock --unit data/Submarine/NSS_Uboat7c/NSS_Uboat7c.dat --date 19410601
cargo run --release -p opensh-viewer -- --data ../assets/stock --unit <...>.dat --show-controls --screenshot ../tools/local/render/x.png
cargo run -p opensh-inspect -- --data ../assets/stock files --ext dat
```
