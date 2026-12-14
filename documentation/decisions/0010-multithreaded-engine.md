# 0010 — Multithreaded engine

**Status:** Accepted (2026-12-11)

**Context:** The original is a 32-bit engine of its era. OpenSH targets modern multi-core
x86-64 CPUs. The game has heavy, parallel-friendly work: many units with sensors and
physics, campaign traffic across the Atlantic, time compression up to ×1024 (many
simulation steps per frame), terrain/model streaming, and a modern renderer (0009).

**Decision:**

## Threads and jobs
- A **work-stealing job system** (thread pool sized to the CPU) runs all parallel work;
  dedicated long-lived threads only where needed:
  - **main thread:** window, OS events, input (platform requirement);
  - **simulation thread:** drives the fixed-step simulation and fans work out to the pool;
  - **render thread:** builds and submits GPU work; command recording itself may be split
    across pool jobs (parallel encoders per pass);
  - **audio thread:** real-time mixing, never blocked by the others;
  - **I/O + decode:** asynchronous file reads, parsing and texture/mesh decoding as pool jobs;
    GPU uploads through staging buffers from the render thread.
- No thread waits on another per frame except through bounded queues/snapshots.

## Simulation
- **Fixed timestep**, independent of frame rate; at high time compression the simulation runs
  many steps per frame, parallelised across units.
- Data-oriented entity storage with **parallel systems** (unit physics/hydrodynamics, sensors
  and contact detection, AI, weapons, damage), scheduled by declared read/write access so
  independent systems run concurrently.
- **Deterministic regardless of thread count:** per-entity seeded RNG, ordered reductions,
  no order-dependent floating-point accumulation across threads. Needed for headless tests,
  saves/replays and (later) multiplayer.
- Spatial partitioning (world grid, 120 km/degree coordinates per `notes/content/world/world.md`)
  so sensor queries scale with nearby units, not all units.

## Time compression (must stay correct far beyond ×1024)
The original has problems at time compression above ×1024 (the observer's own play of the original,
2026-12-11, `notes/observed/handling/time-compression.md`). OpenSH must behave the same at any compression as at
×1:
- **Bounded physics step:** compression never enlarges the integration step; it only runs
  more fixed steps. Per-unit step size may adapt (sub-stepping where things change fast,
  larger steps for units cruising straight), but never beyond a stability limit.
- **Multi-rate simulation:** units far from the player and any contact are advanced by a
  cheap, exact-enough model (e.g. analytic motion along their route legs, events scheduled
  ahead) instead of full physics; they switch to full simulation when they come near the
  player, a sensor range or each other. This is what makes very high compression affordable.
- **No missed events:** collision, sensor detection, zone/trigger and waypoint checks use
  swept (interval) tests over each step, so nothing is skipped because a unit jumped past it.
- **Event-driven slow-down:** detections, attacks, orders completing etc. drop compression
  automatically (as the player expects), decided by the simulation, not the frame rate.
- **Budget, not breakage:** if the CPU cannot keep up, the effective compression is lowered
  and shown to the player; the simulation never degrades accuracy to keep up.
- Headless tests run scenarios at ×1 and at very high compression and compare outcomes.

## Hand-off between simulation and rendering
- The simulation publishes **immutable snapshots** (double/triple buffered); the renderer
  interpolates between the last two. No shared mutable state between simulation and render.
- UI reads snapshots and sends **commands** (orders) to the simulation through a queue.

## Streaming
- Terrain cells, models, textures and sounds stream in asynchronously around the camera and
  the player's area; the game never stalls on I/O; missing data shows a placeholder for a
  frame rather than blocking.

## Tooling
- Every parallel subsystem also runs single-threaded (setting / test mode) with identical
  results; tests compare both.
- Profiling hooks (frame/job timelines) from the start.

**Consequences:** Library choices (job system, ECS or custom storage, channels) are made by
crate when first needed and recorded here or in a follow-up ADR. Code must be `Send`/`Sync`
clean; global mutable state is not allowed (`instructions/code-conventions.md`).
