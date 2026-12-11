# The game executable (`opensh`)

`crates/opensh` plays the vertical slice (`simulation.md`): the player's boat and a merchant
from the built-in slice scenario or a single mission, in a window or headless. Threads:
ADR 0010; simulation contract: ADR 0016; maths: ADR 0013. The crate is a thin `main.rs`
over a library (`src/lib.rs`), so the logic can be unit-tested and used by integration tests.

## Running

```
cd src
cargo run --release -p opensh -- --data ../assets/stock                  # window, slice scenario
cargo run --release -p opensh -- --data ../assets/stock --mission <vpath.mis> --seed 3
cargo run --release -p opensh -- --data ../assets/stock --seconds 60 \
    --script "t=0:telegraph full; t=5:periscope; t=30:fire 0" \
    --view periscope --look 45 --zoom --screenshot ../tools/local/game/shot.png
```

| Flag | Meaning |
|------|---------|
| `--data <dir>` (repeatable) | data roots, later overlay earlier; default `OPENSH_DATA` |
| `--mission <vpath>` | a `.mis` file (default: the built-in slice scenario) |
| `--seed N` | simulation seed (default 1) |
| `--compression N` | starting time compression (window) |
| `--ticks N` / `--seconds S` | headless: simulate this long without a window, print the state dump |
| `--script "<orders>"` | scripted orders (headless), see below |
| `--screenshot <png\|jpg>` | headless: render the final state with the HUD (alone: at tick 0) |
| `--dump <file>` | write the state dump to a file instead of stdout |
| `--view external\|bridge\|periscope`, `--look <deg>`, `--zoom` | start camera; `--look` is relative to the bow |
| `--yaw`, `--pitch`, `--distance`, `--focus <unit id>` | external camera |
| `--width`, `--height`, `--backend`, `--msaa`, `--exit-after-frames`, `--show-controls` | as in the viewer |

The state dump (stdout; logs go to stderr) lists the tick and UTC time, every unit
(position, heading, speed in knots, reference-point depth, integrity), the player's helm
(with keel depth) and tubes, contacts and the event log, one item per line with fixed
formatting, so runs can be compared as text.

## Threads (ADR 0010)

- **Simulation thread** (`sim_thread.rs`) owns the `SimState`. It computes the ticks due
  from the wall time since an anchor (20 Hz × compression; re-anchored on every compression
  or pause change, so ticks never drift), runs them in batches of at most 2048 ticks, and
  publishes an `Arc<Snapshot>` plus the batch's events, the compression and the achieved
  rate. If it falls behind by more than one batch the backlog is dropped and the HUD shows
  the lower achieved rate ("running x…") instead of stalling (ADR 0010, "budget, not
  breakage"). Between batches it sleeps on the order channel (at least 4 ms, which caps
  the publish rate at high compression), so an order applies at the next tick.
- **Main thread** (`window.rs`): winit events, input → `Order`s over the channel, drains
  the published snapshots each frame and renders. Orders given while paused apply when
  time runs again.
- **Interpolation** (`interp.rs`): the main thread keeps the last two snapshots and shows
  the newest one a publish interval late, interpolating poses (positions linearly in
  `f64`, angles the short way round) over the measured interval between arrivals. No
  extrapolation; nothing shared mutably between the threads.
- **Headless** runs (`headless.rs`, `session.rs`) step the same `opensh_sim::step` directly
  on the calling thread: deterministic for a given seed and script.

Time compression levels: ×1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024 (the original's range,
`notes/manual/player-interface.md`). The original limits values above ×32 to the
navigation map; we do not (there is no map yet). Automatic slow-down on events is the
simulation's job (ADR 0010) and not done yet.

## Rendering

- **Models** (`world.rs`): each distinct unit model (`UnitView::model`) is assembled once with
  `opensh_assets::load_unit` (equipment for the mission date) and uploaded; every live
  unit is one set of instances at its pose. Torpedoes are a 7 m grey box (placeholder); a
  unit whose model fails to load is drawn as a magenta box. Sunk units keep being drawn at
  the pose the simulation gives them (they go under).
- **Frame**: the mission frame has the engine axes, so a pose becomes `translate(position −
  origin) · Ry(−heading) · Rx(pitch) · Rz(−roll)` (bow = −Z, ADR 0011). The subtraction is
  done in `f64` against the camera's origin (orbit target or eye) before converting to
  `f32` (ADR 0013).
- **Sea** (`sea.rs`): stand-in, one 80 km flat dark-blue glossy plane at sea level under
  the camera, double-sided (seen from below under water) and slightly translucent (alpha
  0.85, blended) so torpedoes and hulls just below the surface show. To be replaced by the ocean pass
  (`ocean.md`); nothing else depends on it.
- **Sun and sky** (`sky.rs`): `opensh_core::astro::sky_state` for the mission start plus
  the elapsed time at the mission origin's latitude/longitude, turned into
  `Lighting::daylight`; recomputed every 10 simulated seconds. Auto-exposure as the renderer
  sets it (headless frames snap, window frames adapt).
- **Cameras** (`view.rs`):
  - external: orbit around the focused unit (default the player's boat), mouse drag and
    wheel; `,`/`.` cycle the focus through all units;
  - bridge: eye 5 m above the boat's reference point (at sea level when surfaced), looking
    along the bow plus the view offset (drag to look around), `Tab` binoculars 7×;
  - periscope: the head 1 m above the water at the class's periscope depth (height above
    the reference point = periscope depth − surfaced keel depth + 1 m; under water when
    deeper), the own boat hidden, 1.5× / 6× (`Tab`, wheel).
  Eye heights are our estimates.

## Depths

The simulation's body position is the boat's reference point, at sea level when surfaced;
depth orders and the depth gauge use keel depth (`simulation.md`, physics). The game reads
the player's class depths once at load (`session::BoatData`: surfaced keel depth and
periscope depth, from the submarine class parameters; snapshots carry no class data) and
shows keel depth = reference depth + surfaced keel depth.

## Controls

The original's default keys (`notes/manual/controls.md`, `notes/observed/stations.md`) are
kept where the function exists. F1 shows the list in the window.

| Key | Action | Original key? |
|-----|--------|---------------|
| `` ` `` | all stop | yes |
| `1`–`5` | ahead slow, 1/3, standard, full, flank | yes |
| `6`, `7`, `8`/`9` | slow, half, full astern | yes (the original has four astern steps) |
| Up / Down | telegraph one step ahead / astern | new |
| `[` / `]` / `'` | hard to port / starboard, amidships | yes |
| Left / Right (Shift) | ordered course −/+10° (1°) | new |
| `S`, `E` | surface (`E`: emergency surface in the original) | yes |
| `P` | periscope depth (the class's `PeriscopeDepth`; 11 m if the class has none) | yes |
| `D` / Shift+`D` | 10 m deeper / shallower | `D` = dive in the original |
| `A` | maintain current depth | yes |
| `C` | crash dive | yes |
| Enter | fire the selected tube along the view bearing | yes |
| `Y` | next tube | yes ("cycle tubes") |
| Home / End | torpedo running depth ±1 m (1–25 m) | new |
| Insert | next torpedo speed setting | new |
| `L` | point the view at the nearest contact | yes ("lock view to target", simplified) |
| F2 or F12 / F3 / F4 | external / periscope / bridge view | F3, F4, F12 yes; F2 is the command room there |
| Tab, wheel | zoom | Tab yes |
| `,` / `.` | previous / next unit (external camera) | yes |
| Numpad `+`/`−` (also `=`/`-`) | time compression up / down | yes |
| Backspace or Pause | pause | yes (Backspace) |
| F1 | controls list | yes |
| Esc | close the list, quit | Esc opens the options there |

The torpedo course is the view's compass bearing in every view (in the external view: the
direction the camera looks). Running depth and speed setting come from the fire control
(defaults 3 m, setting 0).

## Scripted orders (`--script`)

Entries separated by `;` or newlines, each `t=<seconds>:<order>` (the time prefix is
optional, default 0); entries are given at the start of the first tick at or after their
time, same-time entries in their written order.

| Order | Meaning |
|-------|---------|
| `telegraph stop\|slow\|third\|standard\|full\|flank\|slow-astern\|half-astern\|full-astern` | telegraph |
| `course <deg>` / `turn <deg>` | steer to a course / change the ordered course |
| `rudder <deg>` | hold the rudder (positive = starboard) |
| `depth <m>`, `deeper`, `shallower`, `surface`, `periscope`, `crash` | depth orders |
| `fire [tube] [bearing=<deg>] [depth=<m>] [speed=<n>]` | fire; tubes count from 0; the default bearing is the start view's |

## HUD

Plain overlay text (ADR 0008's styled UI comes later): mission UTC time and elapsed time,
compression (or PAUSED, or the achieved rate when lower), speed in knots, heading, ordered
course, rudder, depth and ordered depth, telegraph, tubes (`>` marks the selected one;
ready / reload seconds / empty) with the torpedo settings, up to four contacts (bearing and
range), the view and its bearing, and the last five event-log lines (fired, hit, dud,
missed, damaged, sunk, contact gained/lost). Periscope and binoculars show a centre cross.

## Tests

- Unit tests next to the code: script parsing, order conversion, pacing and the thread,
  interpolation, cameras, pose transforms, HUD text.
- `tests/sim_slice.rs`: `sim_slice_*` run a synthetic two-unit scenario for 60 simulated
  seconds through the scripted loop and check determinism (no data needed);
  `real_game_slice_60s` and `real_game_headless_binary` (`#[ignore]`, `OPENSH_DATA`) run
  the built-in slice scenario on the data, the second through the executable.

## Open points

- Models load synchronously on the main thread (at start, and when a new model first
  appears); move to a loader thread when missions have many classes.
- Event-driven compression drop, a navigation map for compressions above ×32.
- Bridge eye height from the boat's model (mount points) rather than a constant.
- The sea plane is a stand-in for the ocean pass.
