# Simulation core: contract and who moves what

## Scope

The core runs every single mission and campaign patrol of the three data sets: the player's
boat and every other unit, at 20 Hz, deterministic, behind the contract below. The game
(`crates/opensh`) plays it; headless runs and the tests step it directly. How it stays fast
with many units: `performance.md` and `detail-levels.md`.

## Core contract

| Item | Rule |
|------|------|
| Time | `Tick` (u64), 20 ticks per second (`DT` = 0.05 s). Time compression = more ticks per wall second. |
| Frame | `f64` metres, mission-local tangent frame, engine axes: +X east, +Y up (0 = sea level), −Z north. Origin as lat/long in `Scenario`; world conversion via `opensh-core::coords`. |
| Headings | Compass radians: 0 = north, π/2 = east; positive turn rate and rudder = to starboard. |
| State | `SimState`: unit registry, `bodies` (kinematics), one table per system, dense by `UnitId`. Units are never removed (`alive = false`). |
| Inputs | `Order { unit, command }`, applied at the start of the tick; AI emits the same orders. Game rules that change the simulation come as orders too (`Command::HoldFatigue` for a data set's compression rule): the simulation never reads time compression or wall time, so replaying the same orders gives the same state. |
| Tick order | weather → daylight → detail levels (`detail`, "Detail levels" below) → orders → AI (helmsmen, then escorts, which append their own orders) → collision avoidance → ramming → orders applied → physics → sea floor (`seabed`) → collisions → hazards (mines, nets, survivors: `hazards`) → aircraft (`air`) → weapons → guns → land defences (`land`) → ASW (depth charges, aircraft stores in the water) → damage → the fittings' reactions to hits and collisions (`fittings::react_to_events`) → sensors → TDC → crew → mission script (`mission::script`), then attention (`step.rs`; attention only reads the tick's events). |
| Outputs | `SimEvent`s per tick; `Snapshot::capture` for render, UI and audio. |
| Realism | `SimState::realism` (`realism::Realism`, the 17 switches of `GameplaySettings.cfg`; default and mission default = the data's `[Normal]` preset: limited batteries, limited O2, realistic repair time, realistic sensors, dud torpedoes; stock 29 %, OAE 32 %, GWX 36 %). Set with `SimState::set_realism`: the TDC takes manual targeting, physics limited batteries (off: no drain); the rest (map contact updates, cameras, noise meter, officer assist) is for the game, shown as `PlayerView::realism`. `RealismSettings::load` gives the four presets and the percentage weights. |
| Snapshot for the screens | `UnitView`: `launcher` (a torpedo's boat), `category` (`ShipCategory` merchant / warship / submarine / other from the class and cfg `UnitType`), hull `length` and `beam`, `shaft_rpm` (`snapshot::shaft_rpm`: signed shaft revolutions, engine throttle × the driving plant's rated `eng_rpm`, or flank knots × 28 / 8 without one, *our choice*; for the propellers), `shaft_share` (`snapshot::shaft_share`: the throttle's magnitude, the share of the rated revolutions the screws turn at, 0 to 1; for the propeller wash). `PlayerView`: `salvo_pending`, `reserves` (bow, stern), `realism`, `answered_telegraph` (`PhysicsState::answered`: the answering needle) and `ordered_rudder` (`PhysicsState::ordered_rudder`); per tube (`TubeView`) `guidance` (`GuidanceKind` straight / FaT / LuT / acoustic), `pattern_legs` (FaT data legs), `torpedo_speed` at the TDC speed setting, `solution` (the tube's own gyro angle, run time, distance, `solution_valid()` = gyro and range within limits; from its own mouth and facing, without the salvo fan), `reload_stopped`. |
| Randomness | Only from `SimState::seed`, mixed with tick and unit id (no global RNG, no call-order dependence). |
| Platforms | Deterministic on one build and platform. `f64` `sin`, `cos`, `atan2`, `exp`, `powf` and the like come from the platform's maths library, whose last bits differ between platforms (Windows, Linux, macOS, other CPUs); `+ − × ÷` and `sqrt` are exact (IEEE 754). Saves hold the state, not a replay, so a save loads anywhere; a cross-platform lockstep or replay (multiplayer) would need its own portable maths (a pure-Rust `libm` or fixed point) for those functions. |
| Units | SI inside the simulation (m, s, kg, rad, m/s). Knots, feet, degrees only at the data and UI edges. |

## Who moves what
- `physics`: ships and submarines (engines, rudder, speed, turning, depth, diving, pitch/roll).
- `air`: aircraft (flight, patrols, attack runs) and the stores they drop until they reach
  the water.
- `guns`: gun mounts and the shells in flight.
- `weapons`: torpedoes (run, depth keeping, range, hit tests against hulls).
- `damage`: reacts to hit events; hull integrity, flooding, sinking (it may drive the
  sinking motion of a wreck through `bodies`).
- `sensors`: contacts (visual first).
- `ai`: orders for AI units (waypoints).
- `attention`: when the game should slow time compression (reads events only).
