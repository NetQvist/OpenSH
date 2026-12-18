# Rendering: the game's frame cost

What a game frame costs on the CPU (by stage) and the GPU (by pass) in heavy scenes, how
it is measured, what was wasteful and what is left. The renderer's own cost figures:
`culling.md`, `secondary-view.md`, `effects/quality-cost.md`, `temporal.md`,
`reflections.md`; the simulation's tick: `simulation/performance.md`, "Performance"; loading:
`game/loading.md`, "Measured".

## Measuring

The window with `--perf-log <file.csv>` (`game/performance-overlay.md`): one row per frame
with the CPU stages, the GPU time per pass (timestamp queries), the draw counts and the
simulation thread's tick and snapshot times. The heavy scene: the stock convoy single
mission (41 units), at night in a storm with heavy rain (`--start-hour 23 --weather-at
"t=0:storm"`; `--start-hour` works in the window too), started at a station
(`--station attack-periscope` or `bridge`), `--width`/`--height`, MSAA 4 (`--msaa 4`) or
TAA (a settings file with `[Video] AntiAliasing=TAA`), `VSync=0`, `--exit-after-frames
1500`; the mean of the last 600 frames. Two builds are compared by running them
alternately on the same scene (the machine is shared, so a single run varies by ±0.3 ms).

- **`submit_ms`** is the `queue.submit` part of `present_ms` and **`finish_ms`** the
  `encoder.finish` before it (wgpu encodes the recorded passes there). Until the survey
  (`frame-survey.md`) `submit_ms` included the finish: the `submit` column below does.
- **The benchmark** `tools/frame_bench.py` runs a scene list per set under the machine's
  benchmark lock and summarises the logs (`frame-survey.md`, "Benchmark"). A build with
  `--features spans,memtrack` adds allocations per frame and per stage, and wgpu's queued
  writes, resources created and maintenance per frame (`perf::spans`).
  It checks the forward pass's GPU time against a budget (`FORWARD_BUDGET_MS`: 6 ms at
  1920×1080, about twice the survey's worst scene, scaled by the pixel count): a run over
  it is reported and the script exits 3 (`--no-budget` for another GPU).
- **CPU work** = `cpu_ms − present_ms − gpu_wait_ms`: the main thread's own work. In a
  window on the measuring machine (RTX 4090, Vulkan, a 143 Hz display) every frame took
  about 8.4 ms whatever the scene, size or work: `queue.present` waited 3.5–5 ms (the
  driver's windowed presentation, with the GPU 50 % busy at its lowest clocks), so the
  frame time does not show CPU savings there; the CPU work does.
- **`encode`** includes, while timing is on, the device's maintenance that the GPU timer's
  non-blocking poll runs (`gpu.md`, "GPU timing"); without the poll the same work runs in
  the next `queue.submit` (in `present_ms`).
- Finer splits (inside `encode`, inside the world stage) were taken with temporary timers
  in a private copy of the code, not kept.

## Heavy scenes, before and after

Means in ms; "before" is the code before the changes below, "after" with them, run
alternately. CPU work, the world stage and `encode` before → after; the GPU times are
from the low clocks the driver kept (the GPU was never the limit).

| Set | View | Size | AA | CPU work | world | encode | GPU total | forward | draws / instances |
|---|---|---|---|---|---|---|---|---|---|
| stock | attack periscope | 1920×1080 | MSAA 4 | 4.02 → 3.66 | 1.05 → 0.61 | 2.06 → 2.15 | 2.70 → 2.43 | 1.75 | 293 / 892 |
| stock | attack periscope | 1920×1080 | TAA | 4.05 → 3.80 | 1.06 → 0.61 | 2.12 → 2.31 | 2.56 → 2.65 | 1.07 | 293 / 892 |
| stock | attack periscope | 2560×1440 | MSAA 4 | 4.13 → 3.66 | 1.06 → 0.62 | 2.16 → 2.11 | 3.64 → 3.51 | 2.68 | 333 / 1064 |
| stock | attack periscope | 2560×1440 | TAA | 3.94 → 3.51 | 1.00 → 0.54 | 2.04 → 2.05 | 2.73 → 2.77 | 1.36 | 333 / 1064 |
| stock | bridge | 1920×1080 | MSAA 4 | 3.66 → 3.24 | 1.05 → 0.60 | 1.80 → 1.83 | 3.15 → 3.05 | 2.61 | 257 / 843 |
| stock | bridge | 1920×1080 | TAA | 4.17 → 3.95 | 1.05 → 0.61 | 2.32 → 2.49 | 3.16 → 3.13 | 1.76 | 258 / 843 |
| stock | bridge | 2560×1440 | MSAA 4 | 3.53 → 3.74 | 1.03 → 0.59 | 1.72 → 2.31 | 4.16 → 4.34 | 3.82 | 303 / 929 |
| stock | bridge | 2560×1440 | TAA | 4.03 → 3.48 | 1.04 → 0.55 | 2.22 → 2.09 | 4.28 → 3.67 | 2.63 | 303 / 929 |
| oae | attack periscope | 1920×1080 | MSAA 4 | 4.01 → 3.21 | 1.07 → 0.63 | 2.02 → 1.68 | 2.72 → 2.16 | 1.15 | 288 / 622 |
| oae | attack periscope | 1920×1080 | TAA | 4.00 → 3.39 | 1.06 → 0.60 | 2.04 → 1.89 | 3.50 → 3.34 | 0.80 | 288 / 622 |
| oae | attack periscope | 2560×1440 | MSAA 4 | 3.64 → 3.67 | 1.08 → 0.61 | 1.68 → 2.10 | 3.02 → 3.16 | 1.90 | 299 / 698 |
| oae | attack periscope | 2560×1440 | TAA | 3.89 → 3.39 | 1.00 → 0.55 | 1.97 → 1.89 | 2.75 → 2.71 | 0.82 | 299 / 698 |
| oae | bridge | 1920×1080 | MSAA 4 | 3.74 → 3.44 | 1.07 → 0.60 | 1.89 → 2.03 | 3.68 → 3.74 | 2.80 | 260 / 560 |
| oae | bridge | 1920×1080 | TAA | 3.80 → 3.34 | 1.02 → 0.59 | 1.98 → 1.97 | 3.04 → 4.25 | 1.79 | 260 / 560 |
| oae | bridge | 2560×1440 | MSAA 4 | 3.54 → 3.18 | 1.00 → 0.55 | 1.76 → 1.81 | 4.11 → 3.96 | 3.35 | 282 / 628 |
| oae | bridge | 2560×1440 | TAA | 3.81 → 3.25 | 1.02 → 0.55 | 1.98 → 1.88 | 3.84 → 3.74 | 2.38 | 282 / 628 |
| gwx | attack periscope | 1920×1080 | MSAA 4 | 4.12 → 3.69 | 1.06 → 0.63 | 2.08 → 2.07 | 3.14 → 2.89 | 1.39 | 375 / 700 |
| gwx | attack periscope | 1920×1080 | TAA | 3.82 → 3.47 | 0.99 → 0.55 | 1.90 → 1.94 | 2.32 → 2.37 | 0.80 | 375 / 700 |
| gwx | attack periscope | 2560×1440 | MSAA 4 | 3.86 → 3.30 | 1.04 → 0.56 | 1.87 → 1.77 | 3.19 → 2.57 | 1.30 | 400 / 780 |
| gwx | attack periscope | 2560×1440 | TAA | 3.92 → 3.42 | 1.01 → 0.54 | 1.94 → 1.92 | 3.42 → 3.44 | 1.18 | 400 / 779 |
| gwx | bridge | 1920×1080 | MSAA 4 | 4.03 → 3.22 | 1.05 → 0.60 | 2.11 → 1.77 | 4.30 → 4.10 | 2.92 | 332 / 598 |
| gwx | bridge | 1920×1080 | TAA | 3.89 → 3.51 | 1.01 → 0.55 | 1.99 → 2.03 | 3.55 → 3.37 | 2.10 | 332 / 598 |
| gwx | bridge | 2560×1440 | MSAA 4 | 3.55 → 3.26 | 1.01 → 0.55 | 1.67 → 1.73 | 4.26 → 4.13 | 3.48 | 370 / 687 |
| gwx | bridge | 2560×1440 | TAA | 3.75 → 3.29 | 1.02 → 0.55 | 1.83 → 1.81 | 4.10 → 3.90 | 2.51 | 370 / 687 |

Over all 24 scenes: CPU work 3.87 → 3.46 ms, world 1.04 → 0.58 ms; the other stages
unchanged (effects 0.35, land 0.22, HUD build 0.16, sea 0.06, audio 0.01 ms); the
simulation thread's tick 0.27 ms at 20 ticks a second and the snapshot 0.10 ms. GPU,
same for both: forward 2.0 ms (the sea, the hulls and the sky; 0.8–1.4 ms with TAA,
which drops the MSAA), reflection 0.36, effects 0.35 (the particles; with TAA their
coverage into the temporal mask), bloom 0.14, exposure 0.11, tonemap 0.10, compose
(TAA) 0.3–0.4, interface 0.05 (redrawn only when the HUD changes), shadows 0 at night.
Headless stills of the same scenes (bridge, attack periscope, deck gun, an outside view
of the bridge watch, night and storm) are byte for byte the same before and after.

In the command room (the default start of a windowed mission), stock, by day: world
1.10 → 0.03 ms, the room's own work (`other`) 1.09 → 0.68 ms.

## What was wasteful (fixed)

- **The crew's mesh writes** (the bridge watch, the gun crews and the rooms' crews,
  `import::CrewInstances::flush`): each body pose built a whole posed mesh (cloning the
  rest body's indices and uvs), then compacted each submesh again through a hash map and
  interleaved it, about 240 µs a body for the write alone; 4–5 bodies change pose every
  frame. Now each figure's meshes keep their submeshes' vertex order from the upload and
  the posed positions and normals are gathered straight into one reused vertex list
  (`interiors.md`). World stage 1.05 → 0.6 ms.
- **The bridge watch and the world's morphs while nothing shows the world**: in a room
  or under a full-screen map page the bridge watch was still brought up to time, posed
  and written (about 1 ms) and the flags' morphs posed. They now only record the game
  (`Crews::record_player`) unless the event camera's inset shows the world
  (`Scene3d::world_seen`); seen again, they catch up on the game-time lattice as before
  (`animation.md`).
- **The sea's grid sets**: the sea worker makes a set every frame or two (about 45 a
  second), and each was a new 8.4 MB GPU buffer plus an 8.4 MB staging copy, freed again
  when the set went; the device's maintenance on the render thread paid for it. The set
  buffers are now pooled (`ocean/grids.md`, "Upload"): `encode` 0.1–0.3 ms lower in
  alternating runs.
- **The sea sets' bytes through the queue**: each set's 8.4 MB still went through
  `queue.write_buffer` (eight 1 MiB staging allocations a set, 45 sets a second, freed by
  the device's maintenance in the GPU timer's poll and in `queue.submit`). The worker now
  writes them into upload buffers kept mapped in a ring (`ocean::set::Staging`), the
  frame that first blends a set copies them on the GPU, and they are mapped again after
  the submission (`ocean/grids.md`, "Upload"). Without the remap (a new upload buffer a set)
  `encode` rose back by 1.4 ms; with the ring, `queue.submit` stays at 0.65–0.75 ms whether
  the worker writes the texels or not and whether the copies are recorded or not: what is
  left in it is not the sea.
- **Particles out of view**: every group round the camera was lit (self-shadow), packed
  and sorted. Groups whose sprites cannot reach into the view are now left out before
  lighting (`effects/particles.md`, "Lighting"); the groups drawn are lit and ordered as
  before. In the storm from the bridge 3,253 → 2,381 particles drawn.
- **The effects stage** (`EffectsTracker::build`, 0.45 ms) was blamed on the wake trails;
  timed by parts, the trails took 5–10 µs and the sea sampling 0.37 ms: the hulls'
  waterline wash (6 surface points × 41 hulls, each point 4 full grid samples, 0.3 ms) and
  the boat's piercing span (0.075 ms). The effects now read only the displacement grids
  (`SeaGrids::displacement_reference`, the same values to the bit, `../ocean.md`, "Grids for
  the GPU"); the trails keep each sample's heading sine and cosine
  from when it was sampled instead of a `sin_cos` per point per frame.
- **TAA's instance tracking** (`temporal::TemporalView::begin`): two hash-map lookups
  per instance every frame. The previous frame's list is now matched place by place while
  the meshes and materials agree, hashed only from the first place they differ
  (`temporal.md`, "Motion vectors").

Together, stock convoy, night storm, 1920×1080, two alternating passes each, the means
of the last 600 frames (ms; GPU total unchanged within the noise; particles drawn):

| View | AA | CPU work | effects | encode | submit | GPU total | particles |
|---|---|---|---|---|---|---|---|
| bridge | MSAA 4 | 3.44 → 2.75 | 0.45 → 0.29 | 1.58 → 1.10 | 0.70 → 0.55 | 3.16 → 3.17 | 3253 → 2381 |
| bridge | TAA | 3.92 → 3.10 | 0.45 → 0.33 | 2.17 → 1.40 | 1.04 → 0.81 | 2.94 → 3.01 | 3253 → 2381 |
| attack periscope | MSAA 4 | 3.62 → 2.93 | 0.45 → 0.30 | 1.65 → 1.11 | 0.71 → 0.59 | 2.28 → 2.35 | 3253 → 2381 |
| attack periscope | TAA | 4.12 → 3.23 | 0.47 → 0.34 | 2.16 → 1.40 | 1.00 → 0.83 | 2.56 → 2.61 | 3253 → 2381 |

Headless stills (bridge and attack periscope in the night storm, the bridge by day) are
byte for byte the same before and after. Not covered by them: a torpedo column's spray,
whose red channel is now worked out from the data's hue (0.868 for the stock 0.87).

## Wake trails at a high render scale (fixed)

The overlay in the stock fleet mission (a carrier group and its screen; the
free camera near a ship the boat's torpedoes hit) showed a 33 ms forward pass at
`RenderScale=200` with MSAA 4. Reproduced in `frame_bench.py`'s `fleet-wakes` scene
(outside, 300 m from the leading carrier, ×8 time compression; 3440×1392 window, the
`[Video]` values, so a 6880×2784 picture with 4 samples). The forward pass grew
with time, not with the hits: about 9 ms at the start, 22–44 ms once the trails had grown
(two runs; the escorts' manoeuvres differ from run to run), with the draws steady at about
320. With the wakes off it stayed at 7.5–8 ms: the sea shader's wakes were the rest.

The cause: each wake's bounding circle spans its whole trail (hundreds of metres to
kilometres), and every sea pixel inside it ran the hull's Kelvin and foam terms and two
loops over all of the trail's points (up to 64). Round a convoy most of the sea is inside
many of these circles. The pale band's spread in the wrong units (since replaced by the turbulent wake's slow
growth, `effects/wake-foam-trail.md`) widened the circles further. The fix gives the hull terms their own
circle round the bow and cuts the trails into chunks with bounding circles that the shader
tests first (`effects/wake-wash-and-cost.md`, "Cost per sea pixel"). Headless stills are byte for byte
the same.

GPU forward pass (ms; means over windows of the run's wall time; the boat fires at about
55 s and the carrier is hit at about 80 s):

| Build | 0–15 s | 30–45 s | 60–75 s | 90–120 s | 120–150 s |
|---|---|---|---|---|---|
| before (no pale-band fix, no chunks), two runs | 8.9 / 10.5 | 26.2 / 18.6 | 33.4 / 22.5 | 37.3 / 25.5 | 43.9 / 29.1 |
| pale-band fix only, two runs | 10.6 / 11.1 | 15.6 / 15.8 | 20.6 / 18.6 | 22.6 / 22.3 | 25.2 / 25.5 |
| both (the chunks), two runs | 9.8 / 9.6 | 9.3 / 10.0 | 12.4 / 12.9 | 12.9 / 13.1 | 12.9 / 13.2 |

What is left is mostly the setting's pixel cost: with the wakes off, the same runs take
7–11 ms (up to 14 ms when the screen comes close). Same scene, with the chunks: the
forward pass at `RenderScale=100` takes 2.5–4.9 ms, at 200 9–13 ms, about four times as
many pixels. At 200 with the anti-aliasing off it read 14–22 ms. That is higher, not
lower: every pass, bloom and effects included, read 2–3 times its MSAA run's figures, so
the GPU ran at lower clocks under the lighter load. GPU times from runs with different
loads compare only roughly.

## Volumetric clouds

`Clouds=Volumetric` (`clouds.md`) against the pass before its block march, shadow map and
panorama, by `tools/frame_bench.py --ab` (`--video Clouds=Volumetric`, the convoy by day
from the bridge under broken cloud, 1920×1080, runs alternated; the development GPU was
shared with other work, so the runs spread by up to a millisecond):

| Set | GPU before | GPU after | Runs' spread (before; after) |
|---|---|---|---|
| stock | 4.24 ms | 4.28 ms | 3.95–4.43; 4.06–4.46 |
| GWX | 3.42 ms | 3.23 ms | 2.74–4.94; 2.84–3.94 |

The same within the spread: marching one pixel of each 2 × 2 block (48 steps) pays for the
panorama (a 256 × 64 block march a frame), the shadow map (512², every eighth frame) and
the finer noise and eight scattering octaves. With 64 block steps and the shadow map every
fourth frame GWX's lit volume cost 0.5 ms more than before (6.50 → 7.00 ms, spread 0.1).
The flat clouds are unchanged (stock 2.33 → 2.21 ms, inside the spread). The render
crate's own figures per sky, the eye still: `clouds.md`, "Cost".

## Where the time goes now (open)

- **`encoder.finish`** (0.5–0.9 ms): what was read as a 0.55–0.85 ms `queue.submit` above
  (`submit_ms` then included `encoder.finish`); wgpu encodes the recorded passes there
  (about 300 forward and 190 reflection draws in the convoy). `queue.submit` itself is
  about 0.1 ms. Ranked with the other costs, and the proposals: `frame-survey.md`.
- **Particles** in view are still built every frame (about 2,400 in the storm): the
  generation itself runs for every source, in view or not (only lighting, packing and
  sorting are skipped for groups out of view).
- **Land** (0.22–0.26 ms at open sea): the terrain streamer chooses its tiles and rebuilds
  its draw list every frame; the draw list's quadratic overlap tests are gone
  (`frame-survey.md`, "Fixed").
- **The crew's normals** (about 0.1 ms a body pose, angle-weighted, exact).
