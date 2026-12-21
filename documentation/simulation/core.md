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
| Tick order | weather → daylight → detail levels (`detail`, "Detail levels" below) → orders → AI (helmsmen, then escorts, which append their own orders) → collision avoidance → ramming → orders applied → physics → sea floor (`seabed`) → collisions → hazards (mines, nets, survivors: `hazards`) → aircraft (`air`) → weapons → guns → land defences (`land`) → ASW (depth charges, aircraft stores in the water) → damage → the fittings' reactions to hits and collisions (`fittings::react_to_events`) → sensors → TDC → crew → mission script (`mission::script`) → the spent units' release once a second (`SimState::release_spent`, `performance.md`, "Long patrols"), then attention (`step.rs`; attention only reads the tick's events). |
| Outputs | `SimEvent`s per tick; `Snapshot::capture` for render, UI and audio (`Snapshot::capture_for(state, cache, viewer)`: seen from one player boat, "Several player boats" below). |
| Realism | `SimState::realism` (`realism::Realism`, the 17 switches of `GameplaySettings.cfg`; default and mission default = the data's `[Normal]` preset: limited batteries, limited O2, realistic repair time, realistic sensors, dud torpedoes; stock 29 %, OAE 32 %, GWX 36 %). Set with `SimState::set_realism`: the TDC takes manual targeting, physics limited batteries (off: no drain); the rest (map contact updates, cameras, noise meter, officer assist) is for the game, shown as `PlayerView::realism`. `RealismSettings::load` gives the four presets and the percentage weights. |
| Snapshot for the screens | `Snapshot::units`: the units in play in id order (sunk ships, wrecks and spent torpedoes included; units taken out of the scenario left out), found by id with `Snapshot::unit` (O(1), an index shared between publishes while the units in play stay the same) or, in a slice of views or poses in that order, `snapshot::unit_in` / `pose::pose_in`; `Snapshot::removed_oil`: the burning oil of removed units. `UnitView`: `launcher` (a torpedo's boat), `category` (`ShipCategory` merchant / warship / submarine / other from the class and cfg `UnitType`), hull `length` and `beam`, `shaft_rpm` (`snapshot::shaft_rpm`: signed shaft revolutions, the engine throttle through the driving plant's rated `eng_rpm` (flank knots × 28 / 8 without one, *our choice*) a second behind, a ship's by the revolutions law and running down once she is lost (`physics::shafts`); for the propellers), `shaft_share` (`snapshot::view_shaft_share`: the share of the rated revolutions the screws turn at, 0 to 1, so `shaft_rpm` over it gives the rated revolutions; for the propeller wash, the funnel smoke and the engine sounds). `PlayerView`: `salvo_pending`, `reserves` (bow, stern), `realism`, `answered_telegraph` (`PhysicsState::answered`: the answering needle) and `ordered_rudder` (`PhysicsState::ordered_rudder`); per tube (`TubeView`) `guidance` (`GuidanceKind` straight / FaT / LuT / acoustic), `pattern_legs` (FaT data legs), `torpedo_speed` at the TDC speed setting, `solution` (the tube's own gyro angle, run time, distance, `solution_valid()` = gyro and range within limits; from its own mouth and facing, without the salvo fan), `reload_stopped`. |
| Randomness | Only from `SimState::seed`, mixed with tick and unit id (no global RNG, no call-order dependence). |
| Platforms | Deterministic on one build and platform. `f64` `sin`, `cos`, `atan2`, `exp`, `powf` and the like come from the platform's maths library, whose last bits differ between platforms (Windows, Linux, macOS, other CPUs); `+ − × ÷` and `sqrt` are exact (IEEE 754). Saves hold the state, not a replay, so a save loads anywhere; a cross-platform lockstep or replay (multiplayer) would need its own portable maths (a pure-Rust `libm` or fixed point) for those functions. |
| Units | SI inside the simulation (m, s, kg, rad, m/s). Knots, feet, degrees only at the data and UI edges. |

## Several player boats

Every unit flagged `UnitInfo::player` is a player boat (multiplayer seats;
`mission::seats`). `SimState::players()` gives them in id order (dead boats included);
`SimState::player()` is the first, the boat of single play and the anchor of the few
things the state has once (below). With one flagged unit every system behaves exactly as
before (saves, replays and hashes unchanged).

| System | With several player boats |
|--------|---------------------------|
| Crew | Each boat's crew loads from its own class's roster (`crew::load_player_crew`, `load_boat_crew`); the crew tick runs for every crew. |
| Detail levels | A unit is in play when in reach of any player boat (sensors either way, perceivers of a boat's side near it, hazards near any boat; `detail.rs`). |
| Sensors | Every boat's own tracks; hydrophone signals, sound-contact reports and enemy pings heard (`PingHeard`, `Pinged`) for each; `AcousticState::heard` is the first boat's, the others' in `heard_by`. |
| Waves | Every player boat rides the detailed sea; another hull is sampled when in any boat's sight, at the rate of the nearest (`physics::wave_ride`). |
| Guns | Every boat holds fire until ordered; each crew tires with its own guns firing. |
| Attention | Raised per boat; `SimEventKind::Attention::boat` names it (`attention::limit_where`, `boat_detected`, `detection_time`). |
| Survivors | Seen when any player boat holds the ship. |
| Mission script and credit | Zones met by any boat, messages delivered when any can listen, the boat lost only when every one is; each kill credited to the boat whose hit came last (`credit::PlayerCredit::note_all`, `MissionScript::killer`, `Debriefing::of_boat`; `mission-script.md`). |
| Fitting | `mission::fit_class_boat` fits each boat for its own class. |
| Snapshot | `capture_for(viewer)`: `player`, `contacts`, `sea_scale`, the hazards' mines and nets, the hydrophone signals, the stealth time and the layer's quiet are the viewer's; a sunk viewer (an observer) keeps its player view, of the wreck; `None` gives no player view and no contacts. |

Kept once, at the first player boat: the light (`sensors::daylight`), the thermal layer's
latitude (`sensors::factors::layer_here`), the weather field's anchor (`weather::update`),
the boat fit and boosts (`SimState::fit`, `boost`), the course shown on the map
(`player_course`) and whether saving is allowed (`save::save_block`; a multiplayer battle
does not save). A wolfpack's boats start close together, so one anchor serves all.
Tests: `tests/it/multiplayer.rs`, `mission_script::seated_boats_share_zones_kills_and_the_loss`.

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
- `debug_view`: a read-only capture of every unit's state for the game's debug views
  (`game/debug.md`); taken only when the game asks, never saved or read back.
