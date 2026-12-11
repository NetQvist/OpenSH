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
| `--seed N` | simulation seed (default 1; also seeds the waves) |
| `--wind <m/s>` | override the mission's wind speed (sea state; a testing aid) |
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
navigation map; we do not (there is no map yet).

**Event-driven slow-down** (ADR 0010): the simulation decides, the game applies. Each tick
can end with `SimEventKind::Attention` events (enemy contact, damage, explosions or torpedo
launches nearby, the player's torpedo hitting, a sinking, a depth order reached; reasons and
limits in `simulation.md`, "Attention"), each with the highest compression it allows. The
simulation thread checks every tick of a batch with `opensh_sim::attention::limit`; when the
limit is below the current compression it drops to it at once, ends the batch and publishes
(the HUD and the window take the new compression from the publication). Raising it again is
the player's choice. Headless runs have no compression, so nothing changes there.
Attention events are not written to the event log (the matching report, e.g. the sighting,
already is).

## Rendering

- **Models** (`world.rs`): each distinct unit model (`UnitView::model`) is assembled once with
  `opensh_assets::load_unit` (equipment for the mission date) and uploaded; every live
  unit is one set of instances at its pose. Torpedoes are a 7 m grey box (placeholder); a
  unit whose model fails to load is drawn as a magenta box. Sunk units keep being drawn at
  the pose the simulation gives them (they go under).
- **Surface markers** (`world.rs`): the sea is opaque, so a running torpedo gets an orange
  pole (0.6 m × 5 m) and a live submarine deeper than 4 m (reference point; the hull is
  under water from periscope depth on) a yellow pole (1.5 m × 10 m), each standing on the
  waves above the unit, a third under the surface. That is what the player sees of a
  torpedo's run and of a dived boat from above (the torpedo marker stands in for the wake).
  Dragging the external camera below the surface shows the units themselves, against the
  underside of the sea drawn as flat dark water (no underwater rendering yet).
- **Frame**: the mission frame has the engine axes, so a pose becomes `translate(position −
  origin) · Ry(−heading) · Rx(pitch) · Rz(−roll)` (bow = −Z, ADR 0011). The subtraction is
  done in `f64` against the camera's origin (orbit target or eye) before converting to
  `f32` (ADR 0013).
- **Sea** (`sea.rs`): the renderer's ocean pass (`rendering.md`, "Ocean") fed with wave grids
  from `opensh-ocean` (`ocean.md`, ADR 0015).
  - Sea state: a fully developed wind sea, `U₁₀` = the mission's `WindSpeed` (m/s),
    direction from `WindHeading`. Whether that heading is where the wind comes from or goes
    to is not known (ADR 0015); we take it as the direction of travel, the wave model's
    convention (`wind_direction`), until an observation settles it. The built-in slice
    scenario sets no weather; the game gives it 5 m/s (the mission editor's default)
    blowing south (`sea::scenario_weather`) until the slice carries its own. `--wind`
    overrides the speed. Seed: the simulation's seed. The field is rebuilt
    (`WaveField::set_sea_state`, same random numbers) when the requested sea state changes;
    today the weather is fixed for a mission.
  - Time: the simulation time of what is shown, i.e. between the two interpolated
    snapshots (`tick / 20` seconds), so waves move at the time compression's rate.
  - Window: a worker thread (`SeaWorker`, thread "sea") runs `evaluate_into` with half the
    cores (1–8; the result does not depend on it). Each frame takes the newest finished
    grids and asks for the current time if no request is running, so the sea is at most one
    evaluation (≈ 7 ms) behind; grid buffers are recycled. Before the first frame the window
    waits up to 5 s for the first grids.
  - Headless: `sea::evaluate` synchronously at the exact final tick, so screenshots are
    deterministic.
  - Every frame `Renderer::set_ocean` gets the grids with `origin` = the render frame's
    mission-frame `(x, z)` origin in `f64` and `sea_level = −origin.y` (ADR 0013, 0014; the
    mission frame's `(x, z)` stand in for world coordinates). It is skipped when grids and
    origin are both unchanged.
  - Wave motion of units (`ride_waves`), cosmetic only: a surface unit's pose is raised by
    the mean wave height at its centre and 25 m ahead and astern, and pitched by the bow
    minus stern height over 50 m, fading out over the first 4 m of depth (not torpedoes, no
    roll). The bridge eye rides with it. The simulation does not know about the waves; true
    hull motion is the simulation's job later (ADR 0015, Deferred).
  - Cost (release, RTX 4090 desktop, 16 threads, default 3 × 256² cascades; window run
    600 frames): FFT 6.8 ms average on the worker thread, `set_ocean` (mips, foam quantile,
    upload) 1.9 ms per frame on the render thread. Headless: 40–120 ms for the field plus
    one evaluation.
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
depth orders and the depth gauge use keel depth (`simulation.md`, physics). The game takes
them from the snapshot's `PlayerView`: `keel_depth` for the gauge, the dump and the order
echoes, `depths.periscope` for the periscope-depth order (11 m when the class gives none,
`session::periscope_depth`) and the periscope eye height = `depths.periscope −
depths.surface + 1 m` above the reference point (`session::periscope_eye_height`, set
once at start).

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
| Enter | fire the selected tube along the TDC's solution | yes |
| `Y` | next tube | yes ("cycle tubes") |
| Home / End | torpedo running depth ±1 m (1–25 m) | new |
| Insert | next torpedo speed setting | new |
| `L` | point the view at the nearest contact and lock the TDC on it | yes ("lock view to target", simplified) |
| F2 or F12 / F3 / F4 | external / periscope / bridge view | F3, F4, F12 yes; F2 is the command room there |
| Tab, wheel | zoom | Tab yes |
| `,` / `.` | previous / next unit (external camera) | yes |
| Numpad `+`/`−` (also `=`/`-`) | time compression up / down | yes |
| Backspace or Pause | pause | yes (Backspace) |
| F1 | controls list | yes |
| Esc | close the list, quit | Esc opens the options there |

Enter fires through the TDC (`simulation.md`, "TDC"): the fire control's tube, running
depth and speed setting go to the TDC (also whenever `Y`, Home/End or Insert change them),
then, unless the TDC is locked, the view's compass bearing as the optic bearing (in the
external view: the direction the camera looks), then the fire order. Unlocked with no
target data the torpedo runs along the view bearing; after `L` the TDC gets the
contact's data (without manual targeting) and leads the target. The HUD's `TDC:` line
shows the lock, bearing, range, AOB (S/P = starboard/port), speed, the gyro angle and run
time, with warnings beyond the gyro limit or the torpedo's range. Scripted `fire` orders
bypass the TDC (`Command::Fire` with the given bearing).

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
range), the view and its bearing, and the event log. Periscope and binoculars show a
centre cross.

### Event log

Lines read `HH:MM ROLE: text` (game clock; the last four are shown, the newest orange, older
white; `src/crates/opensh/src/{events,messages}.rs`). Roles: CE chief engineer, WO watch
officer, WE weapons officer. Reports: WO sightings of ships and submarines
("Ship spotted, sir! Bearing 045! Medium range!"; the range class comes from the contact
range limits in `Contacts.cfg` `[ContactRange]`, defaults 1000/3000/20000 m); WE tube fired,
torpedo impact, dud, missed; CE "Hull damaged, sir!" for the player's boat. Order echoes are
detected from snapshots (the player's ordered telegraph, course and depth changing), so they
work for scripts and window input alike: CE "Ahead full", "New course 045 degrees!",
"Surface the boat", "Periscope depth", "Crash dive" (depth and flank ordered together),
"New depth 25 meters!", and "Current depth 11 meters" when an ordered depth is reached.
Identical lines are not repeated within 10 s.

Wording comes from the original's English string table (`Menu/en_menu.txt`) read through the
VFS at load (`Messages::load`): sighting templates, range words, telegraph names, depth and
surface phrases, torpedo messages, hull damaged. Hard-coded English fallbacks (the data has
no string): "New course NNN degrees!", "New depth NN meters!", "Target sunk, sir!"; the
whole set is also the fallback when the table is missing. Window mode builds its log the same
way and calls `EventLog::observe` for every published snapshot.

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
- A navigation map for compressions above ×32.
- Bridge eye height from the boat's model (mount points) rather than a constant.
- Sea: `set_ocean` re-uploads the grids every frame (≈ 1.9 ms on the render thread) even
  when only the origin moved; an origin-only update or GPU mips would remove most of it.
  No wakes, no hull masking, no roll from the waves, no underwater view; the weather does
  not change during a mission.
- Bridge eye at a fixed 5 m sits inside the conning tower of the stock medium boat looking
  forward (the sea shows to the sides).
