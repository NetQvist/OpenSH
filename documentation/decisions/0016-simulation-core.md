# 0016 — Simulation core: state, tick, systems and snapshots

**Status:** Accepted (2026-12-11). Builds on 0010 (threads, time compression) and 0013
(simulation math).

**Context:** The vertical slice (one boat, one merchant, one torpedo, from a stock mission)
needs the simulation core that every later gameplay system plugs into. Several systems are
built in parallel by different people, so the shared contract (state layout, tick order,
inputs and outputs) must be fixed first. Design detail: `documentation/simulation/README.md`.

**Decision:**

1. **Crate `opensh-sim`** (layer 4). Pure and headless: no window, renderer, audio or wall
   clock. It reads original data only through `opensh-assets`/`opensh-formats` at load time.
2. **Time:** a fixed step of 1/20 s (`TICKS_PER_SECOND = 20`), simulation time counted as
   an integer `Tick`. Time compression is the caller running more ticks per wall second;
   the step never changes. Systems needing finer steps sub-step inside a tick with a fixed
   count.
3. **State:** `SimState` owns the unit registry (`UnitInfo`), the kinematic `Body` table and
   one state table per system (`physics`, `weapons`, `damage`, `sensors`, `ai`). All tables
   are dense `Vec`s indexed by `UnitId` (spawn order; units are never removed, they become
   dead/wrecks). Struct-of-arrays inside a table is an optimisation left to profiling
   (ADR 0013 rule 5).
4. **Positions:** `f64` metres in a **mission-local tangent frame** with the engine axes
   (ADR 0011): +X east, +Y up (0 = sea level), −Z north. The mission's origin is kept as a
   world position; conversion to and from world coordinates goes through
   `opensh-core::coords` (ADR 0014). Headings are compass radians (0 = north, π/2 = east).
5. **Inputs:** `Order { unit, command }` lists applied at the start of a tick. Player and
   AI use the same commands. A recorded order stream plus the initial state reproduces a
   run bit for bit.
6. **Tick order (fixed):** orders → AI → physics → weapons → damage → sensors. Each system
   iterates units in id order. Systems communicate only through the state tables and the
   tick's event list, never by calling each other's internals.
7. **Outputs:** `SimEvent`s per tick (fired, hit, dud, sunk, contact gained/lost...) and an
   immutable `Snapshot` built on request (units with pose and status, player status,
   contacts). The renderer, UI and audio read snapshots only (ADR 0010); they never see
   `SimState`.
8. **Ownership in code:** shared types (`state`, `time`, `command`, `event`, `snapshot`,
   `step`) belong to the core; each system module owns its own state table and parameter
   types and may extend them freely.

**Consequences:**
- A system is added by a module with `on_spawn`, `apply_order` and `update` functions and a
  line in `step`; the tick order is documented in `simulation/core.md`.
- Determinism tests compare whole snapshots of two runs and of a recorded replay.
- The app runs the simulation on its own thread and keeps only the newest snapshot for
  rendering; interpolation between snapshots happens on the render side.
