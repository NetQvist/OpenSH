# Simulation (`opensh-sim`)

Design of the simulation core (ADR 0016; maths rules ADR 0013; threads ADR 0010). Each
system module documents its own model in a section below; owners keep their section current.

**Value sources.** Every constant follows one precedence (user decision 2026-12-12): (1) the
original game's data files (and its manual), (2) black-box observation of the original
(`notes/observed/`: our own first, then user-approved videos, ADR 0017), (3) real historical
values from allowed sources (ADR 0012, facts in `notes/history/`), (4) a documented guess
only where none of these exists. A historical value never overrides a data value; where they differ the data value is kept and
the difference is recorded in the history note. In the sections below values are marked
*(data)*, *(historical: notes/history/<file>)* or *(guess)*; unmarked numbers in a sentence
that names a data key are data.

## Vertical slice (current goal)

One player Type VIIC and one merchant from a stock single mission (or a built-in test
scenario): steer, change speed, dive and surface, see the merchant, fire a torpedo, and the
merchant sinks or not. Played through the `opensh` executable (`crates/opensh`).

## Core contract

| Item | Rule |
|------|------|
| Time | `Tick` (u64), 20 ticks per second (`DT` = 0.05 s). Time compression = more ticks per wall second. |
| Frame | `f64` metres, mission-local tangent frame, engine axes: +X east, +Y up (0 = sea level), −Z north. Origin as lat/long in `Scenario`; world conversion via `opensh-core::coords`. |
| Headings | Compass radians: 0 = north, π/2 = east; positive turn rate and rudder = to starboard. |
| State | `SimState`: unit registry, `bodies` (kinematics), one table per system, dense by `UnitId`. Units are never removed (`alive = false`). |
| Inputs | `Order { unit, command }`, applied at the start of the tick; AI emits the same orders. |
| Tick order | orders → AI (helmsmen, then escorts, which append their own orders) → collision avoidance → ramming → dive deferral for gun crews on deck (`guns::defer_dives`) → orders applied → physics → sea floor (`seabed`) → collisions → aircraft (`air`) → weapons → guns → ASW (depth charges, aircraft stores in the water) → damage → sensors → TDC → crew, then attention (`step.rs`; attention only reads the tick's events). |
| Outputs | `SimEvent`s per tick; `Snapshot::capture` for render, UI and audio. |
| Realism | `SimState::realism` (`realism::Realism`, the 17 switches of `GameplaySettings.cfg`; default and mission default = the data's `[Normal]` preset: limited batteries, limited O2, realistic repair time, realistic sensors, dud torpedoes; stock 29 %, OAE 32 %, GWX 36 %). Set with `SimState::set_realism`: the TDC takes manual targeting, physics limited batteries (off: no drain); the rest (map contact updates, cameras, noise meter, officer assist) is for the game, shown as `PlayerView::realism`. `RealismSettings::load` gives the four presets and the percentage weights. |
| Snapshot for the screens | `UnitView`: `launcher` (a torpedo's boat), `category` (`ShipCategory` merchant / warship / submarine / other from the class and cfg `UnitType`), hull `length` and `beam`. `PlayerView`: `salvo_pending`, `reserves` (bow, stern), `realism`, `answered_telegraph` (`PhysicsState::answered`: the answering needle) and `ordered_rudder` (`PhysicsState::ordered_rudder`); per tube (`TubeView`) `guidance` (`GuidanceKind` straight / FaT / LuT / acoustic), `pattern_legs` (FaT data legs), `torpedo_speed` at the TDC speed setting, `solution` (the tube's own gyro angle, run time, distance, `solution_valid()` = gyro and range within limits; from its own mouth and facing, without the salvo fan), `reload_stopped`. |
| Randomness | Only from `SimState::seed`, mixed with tick and unit id (no global RNG, no call-order dependence). |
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

## Unit data

Module `data` (`src/crates/opensh-sim/src/data.rs`; notes: `notes/content/units.md`,
`submarines.md`, `roster.md`, `notes/formats/sim.md`, `cfg.md`).

- **Names.** `.mis` `Class=` values are class ids: the unit cfg's `[Unit] ClassName`, not
  the folder name. `UnitCatalog::build(vfs)` scans `data/Sea/*/` (ships) and
  `data/Submarine/*/` (submarines) and `data/Air/*/` (aircraft, see "Aircraft"), one cfg per folder (`<Folder>.cfg` first). `find`
  matches the class id, then the folder name (both case-insensitive); `resolve` also
  follows a roster alias (`data/Roster/*/*/<name>.cfg` → its `[UnitClass] ClassName`).
  `load_unit_class(vfs, name)` takes a folder name directly, else builds a catalog per call;
  loaders of many classes use one `UnitCatalog` and `UnitCatalog::load`.
- **Files.** `<stem>.cfg` (required), `<stem>.sim` (optional; a missing or broken one
  leaves cfg values and defaults), `model` = `<stem>.dat` path.
- **Values** (SI inside; knots × 1852/3600, nautical miles × 1852, horsepower × 745.7 W):

| Field | Source (first found wins) |
|-------|---------------------------|
| `ShipParams.hull.length` / `beam` | cfg `Length` / `Width` (`Beam` alias; a decimal comma is accepted) |
| `hull.draught` | cfg `Draft`, `.sim` `obj_Hydro.Surfaced.draught`, else 0.06 × length |
| `mast` | cfg `Mast` (`None` if absent: stock submarines) |
| `unit_type` | cfg `UnitType` (`is_merchant()` 100–105, `is_warship()` 0–13) |
| `mass` | `.sim` `obj_Hydro.mass` (tonnes; equals the displacement on stock ships), `Surfaced.displacement` (submarines), cfg `Displacement`, else 0.55·1.025·L·B·T t |
| `propulsion.max_speed` | `.sim` `Propulsion.max_speed`, else cfg `MaxSpeed` (knots); submarines: the cfg's when it differs by more than 0.5 kt (below) |
| `propulsion.power` / `rpm` | `.sim` `Propulsion.eng_power` (horsepower: stock VIIC 3200, Fletcher 60000, matching historical shp; Likely) / `eng_rpm` |
| `telegraph` | cfg `[EngineProperties]` (submarines); ships: the stock table |
| `SubmarineParams.electric` | `.sim` `E_propulsion.max_speed` (else cfg `MaxSpeedSubmerged`; the cfg's on a mismatch, below), `eng_power`, `eng_rpm` |
| `cfg_speeds` | cfg `MaxSpeed` / `MaxSpeedSubmerged` (both present) |
| `submerged_mass` | `.sim` `Submerged.displacement`, else 1.14 × mass |
| `depths` | cfg `[Properties]` `SurfaceDepth PeriscopeDepth SnorkelDepth CrashDepth MaxDepth TorpLaunchMaxDepth` (defaults = stock VIIC) |
| `range_surfaced` / `range_submerged` | `.sim` `Ranges.Surfaced/Submerged` `miles`, `knots` |
| raw, unused yet | `drag_surfaced/submerged` (`drag.LR/UD`), `rudder_drag`, `gc_height`, `dive_plane_drag`, `ballast_flood_speed` |

- Speeds: the `.sim` normally wins (it carries the power and drag the speed belongs to).
  When a submarine's cfg `MaxSpeed` or `MaxSpeedSubmerged` differs from it by more than
  0.5 kt (`SPEED_MISMATCH`, *tuning*), both cfg speeds replace the `.sim`'s and the `.sim`'s
  power and drag stay. Only the stock IXD2 differs (`real_submarine_speeds`,
  `tests/real_submarines.rs`, all three sets): its `.sim` holds the IXC's 18.3 / 7.3 kt, its
  cfg 19.3 / 6.9 kt, which matches the manual (19.2 / 6.9) and what OAE and GWX put in
  their own IXD2 `.sim` (19.3 / 7.0 and 19.3 / 6.9): a copied `.sim`, so the IXD2 runs at
  19.3 / 6.9 kt. Every other boat of the three sets is within 0.3 kt. Some mod AI-only boats
  have no submerged speed in either file (0 kt submerged): GWX VIIC/41, XIV, Scuka, Undine
  and the resupply boat carry a bare `unit_Ship` `.sim` tree (no `E_propulsion`) and no cfg
  `MaxSpeedSubmerged`; DLF and HBW (both mods) have no submerged speed either. They cannot
  move submerged yet.
- Telegraph speeds (`real_submarine_telegraph_speeds`, `tests/real_submarines.rs`, all
  three sets, 2026-12-12): every submarine class from rest, 900 s at each ahead step,
  surfaced and at 30 m; the eight playable boats (`HumanPlayable=YES`) are asserted within
  0.5 kt of `fraction × max` and all reach it (OAE's table has AheadSlow 0.20 / Full 0.85,
  so OAE Full is 14.4 kt on the VIIC against 16.0 on stock and GWX). The table prints for
  every class.
- Real-data group `real_units` (`tests/real_units.rs`): every unit loads — stock 77
  (56 ships, 8 submarines, 13 aircraft), OAE 254 (200 / 22 / 32), GWX 278 (186 / 23 / 69),
  0 failures, all with a model; 7 / 7 / 10 without power data (default time constant). Stock VIIC: 17.0 / 7.6 kt,
  67.4 × 5.3 × 4.8 m, 761 / 865 t, 2386 / 559 kW, depths 5.8 / 12 / 10 / 70 / 300 m.

## Physics

Module `physics` (`src/crates/opensh-sim/src/physics/`: `mod.rs` table, orders and tick,
`model.rs` constants and pure functions, `params.rs` class parameters). Moves live ships
and submarines; torpedoes are `weapons`'. Plain `f64`, units in id order, no maps: two
runs are equal bit for bit (test `deterministic_bit_for_bit`).

**Telegraph.** `EngineOrder` → signed fraction of flank speed from cfg `[EngineProperties]`:
`FullAstern` = `BackFull`, `HalfAstern` = `BackStandard`, `SlowAstern` = `BackSlow`,
`Stop` = `AllStop`, `Slow` = `AheadSlow`, `OneThird` = `AheadOneThird`, `Standard` =
`AheadStandard`, `Full` = `AheadFull`, `Flank` = `AheadFlank` (stock −0.53, −0.40, −0.26, 0,
0.40, 0.57, 0.80, 0.94, 1.0; OAE ahead 0.2 / 0.4 / 0.6 / 0.85). `BackEmergency` (−0.66;
the controls card's "back emergency" key) has no `EngineOrder` yet. Ships use the stock
table. The engine throttle follows the telegraph at the machinery's rate (below; a
submarine's stop to flank in 0.5 s, *observed by an agent playing the original stock game (2026-12-12)*, `notes/observed/orders.md`). Until the
first telegraph order a unit keeps its spawn speed (the helm shows the nearest step).
`Command::Speed(m/s)` holds an exact speed instead: the throttle fraction is speed / the
current plant's maximum (diesels surfaced, electric submerged, recomputed when the plant
changes), clamped to the table's range (full astern … flank); `Helm::ordered_speed` keeps it
and the telegraph shows the nearest step. A `Telegraph` order (or a crash dive) cancels it.
AI helmsmen use it for leg speeds.

**Speed.** Per unit mass, `dv/dt = T(throttle) − D(v)` with drag `D(v) = κ·(v|v| + u_f·v)`
and thrust `T = D(throttle·v_max)` ahead (× the astern factor below when going astern):
thrust balances the drag at the ordered speed, so the steady ahead speed is exactly
`fraction × v_max` (propeller thrust ∝ rpm², rpm ∝ telegraph). `κ = η·P /
(m·(1+a)·v_max³)` from the data power `P` and mass `m` (η = 0.6 propulsive efficiency,
a = 0.1 added mass, both *(guess)*); without power data κ gives 90 s to 90 % speed
*(guess)*. The low-speed term `u_f = 0.3 m/s` *(guess, `physics-review-ships.md`)* is
proportional to κ, so it never outweighs the power drag at service speed but ends a coast in
finite time (it replaced a fixed `λ = 1/150 s`, which stopped a heavy ship far too soon).
Submarines' engines give more thrust below the ordered speed:
`T(throttle)·(|v_t|/max(|v|, u_b))^n`, the full `T` at and above it, so the steady speeds are
unchanged. Surfaced (diesels) `u_b` = 3.3 m/s and `n` = 1.75
(`model::SURFACED_BOLLARD_SPEED`, `SURFACED_THRUST_EXPONENT`, *tuning* to the observed
curve, *observed by an agent playing the original stock game (2026-12-12, `notes/observed/orders.md`)*: a VIIC at rest in a calm sea shows 1 kt 3.2 s after the
flank key, gains about 2 kt/s to 10 kt, 13 kt at 12.8 s, 15 kt at 18 s, 16 kt at 31.5 s
and 17 kt from about 40 s; the constant-power law `n` = 1, `u_b` = 1.7 m/s was 2-3 kt slow
from 8 to 21 s). Submerged (motors, and the diesels on the snorkel) constant power, `n` = 1,
`u_b` = 1.7 m/s (`model::BOLLARD_SPEED`, *tuning*, kept for the submerged fits). Submerged their drag
(and so the electric thrust) is × 6 (`model::SUBMERGED_DRAG`, *tuning* to the loss
of way from 10 to 6-7 kt within 10 s of going under in a crash dive, observed by an agent
playing the original stock game, 2026-12-12, `notes/observed/diving.md`).
Surface ships use the constant-power law (`n` = 1) with `u_b = v_max / r`, `r` the
machinery's static thrust ratio (thrust at rest over thrust at the ordered speed,
`Machinery::static_thrust_ratio`): 2.0 for steam plants and turbo-electric drives, 1 (no
gain, the rpm² law) for diesels. Steam: *tuning* to the observation (by an agent playing
the original stock game, 2026-12-12, `notes/observed/sinking.md`) of an alerted stock C2
that made 7 kt 60 s after starting from a stop (OpenSH 6.9 kt on stock, 6.7 kt on OAE and
GWX, test `real_shelling_merchant_gets_under_way`; the rpm² law alone gave 3.5 kt); the
turbines and turbo-electric drives keep it, the diesels' 1 is a *guess* (torque-limited
plants). A cargo ship (140 m, 14 225 t, 10 000 hp) reaches 90 % of 16.5 kt in 198 s (was
369 s).
Submarines use diesels/surfaced mass on the surface (reference point less than 0.5 m down)
and the electric plant/submerged mass × 1.24 below (the free-flooding water moves with the
boat, *historical*: VIIC about 1070 t against 865 t); a flat battery gives no thrust.
Flooding units get `v_max × damage.speed_factor`. Turning adds a drag `κ·c·(r·L)²` (r turn
rate, L length; c = 4.0 for submarines *(historical calibration, below; was 3.0 before
the observed surfaced thrust law, which holds more speed in a turn)*, 5 for ships
*(guess)*): a steady turn at drift ratio L/R runs at `1/√(1 + c·(L/R)²)` of the straight
speed (VIIC hard over, test `turning_matches_the_viic_trials`: ×0.84 from flank, ×0.69
from slow).

**Machinery** (`physics/handling.rs`; type from the cfg `UnitType`, no data value).
The throttle follows the telegraph at a per-machinery rate; reversing passes through stop
and waits there the reversing time; astern thrust is a share of ahead *(guess /
naval-architecture, `physics-review-ships.md`)*:

| Machinery | Types | Throttle /s | Reverse wait | Astern | Static thrust |
|---|---|---:|---:|---:|---:|
| Triple-expansion steam | corvette, frigate, minesweeper/-layer, cargo and others | 0.10 | 10 s | 0.8 | 2.0 *(fit to the C2 observed by an agent playing the original stock game, 2026-12-12)* |
| Geared turbines | destroyer (escort), cruisers, carriers, battleships, liners, auxiliary cruiser | 0.05 | 30 s | 0.5 | 2.0 |
| Turbo-electric | tanker | 0.08 | 15 s | 0.7 | 2.0 |
| Diesel | patrol craft | 0.08 | 20 s | 0.7 | 1.0 |
| Submarine diesel-electric | all boats | 2.00 *(observed by an agent playing the original stock game, 2026-12-12)* | 0 | 1.0 | own law (above) |

A unit spawned under way keeps its engines running even when an order arrives before its
first update. Crash stop from flank to dead in the water (test `crash_stop_by_machinery`):
106 m destroyer from 36 kt 154 s, 1096 m (10.3 L); 140 m cargo ship from 16.5 kt 546 s,
1719 m (12.3 L) (the static thrust ratio also strengthens the astern thrust while the
ship still runs ahead).

**Steering.** Nomoto first order, `T·ṙ + r = r_s(δ)`, `T = T′·L/max(|u|, 0.5)`, with the
steady rate `r_s = min(K′·u/L·δ, r_cap·δ/δ_max)`.
- *Submarines*: rudder hard over 40° at 9.7°/s both ways *(observed by an agent playing the original stock game (2026-12-12),
  `notes/observed/orders.md`; was 32° at 4.4°/s, historical)*. Surfaced `K′(Fn) =
  K′₀/(1 + β·Fn)` (`Fn = u/√(gL)`), K′₀ = 1.17·32/40 = 0.936, β = 1.15, T′ = 1.0, turn
  drag c = 3.0: one *historical calibration* to the 1940 VIIC trials (trim A, 32° then
  their hard over; the gain is rescaled so the observed 40° hard over turns the same
  circles): circle 270 m entering at full and 230 m at slow, reciprocal heading after 70 s
  and 143 s; the model gives 274 m / 66 s and 232 m / 142 s (test
  `turning_matches_the_viic_trials`). Submerged `K′ = 1.54·32/40/(1 + 0.098·u_kt)`
  *(historical calibration*: VIIC submerged, port, 280 m at 8 kt, 205 m at 3 kt, 180 m at
  1.5 kt, hard over).
- *Ships*: per type `K′₀ = 2/((D_min/L)·δ_max)`, β = 0, δ_max 35°:

| Type | D_min/L | r_cap °/s | Rudder °/s | T′ | Basis |
|---|---:|---:|---:|---:|---|
| Cargo, replenishment, coastal, other | 3.5 | none | 2.3 | 2.0 | history 3–4 L |
| Tanker | 3.4 | none | 2.3 | 3.0 | guess (full form) |
| Liner, troopship, auxiliary cruiser | 4.0 | none | 2.5 | 2.0 | guess |
| Patrol craft, corvette, frigate, minesweeper, minelayer | 3.0 | 5 | 3.0 | 1.5 | guess (out-turns a VIIC) |
| Destroyer, destroyer escort | 3.3 | 1.9 | 3.0 | 1.5 | history (122 m: 3.3 L slow, 3.8 L at 15 kt, 7.6 L at 30 kt) |
| Cruisers | 3.5 | 1.5 | 3.0 | 1.7 | history |
| Carriers, battlecruiser, battleship | 2.7 | 2.2 | 2.5 | 2.0 | history (2.6–2.8 L) |

The course helmsman wants the rate `min(r_max, √(2α|e|), |e|/(0.8·t))` (t = T + rudder
travel time, α = r_max/(2t)) and orders the rudder for it plus damping on the rate error
*(guess: 2, 0.8, 2)*: no overshoot (tests: VIIC and a 140 m cargo ship, 2°–135° course
changes, < 0.5°).

**Depth (submarines; `physics/vertical.rs`, `documentation/physics-review-submarine.md`
items 1, 2, 7, 8).** Keel depth (the depth gauge) = reference-point depth + `depths.surface`;
the reference point is at sea level when surfaced. Ordered depth is clamped to [`surface`,
`max`] *(data)*. Forces are masses (+ = up):
- *Buoyancy*: reserve `R = m_sub − m_surf` *(data; VIIC 104 t)*, else 13.5 % of the surfaced
  mass *(historical)*. Net force `R·(1 − flood) − R·above(d) − trim` with `above(d) =
  (1.3 m − d)/1.3 m`, ≥ 0 (1.3 m to the deck, *historical*; above the trim the hull out of
  the water pushes down). Flooding the main tanks lets the boat settle; once under, a
  trimmed boat with flooded tanks is neutral.
- *Planes set the path* (`vertical::{helmsman_rate, path_limits, hull_pitch, wanted_pitch,
  pitch_step}`): the depth helmsman wants `w* = −error/16 s`, no more than the steepest
  path gives (`u·sin γ_max`: out-of-trim drift such as the negative tank comes off the
  angle) and no faster than he can still check before the depth: `|w*| ≤ √(2·a·(|error| −
  w_closing·4 s))` with the braking `a = 0.35·u·γ̇_max` *(tuning: no overshoot)*. He orders
  the path angle `γ* = asin(clamp((w* − w_b)/u, −sin γ_max, sin γ_max))`, γ_max = 18° both
  ways and in a crash dive (`PATH_CAP`), never more than the planes hold, `13°·(u/4 kt)²` ×
  plane health × diving crew (≤ 1). *Observed by an agent playing the original stock game (2026-12-12)* (`notes/observed/diving.md`): a
  VIIC at the submerged flank (7.6 kt) dives, crash-dives and rises at 1.2 m/s, a path
  about 18° steep, while the hull in the side view is pitched only 11-13°. The **hull's
  pitch** follows the path up to its own caps (`hull_pitch`): 12° down (*historical*
  12-15°, the observed crash dive 11-12°), 12° in a crash dive and 12.5° up (*observed by an agent playing the original stock game,
  2026-12-12*: 11-12° down crash-diving, 11-13° up rising; were 15° and 8°, from history and
  the owner's playtest of OpenSH, 2026-12-12). 13° at 4 kt is *tuned* to history's 0.46 m/s. While the deck is not yet under
  the waterplane holds her nearly level: the angle grows from 2° to 10° as the tanks flood
  *(historical: "2° rising to 10° as the bridge screen dips")*. The path follows `γ*` with
  a 3 s lag but at most 2°/s × plane authority (at least a quarter of it) *(observed by an agent playing the original stock game, 2026-12-12, `diving.md`: a
  1.2 m/s descent turns to a 1.2 m/s rise in about 20 s once the planes answer; was a
  1.5°/s guess)*; the hull no faster. `w = u·sin γ + w_b`, lagged 4 s. While the deck is
  not yet under, the planes only add their lift `c_L·u²·m·sin γ/sin 10°` to the buoyancy.
  A depth order reaches the planes 6.5 s after the crew's answer (`orders::PLANES_DELAY`,
  "Order execution"); until then they steer for the old depth.
- *Drift*: `w_b = ±√(2g|F|/(ρ·C_D·L·B))`, C_D = 1 *(tuning)*: stopped 1 t heavy 0.21 m/s,
  5 t 0.48 m/s. Dynamic lift `c_L·u²·m_sub` (c_L = 0.0012 s²/m², *tuning*: 10 t at 6 kt)
  carries out-of-trim weight that works against the helmsman.
- *Out of trim*: damage water (`damage.flooding × R`), the negative tank (0.4 % of m_sub,
  *historical* 3.5 t; flooded in 5 s for a crash dive, blown in 10 s below periscope depth)
  and the crew's trim: trim tanks (± 1.5 % of m_sub, *guess*; flooded at 100 kg/s, *guess*)
  and pumps (15 kg/s, *historical* 30–80 m³/h, × (1 − d/200 m) × pump health, *tuning*)
  work against the sea's suction and damage water. A boat spawns trimmed for the sea. Damage
  water the pumps put overboard leaves the damage model's compartments
  (`take_pumped_out`, fullest first, together with the bilge pumps of "Damage"). Rigged for
  silent running the pumps stop, unless the boat sinks more than 20 m past the ordered depth
  (`SILENT_PUMP_SLIP`, *guess*) or loses a quarter of its reserve
  (`damage::SILENT_PUMP_LIMIT`, *guess*): then the crew pumps anyway until back within 5 m
  and under half the limit (`PhysicsState::pumps_anyway`). Running pumps are heard
  ("Acoustic sensors"; `pumping`).
- *Snorkel* (`Command::Snorkel(bool)`, review item 4): with the snorkel ordered up, the
  boat submerged, the keel at most the class's `SnorkelDepth` + 1 m (*data + tuning*) and
  at most 6 kt (*historical*: faster tore the mast), the diesels drive submerged: speed
  capped at min(electric flank, 6 kt) on the submerged hull, the battery charges as on the
  surface, the boat is as loud as on diesels. The head stands 1.5 m (*tuning*) above the
  calm sea at the snorkel depth; while the sea at midship (wave surface less the hull's
  heave) covers it the head valve is shut, and after 10 s shut (*tuning*) the diesels stop
  (electric drive) until it opens. Queries `snorkel_ordered`, `snorkelling`,
  `snorkel_valve_shut`. VIIC at 10 m keel, 4 kt (tests `tests/physics.rs`): a half-charged battery
  gains charge over 10 min; 13 m keel or 7.5 kt: no snorkel; flank ordered: 6.0 kt; the head valve
  stays open up to about 14 m/s wind (H_s 4.4 m) and shuts for a few seconds per crest at
  16 m/s; above about 17 m/s the sea's suction lifts the boat out of snorkel depth at 4 kt
  (keel 7.1 m; it stays on the snorkel there).
- *Ballast*: vents flood the main tanks in 10 s *(observed by an agent playing the original stock game, 2026-12-12, `diving.md`: a VIIC
  crash-diving from 10 kt is awash about 10 s after the order and at periscope depth after
  about 20 s, the crew's 2.7 s included; was 22 s, tuned to the manual's 27 s)*. Surfacing:
  the boat rises bow up on the planes and blows near the surface (above 6 m reference
  depth), or at once when the planes give less than 0.2 m/s or her out-of-trim weight (not
  the planes' own dive) sinks her faster than that. HP air blows to 30 % flooded in 60 s at
  the surface *(observed by an agent playing the original stock game, 2026-12-12, `orders.md`: from periscope depth stopped she rises only about 3 m per 10 s;
  was 20 s)*; each m³ of tank costs `1 + d/10` m³ of
  free air (Boyle); capacity 7.9 m³ free air per m³ of reserve *(historical: VIIC 800 m³)*,
  recharged on the surface at 2 m³/min per 800 *(historical)*. The diesel exhaust finishes
  from 30 % in 3 min *(tuning)*; the boat rides low meanwhile. A heavy boat deep down may
  not have the air to come up.
- *Sea*: wave motion decays with depth as `exp(−max(a, k_p)·d)` (`a` the data's `Waves
  attenuation`, `k_p = (2π/T_p)²/g` the sea's peak wavenumber, item 7). Near-surface suction
  `ρ·L·B·k_p·(H_s/4)²·exp(−2k_p·d_axis)` pulls the boat up (C_s = 1, *tuning*; VIIC in a
  10 m/s wind: 2.0 t at a 9 m axis depth, 0.06 t at 30 m).
- `CrashDive` = ordered depth `CrashDepth` (manual: to 70 m at flank) + telegraph flank,
  ends within 1 m of it. While damage says a boat is sinking, physics leaves its depth and
  attitude alone.

**Order execution** (`physics::orders`). The player's helm, telegraph/speed, depth, crash
dive and snorkel orders are registered and shown at once: `PhysicsState::helm` (ordered
telegraph, speed, course, depth) and `PhysicsState::ordered_rudder` read the newest order
from the tick it is given (the order indicators the player sets). The orders then go to the
crew: queued per station (engine room, helmsman, diving station, snorkel), carried out after
a delay, each with a `SimEventKind::OrderAcknowledged { unit, command }` for the crew's
reply (sound, message) at the observed time. Until then the machinery and the answering
telegraph needle follow the previous order (`PhysicsState::answered`; `Helm::rudder` is the
rudder's actual angle). A newer order for a waiting station replaces it without restarting
the delay (the crew is already on its way); `PhysicsState::pending_orders` lists the waiting
ones (each with the indicator reading it shows, `orders::Shown`).
Delays at a normal crew: helm 2.75 s, telegraph 2.7 s (rung and answered), depth 2.7 s,
crash dive 2.7 s (the alarm, then the vents and the planes), snorkel at once (not
observed; was a 5 s *guess*); divided
by the station's crew efficiency (`crew::efficiency`: Steering, Propulsion, Diving) clamped
to 0.25–1.25 (an unmanned station answers four times slower). A depth order then reaches
the planes `PLANES_DELAY` = 6.5 s later (until then they steer for the old depth; a crash
dive acts at once). *Sources*: no delay or response key in the `.sim`/`.cfg`; the
original's acknowledgement voice clips show orders are repeated back; *observed by an agent playing the original stock game (2026-12-12)*
(`notes/observed/orders.md`, `diving.md`): the message line and the first movement of the
rudder 2.7-2.8 s and of the telegraph needle 2.2-3.2 s after the key; depth and crash-dive
messages within 5 s; the depth rate changes only about 9-10 s after a depth order (were
guesses of 1.5 / 3 / 2 / 1 s). Once acknowledged, the machinery's own rates do the rest:
the throttle follows at 2.0 of flank per second and the rudder at 9.7°/s (both *observed in
the same agent play*) × crew × rudder health, the path at 2°/s × plane authority, the tanks at
their flood and blow times × diving crew. AI units act at once; `set_crew_orders(false)` turns the delays
off (physics tests, tools). Tests: `crew_carries_out_orders_after_a_delay`,
`physics::orders` unit tests.

**Attitude.** Submarine pitch is dynamic (above). Submarine heel = (u·r/g) rad, outward on
the surface, inward submerged, ±10°, 4 s lag *(guess)*. Surface ships heel outward by
`atan(u·r·(KG − T/2)/(g·GM))` (KG and GM of the hull response, "Sea"; standard ship theory,
`physics-review-ships.md` item 6) less 0.2 × the heel of the turn rate still to come (the
brief inward heel while the rudder leads, *guess*), 4 s lag, ±20° *(guess)*. Hard over from
flank (test `heel_in_a_hard_over_turn`): 115 m destroyer at 30 kt 4.0° (the review's 6–15°
assumes GM 0.6–1.2 m; the band caps the data's 3.8 m at 1.4 m), 140 m cargo ship 2.0°
(target under 3°). Surface ships have no heave: physics
never writes their height, and leaves pitch/roll to damage while they flood or sink.

**Battery.** `dSoC/dt = −(P_e)^1.25 / t_ref` with `P_e = 0.06 + (u/u_max)³` (Peukert k = 1.25
*historical*, U-570; hotel load 0.06 *tuning*) and `t_ref` such that `Ranges.Submerged`
comes out exactly *(data)*: VIIC 20.0 h at 4 kt, 2.6 h at 7.6 kt, 38.6 h at 3 kt, 67 h at
2 kt, 89 h at 1 kt. Recharge on the surface at 80 %/4.4 h, tapering above 80 % with the
charge still missing (floor 25 %): 80 % after 4.4 h, full after 7.0 h *(historical 7 h)*.
No drain without `Realism::limited_batteries`. No fuel model yet.

**Type VIIC (stock) in the model** (tests `tests/physics.rs`, `physics/vertical.rs`,
`physics/handling.rs`): flank 17.0 kt surfaced, 7.6 kt submerged (steady within 2 %); 90 % of
flank from rest in 20 s without the crew's delay (140 m cargo ship: 369 s); flank to 0.5 kt
with engines stopped in 984 s; turning circle at flank, hard over (40°), 274 m at 14.2 kt in the turn (3.1°/s,
heel 2.3°; history 270 m), at slow 229 m (history 230 m); reciprocal heading 66 s from
flank, 149 s from slow (history 70 s, 143 s); course change 90° at flank settles in 53 s;
planes settled at 2 / 4 / 6 kt: 0.06 / 0.46 / 0.95 m/s; dive at standard to periscope depth
20 s, to 50 m 65 s (overshoot 0.3 m); surfacing from 50 m 53 s (bow up 12.5°); crash dive
from 12 kt to periscope depth 19 s from the order, to 69 m 75 s, hull 12° down.
**Observed curves** (observed by an agent playing the original stock game, 2026-12-12,
`notes/observed/orders.md`, `diving.md`; tests `observed_*`, crew delays on, times from the
key; the gauges show whole units): ahead flank from rest surfaced in a calm sea within 0.71 kt (tolerance
1.0) of the observed series to 203 s (1 kt at 3.2 s, 10 kt at 8.5 s, 15 kt at 18.1 s, 17 kt
from 41.5 s; the telegraph answered between 2.2 and 3.2 s); ahead flank from 1 kt in a seaway
within 1.02 kt to 16.5 s and 1.20 kt to 243 s (tolerance 1.5; the test gives a head sea of
11.2 m/s wind in which the guessed wave speed loss leaves 15.2 kt, the observed mean 15.1); rudder hard to port and back within 1.2° (0 until 2.7 s, 40° at 7.3 s);
surfacing from periscope depth stopped within 1.2 m; crash dive from 10 kt within 2.2 m
(periscope depth after 19 s); periscope depth from 58 m after it within 4.7 m (the observed
boat turns 3 m higher, below); dive from 13 m at flank within 2.0 m (139 m at 124 s); hold
at 139 m (145 m 5 s later); surfacing from 145 m within 2.6 m (turns at 157-160 m, rises at
1.2 m/s). The owner's playtest of OpenSH (2026-12-12; test `crash_dive_and_periscope_return_angles`): crash dive
from 17 kt surfaced, periscope depth after 19 s, 12° down, caught at 60 m (61.5 m: the
planes' delay), then 60 m to periscope depth in 64 s at 12.5° up, the angle eased to under
4° 2 m from the depth, 0.4 m above at most, no broach; the hull never changes faster than
2°/s. Real data (`real_submarine_dive_angles`, stock/OAE/GWX IIA, VIIC, IXC, XXI): periscope
depth after 15–20 s, 12° down and 12.5° up at most, caught at 60 m within 1.6 m (XXI 5.7 m:
2.3 m/s down at 17 kt and the planes' delay), back to periscope depth in 63–69 s (XXI 45 s),
never more than 0.4 m (XXI 0.7 m) above it. Crew and damage (tests `tests/wiring.rs`): from
10 m at rest, standard, 60 s: 48.9 m (constant-power motors and the steep path); control
room empty or planes wrecked: 10.0 m (a trimmed boat without planes stays). 10 % of the
reserve flooded at 40 m: holds at standard, sinks to 55 m in 5 min at slow; surfacing from
40 m stopped: dry 50 s, 40 % flooded 117 s.

**To measure black-box in the original** (each *tuning* constant in `model.rs` stands for
one of these):
1. Which max speed applies when cfg and `.sim` differ (stock IXD2: cfg 19.3 / 6.9, `.sim`
   18.3 / 7.3 kt): steady flank speed of the stock IXD2 surfaced and submerged.
2. Steady speed at every telegraph step, ahead and astern (confirms the fraction table and
   the step ↔ key mapping; is `BackEmergency` reachable?).
3. Time from all stop to 90 % of flank, surfaced and submerged (VIIC; a large merchant).
   *VIIC surfaced from rest, calm sea, observed by an agent playing the original stock
   game (2026-12-12) (15 kt, 90 %, at 18 s; 17 kt
   from about 40 s).*
4. Coasting: time from flank to 1 kt after all stop; stopping time with full astern.
5. Telegraph response delay (engine spool-up) after an order. *Observed by an agent playing the original stock game
   (2026-12-12) (VIIC surfaced, flank).*
6. Rudder: hard-over angle, time from amidships to hard over. *Observed by an agent playing the original stock game (2026-12-12) (40°,
   9.7°/s, 2.7 s to the first movement).*
7. Turning circle diameter and time for 360° at hard over at flank, standard and slow,
   surfaced and submerged (is the diameter speed-independent?); speed loss in the turn.
8. Overshoot and time of the helmsman for 10°, 90°, 180° course changes.
9. Normal dive: time from surfaced to periscope depth and to 50 m at standard; vertical
   speed at depth vs speed; max dive angle.
10. Crash dive: time to periscope depth and to crash depth from surfaced at 12 kt and at
    flank (manual dive time VIIC 27 s, II 25–35 s, IX 35–42 s, XXI 25 s). *VIIC from 10 kt
    observed by an agent playing the original stock game (2026-12-12) (about 20 s to periscope depth); crash depth and other classes
    open.*
11. Surfacing time from 50 m and from periscope depth; emergency surface.
12. Depth reading when surfaced (does the gauge show `SurfaceDepth`?). *Observed by an agent
    playing the original stock game (2026-12-12): 6 m (4-7 m in a seaway) for the data's 5.8 m; but periscope depth is held at
    13 m on the gauge for the data's 12 m.*
13. Battery: hours at 4 kt and at flank submerged; recharge time on the surface.
14. Heel in a hard turn surfaced and submerged; pitch when diving, in a crash dive and
    coming up to periscope depth (largest angle, how it eases off near the depth).
15. Order acknowledgement: time from a telegraph, rudder, depth and crash-dive order to
    the crew's reply and to the first response of the telegraph, rudder and planes; with a
    tired or thinned crew.

Open: rudder/plane drag and `drag.LR/UD` are unused (the turn drag is a calibrated
model, not from them); merchants use the VIIC's turning calibration; speed
with a flat battery; fuel; the snorkel's own noise and wake (it is as loud as a surfaced
boat on diesels); depth keeping on the snorkel in a heavy sea; `MaxDepth` is a helmsman limit only
(hull crushing belongs to damage); one main-tank flood time for every class (IX and the
larger boats reach periscope depth in 15–20 s, history 35–45 s; the raw
`Ballast.ManBT_flood_speed` is unused); the snorkel delay is a guess and the delays with a
thin crew are not observed (item 15); in the agent's play of the original stock game
(2026-12-12, `diving.md`) the hull angle answers a depth order within
5 s while the depth rate waits about 10 s (ours: the hull follows the path, so both wait);
the observed crash dive slows earlier (1.0 m/s at 58 m, turning at 65 m after a periscope
order; ours steers for the data's 70 m); the observed boat loses way faster going under
(6 kt, then 7); the speed gauge may show the horizontal speed (8 kt level, 7 kt steep at
the submerged flank), which the model does not split.

## Sea

Modules `sea` (`src/crates/opensh-sim/src/sea.rs`: sea state, wave field, data keys) and
`physics::waves` (`src/crates/opensh-sim/src/physics/waves.rs`: hull motion). Wave model:
ADR 0015, `documentation/ocean.md`. Tests: `tests/sea.rs`.

**The sea.** `SimState::sea` (`sea::Sea`) holds the sea state, the field seed and the data's
wave keys. Missions: `Sea::from_weather` = a fully developed wind sea at `U₁₀` = `WindSpeed`
blowing towards `WindHeading` (from/to Unknown, ADR 0015; taken as "towards", `x` = sin,
`z` = −cos of the compass heading); seed = `SimState::seed`. The slice scenario uses
`SLICE_WEATHER` (5 m/s towards 180°, the game's stand-in). Default (`SimState::new`): not
modelled, nothing moves with waves and sensors keep the game's sea state.
`SimState::set_sea_state` replaces it (e.g. the game's `--wind`). The field is built on
first use (about 20 ms release; `Sea::prepare` builds it up front) and shared read-only by
clones (`Arc`). The simulation queries a pruned `SurfaceSampler` of 512 components
(`SIM_SAMPLER_BUDGET`; 85–89 % of the variance at 3–15 m/s: the strongest components are the
long, high waves that move hulls).

**The renderer must build the identical field:** `WaveField::new(OceanParams::new(sea_state),
seed)` with `sea_state = state.sea.sea_state()` and `seed = state.sea.seed()` (=
`SimState::seed`), positions = mission-frame `(x, z)`, time = `Tick::seconds()` of the
snapshot's tick. With the default `OceanParams` both fields are bit-identical (ADR 0015); a
different seed, wind direction mapping or cascade set makes the hulls ride invisible waves.

**Data keys** (`sea::WaveConfig::load`, `Sim.cfg [Mech]`; `notes/content/rules-sim.md`):

| Key | Stock / OAE / GWX | Reading in OpenSH |
|-----|-------------------|-------------------|
| `Waves amplitude` | 0.5 / 0.7 / 0.5, [0,1] | Gain of the hull response: the motion is that fraction of the filtered surface motion (1 = the hull follows the filtered waves fully). Scales heave, pitch and roll, not the sea (ADR 0015). *Data; the reading is an assumption.* |
| `Waves attenuation` | 0.03 / 0.06 / 0.03, >= 0 | Decay with depth, per metre of reference-point depth: motion × `exp(−0.03·d)` (0.83 at periscope depth, 0.22 at 50 m, 0.05 at 100 m). *Assumption:* the file gives no unit and the note leaves depth or speed open; 0.03 /m is the wavenumber `k = 2π/λ` of a 210 m wave, the longest waves of the strongest mission wind, whose orbital motion decays exactly as `exp(−k·d)`; a speed reading has no physical counterpart. Physics uses `max(a, k_p)` with the sea's peak wavenumber, so shorter (moderate) seas decay faster; storms keep the data value. |

**Hull response** (`HullResponse::for_ship`, per class at spawn). From the data: cfg
`Length`, `Width`, `Draft`, the mass (`obj_Hydro.mass` / surfaced displacement) and
`obj_Hydro.gc_height`, read as KG, the centre of gravity above the keel (stock submarines
hold half their draught, merchants about their draught; Likely). Public ship-theory
approximations *(guess where marked)*: block coefficient `C_b = m/(ρLBT)` (0.35..0.9),
waterplane `C_wp = (1 + 2C_b)/3`, `KB = T(5/6 − C_b/(3C_wp))` (Morrish), waterplane inertias
`C_wp²LB³/12` and `C_wp²BL³/12`, `GM = KB + BM − KG` (no `gc_height`: KG = T for ships, T/2
for submarines). Ships' GM is clamped to the type's band *(history / naval architecture,
`physics-review-ships.md`)*: merchants and other types 0.03–0.07 B (laden; no loading state
yet), escorts and destroyers (types 0–5, 12) 0.06–0.10 B, cruisers 0.05–0.09 B, carriers and
battleships 0.05–0.09 B of a waterline beam of 0.9 × the cfg beam (bulges, *guess*);
submarines ≥ 0.02 B. `HullResponse::kg` = `KB + BM − GM` (consistent with the clamp) feeds the
heel in turns and damage. Natural periods: heave `2π√((1 + 1.0)m/(ρgC_wpLB))`, pitch with a
radius of gyration 0.25 L and added inertia 1.0, roll `2π·0.4B/√(g·GM)` *(guesses: added
mass, gyradii)*; at least 1.5 s. Damping ratios 0.25 heave, 0.25 pitch, 0.08 roll *(guess)*.

| Class (stock) | Heave | Pitch | Roll | GM |
|---------------|------:|------:|-----:|---:|
| Type VIIC (67.4 × 5.3 × 4.8 m, 761 t, KG 2.4) | 5.2 s | 5.7 s | 4.4 s | 0.92 m |
| C2 cargo `KLS` (140.5 × 19.5 × 7.8 m, 14 225 t, KG 6.5) | 7.3 s | 7.2 s | 13.4 s | 1.37 m (data 1.47, band top) |

**Motion.** Three centreline stations (stern, midship, bow at −0.4 L, 0, +0.4 L) give the
surface height and slope (`SurfaceAt::sample_reference`; the horizontal displacement is
ignored, a second-order height error). Excitations: heave = `(h_a + 2h_m + h_f)/4`; pitch =
`atan((h_f − h_a)/0.8L)`; roll = `atan` of the mean downward slope to starboard at the three
stations. Each drives `ẍ + 2ζωẋ + ω²x = ω²·g·e(t)` with the gain `g = Waves amplitude ×
exp(−max(attenuation, k_p)·depth)` (semi-implicit Euler at the 1/20 s tick). The stations are sampled
at 4 Hz (`SAMPLE_TICKS` = 5, phase spread by unit id) at the position and time of the next
sample (dead reckoning 0.25 s ahead) and interpolated linearly in between, so the input is
never late. Pitch ±20° and roll ±40° at most. The long hull's stations average out waves
shorter than itself: the C2 pitches about 0.4 times as much as the VIIC.

The result is an **offset on the calm-water pose**: `Body` keeps the pose physics and damage
integrate (depth, surfaced/submerged, hit boxes, sensors read it), `PhysicsState::waves(id)`
returns the offset (`WavePose`) and the water at midship, and `Snapshot::capture` adds the
offset to `UnitView` `position.y`, `pitch` and `roll`. `PlayerView::keel_depth` stays the
calm depth. No offset while damage owns the pose (a sinking unit, a flooding ship).

Numbers (tests `motion_grows_with_wind_and_long_ships_pitch_less`, `real_sea_slice_classes`;
stock classes, stopped, head sea for pitch, beam sea for roll, seed 11, 300 s; significant
amplitude = 2 × RMS, max in brackets):

| Wind (`H_s`) | VIIC pitch | VIIC roll | C2 pitch | C2 roll |
|--------------|-----------:|----------:|---------:|--------:|
| 5 m/s (0.56 m) | 0.1° (0.2°) | 2.5° (4.2°) | 0.03° (0.05°) | 0.1° (0.2°) |
| 10 m/s (2.25 m) | 1.4° (2.3°) | 6.2° (10.8°) | 0.6° (0.9°) | 0.6° (0.9°) |
| 15 m/s (5.05 m) | 2.8° (4.1°) | 6.1° (10.7°) | 1.3° (2.0°) | 4.6° (5.6°) |

Heave (significant): VIIC 0.07 / 0.31 / 0.98 m, C2 0.03 / 0.36 / 0.68 m. The VIIC's roll
saturates above 10 m/s: in a fully developed sea the wave slope at a period well below the
peak (its 4.4 s roll period) no longer grows with the wind; the C2's 13.4 s roll meets the
15 m/s peak (11.2 s). The pruned sampler adds to that (with 2048 components the VIIC rolls
6.4° / 6.8°).

**Speed loss in waves** (surface ships and surfaced boats; statistical, every unit and tick,
no point queries): the engines' maximum speed × `1 − 0.9·f·H_s²/L` (at most 60 % loss), `f` =
1 head to sea, 0.55 abeam, 0.1 running before it *(guess: added resistance grows with the
wave height squared and falls with the length)*. Stock C2 at flank in 15 m/s: 0.84 of flank
head to sea, 0.91 abeam, 0.98 before the sea; the VIIC loses about a third head to sea.

**Sensors** (`sensors.rs`; with a modelled sea only):
- Sea state for the visual waves term = the WMO (Douglas) code of `H_s` (interpolated:
  5 m/s 2.1, 10 m/s 3.8, 15 m/s 5.5), replacing the game's `SensorEnvironment::sea_state`.
- Periscope: blind while the water at midship covers the head (`periscope_dipped`); the head
  stands 1 m above mean sea level at the ordered periscope depth and moves with the boat's
  depth and heave. A VIIC at periscope depth heading into the sea is under water 0 % of the
  time at 5 and 10 m/s, 8 % at 15 m/s (test `periscope_dips_in_a_high_sea`).
- Broaching: a boat below the surface is seen while its tower top (cfg-height above the
  calm reference point, plus heave) is above the local water (`tower_exposure`); the
  silhouette height is the exposed part (at most 2.5 m).
- Crests hide low targets: range × `1 − k·0.6·min(1, H_s/(2·visible height))` (`k` = the
  visual waves factor, `wave_masking`; *guess* 0.6). At 15 m/s: a surfaced boat (2.5 m) × 0.52,
  a merchant (9 m) × 0.87.
- Hydrophone noise from the sea state: later (`[Hydrophone] Waves factor`).

**Cost and degradation policy.** Per sampled unit and tick 4.8 µs (release, 50 units
around the player at 15 m/s, `stress_sea_50_units`; 3 point queries of 512 components every
5 ticks plus the shared rotation of the components each tick); a unit not sampled costs
nothing measurable. The simulation never reads the time compression (ADR 0010), so the
policy depends on the state only:
- Sampled: the player's boat, and every unit within 15 km of it (`DETAIL_RANGE`; all units
  when there is no player). Beyond, the motion dies out with the hull damping (cosmetic,
  out of sight).
- Not sampled: boats deep enough that `Waves amplitude × exp(−a·d) × H_s` < 1 cm (about
  110 m at 5 m/s, 185 m at 15 m/s), calm or unmodelled seas, torpedoes.
- At ×1024 (20 480 ticks/s) the player alone costs about 0.1 s of CPU per wall second. 50
  units within 15 km cost about 5 s/s on top of the rest of the tick (sensors alone are
  2–4 s/s then): the effective compression drops, as ADR 0010 asks (budget, not
  breakage). Ships near the player are contacts, which drop the compression to ×8 anyway
  (Attention).

**To measure black-box in the original:** roll and pitch of the boat and of a large
merchant at wind 5, 10 and 15 m/s, head and beam seas (amplitude and period); whether
`Waves amplitude` changes them; boat motion at periscope depth and at 50 m (decay with
depth); periscope dipping and tower broaching at periscope depth in a storm; speed made
good head to sea in a storm; whether sea state shortens sighting ranges of a surfaced boat.

**Open:** the sim sampler's pruning keeps the strongest components, not the ones a hull
responds to (a response-weighted selection or a cheaper multi-point query belongs in
`opensh-ocean`); swell and the wind's from/to; roll damping that grows with amplitude
(bilge keels); deck wetness; hydrophone and radar waves factors; motion of submerged boats
from orbital velocities instead of the attenuated surface.

## Attention (time-compression slow-down)

Module `attention` (`src/crates/opensh-sim/src/attention.rs`; ADR 0010 "event-driven
slow-down"). The simulation decides, the game applies: at the end of each tick
`attention::update` reads the tick's events and appends `SimEventKind::Attention { reason,
max_compression }`; physics adds the depth report. The game lowers its compression to
`attention::limit(events)` (the lowest `max_compression`) when it is higher. Only the
player's situation counts; the simulation never reads the compression, so runs are equal at
any compression. Values: *(data)* = OAE/GWX `Main.cfg` `[TIME COMPRESSION]` (stock ships no
such file; the keys read as the highest compression per situation, Likely;
`notes/content/rules-career.md`).

| Reason | When | Max |
|--------|------|----:|
| `EnemyContact { target }` | the player gains a contact on a non-Axis unit | 8 *(data: `EnemyDetected=8`)* |
| `Damaged` | the player's boat is damaged | 1 *(data: `CriticalDamage=1`, applied to any damage: guess)* |
| `Explosion { distance }` | an explosion within 2000 m *(guess)* | 1 *(guess)* |
| `TorpedoLaunched { shooter, torpedo }` | another unit fires within 5000 m *(guess: hydrophone distance)* | 1 *(guess)* |
| `TorpedoImpact { torpedo, target, detonated }` | the player's torpedo hits or duds | 1 *(guess; the data's event camera for impacts, `EventCamera.cfg [TorpedoImpact]`, says impacts are watched)* |
| `Sunk { unit }` | the player's boat or one of its contacts sinks | 1 *(guess)* |
| `Collision { other }` | the player's boat touches another hull (`SimEventKind::Collision`) | 1 *(guess, as `Damaged`)* |
| `DepthReached { depth }` | a depth order (or crash dive) that moved the boat more than 1 m is reached (0 = surfaced) | 8 *(guess, at the data's report level `RadioReport=8`)* |

Not raised: reaching an ordered course (it completes within about a minute and would undo a
compression the player just chose for a long leg); proximity of units the player has not
detected (the manual names proximity to ships or land as a cause; contacts cover ships
without revealing undetected ones; land has no model yet). The original's values read as
caps while a situation lasts; OpenSH only drops at the onset (the player may raise it again).
The caps come from `SimState::tuning.attention` (`tuning::AttentionCaps`; default the
constants above), which the game fills from the data set (`EnemyDetected`, `CriticalDamage`,
`RadioReport` for a reached depth; "Tuning").
To measure in the original: which events drop compression, to which level, and whether the
level is held while the situation lasts. Tests: `tests/attention.rs`.

## Tuning (per data set)

Module `tuning` (`src/crates/opensh-sim/src/tuning.rs`; ADR 0019 step 3). Values and switches
the data cannot express but a data set expects of its engine (the mod packs' executable
patches). The simulation never asks which set runs: the executable resolves each value (data
first, then `opensh-app/profiles/<id>.ini`) and calls `SimState::set_tuning` before the first
tick. `Tuning::default()` is stock: every default equals the constant it replaces, so runs
without tuning are unchanged.

| Field | Used by | Stock | Profile key |
|---|---|---|---|
| `attention` (`AttentionCaps`) | "Attention" | the constants | `[TIME COMPRESSION]` (data `Main.cfg` in the packs) |
| `disturbance_time` | acoustic sensors | 60 s | `[SENSORS] DisturbanceTime` (OAE: data) |
| `hydrophone_deaf_on_snorkel` | acoustic sensors | off | `[SENSORS] HydrophoneDeafOnSnorkel` |
| `equipment_repair_factor`, `realistic_repair_factor` | damage control | 1, 3 | `[REPAIR] EquipmentFactor`, `RealisticFactor` |
| `silent_seepage` (`SilentSeepage { depth, rate }`) | damage (`boat_upkeep`: while rigged for silent running below `depth` keel, `rate` × √(keel / depth) m³/s seeps in, shared by the intact compartments; the boat grows heavy until the crew pumps anyway, "Physics") | none | `[REPAIR] SilentSeepageDepth`, `SilentSeepageRate` (OAE 100 m, 0.0002 m³/s = `damage::SILENT_SEEPAGE_RATE`, a guess) |
| `torpedo.failure_periods`, `torpedo.wave_depth_failure` | torpedo failures | history, off | `[TORPEDOES] FailurePeriods`, `WaveDepthFailure` |
| `storm_reload` | tube reloads (`weapons::reload_rates`: stop while wind ≥ `wind` and the boat's depth < `depth`) | none | `[TORPEDOES] StormReloadWind`, `StormReloadDepth` |

Per pack: `notes/content/oae-behaviour.md`, `gwx-behaviour.md`. Tests: `tuning.rs` unit
tests, `tests/tuning.rs`.

## Weapons

Module `weapons` (`src/crates/opensh-sim/src/weapons/`: `mod.rs` table, orders and tick;
`run.rs` torpedo motion and hull test; `pattern.rs` run programmes; `load.rs` data).
Straight runners, FaT ladder and LuT zig-zag patterns, and acoustic homing (see
"Programmes" below). Values marked *(guess)* are not in the data, the manual or history;
history for this section: `notes/history/torpedoes.md` (data vs history differences there:
G7a ranges, gyro limit 135° vs 90°, depth dial 25 m vs 12–15 m; the data wins).

**Data.** Torpedo classes are the `amun_Torpedo` controllers (and the wrappers
`amun_FaTorpedo`, `amun_LuTorpedo`, `amun_AcousticTorpedo`) of `data/Library/Torpedo.sim`,
named after their target node in `Torpedo.dat` minus the library prefix (`G7a_TI`,
`G7e_TII`, ...); `type` is the `[TORPEDO_TYPEn]` / loadout index. `Speeds[]` = (knots,
metres) per speed setting, `max_turn_angle` = largest gyro angle, `max_dive_angle` = depth
change slope, `depth` = default depth, `Detonating.impulse` = warhead strength. Every set
has 11 classes, types 0..10 (stock: impulse 2000, gyro 135°; OAE: 3000, 135°; GWX: 2000,
90°, single speed for the FaT I and LuT I). Submarine fits (`load_submarine_fit(vfs, unit
or ClassName, year)`): tube count, `Rooms.*.load_time` and `External.*.xfer_time` from
`wpn_SubTorpedoSys` in the unit `.sim`; bow/stern tubes and the default load of the year
from `Basic.cfg` `[SUBMARINE_AMMOn]` (version found as the `[SUBMARINEt]` `Name<k>` the
`ClassName` ends with); `ForeResExtra` counts as bow-room reserve. Launch depth
(`TorpLaunchMaxDepth`) and hull dimensions come from `physics` params. Stock VIIC 1940:
4 bow + 1 stern tube loaded (G7a/G7e), reserve 6 + 1, external 1 + 1. Mod-only AI boats
without `wpn_SubTorpedoSys` get no fit.

**Tubes.** A fit is registered per submarine class name (`WeaponsState::register_fit`)
before spawning; `on_spawn` copies it. Tube indices: bow tubes first, then stern tubes.
After a shot the tube reloads from its room's internal reserve (same type preferred) in
`load_time` *(data)* × 600 s *(guess: unit Unknown; history may not decide a data field's
unit, and no reliable historical reload time was found)* **with `RealisticReload` on** (a
Hard/Realistic preset, not the default 29 %): stock 1.32 → 792 s, the type XXI 0.35 → 210 s, OAE
1.271 → 763 s, at Normal crew efficiency with intact tubes (the time runs at the torpedo
room's rate, see "Crew"; a tier-3 stock crew is High: 634 s). **With it off** (default) the
time is 120/792 of that (`weapons::QUICK_RELOAD_FACTOR`, *fitted guess*): stock 1.32 → 120 s,
as observed in the original at 29 % (two tubes fired together reported ready after about 2
and 4 min). Each room reloads one tube at a time, oldest first (*data*: observed with the
switch off; the same with it on is a guess); `TubeView::reload_seconds` includes the wait. External
containers are listed but not used yet.

**Fire.** `Command::Fire` succeeds if the tube is loaded and the boat's keel depth ≤
`TorpLaunchMaxDepth` (VIIC 20 m). The torpedo is spawned (kind `Torpedo`, its class added
to `SimState::classes` at the first shot) at the bow (stern) end of the hull, 3 m below the
boat's reference point *(guess)*, heading along the boat (stern tubes: reversed), and runs
at the set speed. The gyro angle (course − launch heading; for a stern tube measured from
the reversed heading, so a stern shot at a target ahead needs nearly 180° and ends on the
reversed heading ± the limit) is clamped to ±`max_turn_angle` *(data)*;
the depth setting to 3..25 m (manual: 3 m minimum running depth, 0-25 m dial). Events:
`TorpedoFired`.

**Run.** Per tick in 4 fixed sub-steps: turn toward the gyro course at `speed / 100 m`
*(guess: turn radius)*, change depth at most along `max_dive_angle`, move along the
heading; the last step is shortened so the run ends exactly at the setting's range
(`TorpedoRanOut`, `alive = false`; run time = range / speed, e.g. 12 500 m at 30 kn =
810 s).

**Hits.** Each sub-step's swept segment is tested against every live ship and submarine
as an oriented box around its reference point (waterline centre): ±length/2, ±beam/2,
from `draught` below to `draught` above *(guess)*; target pitch and roll are ignored. A
torpedo set deeper than the draught passes under the impact pistol (see "Pistols and
failures" for the magnetic pistol).
The earliest contact counts. Before 150 m of run *(historical: notes/history/torpedoes.md;
arming impeller issued to U-boats; the data and manual give none)* the shooter cannot be hit and any other contact is a `TorpedoDud`. An armed
contact is a `TorpedoDud` with the dated chance of "Pistols and failures" below (the data
has the `DudTorpedoes` switch but no rate) or the flat `WeaponsConfig::dud_chance`
(default 0), otherwise `TorpedoHit` plus `Explosion { strength: impulse }` at the contact
point.

**Programmes** (`weapons::pattern`, chosen at launch by `weapons::program` from the class's
guidance and the shooter's TDC pattern dials, `PatternSettings`; also for plain
`Command::Fire` orders). After the gyro turn the torpedo steers by its programme; turns use
the gyro circle (`TURN_RADIUS`, guess) in the programmed direction.
- *Straight* (`amun_Torpedo`): hold the gyro course.
- *Ladder* (FaT, `amun_FaTorpedo`; manual p. 52): straight run, then a 180° turn to the
  chosen side, a leg, a 180° turn to the other side, and so on until the range is spent. The
  rungs lie along the gyro course and the ladder advances one turn diameter (200 m) per turn
  to the side of the first turn. Leg = the data's `Ladder[].leg_length` nearest the
  setting (stock/OAE 800 or 1600 m, GWX 870 or 1570 m; default the first). The data gives
  the FaT II the same ladder; the manual describes a circle for it *(data wins; to observe)*.
- *Zig-zag* (LuT, `amun_LuTorpedo`; our model of the manual's dials Straight Run, Second
  Gyro Angle, Pattern Leg, Pattern Angle, p. 20, which it does not define): after the
  straight run, legs alternate between `base + angle` and `base − angle` (first to the
  chosen side), so the pattern advances along `base` = launch heading + second gyro angle;
  turns between legs go through `base`. Angle 90° gives a ladder across `base`. Defaults:
  leg 800 m *(guess: the FaT data's short leg; the LuT data has no leg)*, angle 90° *(guess)*,
  second gyro 0.
- *Homing* (`amun_AcousticTorpedo`; manual p. 52): after the class's `straight_run`
  (data: 300 m in every set) the seeker steers straight at the target it hears best. A ship
  is heard within a 30° half-angle cone *(guess)* around the heading, out to 500 m *(guess)*
  × min(1, speed / 12 kt) (manual: practical only against targets doing 12–15 kt; noise
  modelled by speed alone, so a stopped ship is silent); best = largest ratio of that range
  to the distance. The shooter counts once the torpedo is armed (manual: the seeker may
  acquire the firing boat). No decoys yet. The acoustic classes are 1943+ in `Basic.cfg`
  (`notes/content/rules-boats.md`), outside the 1940 slice; implemented behind the class
  type.
- Straight run (FaT, LuT): the TDC dial; automatic (dial unset) = the TDC solution's run
  distance, so the pattern starts where the torpedo would have met the target (manual: the
  run is set to carry the torpedo into the convoy); without a solution or for plain fire
  orders the class's `straight_run` (LuT data: 2500 m) or 1000 m *(guess)*. Clamped to the
  speed setting's range.

**To measure black-box in the original:** dud and premature rates with `DudTorpedoes`
per year and pistol, the magnetic sensing depth below the keel and the under-keel damage,
whether torpedoes run deep, circular runners, how far away AI ships see a wake and how
they evade; torpedo speed and run time per setting (check
that range/speed holds), gyro turn radius, arming distance (shortest range that still
detonates), tube reload time per boat (and with `RealisticReload` off), transfer time from
external containers, dud rate with `DudTorpedoes` on, the minimum running depth, the depth
a torpedo leaves the tube at, the launch-depth limit, and whether a torpedo set just below
the keel hits with the impact pistol; pattern geometry (FaT turn size and leg lengths on the
attack map, FaT II circle or ladder, what the LuT dials do); seeker range, cone, the speed
a target must make to be heard, and whether the seeker can acquire the firing boat.

**Pistols and failures** (`weapons::reliability`; manual pp. 20, 41, 51; history
`notes/history/torpedoes.md`). The TDC's pistol setting (`Pistol::Impact` / `Magnetic`,
now `weapons::Pistol`, re-exported as `tdc::Pistol`) goes with every shot
(`Shot::pistol`, `TorpedoRun::pistol`; plain `Command::Fire` takes the TDC's).
- *Magnetic + impact*: once armed, a working magnetic pistol fires when the torpedo ends a
  sub-step under a hull box, at most `MAGNETIC_RANGE` = 2.5 m below the keel *(guess;
  manual: set draught + 1–2 m, too deep and the field is not sensed)*: `TorpedoHit` +
  `TorpedoUnderKeel` + `Explosion { impulse × UNDER_KEEL_FACTOR }` (3 *(guess; manual: an
  under-keel hit vents the whole blast and can sink a battleship)*; the damage model takes
  the explosion's charge, so it breaks ships up to about 32 000 t). A contact still fires
  the impact part.
- *Failures* only with the realism switch `DudTorpedoes` on and a mission date
  (`WeaponsConfig::date`, `YYYYMMDD`; `None` = no dated failures). Rolled at launch from
  the seed, the tick and the torpedo (`launch_faults`, `Faults`), per period
  (`reliability::reliability(date, propulsion)`):

  | From | Impact dud | Magnetic premature | Magnetic fails to sense | Depth error | Source |
  |---|---|---|---|---|---|
  | war start | 30 % | 30 % | 15 % | +1.8 m (all) | history [C]: 30–35 % of attacks failed in Norway; 3/3 prematures, 3/3 contact failures |
  | 1940-04-11 | 30 % | 30 % | 15 % | +1.8 m (all) | [C]: magnetic firing restricted, commission reported late July 1940 |
  | 1940-08-01 | 10 % | 15 % | 10 % | electric +1.8 m | *guess*; [W]: crisis to the end of 1941, contact/depth "mostly solved" |
  | 1942-01-01 | 5 % | 10 % | 8 % | electric +1.8 m to 1942-02-09 | *guess*; [C]: G7e depth fault found 1942-01-30 |
  | 1942-12-01 | 3 % | 3 % | 5 % | none | [C]/[W]: new magnetic-and-contact pistol; [H]: British ~2.2 % |

  The impact dud chance grows with the impact angle θ (track to hull axis):
  `base · (2 − sin θ)`, always a dud below 16° *(history [W]; shape guess)*. The premature
  chance × (1 + H_s / 4 m, at most 2) × 2 at or above 60° latitude *(guess; manual: worse
  in bad weather and some regions; [C]/[W]: the fjords, high latitudes)*; a premature fires
  uniformly between the arming distance and the solution's run (`TorpedoPremature` +
  `Explosion` at the torpedo, which still damages a ship close by). The depth error adds to
  the set depth (so a G7e set at draught + 1.5 m passes under the magnetic range until
  1942: the historical "running deep"). A circular runner (0.5 % per shot *(guess)*) turns
  at its full rate from 75 m of run (`TorpedoCircling`) and can hit the boat that fired it
  once armed. `WeaponsConfig::dud_chance` adds a flat dud chance on top (tests, mods).
  A data set's own rates (`Tuning::torpedo.failure_periods`, profile key
  `[TORPEDOES] FailurePeriods`; OAE: 25/15 %, from July 1940 10/10 %, from July 1942 3/2 %,
  mod-pack documentation (clean-room rewrite, `oae/hsie-patch-v16b1`)) replace the impact-dud and magnetic-failure columns
  (`dated_reliability`). With `WaveDepthFailure` (OAE) a torpedo set shallower than
  0.4 × wind (m, wind in m/s) fails with a chance of 98 % at or above wind / 4, falling
  linearly to 0 at 0.4 × wind (the period rates act through the pistols), and then runs at
  25 m (`wave_depth_fault`; `tuning::TorpedoTuning::wave_failure_chance`).
- *Wakes* (`weapons::wake`): `TorpedoParams::propulsion` from the designation (`G7a` steam,
  `G7e`/`G7es` electric, `G7ut` turbine; data names; manual: steam highly visible, electric
  essentially wakeless). `wake::sighted_torpedoes(state, ship)` lists the running steam or
  turbine torpedoes a live ship (or surfaced boat) sees within `wake_range` = 1500 m
  *(guess)* × (0.2 + 0.8 daylight) × (1 − H_s / 4 m), capped by the visibility, with the
  closest approach, its time and a `threat` flag (passes within half the hull length +
  30 m); `wake::comb_course` is the turn that combs the track. The AI helmsmen comb the
  nearest threatening wake they see ("AI").

**Open:** decoys and seeker search patterns;
external reserve transfer
(surfaced only); torpedo model path is the
whole library `.dat` (`UnitClass::model`), the torpedo's root node name is the class name
suffix; no event for a refused fire order.

## TDC

Module `tdc` (`src/crates/opensh-sim/src/tdc/`: `mod.rs` table, orders and tick;
`solve.rs` the firing solution, pure functions). One TDC per submarine; it runs after the
sensors each tick. Behaviour from the manual (`notes/manual/torpedo-attacks.md`,
`attack-stations.md`); geometry is our own. Orders: `Command::Tdc(TdcCommand)`; the
player view carries `PlayerView::tdc` (`TdcView`: dials, AOB, solution for the selected
tube, torpedo speed) and each tube's own solution (`TubeView::solution`,
`tdc::tube_solutions`). `TdcCommand::TargetCourse` sets the target's true course directly
(the AOB follows).

**Target data.** Bearing (true), range, AOB and speed. The TDC stores the target's true
course, `course = bearing + 180° − AOB` (AOB signed, positive = the boat is on the
target's starboard side), so a new bearing changes the AOB and keeps the course (manual
p. 40: AOB corrected automatically as the optic moves; p. 43: other ships of a convoy on
the same course get a correct AOB). `Reset` clears range, speed and AOB and the lock;
torpedo settings stay.

**Auto-update** (default on; the data's command `Toggle_TDC_autoupdate`): each tick the
believed relative position (bearing, range) moves by (target velocity − own velocity) × DT
and the range follows. With the **optic input** on (default; manual: the TDC normally takes
its data from the optic) the bearing is the optic's; off, it is dead-reckoned too. *(Our
model; the manual only says the AOB is corrected.)*

**Lock.** `Lock(target)` is accepted for a held sensor contact only and drops when the
contact is lost or dies. While locked, the bearing follows the target; range, course and
speed stay as they were. **Estimate.** `Estimate(target)` (the stations' card tick) takes
the held contact's true range, bearing, course and speed once, then auto-update
dead-reckons them; refused under the realism option `ManualTargetingSystem`
(`TdcConfig::manual_targeting`), where the player enters range, AOB and speed. Without the
tick the TDC keeps its previous (or zero) inputs (observed by an agent playing the
original stock game, 2026-12-12).

**Solution.** Target speed 0 (after a reset): fire along the bearing ("point and shoot",
manual p. 40). Otherwise the torpedo leaves the tube mouth (half the hull length ahead,
astern for a stern tube) on the launch heading, turns on the gyro circle (`TURN_RADIUS`,
a guess) onto its course and runs straight; the course meeting a target on constant course
and speed is found by fixed-point iteration (straight-line intercept from the end of the
turn, then the turn for the new course; converges in a few iterations). The solution has
the gyro angle, run distance and time, the predicted hit point, and flags for the gyro
limit (`max_turn_angle`) and the speed setting's range. No solution if the torpedo cannot
catch the target; firing then goes along the bearing.

**Settings and fire.** Depth dial 0–25 m (default 4 m: the data's default running depth;
the torpedo runs at ≥ 3 m), speed setting, pistol I/M (see Weapons, "Pistols and
failures"),
single tube or salvo (tube bit mask), spread 0–20° *(dial observed in the owner's screenshots of the original, 2026-12-11,
`notes/observed/stations.md`)*, pattern dials (`PatternSettings`: straight run, leg,
first-turn side, second gyro angle, pattern angle; commands `StraightRun`, `PatternLeg`,
`PatternStarboard`, `SecondGyro`, `PatternAngle`; see Weapons, "Programmes"). `Fire`
launches through `weapons::fire`. A salvo fires its first tube at once and each further
tube `SALVO_INTERVAL` = 2.5 s later *(historical: local firing on the captured VIIC,
`notes/history/torpedoes.md`; the data and manual give none)*; each torpedo gets its
tube's solution at its own launch tick plus its fan offset (n torpedoes evenly over the
spread, tube order = port to starboard). A fire order while a salvo is running is refused;
`TdcState::salvo_pending` counts the torpedoes still to go; a dead boat's pending shots
are dropped.

**Tests:** `tdc::` unit tests (AOB, tubes, intercept, turn) and `tests/tdc.rs` (hits from
entered data, a stern tube, a moving boat with dead reckoning, a lock; manual targeting;
point and shoot; salvo timing and fan); `weapons::pattern` unit tests and `tests/weapons.rs`
(FaT ladder geometry per side and leg, LuT zig-zag headings, defaults, acoustic hit on a
fast ship with a straight-runner control, no homing on a slow ship).

**To measure black-box in the original:** whether auto-update also propagates range and
bearing, what the lock gives at each realism setting, the default depth, pistol and speed
dials, the salvo interval, whether the solution accounts for the tube offset and the
gyro turn, and how a refused or impossible solution is shown.

**Notepad** (`tdc::notepad`, pure; manual pp. 39–40): `masthead_angle(mast, range)`,
`stadimeter_range(mast, α)` = mast / tan α, the reticle graduations (`reticle::
PERISCOPE_LOW` 1°/5°, `PERISCOPE_HIGH` 0.25°/1.25°, `UZO` 0.2°) and `read_reticle` (an
angle to a fraction of a mark), `Fix` (time, true bearing, range, own position) and
`track_from_fixes` (speed and course from two timed fixes, own motion removed), `aob` /
`course_from_aob` (the TDC's convention), `aob_matching_course` (manual: AOB = 180° −
bearing on a parallel course). The game's notepad and stadimeter tool should call these
(they replace its own copies in `periscope.rs` / `tdc_panel.rs`).

**Attack plot** (`tdc::plot::attack_plot(state, boat)`, pure): the boat (position,
heading, speed), the TDC's bearing line to the believed range, the believed target
(position, course, speed, position at the hit), per firing tube (single, or the salvo's
tubes with their fan offsets, `tdc::fan_offset`) the solution, validity and the torpedo's
whole path as the simulation would run it with nothing in the way (gyro turn, straight
run, FaT ladder or LuT zig-zag with the TDC's pattern dials: `torpedo_path`, points
`PATH_SPACING` = 50 m apart), and the boat's running torpedoes with their path ahead (as
sound torpedoes). The game draws it on the attack map (red solution line, pattern
preview, target track).

**Tests** (real data, `tests/real_tdc.rs`): the manual attack on the slice merchant
(periscope depth; lock with bearing only; stadimeter fixes at 60 s and 120 s from the
data's mast height read to 0.025°; speed/course from the fixes; AOB rounded to 5°, speed
to 0.5 kn; fire tube 0 at 4 m, impact) hits on all three sets (stock: 2658 m / AOB 55° P /
7.5 kn measured vs 2674 m / 53° P / 8.0 kn true); with errors uniform within range ±10 %,
AOB ±10°, speed ±1 kn *(our band)* single shots hit 33/40 (stock), 23/40 (OAE, GWX: the
mods' armed merchant zig-zags between the fixes, so the estimate is off already); dated
failure rates per year with the data's G7a and G7e (impact, 4 m, 200 shots each): 26 %
(1939), 34 % (1940-04), 16 % (1940-10), 12 % (1941), 6 % (1942), inside the history
bands; the magnetic pistol at 8.5 m under a 7 m draught fails 100 % while torpedoes run
1.8 m deep, 10–14 % after.

**Open:** the input switch's manual mode UI; the attack map's target symbol.

## Damage

Module `damage` (`src/crates/opensh-sim/src/damage.rs`; surface-ship flooding in
`damage/ship.rs`). Data used: hull length, beam, draught, mass, cfg `Mast` and `UnitType`
and the metacentric height of `physics::HullResponse` (from `gc_height`, clamped to the
type's band, see "Sea"); the stock torpedo charge (`.sim` `amun_Torpedo.Detonating.impulse`
= 2000) as the reference for every damage constant; `Zones.cfg` `Critical Chance` (0.05).
Everything else is history or a **guess** (marked), to be measured black-box
(`instructions/original-install.md`). The model follows `physics-review-ships.md`,
"Flooding and loss"; the structural constants are calibrated to historical aggregates
(`notes/history/sinking.md`: one hit sank about half of the ships hit, two hits about nine in
ten; about 70 % of the ships sunk went down within 15 minutes).

**Surface ships** (`damage::ship`). A hull is split lengthwise into compartments (stern
first) whose length, permeability, freeboard and pumps follow a cargo kind chosen from the
cfg `UnitType` and length (`CargoKind::of`; the data has no cargo):

| Kind | Types | Cargo μ | Water weight | Freeboard / T | Compartment | Free-surface breadth | Off-centre lever | Pumps m³/s |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Ore (dense cargo) | cargo (102) under 100 m | 0.70 | 1 | 0.20 | 20 m | 1.0 B | 0.15 | 0.15 |
| General cargo | cargo ≥ 100 m, coastal, other | 0.60 | 1 | 0.40 | 15 m | 0.8 B | 0.15 | 0.2 |
| Tanker | tanker (101), replenishment (100) | 0.95 | 0.15 (sea water replaces oil) | 0.30 | 12 m | 0.33 B | 0.33 | 0.3 |
| Liner | troop transport (103), auxiliary cruiser (13) | 0.95 | 1 | 0.60 | 12 m | 0.6 B | 0.15 | 0.5 |
| Warship | 0–12 | 0.85 | 1 | 0.90 | 10 m | 0.5 B | 0.4 | 0.3 + 0.05 per 1000 t |

Permeabilities (*historical: regulations*, review): cargo 0.60, machinery 0.85, empty spaces
and accommodation 0.95; the machinery space is amidships (tankers: aft), the peaks are empty.
The rest of the table is *guess* within history's ranges (ore ships went in 1–3 min, tankers
floated for hours, liners had close subdivision and a high bulkhead deck, warships side
spaces). The deck has the standard sheer, L/60 + 0.5 m at the bow and half that aft
*(naval architecture; guess that the data's hulls follow it)*. n = round(L / compartment
length), 3..30. Block coefficient `C_b = V/(LBT)` (0.35..0.9), waterplane `(1 + 2C_b)/3·LB`,
`KB`, `BM`, `BML` as in "Sea"; `KG = KB + BM − GM`.

| Step | Rule |
|------|------|
| Hits | This tick's `TorpedoHit` takes the charge of the `Explosion` at its point (weapons emits both; fallback: the torpedo class impulse) and that explosion spares the hit unit. Every other live ship/submarine gets each `Explosion` with falloff: full within 5 m of the hull box, then × (5 / d)², ignored below 20 (e.g. 2000 reaches 50 m; 100 at 100 m does nothing). Collisions are contact hits without the critical roll (`collision`). |
| Structure | Effective charge adds to the damage against the hit points: 6 × (tonnes)^(2/3), armoured hulls (cruisers, carriers, battleships, types 6–11) × 2 *(guess, calibrated to history: one torpedo breaks up to about 6100 t, two up to 17 000 t; battleships took 3–5 hits and capsized)*. |
| Break | The hull girder breaks at damage ≥ hit points, on a contact hit rolling below 0.05 *(data: magazine, boiler, keel)*, or on a contact hit within 0.15 L of midships of a ship under 120 m past half its hit points *(guess; history: small escorts broke in two)*. A broken hull opens every bulkhead to 0.3 of its area and a hole of 0.3 × B × T at the break, at the keel *(guess)*. |
| Keel (`damage::keel`) | A ship whose model carries keel boxes breaks on a contact hit they cannot take *(data, observed)*. The keel zones are the `Zones.cfg` sections with `Category=Keel` (`KeelTable`: `HitPoints`, `Multiplier`, `Critical Chance`); the boxes are the `.zon` boxes of those zone ids, placed through the `.dat` node tree (on the root hull node, often also on the hidden halves `<hull>_F` / `<hull>_B`). A hit's strain on a box = effect at the box (the explosion falloff from the box, in effect units: one stock torpedo = 150 = charge 2000) × multiplier / hit points; strain ≥ 1 on any box breaks the keel (stock `NKeel` 120 hp × 5: one torpedo breaks a C2 within about 28 m of midships, not at its ends). The ship is lost (`Sunk`, mode **break**) 2 s later (`BREAK_LOSS_DELAY`), whatever its flooding. A ship with both hull halves (`KeelData::sections`: each half's z span from its mesh bounds, the break at their meeting) has its sections drawn by the renderer ("Sinking ships" in `rendering.md`): its body stays level at its float height for 60 s (`SECTIONS_GONE`) and then goes down. The break starts big fires (intensity 0.8) in every burn zone within 15 m of the hit *(guesses, after the same observation: three burning pieces)*. Loaded per model at mission load (`keel::equip`, `equip_units`); `KeelState::of`, `has_sections`. Armour level ignored. |
| Holes | An explosion below 1 m above the sea opens 1.6 × ∛charge metres of hull (20 m for a torpedo) with an area of 25 m² × (charge / 2000)^(2/3) *(guess within history's 20–40 m² for a torpedo on a merchant)*, shared by the compartments it overlaps, at the hit's height above the keel and on its side. Armoured hulls: 0.2 of it gets past the side protection *(guess; history: capsizes 4–15 min after 3–4 hits)*. Bulkheads within 10 m of the hole's ends leak 0.001 of their area, others 0.0005 *(guess)*. |
| Inflow | Torricelli: `Q = C_d·A·√(2g·Δh)`, C_d 0.6 *(historical)*; Δh = outside level at the hole (draught + sinkage − trim × x + list × side × B/2) − the higher of the hole and the inside water (water height = volume / (μ·C_b·l·B)). Out-flow when the ship rises. Each tick's volume is capped at what levels the water (stable at 20 Hz). A full compartment (water at the deck) passes water on only through its deck openings. |
| Progress | Bulkheads leak once the head across them exceeds 2 m *(guess)*; a deck under water at the centre line lets the sea in through openings of 0.005 of its area *(guess)*; water above a full compartment's deck goes on to the neighbour with room. |
| Pumps | The kind's pump capacity empties the fullest compartment without a hole (not on a broken hull) *(guess; review 0.1–0.3 m³/s merchants, 0.3–0.6 escorts)*. |
| Posture | Added weight W (tanker cargo tanks 0.15 of it): sinkage `W/(ρ·A_wp)`, trim `atan(−M_L/(Δ·BML))`, effective `GM = KB′ + BM′ − KG′ − Σ i_fs/V′` (the water's weight at half its height lowers G; the added layer raises B; BM falls with the volume; free surface `μ·l·b³/12` of each partly filled compartment, its breadth growing with the fill up to 20 % *(guess)*), list from the off-centre water of holed compartments (lever × B/4 to the hole's side) by the wall-sided formula `sin φ·(GM + ½·BM·tan² φ) = M_T/Δ` (a negative GM lolls). The pose follows the equilibrium with 10 s (sinkage, trim) and 8 s (list) lags *(guess)*; damage writes `Body` `y`, `pitch`, `roll` after physics; physics and the wave offset leave a flooding ship's pose alone. |
| Loss | First of: **capsize** (list beyond the deck-edge angle `atan(2(f − s)/B)` + 10°, or GM < 0 with list > 20°), **plunge** (midships still dry but the deck under at more than 40 % of the compartments: by the bow or the stern), **founder** (sinkage ≥ freeboard: reserve buoyancy gone). A broken hull's loss is reported as **break**. `Sunk`, `alive = false`, `DamageState::loss_mode` and `UnitView::loss` give the mode. |
| Afloat queries | `integrity` = min(1 − damage / hit points, 1 − W / reserve), reserve = waterplane × freeboard; `flooding` = W / reserve; `compartments` = fill per compartment; `posture` (sinkage, trim, list, effective GM, broken); `ship_model` (kind and hull figures); `speed_factor()` = 1 − 0.7 × flooding for physics. |
| Sinking motion | Founder: over 60 s + 0.02 s/t (60..600 s) the wreck settles to deck awash (freeboard ≈ 0.45 × draught + 1 m), trims 8..20° by the heavier end and lists 5..20° to its side. Plunge: in a third of that, trim 35..60° by its end. Capsize: in 30..70 s, rolls over to 150..175°. Break: in 30..60 s, 25..45° by the heavier end; a keel break with sections stays level for 60 s instead (the renderer moves the sections). Then down at 0.15 m/s² to 3 m/s (trims below 30° steepen to 1.8×); rest with the keel on the sea floor where `seabed` knows it (in water shallower than the awash depth the wreck settles onto the bottom), else at 150 m (or 50 m below a deeper start). Way decays with a 30 s time constant. Signs follow the pose, else a seeded coin *(guesses)*. |
| Events | `Damaged { integrity }` once per hit unit and tick; `Sunk` once. |
| Randomness | Critical roll, coins and magnitudes from `SimState::seed` hashed with tick, unit id and a per-use salt (`damage::mix`, SplitMix64). |

Validation (tests `tests/damage.rs` with stock-like hulls and `tests/real_damage.rs` with the
stock classes; one stock torpedo 4 m down on the starboard side; against the review's table):

| Class (stock) | Hits | Model: lost / under water | Mode | History |
|---|---|---|---|---|
| `KSS` small merchant (dense cargo) | 1 | 0.2 / 1.2 min | break | 1–3 min |
| `KLS` C2 | 1 off the keel | 25 / 31 min | founder | survives or 10–30 min |
| `KLS` C2 (stock keel data) | 1 amidships | 2 s / about 70 s (deck under 98 s after the shot) | break (keel) | observed: in two within 2 s, nearly gone by 80 s |
| `KLS` C2 (the slice merchant) | 2 close | 0.4 / 1.2 min | break | nearly all ships hit twice sank |
| `LL` Liberty | 1 | 35 / 40 min | founder | survives or 10–30 min |
| `OTMST2` T2 tanker | 1 | afloat after 4 h | – | floats for hours |
| `PPL` liner | 1 | 3.2 h | founder | 1–15 h |
| `PPL` liner | 2 forward | 20 / 24 min | plunge by the bow | about 1 h |
| `COFlower`, `DDFletcher` | 1 amidships | 0.5–1.0 / 0.7–1.3 min | break | 1–5 min |
| `BBKingGeorgeV` | 3 / 4 on one side | 7.1 / 2.6 min (8.5 / 3.1 under) | capsize / break (critical roll) | capsize in 4–15 min |

One torpedo amidships on every ship class (`real_damage_one_hit_survey`, 15 min): stock 57 %
of 44 classes lost, OAE 56 % of 188, GWX 60 % of 163, nearly all by break (history: about half
the ships hit once sank). Two hits apart on a C2-like hull break it (loss in 22 s, under
water in about 80 s).

Observed by an agent playing the original stock game (2026-12-12, `notes/observed/sinking.md`):
one torpedo amidships broke a C2 in two within about 2 s ("Enemy Unit Destroyed"), the
sections lay over, one overturned, and they were nearly gone 80 s after the shot. The keel
rule reproduces it (`tests/real_breakup.rs`, `real_breakup_one_torpedo_breaks_a_c2`: loss
2.0 s after the hit, level 40 s later, deck under 98 s after the shot). A hit that does not
break the keel keeps the slow flooding above; that path is *not observed in detail* (one
stern hit on a C2 left it afloat for the rest of the observation). One torpedo on the keel
boxes breaks (`real_breakup_merchant_sections`):

| Set | Merchant classes | With halves | With keel boxes | Broken amidships / at 0.4 L aft |
|---|---:|---:|---:|---:|
| Stock (`NKeel` 120 hp × 5) | 23 | 12 | 13 | 11 / 4 |
| OAE (`NKeel` 200 hp × 1, also `TKeel`, `AISKeel`) | 124 | 71 | 103 | 26 / 25 |
| GWX (`NKeel` 351 hp × 1) | 86 | 37 | 65 | 2 / 2 |

The packs' larger keels mean their C2 does not break on one hit (strain 0.38 OAE, 0.22 GWX)
and goes down by flooding; not observed.

**Submarines** (unchanged model):

| Step | Rule |
|------|------|
| Hull | Displaced volume V = mass / 1.025 t/m³. Reserve buoyancy R = 0.12 V *(guess)*. Hit points 12 × (tonnes)^(2/3) (VIIC ≈ 1100) *(guess; `notes/history/asw.md`: the hull failed only within 3–6 m of a charge)*. Height 4.7 m *(historical: VIIC tower top above the waterline)*. Breach inflow 6 m³/s per 2000 charge at the hit's depth *(guess)* into the compartments the opening overlaps, kept as a breach the crew cannot seal (it scales with depth like leaks, "Damage control"); loss when the flooded volume reaches R. Not posed while alive (physics owns them). |
| Heavy boat | A dived submarine's depth rate loses 0.5 m/s × (flooded / R) × main-tank flood state *(guess)*: it settles below an ordered depth (40 % of R: 1.9 m deeper at slow) and surfaces later (blowing the tanks carries the water while R lasts: 99 s vs 87 s from 40 m). |
| Scripting | `set_system_health`, `set_equipment_health`, `set_compartment_damage`, `add_leak`, `add_breach`, `add_water`, `reserve_buoyancy` for scenario scripts and tests. |
| Boat compartments | Submarines get the 8 compartments of `Zones.cfg` (stern torpedo room, electric motors, diesels, aft quarters, control room, radio room, forward quarters, bow torpedo room; `damage::BOAT_COMPARTMENTS`), equal length, capacity weighted by each zone's `Flotability` *(data)*. Each boat takes its set's `HitPoints`, `Flotability` and `FloodingTime` of those sections with its equipment (`equipment::compartment_zones`, `BoatEquipment::compartments`, `DamageState::compartment_zones`) *(data: stock 200 hit points each; OAE and GWX 400 (control room, radio room, bow room, both engine rooms) and 450 (both quarters, stern room), flotability 20–35, flooding 80–140 s; `Armor Level` -1, no armour, in all three)*; a boat without loaded data keeps the stock values. |
| Shock (depth charges) | An `Explosion` with a `DepthChargeDetonated` at the same point hits a submarine as shock: charge × (1 + 0.5 × keel / max depth) *(guess: deeper hulls are more stressed)* with the normal falloff (full within 5 m of the hull box, × (5 / d)², nothing beyond the charge's explosion range). Damage adds to the hull; the nearest compartment takes the charge, its neighbours half; the equipment in and over them takes the same. |
| Shells | A shell below the waterline hits the compartment (and its equipment) with its charge and the bridge and guns over it with 0.1 of it; above the waterline the casing takes 0.1 and the bridge, guns and snorkel over it the full charge *(guess)*. Fire damages the compartment and the equipment inside. Shell hits on the player's or another boat follow the softer rule in "Guns", "Hits" (`boat_shell_hit`). |
| Leaks | A compartment taking ≥ 50 starts a leak of 0.2 m³/s per 1000 × √(keel / 50 m) at the hit *(guess)*, `Leak` event; leaks are kept as their 50 m rate and come in × √(keel / 50 m) at the boat's current depth (Torricelli). Sealing, pumping: "Damage control". `pumping(id)`. |
| Compartments | Compartment damage ≥ 2.5 × its `Zones.cfg` hit points (stock 200 → 500, packs 400–450 → 1000–1125) destroys it: it floods in its `FloodingTime` (stock 120 s, packs 80–140 s) *(data)*, `CompartmentDestroyed` *(manual: a destroyed pressure-hull compartment loses the boat)*; the flooding exceeds the reserve buoyancy and the boat is lost. |
| Equipment | Each boat carries the equipment of its `Basic.cfg` `[SUBMARINEn]` section (`damage::equipment`: slot, location, zone, `TimeRecovery`), with `Zones.cfg` hit points × 2.5 and `Destructible` *(data × guess)*; until the game loads it (`damage::load_equipment`, from `crew::load_player_crew`) a boat has the stock Type VII table (`BoatEquipment::type_vii`). Items in the pressure hull sit in their compartment; the bridge's (periscopes, antennas) and the flak's over the control room, the deck gun's and the snorkel over the forward quarters *(guess)*. An item at its hit points is destroyed if `Destructible` (tubes, rudders, deck gun; not repairable at sea), else not working. `EquipmentDamaged { slot, status, health }` on each status change (functional, damaged, not working ≤ 30 % health, destroyed; strings 556–559). |
| Systems | 12 aggregate systems (`damage::BoatSystem`: hydrophone, sonar, diesels, electric motors, batteries, pumps, bow and stern planes, rudder, propellers, bow and stern tubes) read the mean working health of their items (an item at ≤ 30 % or destroyed counts 0; `equipment::system_of`); `SystemDamaged { health }` once per system hit. `system_health(id, system)` 0..1; hydrophone and sonar health scale their ranges. |
| Crush depth | `crush_depth` = the class's max depth × (1 − 0.3 × hull damage share) *(guess)*. Below it the hull takes hit points × (excess / 30 m) per minute, `CrushDepth` every 10 s *(guess)*. |

Boat numbers (`tests/asw.rs`, VIIC-sized stand-in at 60 m, one stock charge at hull depth):
a charge 8 m off the centreline (4.9 m from the hull) breaks the hull; 15 m leaves 80 %
integrity, 30 m 96 %, 45 m (beyond the 40 m range) nothing. A charge 4 m off destroys a
compartment and the boat is lost after 35 s.

### Damage control

Module `damage::repair` (`src/crates/opensh-sim/src/damage/repair.rs`). Each tick for a live
boat: the damage-control team's place, leak sealing, repairs, pumping, and their reports.
The page's data is `PlayerView.damage` (`BoatDamageView`).

| Step | Rule |
|------|------|
| Who works | The local crew of every location works at 0.5 × its compartment factor (1 without a crew) *(guess)*; the damage-control team (crew compartment 11) at its efficiency (`crew::efficiency(Repair)`) where it is. Nobody works while rigged for silent running (manual) unless the crew pumps anyway (`physics::PhysicsState::pumps_anyway`), outside the pressure hull while submerged, in a destroyed compartment or one ≥ 90 % flooded *(guess)*. |
| The team's place | The player's order (`CrewCommand::Repair(Some(location))`) while work waits there; else the most urgent reachable place: leaks first, then structure beyond 30 % damage, then equipment beyond 30 % (or not working), then the rest by damage. `RepairTeamMoved`. Refusals: `Submerged` for the bridge, deck gun and flak under water (string 109), `NoCrewAvailable` without a live team member (string 504), `NotAccessible` for a place the boat lacks. `CrewCommand::Repair(None)` returns to automatic. |
| Leaks first | A location with a leak only seals it: the leak decays with time constant 600 s / the best worker's rate (team or local) *(guess; Normal team: 0.1 m³/s sealed in 5526 s)*, `LeakStopped` below 10⁻⁵ m³/s. Breaches (torpedo and shell openings) are not sealed at sea. |
| Repairs | Then the structure, then the most damaged item: damage falls at rate / (class × 20 s × realism) of the hit points per second, class = the item's `TimeRecovery` (1–3, *data*) or 2 for structure *(guess)*, rate = the team, or the local crew when it is better and the damage is within 30 % ("clock damage till 30 %" in the page data, manual: the local crew handles minor damage, *Likely*). Realistic repair time (realism option, strings 2315/2345; on in every preset but Easy) × `Tuning::realistic_repair_factor` (3 *(guess)*), so a whole repair takes one minute per class with it on: a periscope 1 min, a diesel 3 min. Source: mod-pack documentation (clean-room rewrite, `oae/hsie-patch-v16b1`, `gwx/kc-manual`: stock equipment repairs take 1–3 minutes even after a direct shell hit; reading the classes 1–3 as those minutes is ours, Likely) and observed by an agent playing the original stock game (2026-12-12: the diesels, stern tubes and tower, damaged by gunfire at the default realism, reported repaired within one to two game minutes); equipment (not structure or leaks) × `Tuning::equipment_repair_factor` (stock 1; OAE and GWX 60, mod-pack documentation (clean-room rewrite, `oae/hsie-patch-v16b1`, `gwx/kc-manual`)). `CompartmentRepaired`, `EquipmentRepaired { slot }`. Destroyed items and compartments are not repaired at sea. |
| Pumps | The bilge pumps deliver 0.05 m³/s × pump health / (1 + keel / 150 m) *(guess; history: the VIIC main ballast pump 80 m³/h at the surface, 30 m³/h against 105 m head, which this curve gives with 63 m; the milder guess keeps `tests/asw.rs`' silent boat savable)*, from the fullest intact compartment, plus the trim pumps' share ("Physics"). Stopped while silent unless the boat must pump. Blowing the tanks is physics'. |
| Reports | `FloodingChanged { level }` when a compartment's flooding level rises (leaking, light ≥ 5 %, serious ≥ 30 %, critical ≥ 70 % *(guess)*; strings 570–574); `FloodingUncontrolled` when the inflow the crew cannot stop (breaches, destroyed compartments) exceeds what the pumps could remove at this depth (string 4518), again after it fell under 90 % of it. |

Numbers (`tests/damage_control.rs`, VIIC-sized stand-in, Normal team): a whole periscope repair
60 s and a diesel 180 s with realistic repair, 1 h and 3 h with the packs' factor 60; a stock charge 22 m off a
boat at 60 m opens one leak that the team seals in 4450 s (the local crew alone 8880 s); a
breach of 0.03 m³/s (at 50 m) is held by the pumps down to 67 m, at 30 m nothing stays, at
120 m it is reported uncontrolled and the boat fills; two diesels at half health take
2 × 0.5 × 3 × 20 s = 1 min (realistic 3 min), at 80 % 24 s. History has repairs at sea from
hours (re-welding a seam, 3–4 h) to two days (tanks) and dock work for batteries and
structure (`notes/history/uboat-damage-and-losses.md`): the packs' 60-fold times come close to
it, stock does not. Still to observe: a timed stock repair with realistic repair on and off
(`open-values.md`).

Gaps: Type II and XXI keep the eight-compartment hull of `Zones.cfg` (the damage page has
seven locations for Types II and XXI); the bridge, deck gun and flak are locations only for their
equipment; blowing tanks and the compressor's health are not linked; the dead/wounded team
refusals (strings 409/410) are not modelled; per-variant sensors (`Nb` in the page data) are
not chosen.

**Damage zones later:** `Hull` and the compartment vector are the seam. The `.zon` boxes
(`Boxes[].Type` = `Zones.cfg` zone id, `notes/formats/zon.md`) become the compartments: each
with its own position range, `HitPoints`, `Armor Level` (penetration), `Flotability` (its
share of R instead of equal shares), `FloodingTime` (instead of the charge-scaled inflow),
`Critical`/`Critical Chance`, `Crash Depth` and effects; hits pick zones by box test instead
of the length overlap. The boat's compartments add crew, systems and repair
(`notes/content/rules-damage-zones.md`). The events and the public queries
(`integrity`, `flooding`, `compartments`) stay.

To measure in the original: time from one torpedo hit to the sinking message and to
disappearance for a small merchant, a large cargo ship, a tanker, a liner and an escort; how
many hits each needs; trim/list direction and size while afloat; whether ships capsize, go by
the bow or break in two; whether near misses damage; whether pumps or cargo matter.

## Fires

Module `fire` (`src/crates/opensh-sim/src/fire/`). Fires on ships and boats, cargo explosions
and burning oil on the sea. Runs every tick after `damage`.

**Data.** `data/Zones.cfg` (`notes/content/rules-damage-zones.md`): per zone `HitPoints`,
`Multiplier`, `CargoType` (`None`/`Ammo`/`Fuel`/`Custom`) and the effects `#Fire_small, N` /
`#Fire_big, N` (the effect plays from N % damage, the file's own comment); globals
`CargoExplosionRange` (stock 25 m, mods 15), `AmmoForceMultiplyer` (stock 4, mods 1.5),
`FuelForceMultiplyer` (0.5). The `.zon` `ZonesCtrl` boxes of each ship (`notes/formats/zon.md`;
`Type` = zone id) are placed in model space through the paired `.dat` node chain; touching boxes
of one zone (gap under 2 m) merge into one burn zone. A zone is burnable if it has a fire effect
or a cargo type. Mission `CargoInt` (`notes/formats/mis.md`: 0 freight, 1 ammunition, 2 oil)
says what the `Custom` zones hold.

| | stock | OAE | GWX |
|-|-:|-:|-:|
| Zones / burnable (fire effect, fuel, ammo, custom) | 190 / 39 (8, 9, 18, 4) | 227 / 44 (11, 7, 16, 11) | 210 / 46 (10, 8, 20, 8) |
| Ship classes with `.zon` burn zones | 49 of 56 (16.4 each) | 185 of 200 (13.2) | 167 of 186 (13.3) |
| Zone span / hull length, median | 0.93 | 0.89 | 0.92 |
| Tankers with fuel or cargo zones | 3 of 3 | 14 of 16 | 8 of 10 |

**Fallback zones** (classes without burnable boxes; *guesses*): merchants get cargo holds
(`Custom`), deck-cargo zones (hit points 20, small fire from 40 %, the stock `Load` zone) except
tankers, and a fuel bunker (100, × 5); warships ammunition bunkers at ± 0.3 length (50, × 5) and
a deck zone. Submarines: their 8 compartments (`damage::BOAT_COMPARTMENTS`).

| Step | Rule |
|------|------|
| Hits | Every explosion, shell burst and depth-charge shock that the damage model applies to a hull (not collisions) damages the burn zones near it: effect = charge × 150 / 2000 (*data*: the torpedo effect 150 is the damage model's reference charge 2000) with the explosion falloff from the point to the zone box, × the zone's `Multiplier`. |
| Ignition | A zone past its data start share (`#Fire_small, 40` → 40 % of its hit points) ignites (*data*). Fuel zones (bunkers, oil cargo, `Custom` with `CargoInt` 2 or tankers without one) past 30 % *(data-derived guess: the big fire's start)* ignite with 30 % per hit (one roll per ship and tick, *guess*); freight holds past 60 % with 30 % *(guess)*. Zones whose top is more than 0.5 m under water never ignite. |
| Cargo explosions | Ammunition zones past their hit points (from hits or heat) and fuel zones past them from a hit (oil heated in a tank burns rather than bursts, *guess*; otherwise a burning T2 cooked off tank by tank and broke in 7 min, against the 4 h afloat of `real_damage_stock_sinking_times`) explode once: `CargoExploded`, an `Explosion` of hit points × `AmmoForceMultiplyer` (or `FuelForceMultiplyer`) in effect units (*data*) that hits other hulls in range normally and the ship itself in its girder (critical roll, no new hole, *guess*). Ammunition then always burns big; fuel by its chance. |
| Boats | A hit on a compartment starts a small fire with a chance by compartment (stern torpedo room 5 %, motors 20 %, diesels 30 %, aft quarters 5 %, control room 10 %, radio room 10 %, forward quarters and bow room 5 %) × min(1, effect / 30) *(guess)*. |
| Growth | Intensity 0..1 grows logistically: start 0.15 / 0.3 / 0.5 (small / big / oil), rate 1/180, 1/120, 1/45 per second *(guess)*. Fuel: small 20 min, big 40 min, bunker 1 h, freight hold 1.5 h, oil cargo 4 h at full intensity, then it dies down (60 s) *(guess)*. A zone that goes under water goes out. |
| Spread | Once a second a fire heats every other zone within 25 m: 0.25 × intensity × min(1, (3 m / gap)²) effect units per second *(guess)*; heat ignites without a roll (a full fire lights a neighbouring small-fire zone in under a minute and cooks off an ammunition bunker in a few minutes), except fuel zones: heat lights a fuel zone past 30 % only if its one roll (10 % per zone, *guess*) says so, tuned so one torpedo amidships sets a loaded tanker's oil alight in about a third to a half of runs (*guess*: no source; our history notes give no rate; listed in `open-values.md`). The data's own fire-effect start shares stay as they are. |
| Damage | Hull girder 0.1 charge units per second × intensity *(guess: an hour of one full fire costs about a fifth of a 6000 t freighter)*, the ship's fires together capped at the load of one full fire *(guess: burning tankers stayed afloat for hours; the T2 hit once floats for 4 h in `real_damage_stock_sinking_times`)*; in a boat 0.3 per second to the compartment and its systems, and each 10 s a 30 % chance × intensity of a 20-point burn to a man in it *(guess)*. |
| Fighting | Boats: the damage-control team puts a fire out with a 90 s time constant × efficiency (the local crew alone slower, none while silent, as leaks; *guess*). Warships: 900 s. Merchants do not fight fires *(guess)*. `FireOut` when the intensity falls under 0.02. |
| Boats in burning oil | A surfaced boat inside a burning patch takes 1 charge unit per second × intensity on its hull (a VIIC is lost in about 18 min; *guess*) and every 10 s a 50 % × intensity chance that a man on the bridge or at the deck gun is burnt (20 points; *guess*). Diving ends it. |
| Night | A burning unit lights itself: in the visual range the darkness loss is cut by 0.9 × its glow (strongest fire, small fires half, or the burning oil it spilled; *guess*), so a ship fully ablaze is seen nearly as far as by day. |
| Burning oil | An oil fire on a zone holed below the waterline, or on a flooding ship, spills burning oil: a patch at the waterline that spreads at 0.3 m/s to 0.4 × the ship's length, burns 1 h and dies down in 10 min (at most 64 patches; *guess*). A burning zone that goes under also spills. |

Numbers (`tests/fire.rs`, synthetic): a torpedoed 10 000 t tanker caught fire in 7 of 20
seeds and spilled burning oil in 7; a shell burst on deck cargo lit the freighter (peak 0.84
after 10 min, burnt out within 6 h); a boat fire is out after 341 s with a normal team; an
ammunition bunker cooked off breaks a destroyer; a surfaced boat in burning oil loses 10 % of
its hull in 2 min; at night a burning tanker is seen from 11 km, unlit from 3 km. Real data
(`tests/real_fire.rs`, stock-path convoy mission, the first tanker, one torpedo amidships 4 m
deep, 30 min, 20 seeds): every run starts fires at once (the data's `#Fire_small`/`#Fire_big`
zones next to the hit pass their start shares, kept as data); the oil goes up (burning oil on
the sea) in stock `OTMS` 12 of 20, OAE `OTMS` 4 of 20 (40 % together); the GWX `NECT` has no
fuel zones and never does. None sank within 30 min.
History: many torpedoed tankers burned (petrol cargoes almost always), many with crude or
fuel oil did not; no fire rate is in our notes, so all rates are guesses.

**API for the game.** `Snapshot.units[i].fires: Vec<FireSpot>` (`zone`, `position` in model
space: engine frame +X starboard, +Y up, −Z bow, the render model's frame; `size` = half size of
the burning area in metres; `intensity` 0..1; `kind` Small/Big/Oil) and `burning_oil:
Vec<BurningOil>` (`position` mission frame at sea level, `radius`, `intensity`, `since`).
`fire::world_position(body, model)` / `model_position` convert. Events `FireStarted { unit,
zone, position (mission frame), kind }`, `FireOut { unit, zone }`, `CargoExploded { unit,
position, strength }` (an `Explosion` follows). State: `state.fire.spots(id)`, `burning(id)`,
`zones(id)`, `glow(id)`, `oil()`, `oil_of(id)`, and for scripts `ignite(id, zone, kind)`,
`add_burning_oil(source, position, max_radius, since)`.

**Lifeboats and the crew leaving a sinking ship.** Stock has no data for them. OAE and GWX
ship a lifeboat-and-debris model library referenced by some ship `.val` files: render
particles, no behaviour. The sim models none; the renderer can place those models on a
sinking ship.

Gaps: fires use no oxygen; a burning ship does not light up other ships near it; deck cargo (`CargoExt`) does not change the zones.

## Sensors

Module `sensors` (`src/crates/opensh-sim/src/sensors.rs`). Visual (lookouts, bridge,
periscope) below; hydrophone and active sonar in `sensors::acoustic` (next table); radar
later (the same track machinery takes other range and time functions). Constants: `VisualConfig::load(vfs)` reads `data/Cfg/Sim.cfg`
`[Visual]`, `Sensors.cfg` `Visual ...` and `Contacts.cfg` (defaults = stock). Environment:
`SensorEnvironment { daylight 0..1, visibility m, sea_state 0..9 }`, set by the game in
`state.sensors.environment` (default: day, 20 km, sea state 2).

| Step | Rule |
|------|------|
| Observers | Live ships (eye at 0.6 × mast *(guess)*, ≥ 5 m; mast from the cfg *(data)*) and submarines: surfaced (depth ≤ 0.5 m) bridge eye 5 m *(guess; historical VIIC tower top 4.7 m above the waterline agrees: notes/history/uboat-performance.md)*; at or above periscope depth (`Depths::periscope − Depths::surface` + 0.5 m) periscope eye 1 m *(guess)*; deeper: blind. |
| Targets | Ships, and submarines only when surfaced; submerged boats, torpedoes and wrecks below the surface are invisible. Silhouette: length × visible height (ships 0.4 × mast, boats 2.5 m *(guesses)*) side on, beam × height end on, blended by the `aspect` weight (0.9). |
| Range | nominal 20 000 m (`Contacts.cfg` long range; no visual range in the data *(guess)*) × `range factor` 0.5 × √(area / `Enemy surface factor` 400 m²) (0.02..3) × (1 + `enemy speed` 0.2 × speed / 15 kt, ≤ 2) × (eye / 5 m)^(0.5 × `sensor height factor`) × fog (k = fog × family fog: blend to min(range, visibility)) × light (1 − k × (1 − daylight), k = 0.8) × waves (1 − k × 0.5 × sea state / 9, k = 0.8); capped by the geometric horizon 3570 m × (√eye + √top). |
| Time | t = `Detection time` 0.5 s × (1 + range / (`Sensitivity` 0.01 × effective range)) (`Sim.cfg`: at sensitivity × range the time doubles; linear reading *(guess)*). Progress builds at 1/t per second while in range and resets out of range; at 1 → `ContactGained`. |
| Keeping | A held contact stays while in range; out of range (or the observer blind) it is kept `Decay Time For Precise Sensor Contacts` (60 s) with its last position, then `ContactLost`; a dead observer loses its contacts at once. Within `Visual decay time` (200 s) after a loss, detection runs `already tracking modifier` (600) times faster. |
| Output | `contacts_of(observer)`: held contacts, true bearing and horizontal range (exact) to the last known position; `holds(observer, target)`. Deterministic, no randomness. |

History (`notes/history/visibility.md`): convoys were usually first sighted at 10–15 nm
(18–28 km); no allowed source gives single-ship, night or periscope sighting ranges, so the
nominal range stays the data's long contact range.

Numbers (stock values, small merchant 78 m stopped, broadside): effective range from a
surfaced boat's bridge 11.3 km by clear day (12.7 km at 9 kt), from the periscope 7.6 km;
detection at 4 km after 18 s. Clear night 2.3 km; night with 1.5 km visibility 270 m. A
surfaced boat seen from that merchant: 7.3 km by day, 1.5 km by clear night.

To measure in the original: first-sighting range and delay of a merchant by day, dusk, night,
fog; periscope vs bridge; how long a contact stays on the map after it is out of sight;
detection of a surfaced boat by escorts. Open: whether the data's detection is
probabilistic per check (`already tracking modifier` reads as a probability multiplier);
the real visual range per sensor (`.sns` links `AI_Visual`/`Periscope`); moonlight and
the eye-height factor's form; the mods' crew-efficiency sensor weights (our crew factor
scales the visual range: `Lookouts`, see "Crew"). Combined weights are clamped to
0..1, so the mods' light factors (5.0) make full darkness (daylight 0) blind: the game must
pass a small night daylight (moon, stars) until night light is modelled. Real-data check:
`real_sensors_visual_config` (stock equals the defaults; OAE/GWX values as in the notes).

### Acoustic sensors

Module `sensors::acoustic` (`src/crates/opensh-sim/src/sensors/acoustic.rs`), state in
`state.sensors.acoustic`. Sets: `AcousticSet` (range, target/sensor heights, bearing and
elevation windows, `Sensitivity`) from `AI_Sensors.dat` / `Sensors.dat`
(`notes/content/asw-library.md`); defaults: escorts (`UnitType` 0..4) the generic
`AI_Hydrophone` + `AI_Sonar`, submarines the boat hydrophone; `asw::equip` puts the dated
unit fits in. Constants: `AcousticConfig::load(vfs)` (`Sim.cfg` `[Hydrophone]`, `[Sonar]`,
`Sensors.cfg` families, `Contacts.cfg` classes; defaults = stock).

| Step | Rule |
|------|------|
| Noise | `radiated_noise` = max((speed / 15 kt)², 0.001); × 0.5 submerged (electric) *(guess)*; × 2 above the cavitation speed 4 kt × √(1 + keel / 10 m) *(guess)*; × 0.25 rigged for silent running *(guess)*. `unit_noise` (what the enemy hears): a snorkelling boat counts as on diesels (not × 0.5), and running pumps add 0.1 *(guess; review item 2: slow and noisy)*. `PlayerView.noise` uses it. |
| Hydrophone | Range = set range × `range factor` × min(1, noise)^(`noise factor` × family) × (1 − `speed` × min(own speed / 15 kt, 2)) × (1 − waves × sea state / 9) × hydrophone health. Bearing and elevation windows of the set; AI sets hear only targets 10 m or more below the sea. Time as visual (`Detection time` 1 s, `Sensitivity` 0.03). |
| Sonar | Only while pinging (`set_sonar_active`; escorts ping when they hunt). Range = set range × (echo area / `surface` 200 m²)^(0.25 × `aspect`) (side area L × B, end area B²) × (1 − (own speed / 20 kt)⁴) × waves × sonar health, capped at the set range. Elevation window 90..100° → blind closer than ≈ 5.7 × depth difference *(data)*; time 20 s × (1 + r / (0.03 × range)). |
| Keeping | A held track stays `Decay` 150 s (`Sensors.cfg`) after the last detection; an interrupted track's progress fades over one detection time *(guess)*. Fixes: `hydrophone_fix`, `sonar_fix` (`Fix { position, velocity, at }`); hydrophone fixes are bearing-only for the AI (range drawn 0.6..1.4 ×, `asw`). |
| Disturbance | Each detonation deafens both sets within 400 m for `Tuning::disturbance_time` (stock 60 s *(guess; manual: explosions spoil the acoustics for a while)*; OAE: its tuning file's duration *(data)*). With `Tuning::hydrophone_deaf_on_snorkel` (OAE) a boat's hydrophone hears nothing while its diesels run on the snorkel. |
| Player reports | `SoundContact { observer, contact }` when the boat's hydrophone gains a hostile contact and when its description changes (≥ 120 s apart): `SoundContactView { target, bearing (relative), class (Merchant/Warship by unit type), speed (Stationary/Slow/Medium/Fast/VeryFast by `Contacts.cfg` thresholds), closing, range (Short ≤ 1 km / Medium ≤ 3 km / Long) }` — the manual's "Warship, moving fast, moving away, bearing 014, long range". |
| Pinged | An escort's ping reaching the player (within 1.5 × the sonar range): `Pinged { by, target }`, at most every 180 s *(from third-party gameplay video 1, ADR 0017, `notes/observed/video1-message-log.md`: an old stock-game recording, about 15 years old, patch level unknown, so it ranks below our own and the agent's observations; the report repeats about every 3 game minutes)*. |
| Player sonar | `Command::SonarPing { bearing }` (one ping): `SonarEcho { bearing, range ± 10 % }` per target in the beam; every hostile hydrophone within 1.5 × range hears it at once. |
| Silent running | `Command::SilentRunning(bool)`: noise × 0.25; if faster than slow, the boat is put to `Slow` (`asw::expand_orders`). |

Tests: `tests/asw.rs` (2 kt boat heard at 400 m but not 900 m, 7 kt at 1500 m not 2500 m,
silent 2 kt only at 200 m; sonar gains a stopped boat at 1000 m in ≈ 190 s, not under the
beam at 200 m nor at 4500 m; player report of a merchant abeam); unit tests in the module.

To measure in the original: hydrophone ranges by speed and depth, the effect of silent
running, sonar gain time and blind range, how often "pinging us" repeats.

## Missions

Module `mission` (`src/crates/opensh-sim/src/mission/`; format: `notes/formats/mis.md`).

| Step | Rule |
|------|------|
| Parse | `mission::mis::parse(bytes)` on the shared INI dialect (line comments only). Keeps `[Mission]` (date, time, weather, title), `[Group N]` + `[Group N.Unit M]`, `[Unit N]`, their waypoints and `[Objective N]`. Random groups, ordnance, map zones/notes, triggers and events are only counted (`LoadReport::ignored_sections`). Never panics; a unit without class or position is dropped and counted (`malformed`). |
| Origin | The player's start (`Commander=1`), else the first unit, else 0 E / 0 N, at sea level. `Scenario::origin_lat_lon` is its latitude/longitude. |
| Frame | `mission_frame_position(origin, Long, Lat, Height)` = `origin.delta_to(WorldPos::from_mission(..))` (`opensh-core::coords`, ADR 0014): map metres, wrapped across the date line, `y` = height. |
| Units | Type 0..199 ship, 200..299 submarine, 300..305 aircraft (routes in `air`, see Aircraft); other types (land, ordnance) are skipped (`unsupported`), type 406 units become air bases. Skipped as well: mission date outside `GameEntryDate`..`GameExitDate` (`out_of_service`), `DelayMin > 0` (`delayed`; spawn events not supported). Classes come from `data::UnitCatalog` (built once per load; `load_mission_with` shares one), cached per class name; a class that fails to load skips its units with one warning (`missing_classes`). The class decides ship or submarine. Submarine classes get their torpedo fit for the mission year (`weapons::load_submarine_fit`, registered before the first spawn; missing fit: warning, no tubes). |
| Spawn | Position as above, heading from `Heading` (degrees), speed from `Speed` (knots), side 0 neutral / 1 Allies / 2 Axis. The first commander submarine is the player and gets no helmsman. |
| AI | Every other unit gets a `Route`: its waypoints (map metres → frame), speeds per waypoint (knots → m/s; `Speed=0` keeps the current speed *(guess; 10 of 500 stock ship waypoints)*), `Loop` = 0-based waypoint index jumped to with `LoopProbability` % (stock: every `Loop` is 0, 42/42; GWX 81/98), hold course at the end. A group member without waypoints follows the command unit's path shifted by its start offset (keeps station). Submarines below the surface get a depth order (`-Height`). |
| Time | `Year`..`Minute` taken as UTC (local vs UTC not known). |

**Finish** (`mission::finish_scenario(vfs, state, date, crew_rating)`, every scenario: missions,
the slice, the escort slice): the realism switches of the data's `[Normal]` preset
(`realism::RealismSettings`), `asw::equip` for the mission date (sensor sets, depth charges,
acoustic and ASW constants), and the player's crew from the commander unit's `CrewRating`
(`crew::load_player_crew`; absent key: 3, the value of 80 % of the units; the slice uses 3).
A roster that fails to load leaves the boat without a crew (warning). Real data: every single
mission of all three sets gives its player a crew (stock 20/20, OAE 7/7, GWX 153/153).

**Groups added and removed while running** (campaign traffic, `documentation/campaign.md`):
`mission::spawn_group(state, vfs, catalog, &MisGroup, date) -> (Vec<UnitId>, LoadReport)`
spawns a group into a running state with the same loop as the mission loader (filters,
class cache seeded from the classes already in the state, routes and station keeping),
positions in the scenario's frame (`SimState::mission_origin`, set by the loader), escort
fits for the date (`asw::equip_units`); never a player unit; new ids follow the existing
ones. `mission::remove_units(state, &ids)` takes units out: not alive, `UnitInfo::removed` /
`UnitView::removed` set, no `Sunk` event; the snapshot keeps their entries so
`units[id.index()]` stays valid (the game skips removed units). Ids are never reused. Test
`real_missions_spawn_and_remove_groups` (all three sets: a mission's groups added again,
run, removed, run; bit-identical twice).

`Loadout`, `CargoInt` and `CargoExt` are parsed (`MisUnit::loadout`, `cargo_int`,
`cargo_ext`); the loader copies `Loadout` and `CargoInt` to `UnitInfo::loadout` / `cargo`.
`Loadout` selects aircraft stores ("Aircraft") and the `.eqp` loadout label of every unit's
gun fit (`GunLibrary::unit_guns`; e.g. the mods' `Armed`, `Flak`, `40mm Quadruple`);
`CargoInt` decides what a `Custom` cargo zone holds ("Fires"). Values in the data
(`real_missions_loadouts`, single missions and campaign layers): stock 30 units, all
aircraft, 5 values (`5x250Kg Bombs` 16, `6x250Kg Bombs` 6, ...), all 30 found in their class;
OAE 1109 units (327 aircraft, 248 ships, 77 submarines, 457 land: `Big Searchlight` 352,
`4x500Kg Bombs` 70, `Crew on Deck` 45, `Armed` 33, `Minen` 33, `8xDepth Charge` 18 ...),
59 values, 318 of 327 aircraft loadouts in their class; GWX 1480 units (687 aircraft, 189
ships, 106 submarines, 498 land), 57 values, 670 of 687 in their class. The misses name a
loadout the class lacks (GWX `DBJU87Stuka` / `3x500Kg Bombs` 12, `TBAvenger` /
`2x100Kg Bombs` 4; OAE `LBJU88` / `5x250Kg Bombs` 5 ...): they carry the fallback.

Not applied yet: `RandStartRadius` and waypoint `Radius` (units unknown), `DeleteOnLastWaypoint`
(units are never removed; they hold course), `CfgDate` versions, deck cargo (`CargoExt`), report
intervals, formations of random groups. Objectives are parsed but not evaluated.

Real data (`tests/real_missions.rs`, release): every single mission loads. Stock 20 missions,
344 units spawned (aircraft included), 14 skipped (6 out of service, 8 delayed); OAE 7 / 137
/ 3; GWX 153 / 2959 / 69 (40 units of 14 classes not found, 9 out of service, 20 delayed),
12.5 s. The gun and air libraries load once per `UnitCatalog`
(`UnitCatalog::combat_libraries`) and gun fits once per class per mission.

### Slice scenario
`slice_scenario(vfs, seed)`: origin 50 N 20 W, 1941-06-01 12:00 UTC; finished like a mission
(Normal realism, 1941 fits, a tier-3 crew). Player `SSTypeVIIC`
(Type VIIC, Axis) at the origin, stopped, surfaced, heading 000; with its 1941 fit (4 bow +
1 stern tube, all loaded; `real_missions_slice_player_tubes`). Merchant `KLS` (C2 cargo,
140 m, Allies) 3 km off on bearing 045, heading 270 at 8 kt towards a waypoint 60 km west,
holding course after it: it crosses about 2.1 km ahead of the boat after about 8.6 minutes.
Without a loadable class (no data) both use stand-ins with the cfg speeds and the unit
folders' models.

Stock single missions with a Type VII and merchants (no stock mission has a lone merchant):
- A 1940 convoy attack, Type VIIB, 41 units (32 merchants, tankers and transports, 8 escorts):
  `data/SingleMissions/English/Happy Times/happy times.mis` (stock, OAE and GWX).
- GWX: a 1942 Arctic convoy, Type VIIC, 21 units (16 merchants and transports, 4 escorts):
  `data/SingleMissions/English/Russian Convoy (GWX)/Russian Convoy (GWX).mis`.
- GWX: a 1943 convoy with a heavy escort, Type VIIC, 30 units:
  `data/SingleMissions/English/Tiger's Jaws (GWX)/Tiger's Jaws (GWX).mis`.

## AI

Module `ai` (`src/crates/opensh-sim/src/ai.rs`). A helmsman per AI unit (`AiState::set_route`)
steers through the normal `Order` path (`Course`, `Telegraph`, `Depth`), emitting an order only
when it changes (course by more than 0.1°). Runs first in the tick, units in id order; skips
the player and dead units.

| Item | Rule |
|------|------|
| Course | Compass bearing to the next waypoint (+ zig-zag offset). |
| Speed | The leg speed (route's initial speed, then each reached waypoint's speed) as an exact `Command::Speed` (physics shows the nearest telegraph step); 0 below 0.05 m/s. Re-ordered only when it changes. `ai::telegraph_for_speed` remains as a helper. |
| Arrival | Within `arrival_radius` (default 250 m), or abaft the beam within 4 × that (so a unit with a wide turning circle does not orbit it). |
| Jumps | A waypoint's `Jump { to, probability }` is taken when a roll < probability; the roll is SplitMix64 of seed, tick, unit and waypoint index (no RNG state). |
| End | `Hold` (default: keep course and speed), `Stop` (telegraph stop), `Loop` (back to waypoint 0). No waypoints = hold the spawn heading at the initial speed. |
| Zig-zag | `Route::zigzag`: legs of (course offset, seconds) cycled from the route's first tick; `ZigZag::standard()` is ±30° for 4 minutes each. For merchant evasion later. |
| Alarm | `ai::alarm`, after `damage` each tick: a live AI ship is alerted (`AiState::alerted`, `alerted_since`, `alert`) by rounds fired at it, a shell hit on it, any damage to it, or an explosion within 2000 m *(guesses)*; a torpedo launch alone alerts nobody (observed by an agent playing the original stock game, 2026-12-12: a C2 steaming at 6-7 kn still made 7 kn 32 s after a torpedo was fired at it from 500 m and was hit amidships; the 5000 m launch alarm, a guess, is gone). An armed merchant (a surface gun) is also alerted when it holds a surfaced hostile boat in sight within its guns' reach (`guns::surface_reach`: the longest surface mount's range, capped at `[AI Cannons] Max fire range`); an unarmed one only by the attacks above. Observed by an agent playing the original stock game (2026-12-12): in four test missions a stopped armed C2 900 m from the surfaced boat reported "Enemy ship engaging us" at the mission start, before any shot, fired within seconds and got under way at once (stern-on, 1099 m about 85 s after the shot; OpenSH runs about 200 m in the 85 s after the alarm). An alerted merchant's helmsman orders flank speed (its course unchanged); alerted merchants may open fire ("Guns"). Observed by an agent playing the original stock game (2026-12-12): a stopped C2 opened fire as the boat fired a torpedo at 900 m and made 7 kn 60 s later, its heading unchanged; OpenSH's ship physics reaches 6.9 kn on stock, 6.7 kn on the packs (the steam plants' static thrust ratio is fitted to it, "Physics"; 3.5 kn before). Tests `tests/shelling.rs`, `real_shelling`. |
| Torpedo evasion | While any torpedo runs, a helmsman whose ship sees a wake heading for its hull (`weapons::wake::sighted_torpedoes`, `threat`) steers the nearest one's `comb_course` instead of the route's course; the route's course is ordered again once no wake threatens. Units steered by `asw` or `convoy` keep their own steering. Test: `tests/weapons.rs` `ships_comb_a_torpedo_wake_they_see`. |

Escorts hunting a submarine are taken over by `asw` ("Escorts and depth charges"), and
members of a convoy by `convoy` ("Convoys"): the helmsman is suspended while
`asw.controls(id)` or `convoy.steers(id)` and resumes its route afterwards.

Tests: `tests/ai.rs` (stand-in kinematics for the helmsman alone, plus runs through the real
tick including the slice merchant crossing the bow) and `tests/mission.rs` (synthetic
`.mis`, malformed input, frame conversion, slice scenario).

### Collision avoidance

Module `avoid` (`src/crates/opensh-sim/src/avoid.rs`), on the tick's orders after the
helmsmen and escorts. It remembers each AI unit's wanted course and speed; once a second per
unit (staggered) it checks that velocity against every hull within reach by the closest
point of approach (constant velocities, 240 s ahead *(guess)*). Safe distance: the two half
lengths + 2 × the larger beam + 100 m *(guess)*; a pair already closer must open the range.
If the wanted velocity is unsafe it takes the cheapest safe one from course offsets 0, ±15 …
±90, 120, 180° (starboard preferred, rule of the road) × speed 100 / 60 / 30 / 0 % (cost
`|offset|/60° + 1.5·(1 − speed share)`), else the least unsafe; it holds that until the
wanted velocity is safe again, then gives the wanted course and speed back. Obstacles:
ships and submarines with the keel above 15 m; escorts that are hunting (not on patrol)
ignore hostile submarines, so they still ram. The player is never steered.
`state.avoid.active(id)` tells whether a unit is avoiding. Test `tests/avoid.rs`: 15
merchants in 5 columns (900 m × 550 m) at 9 kt with a 40° turn, 4 escorts weaving ±60°
every 5 min at 16 kt, 2 h: no collision (closest centres 203 m, 100 unit-minutes avoiding);
the same run without avoidance: 11 collisions.

### Ramming

Module `ram` (`src/crates/opensh-sim/src/ram.rs`), on the tick's orders after `avoid`.
Historical practice: a merchant master who sighted a surfaced enemy boat close by turned
towards it at full speed to ram. An AI merchant (cfg `UnitType` 100–105) on a helmsman's
route that holds (`sensors.holds`, visual) a hostile (not neutral) surfaced submarine within
1500 m *(guess)* runs at flank speed for the intercept point (`intercept_course`: lead on
the boat's present velocity; straight at it if it cannot be caught). A pure pursuit of a
heavy hull overshoots (its turn goes on for the yaw time after the rudder eases) and passes
the boat, or circles it when the boat lies inside its turning circle, so the merchant
steers the tangent from its turning circle to the point (`turn_in_course`, `φ = θ_c ±
asin(R/d_c)`, the circle of the hard-over diameter `2L/(K′·δ_max)` set 0.5 × speed × yaw
time ahead for the lag *(guess)*); a point within 15° of the bow it runs at directly; a
point inside the circle makes it open out, straight away from the boat, to 1.75 turning
diameters (`ram::OPEN_OUT` *(guess)*), then turn back in on the tangent and a straight run;
nearly astern (beyond 150°) it always turns to starboard; it keeps the target
while it stays surfaced, held and within 3000 m *(guess)*, re-evaluated once a second
(staggered), and then gives the route's course and speed back (`AvoidState::wanted`). Ramming
overrides avoidance; the impact is `collision`'s. Queries `state.ram.target(id)`,
`UnitView::ramming`. Tests `tests/ram.rs`: an 8 kt, 11 kt-flank 140 m cargo ship with a
stopped boat 900 m on its starboard bow turns and hits it after 238 s, and from six other
places within the ramming range (close abeam inside its circle to 1.4 km ahead) after
253–608 s (`merchant_rams_from_every_side`); a neutral merchant
and a boat 3 km off are left alone; when the boat dives, the merchant gives up and comes
back to its course. Armed merchants (any surface gun) do not ram: they fight with the gun
(observed by an agent playing the original stock game, 2026-12-12: an armed C2 shelled a
stopped boat at 900 m for ten minutes and never closed; `tests/shelling.rs`). Open: escorts
already ram through `asw`; whether the original's unarmed merchants ram at all and from what
range is to be observed.

## Aircraft

Module `air` (`src/crates/opensh-sim/src/air/`; data notes `notes/content/units.md` "Air",
`notes/formats/sim.md` `cmdr_AIAirplane`; history `notes/manual/enemy-threats.md`).
Aircraft are units (`UnitKind::Aircraft`, `ClassParams::Aircraft(AircraftParams)`,
`ShipCategory::Other`) that `air` moves (not physics); `Body::position.y` is the height. No
hull: damage, collisions, sonar, hydrophones and torpedoes ignore them. `AirState` (in
`state.air`) holds one row per unit, the stores in the air and the scenario's air bases.

| Item | Rule |
|------|------|
| Class data | cfg `MaxSpeed`/`MinSpeed` (knots; unit Unknown), `MaxRadius` (km), `Length`, `Width` (span), `UnitType`; `.sim` `cmdr_AIAirplane` `min_height`, `level_bomber`; `.zon` largest `Hit_Points` *(data: Catalina 50)*; cfg `[Loadout N]` + `.eqp` pylons (`B01`..) = stores per loadout; `.sns` `R01` dated radars. Cruise speed = 0.7 × max *(historical: patrol aircraft cruised at 60–75 % of top speed)*; presented area = 0.3 × length × span *(guess)*. |
| Missions | `.mis` `Type` 300..305 spawn aircraft at the unit's `Height` and `Speed`; waypoints keep their `Height`, `Speed` (knots, 0 = keep) and `Loop` jumps; `DeleteOnLastWaypoint` lands the aircraft at its last waypoint. `Type` 406 units are air bases (`mission::AIR_BASE_TYPE`; reading Likely). The mission `Loadout` (`MisUnit::loadout` → `UnitInfo::loadout`) picks the class's loadout of that name (case-insensitive; an empty one such as `No Bombs` leaves it unarmed); absent or unknown: its first loadout with depth charges, else the one with the most stores (`AircraftParams::loadout_for`). |
| Flight | `air::flight::fly`: turn at a bank angle (patrol 30°, attack 45° *(guess)*; rate g·tan φ / v), roll 20°/s, climb 5 m/s, descend 12 m/s, accelerate 1.5 m/s² *(guesses, typical of the era's twin-engined aircraft)*, speed between the class's min and max. |
| Patrol | The route's waypoints, then an expanding-square search from the last point (legs 10, 10, 20, 20, 30 km ... *(guess)*, 16 legs, repeated). |
| Fuel | Full = 2 × radius of action; at the start the distance from the base is counted as flown. Burn = distance × max(1, (v / cruise)²). Home when fuel ≤ 1.15 × distance to base + min(50 km, 5 % of the full range) or damage ≥ 50 % *(guesses)*. Base = nearest same-side air base; without one, a point half the radius of action back along the spawn heading *(guess)*. Within 1.5 km of the base it lands (`AircraftLanded { ditched: false }`, removed); empty tanks at sea: `ditched: true`. |
| Detection | Eyes: the visual model with the aircraft's height as eye height, capped at the `AI_Visual` set's 8000 m *(data)*. Radar: the class's `.sns` set on the date (`AI_Sensors.dat` `MaxRange`, `MinSurface` *(data: ASV I 8 km / 1.5 m², III 12 km / 0.3, VII 16 km / 0.03)*). Echo = surfaced length × 2.5 m, snorkel 0.5 m², periscope 0.1 m² *(guesses)*; seen if echo ≥ `MinSurface`, out to max range × min(1, (echo / (16 × MinSurface))^¼) *(radar equation shape, guess)* and the radar horizon 4120 (√h + √h_target); detection builds over 5 s × (1 + r / r_max) *(guess)*. |
| Attack | Once a second, while it has stores: a held, hostile, attackable boat within 20 km *(guess)* → attack. `AircraftAttacking` (the player's "Aircraft attacking!") is sent once per attack, only when the boat holds the aircraft (`sensors`) or the first store falls, not when the aircraft decides to attack; without stores it goes home (guns alone do not make an attack, *guess*). Attackable: surfaced or at periscope depth, or dived less than 30 s ago *(historical: aircraft attacked the swirl of a boat that had just dived)*. Approach at max speed to the lead point at the attack height (patrol height for level bombers, else max(`min_height`, 15 m)); within 3 km, lined up within 30°, a run: stick of min(4, left) stores *(historical: 4–6 per stick)* 18 m apart *(historical)*; release when the impact point (fall time √(2h/g), the aircraft's velocity) is half a stick short of the target plus an along error σ = 30 m + 0.2 × h, across σ = 20 m *(guesses)*; more than 60 m off across: break off and come round. Breakaway to 3 km, then again until the stores are gone, then home. |
| Stores | Fall under gravity from the release velocity. A contact-fused bomb that lands on a hull explodes there (`StoreHit`, `Explosion` at 0.5 m height); anything else becomes a depth charge of `asw` at its depth ± precision (`AirDepthCharge` *(data: depth 10 m, ± 5, fall 5 m/s, impulse 1000)*), so the damage model's shock path applies. `AirLibrary::load` reads `amun_Bomb`/embedded `amun_DepthCharge` from `data/Library` (`Bombs.sim`). |
| Damage | Shells: `effect` (the `AmmoDamageInfo` scale) per hit against the class's hit points; health 0 → `AircraftDestroyed`, falls (`AircraftCrashed` at the sea). |
| Guns | Aircraft guns (own `.sim` `wpn_Cannon`) fire at the boat under attack within 1200 m *(guess)* during the approach and run, with 10 × a steady mount's dispersion and no hits below the water line (see Guns). |

Outputs: `air.view(id)` / `air.views()` → `AircraftView { mode, phase, target, stores, fuel,
health, radar }`; `air.stores_in_air()` (`FallingStore`: position, velocity, params) for the
renderer; `UnitView` of an aircraft carries `integrity` = its health. Events:
`AircraftAttacking`, `StoreReleased`, `StoreHit`, `AircraftDamaged`, `AircraftDestroyed`,
`AircraftCrashed`, `AircraftLanded`, plus `asw`'s `DepthChargeLaunched`/`Detonated`. An
aircraft's attack on the player raises attention (`EnemyContact`).

Setup: `mission::finish_scenario` and `spawn_group` call `guns::equip`, `asw::equip`,
`air::equip` (stores and radars for the date). Tests may set `air.set_route`, `set_base`,
`set_stores`, `set_radar`.

Numbers. Synthetic (`tests/air.rs`, stand-in patrol aircraft, 300 m, 7 km from a boat
steaming at 10 kn): attack after 10 s, first release 65 s later, 4 charges in a stick, all
detonate. Real data (`tests/real_combat.rs`, group `real_combat`): stock 13 aircraft classes
(all with bombs or depth charges, 5 with dated radars), OAE 32, GWX 69; stores stock 4 /
OAE 12 / GWX 15; stock missions spawn 22 aircraft (Malta's 8 all airborne after a minute),
OAE 3, GWX 201; no stock single mission has a type-406 air base. Stock Sunderland (8 depth
charges, ASV) from 12 km against a surfaced, non-evading crew-less Type VIIC at 10 kn,
1942-07, 20 seeds: attacked in 20/20 (contact at 76 s); boat sunk 11/20 by the charges
alone, 10/20 with the aircraft's guns strafing; with the boat's two 2 cm fighting back the
aircraft is hit in 20/20 and shot down in 4/20. Historical comparison (order of magnitude,
`notes/manual/enemy-threats.md` and general history): a boat caught on the surface by a
well-flown depth-charge attack was often sunk or badly damaged (roughly a third to a half
of such attacks in 1943); boats that fought it out with flak shot down roughly one aircraft
in five to ten attacks.

To measure in the original: aircraft patrol pattern and heights, radar and visual detection
ranges against a surfaced and a snorkelling boat, attack height and stick size, how long
after a dive an aircraft still attacks, whether aircraft strafe, flak hit rates.

## Guns

Module `guns` (`src/crates/opensh-sim/src/guns/`; data notes `notes/formats/sim.md`
`wpn_Cannon`, `notes/formats/zon.md` `AmmoDamageInfo`; manual
`notes/manual/deck-and-flak-guns.md`). `GunState` (in `state.guns`) holds each unit's
mounts and the shells in flight; `GunLibrary::load(vfs)` reads every library `wpn_Cannon`,
`amun_Shell` and `AmmoDamageInfo` of `data/Library`; `guns::equip(vfs, state, date)` fits
every unit from its `.eqp` links on the date plus its own `.sim` guns.

| Item | Rule |
|------|------|
| Mount data | `type` 0 surface / 1 anti-aircraft; `shell_speed`; `recoil_time` = between rounds of a clip, `clip_size`, `reload_time` = between clips (a clip of 1: the reload is the round time) *(data: 8.8 cm 4 s, 2 cm 20 rounds at 0.215 s + 5.5 s)*; `Range` at `angle`; traverse arc and speed; `ammo_storage` AP / HE / AA / SS rounds *(data: 8.8 cm 120 / 0 / 40 / 5)*. Without data: stand-ins (`GunParams::stand_in_*`). |
| Ballistics | Quadratic drag k fitted per gun so the range at the data's angle equals the data's range (`RangeTable`, 0.25° steps); time of flight and descent angle by range *(physics; 8.8 cm: 2 km in about 3 s)*. |
| Stations | Boats: deck and flak (crew compartments of the same names). Usable only surfaced, below sea state 4 (`crew::model::ROUGH_SEA_STATE`; manual: guns only in moderate seas), manned (crew model: efficiency > 0; without a crew model the `Man` order's flag), no dive pending. Ships: always manned; aircraft: always. |
| Orders | `Command::Guns(GunCommand)`: `Man { station, manned }` (with a crew = the crew order `Man`/`ToQuarters`), `Target { station, target }`, `Mode { station, Hold / FireAtWill }`, `Ammo { station, kind }`. The player's boat starts on Hold; AI units fire at will. |
| Targets | Ordered target first (any ship, surfaced boat or, for flak, aircraft); fire at will: flak → nearest held hostile aircraft within 2.5 km *(guess)*; player deck gun → nearest held hostile ship within 5 km *(guess)*; AI surface guns → held surfaced hostile boats within `Sim.cfg [AI Cannons] Max fire range` *(data: stock 6000 m, OAE 20 000 m, GWX 31 000 m)*; AI ships' AA guns also at a surfaced boat within `[AI AA guns] Max fire range` *(data: stock 1000 m, OAE 2500 m, GWX 3500 m)*. Merchants hold fire until alerted (`ai::alarm`: attacked, or, if armed, on sighting a surfaced hostile boat within their guns' reach; observed: an armed merchant engaged the surfaced boat before any shot). Inside the mount's training arc. Ammunition: the ordered kind, else HE → AP → AA against ships, AA → HE → AP against aircraft. |
| Laying | On a new target: training time (arc / traverse speed) + 5 s *(guess)*, a range estimate error σ = 5 % of the range *(guess)* that halves with every round (spotting the fall of shot). Rate × crew efficiency (at least ¼). |
| Surface fire | Errors: across σ = r (0.002 + 0.001 × sea state) + 0.1 × crossing travel in flight; along σ = r (0.005 + 0.003 × sea state) *(guesses)*; both ÷ crew factor. Height at the target = 0.5 m aim + along error × tan descent. Hit if within the presented half width (aspect-weighted length/beam) and between 1 m below the waterline and the top (ships 0.4 × hull height; boats casing 1.3 m, tower 4.7 m within ±4 m *(historical)*); else a splash where the round meets the water. The fate is drawn when fired and applied at the arrival tick (`Shell.impact`). |
| Hits | Charge = effect (uniform MinEF..MaxEF) × reference charge / 150 *(the data's torpedo effect mean, so one torpedo = 150)*; hole diameter from the gun's calibre (`GunParams::calibre`, *data*: the bore in the library name, `88mm`, `2cm`, `5in38`, `4_7Inch`): 1 calibre for AP (solid shot punches about its bore), 3 calibres for HE, AA and star (a burst in plating) *(guesses: 20 mm AP 0.0003 m², 8.8 cm AP 0.006 m², HE 0.055 m², 5-inch AP 0.013 m²; was `MinRadius`, which gave 20 mm 0.07 m² and 8.8 cm HE 0.79 m²)*; without a calibre in the name `MinRadius` *(guess)*. Ships: structure damage = 0.1 × charge (`damage::SHELL_STRUCTURE`, *guess, tuned so a small merchant takes 50–70 hits*) plus a breach at the hit point if at or below the waterline band; boats (`damage::boat_shell_hit`): the pressure hull is out of reach of most rounds — fused rounds (HE, AA) burst on the water short of the hull, only solid shot strikes under water; below water the compartment takes 0.1 × charge and one item inside it 0.1 × (solid shot holes it rather than bursting inside; was 0.5), the leak is × 0.05 (`SHELL_PRESSURE_HULL`); on the casing or tower the structure takes 0.1 × charge, never past half its hit points (`SHELL_CASING_LIMIT`; bursts outside the pressure hull; was 0.99), and one exposed item (bridge, flak, deck gun) 0.25 × or an item inside 0.1 ×; the hull girder is never broken by shells (capped at 0.9 of its hit points); shells start no fires on a boat; a man on the bridge or at the guns is wounded only by tower hits (chance 0.15 × effect / 5, at most 0.5) *(all guesses, fitted to the observation: ten minutes of a C2's gunfire at 900 m left the boat afloat and level, the hydrophone, radio room, diesels, bow torpedo room, deck gun, forward deck and tower damaged and repaired within one to two minutes)*. Aircraft rounds hit only above the water. |
| AI gunnery | AI ships' rounds (not the player's, not aircraft) take the data's spread instead of the crew errors across the line of fire: a uniform angle within ± `Max error angle` *(data: `[AI Cannons]` stock 3°, OAE 4°, GWX 3°; `[AI AA guns]` 5°)* × (1.7 − skill) (skill from the crew rating, 0.2–1.0, *guess*) plus the sea term; after each clip a pause of up to `Max fire wait` *(data: cannons stock 12 s, OAE / GWX 6 s)*, drawn per clip, on top of the gun's own reload. A hull hit lands on the first part of the outline along the line of fire (the tower for boat hits above the casing). `AiGunnery::load` reads `Sim.cfg` when `equip` first loads the library. |
| Player stock | The player's boat is stocked from `data/Cfg/Basic.cfg`, not from the guns' magazines (`guns::stock`): its `[SUBMARINE_AMMOn]` row for the year names the deck gun's (`M01`) and the flak mounts' (`A01`, `A02`, …) `[AMMO_TYPEn]`, whose `AP`/`HE`/`AA`/`SS` give the rounds *(data: stock 8.8 cm 40 AP / 160 HE / 40 star, 2 cm 1000; OAE 8.8 cm 0 / 220 / 20; GWX 17 / 208 / 0)*; a kind the gun has no shell for stays empty, one the type does not list gets none. Observed by an agent playing the original stock game (2026-12-12): the deck gun's page shows 40 of the chosen kind, the flak's 1000. Test `real_shelling_player_gun_stock`. |
| Air fire | Hit probability = 1 − exp(−a²/2σ²), a = √(area/π) (+ half the round's `MaxRadius` for AA rounds), σ = d (0.05 + 0.001 × sea state) + 0.25 × crossing travel in flight *(guesses; a few per cent of rounds hit at 1 km, historical order of magnitude for hand-trained light flak)*, ÷ crew factor; hit → `air::hit` with the round's effect. Misses burst in the air near the aircraft. |
| Diving | A dive order (`Depth` below the surface, `CrashDive`) with men at a station waits 15 s (deck gun), 8 s (flak), 20 s (both) *(guesses; historical crash dives took 25–40 s, longer with gun crews on deck)*: guns stop, the crews go below (`DeckClearing { unit, seconds }`), then the order is given. |

Outputs: `guns.mounts(id)` (`Mount`: gun, station, rounds per slot, `target()`, `fired`),
`guns::station_views(state, id)` → `StationView { station, guns, manned, ready, mode,
target, ammo, rounds, firing, clip, loaded }` for the gun page; `guns.shells` (`Shell`: origin, end,
fired/impact ticks, outcome) for tracers and splashes; `guns.clearing(id, tick)`. Events:
`GunFired { unit, mount, position, target, time }`, `ShellHit { shooter, target, position }`,
`ShellBurst { position, air }`, `DeckClearing`. The crew's guns-firing flags
(`Crew::set_guns_firing`) follow the player's stations.

Numbers. Synthetic (`tests/guns.rs`): stand-in 8.8 cm against a stopped 78 m merchant
(2300 t) broadside at 1.5 km: 52–71 rounds, nearly all hits, sunk after 3.5–5 min; a 4-inch
on a stand-in escort against a stopped surfaced boat at 3 km: 14 hits in 62 rounds (23 %).
Real data (`real_combat`): stock Type VIIC 8.8 cm (750 m/s, 2 km in 2.9 s, a round every
4 s; stocked from `Basic.cfg` with 40 AP / 160 HE / 40 star, the gun's own magazine has
AP 120 / AA 40 / star 5 and no HE) against the stock C2 freighter (`KLS`, 140 m, 6200 t)
stopped broadside: at 1.5 km 130–139 rounds, 123–129 hits, sunk after 9 min; at 3 km
178–200 rounds, 123–135 hits, sunk after 12–23 min (before the `Basic.cfg` stock, with AP
only: 160 hits and 31–40 min at 1.5 km). Historical: a 8.8 cm gun action
against a lone merchant of 2000–6000 GRT took some 30–150 rounds and often an hour or
more, and was sometimes finished with a torpedo. The 1942 Type VIIC fit loads in all three
sets (8.8 cm plus two 2 cm). Stock missions: 278 of 344 units carry guns, OAE 107 / 137,
GWX 2472 / 2959.

Shelling of the boat (`tests/shelling.rs`, synthetic 4-inch on a C2-sized merchant at
900 m, 10 min, 4 seeds): afloat, level, no compartment destroyed. Real data
(`real_shelling_ten_minutes_at_900_m`, seeds 1–4, the slice's VIIC and C2, which sees the
surfaced boat, is alerted about 15 s in and makes 7 kt 60 s later; a stock C2 has no gun in
its `.eqp`, so the stock Liberty's 3-inch and 4.7-inch stand in, the observed stock C2 had
one; each boat with its set's compartment hit points): stock 142–150 rounds, 23–27 hits,
19–21 item reports, 10–14 repairs, integrity 0.33–0.44, flooding 0.00; OAE (5-inch 38,
3-inch, 20 mm) 1780–1845 rounds, 248–310 hits; GWX (the same guns, its 20 mm firing from
900 m under `[AI AA guns] Max fire range` 3500 m) 1780–1881 rounds, 187–225 hits; on the
packs afloat and level on every seed with no compartment destroyed, the hull girder at the
shells' 0.9 cap (integrity 0.10); the merchant away at 16.5–17 kt, 4.3 km. Before the
revision of the hole size, the below-water share (0.5) and the casing cap (0.99) the packs
sank the boat or flooded it to 0.56–1.0 on most seeds, and stock settled to 0.4 on one.

To measure in the original: rate of fire of the deck gun and flak with a normal crew, hit
rates by range and sea state, how many hits sink a merchant, damage of shell hits to the
boat, the time gun crews need before a dive.

## Escorts and depth charges

Module `asw` (`src/crates/opensh-sim/src/asw/`; data `notes/content/asw-library.md`, history
`notes/history/asw.md`). `AswState` (in `state.asw`) holds each escort's launchers and
mind, and the charges in the water. `AswLibrary::load(vfs)` reads every library charge and
launcher; `asw::equip(vfs, state, date)` gives each spawned escort its dated `.sns`/`.eqp`
fit (the mission loader should call it); without data `AswFit::default_for` gives escort
types the generic sets, 2 racks and 2 K-guns *(guess)*. `AswConfig::load(vfs)`: `Sim.cfg`
`[AI detection]` lost contact time (15 min) *(data)*; the rest below.

| Step | Rule |
|------|------|
| Modes | `Patrol` (route or convoy station; sonar off, or sweeping on a convoy screen) → `Investigate` (run to a datum at 10 kt; within 800 m hold off 1000 ± 300 m bow on at 5 kt for 300 s, then close it; sonar on) → `Search` (alone: star legs through the datum to a circle of 800 m + 1 m/s, 135° apart; with a partner: a box round the datum, the partner on the opposite corner; 5 kt) → `Attack`; `Direct` (holding the contact at 1000 m for a partner's creeping attack). Every step a *guess* unless marked. |
| Triggers | A fresh fix (≤ 5 s), acted on after the crew's reaction delay: visual, radar or sonar → Attack (if armed), hydrophone → Investigate; a torpedo hit on own side within 5 km → Investigate at the hit; a partner's call → Investigate at its datum. |
| Fixes | Best of sonar (exact), visual and radar (exact), hydrophone (bearing exact, range × 0.6..1.4, redrawn every 30 s); a partner's fix when better (voice radio). |
| Radar | Ships with a dated `.sns` `R` link (`Type271`, `Type286`, `TypeSG` ...: `AI_Sensors.dat` `Type` 1 `MaxRange`, `MinSurface` *(data)*) sweep once a second: a surfaced boat (echo length × 2.5 m) or a periscope head (0.1 m²) within `air::radar_range` and the radar horizon 4120 m × (√aerial + √target), aerial 0.8 × mast *(guess)*; detection time 5 s × (1 + r / range), track dropped 30 s after the last echo *(guesses, as the aircraft's)*. |
| Depth | Set from the range at which the sonar lost the boat under its beam (< 800 m): r × tan 10° + own keel; else the charges' default depth *(data: 25 m)*; ± the crew's depth error. |
| Attack | Approach at 15 kt *(historical)* (≤ 0.8 × max) to the lead point (boat's velocity × time to go) plus the crew's aim error; release when the aim is half a pattern length astern; pattern = the doctrine's 6 or 10 charges, racks alternate one every 3 s off the stern, each thrower fires once mid-pattern at its middle throw range (stock 75 m) to its side; every second charge 15 m deeper. `DepthChargesInWater { escort, count }` at release. Then open out to 800 m and re-attack if the fix is ≤ 120 s old, else search from the dead-reckoned datum. An approach without a release for 600 s runs out and comes in again (no escort circles a datum). Out of charges → search. |
| Creeping attack | Doctrine from June 1943, with a partner: the escort holding its own sonar fix becomes `Direct` (holds 1000 m off, slow, pinging); the partner attacks with its sonar off at 5 kt *(historical: [SON] about 5 kt)* on the director's fix, a pattern of 2 × the doctrine's charges spaced 25 m *(guesses)*. When the partner is done the director attacks itself. |
| Hedgehog | Fits with `Hhog` (`guns.sim` `wpn_Hedgehog` *(data)*: 10 salvos, `max_range` 172 m, ring `diameter` 61 m, reload 180 s; bomb `DC_X_H`: 7.3 m/s, contact only, range 30 m, impulse 1000). Used instead of a pattern when loaded and the sonar fix is ≤ 20 s old *(guess)*: approach at ≤ 10 kt *(guess)*, fire when the lead point is at the throw range within 20° of the bow; 24 bombs *(historical [HH])* land on the ring; `HedgehogFired { escort, position, count }`. Bombs sink and explode only on a hull (box length × beam, −8..+3 m about the boat's reference *(guess)*), else vanish below 400 m without a sound (manual: no blind zone from misses). |
| Coordination | From 1941 *(doctrine)* an escort that starts a hunt calls the nearest free escort of its side within 12 km *(guess)*: `EscortCalled { escort, by }`; in a convoy only while hunters ≤ the doctrine's share of its escorts (⅓, from 1943 ½; at least 1). Partners share their best fix. |
| Give up | After `Lost contact time` *(data: 15 min)* × doctrine persistence (1 / 2 / 4) × crew (0.5 + 0.5 × skill) without a fix; a convoy escort also when farther than the doctrine's leash (6 / 12 / 25 km) from its station without a fresh contact. `EscortGaveUp { escort }`; the convoy (or the helmsman) brings it back. |
| Star shells | At night (daylight < 0.3 *(guess)*) a hunting escort fires one star shell a minute *(guess)* over its datum within 6000 m (`Sim.cfg [AI Cannons] Max fire range` *(data)*) while its guns carry `SS` rounds *(data)*; under the Raspberry doctrine (Feb 1942 - May 1943, [WATU]) the escorts of a torpedoed ship's convoy on patrol fire one 1500 m outward. `StarShell { escort, position }`; `AswState::illumination` lights targets within 1500 m for 60 s, taking up to 70 % of the darkness away *(guesses)*; the visual sensors use it like a fire's glow. |
| Crew | `CrewRating` 0..4 → skill 0.2 / 0.35 / 0.5 / 0.7 / 1 (the data's five-step rating table of `CrewAI.cfg`, there for air bases; *guess* of use): reaction delay 60 s × (1 − skill), aim error 20 m + 150 m × (1 − skill), depth error ± 30 m × (1 − skill), search time × (0.5 + 0.5 × skill) *(guesses)*. `asw::set_crew_rating` (the mission loader calls it). |
| Charges | `launch` sets the depth ± the charge's precision *(data: ± 5 m)*, min 2 m; `DepthChargeLaunched`. They sink at the fall speed *(data: 3 m/s)* and detonate at their depth (or on the bottom later): `Explosion` (impulse *(data: 1000)*, `DepthChargeDetonated { position, strength, range }`), acoustic disturbance. Damage: see Damage, shock. |
| Ramming | A surfaced boat with a fresh fix within 4 km *(guess)*: the escort steers for the boat's position one closing time ahead at its maximum speed, in every mode but patrol (`notes/manual/enemy-threats.md`: surfaced boats face ramming). Merchants do not ram yet. |
| Randomness | Precision and hydrophone range draws from `SimState::seed` (`damage::unit_random`). |

Doctrine (`asw::Doctrine::for_date`, from `AswState::date` = the `equip` date; history in
`notes/history/convoy-escort-practice.md`, `asw.md`):

| | to 1940 | 1941 | 1942 | from Jan 1943 | from Jun 1943 |
|-|-|-|-|-|-|
| Pattern | 6 | 6 | 10 | 10 | 10 | 
| Call a partner | no | yes | yes | yes | yes |
| Creeping attack | no | no | no | no | yes |
| Search persistence | 1 | 2 | 2 | 4 | 4 |
| Leash from station | 6 km | 12 km | 12 km | 25 km | 25 km |
| Raspberry | no | no | from 23 Feb | to 31 May | no |

Pattern sizes *historical* ([DC] six to ten, K-guns standard from 1942; [D] 9 or 10); the
other dates follow the history notes (escort groups 1940-41 [EG], support groups and long
hunts from 1943 [BOA], Walker's group [FJW]), their values are *guesses*. The equipment
(sets, radar, hedgehog) is dated by the data's fits.

Outputs: `asw.escort(id)` → `EscortView { mode, target, datum, depth, attacks,
hedgehog_salvos, laying, partner, creeping, radar, skill }`, `asw.ammo(id)`, `asw.views()`
(charges for rendering with `contact` for hedgehog bombs, also `Snapshot::depth_charges`),
`asw.flares()` and `asw.illumination(position, tick)` (star shells for rendering and the
sensors), `asw.doctrine()`.

`slice_escort_scenario(vfs, seed)` = the slice scenario plus a corvette (`COFlower`, stock
fit on 1941-06-01: `Type123P`, `Type128A`, 2 K-guns, 2 racks; stand-in without data)
1500 m ahead of the merchant on its course and speed. `mission::slice_scenario` is unchanged.

Numbers (`tests/asw.rs`): a stopped escort with a boat creeping at 5 kt, 60 m deep, 1000 m
away: first charge after 353 s, 10 charges, pattern centre 91 m from the boat. Real data
(`tests/real_asw.rs`, group `real_asw`): stock 2 charges / 4 launchers, OAE 8 / 27, GWX
3 / 21; all three load the slice escort scenario.

Ramming (`tests/asw.rs`): a stopped escort sights a stopped surfaced boat 2 km off and
rams it after 301 s at 16 kt closing: the boat breaks (integrity 0), the escort keeps 0.75.

To measure in the original: escort reaction to a hydrophone contact, attack speed, pattern
count and spacing, how depth settings follow the boat's depth, how long escorts search,
whether and from which range escorts and merchants ram; whether escorts work in pairs,
fire star shells or hedgehogs, and how crew ratings show. Not modelled: thermal layers (the
stock data has none; OAE's extra tuning file describes them), HF/DF, escort carriers'
aircraft working with the escorts.

## Convoys

Module `convoy` (`src/crates/opensh-sim/src/convoy.rs`), state `state.convoy`. Every
mission or campaign group whose members follow the command unit (members without their
own waypoints, ships only, at least two) is formed by the mission loader
(`convoy::form(state, ids, leader, date)`): each member's station is its start offset
from the command unit in that unit's heading frame (metres to starboard and ahead). The
campaign lays the stations out from the data (`ColumnsNo`, `Spacing`; `documentation/
campaign.md`, "Formation"). Constants `ConvoyConfig` (all *guesses* unless marked).

| Step | Rule |
|------|------|
| Guide | A point that runs the command unit's route (waypoints, speeds, jumps rolled as the helmsman's, end) at the speed of advance: the leg speed, at most the slowest ship's flank speed at forming − 1 kt *(historical: convoys made good less than nominal)*, slowed while the merchants lag (× (1 − mean lag / 3 km), ≥ 0.3). |
| Course changes | The formation axis wheels to the next leg at the rate that leaves the outermost merchant ≤ 1.5 kt extra speed. |
| Zig-zag | Convoys of 12 kt or more *(historical: useless below about 12 kt, [ASW])* zig-zag together: ±25° legs of 10 min with 5 min on the base course between *(guess)*; the formation keeps its axis and the guide moves along the leg (speed of advance × cos of the leg). |
| Station keeping | Every member steers the guide's velocity + its station error / 180 s (≤ 2 kt; escorts 4 kt); farther than 2.5 km it runs straight for the station's lead point at full speed (escorts 95 %). |
| Screen | Escorts (members with launchers or a sonar) weave about their station course: legs of 210 s *(historical: 15-17 changes in a ~57 min plan, [ASW])* at ±θ with cos θ = wanted speed / weave speed; weave speed = wanted + 2 kt, at least 12 kt *(historical [ASW])*, at most 90 % of flank, legs never wider than 60°. Their sonar sweeps on station *(historical [CWA])*. A hunting escort is the escort AI's (`asw`); back on patrol it rejoins. |
| Stragglers | A merchant more than 1.5 km behind its station that has not won back a tenth of it in 10 min leaves: `ConvoyStraggler { convoy, unit }`, its helmsman takes the rest of the route shifted by its station. |
| Emergency turn | A torpedo hit on a member turns the convoy together 45° away from the side hit (starboard half → port) for 30 min: `ConvoyEmergencyTurn { convoy, offset }`; further hits extend it. |
| Scatter | A hostile surface warship held by a member within 15 km *(historical: HX 84 1940, PQ 17 1942 scattered from surface raiders)*, or no escort left and 3 hits within an hour: `ConvoyScattered { convoy }`; merchants fan out −80..+80° about the base course by column at flank speed, escorts follow the route. |

API: `convoy.steers(id)`, `convoy_of(id)`, `member_state(id)` (`OnStation`, `Straggling`,
`Scattered`, `Lost`), `station_position(id)`, `members(convoy)`, `views()`/`view(convoy)` →
`ConvoyView { position, course, heading, speed, reaction (Steady / EmergencyTurn /
Scattered), zigzag, on_station (merchants, escorts), stragglers, hits }`.

Tests `tests/convoy.rs`: a 9-ship convoy in 3 columns (900 m, rows 450 m) at 8 kt with 4
escorts wheels 90° to the east over 2.5 h without a collision, worst merchant station
error 184 m (escorts within their weave, < 500 m); a 13 kt convoy zig-zags ±25°; a hit on
the starboard column turns the convoy to about 315° and back after 30 min; a merchant whose
speed falls to 4 kt straggles; a surface raider at 9 km scatters the convoy (headings fan
over more than 100°); a 1940 screen escort finds a boat ahead, hunts it, gives up when the
boat goes deep and silent and is back on station; a 1943 escort calls a partner; a
hedgehog salvo on a boat 30 m deep explodes only on its hull (2 of 24); star shells at night.
`stress_convoy_40_ships` (`--ignored`, release): 32 merchants + 8 escorts, 1 h: 235 µs per
tick (≈ 210 × real time) for the whole simulation, all on station, no collision.

Real data (`opensh-campaign/tests/real_convoy.rs`, group `real_convoy`, `--ignored`,
release, `OPENSH_CONVOY_SEEDS`, default 6): the largest North Atlantic campaign convoy of
September 1940 (21 merchants, 4 escorts, 7 kt) and of May 1943 (21 + 7, 8.5 kt) with
their dated fits, crew rating 3, against a Type VIIC waiting at periscope depth 5-9 km
ahead and 0.6-2.4 km off the track; it fires a four-torpedo fan inside 1200 m, then goes
to 120 m, silent, abeam; 3 h. Four seeds each: 1940 detected 25 %, attacked 0 %, sunk 0 %,
escaped 100 %, 2.5 hits per run; 1943 detected 50 %, attacked 25 %, sunk 25 %, escaped
75 %, 2.0 hits. No escort is left more than 40 km off its station. History: in 1940 boats
attacking convoys were rarely caught (few escorts, no radar, short hunts); by spring 1943
escorts held contacts for hours and losses per attack rose sharply ([BOA]). The model
shows the direction; the escape rate against a deep, silent boat is high in both years
because the stock sonar rarely regains a 120 m boat after it goes quiet.

## Sea floor

Module `seabed` (`src/crates/opensh-sim/src/seabed.rs`), run right after physics.
- *Source*: `SimState::set_seabed(Some(Arc<dyn SeabedSource>))`; `SeabedSource::depth_at(x,
  z)` gives the floor depth (m, positive down; negative = land) at a mission-frame point,
  `None` where unknown. No source (the default) = no floor anywhere. Tests use
  `FlatSeabed(depth)` and `SlopedSeabed { depth, gradient }`; the game fills it from the world
  relief (`game.md`, "Sea floor"). A source must be deterministic; the simulation stays
  renderer- and world-free.
- *Sampling*: every live ship and submarine (not a sinking wreck) samples the floor under
  three keel stations (stern, midship, bow at −0.4, 0, +0.4 L) and reuses the samples until
  it has moved (or its bow swung) more than ¼ of the water under its keel, clamped to
  2..200 m. Keel depth: a submarine's reference depth + `depths.surface` *(data)*, a ship's
  reference depth + cfg `Draft` *(data)*, each station ∓ 0.4 L · sin(pitch).
- *Contact* (a station's keel within 5 cm of the floor): a submerged boat pivots on the
  deepest station onto the floor's slope at up to 5°/s (faster than the planes pitch her),
  is lifted onto the floor, stops sinking and loses way with a 5 s time constant (her
  engines still push): she rests on the bottom ("bottoming"). A floor that would lift her
  above the surface, one rising more than 0.25 m/m along her course (a wall), and any
  contact of a surfaced boat or a surface ship (they cannot rise) runs her **aground**: no
  way towards the shallower end (she can back off), turning damped. A contact ends 0.5 m
  clear of the floor. Queries `in_contact`, `aground`, `floor_under`,
  `seabed::depth_under_keel(state, id)`.
- *Impact speed*: boats submerged `hypot(sink rate + way × rise of the floor ahead, 0.3 ×
  way)`; aground or against a wall `hypot(sink rate, 0.4 × way)`; ships their way.
- *Damage* (once per contact, above 0.5 m/s): boats `150 × (v − 0.5)² × (t/1000)^(2/3)`
  charge units on the hull and, shared, the touching compartments' structure (not the gear
  inside), `damage::seabed_hit`; above 1.0 m/s also `150 × (v − 1.0)² × (t/1000)^(2/3)` on the
  planes, rudder and screws at the touching end (stern: stern planes, rudder, screws; bow:
  bow planes) and a leak of 0.02 m³/s per m/s over; above 2.0 m/s a breach of 0.05 m³/s per
  m/s over (at 50 m). Ships `12 × (v − 0.5)² × (t/1000)^(2/3)` as contact hits at the keel
  stations (`damage::collision_hit`: hit points and a hole). All *guesses*
  (`open-values.md`).
- *Exempt*: a unit already below the floor at its first sample (a ship in a harbour the 1 km
  relief makes too shallow, units present when the source is set) ignores the floor until
  it has once been clear of it.
- *Wrecks*: a lost unit comes to rest with its keel on the floor under it (`damage`,
  "Sinking motion").
- *Outputs*: `SimEventKind::SeabedContact { unit, speed, damaged }` once per contact (a
  `Damaged` follows a damaging one); `PlayerView::depth_under_keel` (least along the hull,
  `None` without a floor), `seabed_depth` (under midship), `on_bottom`.

Tests (`tests/seabed.rs`, VIIC and a 140 m cargo ship): no source, no floor; ordered to
150 m at standard with the floor at 80 m she lies level on it (deepest station 80.00 m),
one contact at 1.35 m/s (integrity 0.90), and stopped stays there, never below 80.00 m; at
2 kt ordered 10 m past the floor she settles at 0.30 m/s without damage; at the submerged
flank into a floor at 60 m: 1.68 m/s, integrity 0.81, bow planes 0.75; surfaced at 8 kt up
a 5 % slope she grounds at 1.65 m/s (integrity 0.84), stopped, and backs off astern; the
cargo ship at 10 kt grounds (5.1 m/s, integrity 0.41, flooding 0.59) and stops; a ship
below a 5 m floor at its start is exempt; a sunk cargo ship rests with its keel on a 60 m
floor; two runs are identical. Real data (`opensh` `tests/real_seabed.rs`): see `game.md`.

## Collisions

Module `collision` (`src/crates/opensh-sim/src/collision.rs`), run after physics.
- *Shapes*: every live ship and submarine is an oriented box, length × beam at its heading
  *(data: cfg Length/Width)*. Vertically a ship runs from its keel (`−draught`) to 0.8 ×
  draught above the waterline *(guess)*; a submarine from its keel to its tower top 4.7 m
  above the surfaced waterline *(historical, VIIC)*. So a deep boat passes under a keel and
  a boat at periscope depth (VIIC tower top 1.5 m down) is hit by a ship of more than 1.5 m
  draught. The data's `.zon` damage boxes are not used yet: they sit in the model's node
  space (`notes/formats/zon.md`), so they need the `.dat` node transforms first (not cheap;
  left for when the scene graph is available to the simulation).
- *Detection*: broad phase by horizontal distance (sum of half-diagonals); separating axes
  on the two rectangles plus the vertical overlap.
- *Response*: the bodies are pushed apart along the axis of least overlap, by inverse mass
  (a vertical contact moves only the submarine: ships never heave). The closing velocity
  along that axis exchanges an inelastic impulse (restitution 0.1, *guess*), applied to each
  body's speed along its heading (no sway state: the lateral part is lost).
- *Damage*, once per contact (`state.collisions` keeps the pairs in contact; the push runs
  every tick): impact energy `½·μ·v_n²` (μ reduced mass) at the contact point, as a
  non-explosive contact hit of charge `E / 10 kJ` through the damage model (hit points,
  breach and flooding of the compartments at that point, no critical roll). A bow takes 10 %
  of it (crumple zone), a side all of it *(guess)*. Calibration *(guess vs history)*: a
  14 000 t merchant ramming a surfaced VIIC beam-on at 12 kt (6.2 m/s closing, 14 MJ)
  breaks it; at 4 kt the boat loses 21 % integrity. Impacts below 50 kJ only push.
- *Event*: `SimEventKind::Collision { a, b, speed }` (closing speed, m/s) once per contact;
  `Damaged` for each unit damaged; attention `Collision { other }` for the player.
- *Sea floor*: see "Sea floor" (`seabed`).

Tests (`tests/collision.rs`): head-on 8 + 8 kt (two 14 000 t cargo ships, 8.2 m/s
closing): both stop and back off slightly, integrity 0.32 each, both afloat; glancing
(parallel, 0.13 m/s closing): integrity 0.998; a cargo ship crossing over a boat at 30 m
keel: no contact; at periscope depth (keel 12 m): hit and broken.

## Crew

Module `crew` (`src/crates/opensh-sim/src/crew/`; data: `notes/content/rules-crew.md`;
manual: `notes/manual/crew-and-damage.md`). Runs after the TDC in the tick
(`crew::update`), reading the boat's depth and the tick's torpedo events.

| Item | Rule |
|------|------|
| Who | Only units given a `Crew` (`CrewState::assign`); the player's boat via `crew::load_player_crew(vfs, state, crew_rating)`. `crew::efficiency` is 1.0 for every other unit. |
| Loading | `load_crew(vfs, class, tier)`: rules from `Basic.cfg` (`[CREW_n]`, `[COMPARTMENT]`, `[FATIGUE_COEF]`), layout from the `[SUBMARINEn]` whose version name ends the class name (else the roman type after `Type`, else Type VII), roster `data/Cfg/crew_config_<II\|VII\|IX\|XXI>_<tier>.cfg` *(data)*. Tier from the mission's `CrewRating`: 0-1 → 1, 2 → 2, 3-4 → 3 *(guess)*. |
| Placement | Named roster slots in slot order; each man in his `NrComp` compartment while it has a free slot; `NrComp = -1` = not aboard (`ashore`); men of a compartment the boat lacks (type II and XXI rosters fill the stern torpedo room) or of a full one go to the quarters, bow first. |
| Compartments | Ids 0 bridge, 1 radio/sonar, 2 command room, 3 diesel, 4 electric, 5 bow torpedo, 6 bow quarters, 7 stern quarters, 8 stern torpedo, 9 deck gun, 10 flak, 11 damage-control team *(data: one numbering for rosters, `[SUBMARINEn]` and `[FATIGUE_COEF]`)*. A boat has the `Comp<k>` ids of its section plus both quarters and the team. |
| Slots | Observed on the crew screen per type in the owner's screenshots of the original (2026-12-12, `notes/observed/crew-screen.md`; leader seat + places): `[II, VII, IX, XXI]` bridge 5, radio 2, command 6 (CE, NO, WP + 3), diesel and electric 7/9/9/11, bow torpedo 11/15/15/13, bow quarters 15/17/17/17, stern quarters 7/9/13/17, stern torpedo –/7/9/–, deck gun –/3/3/–, flak –/1/2/– (VIIB 1939, IXC 1943: follows the fit). Team 9 (1 + 8) *(guess)*. |
| Effect of a man | `QualEffect` of his rank if he holds the compartment's qualification, else 1 *(guess: key name; manual: specialists raise efficiency)*; × `1 − CoefFatigue·fatigue` × `1 − CoefMorale·(MoraleMax − morale)` *(guess: key names)*; wounded × 0.5 *(guess)*, dead 0. Qualification per compartment: bridge watch, radio radioman, command helmsman, engines machinist, torpedo rooms torpedoman, quarters medic, guns gunner / flak gunner, team repair *(data: roster petty officers carry the matching one)*. |
| Efficiency | Sum of the men's effect against the `[COMPARTMENT]` row whose `NumberOfCrew` equals the compartment's slots (next larger, else largest): below `Interval1` None, to `Interval2` Minimal, to `Interval3` Normal, else High *(data; key = slot count: Likely)*. `EfficiencyLevel::factor`: None 0, Minimal 0.5, Normal 1, High 1.25 *(guess)*. |
| Fatigue | Per hour *(guess)*, `k` = 0 surfaced, 1 submerged *(Likely)*: `RegularFactor<c><k>`, + `SpecificFactor<c><k>` while the compartment works, + `BadWeather<c>` surfaced in rough sea; clamped to the rank's `FatigueMin..Max`. Working: bridge, radio, command always; diesel surfaced with the telegraph off stop; electric submerged with it off stop; torpedo rooms while a tube of the room reloads; guns while firing and the team while repairing (hooks `Crew::set_guns_firing`, `set_repairing`). Quarters: their `SpecificFactor` (negative) = rest. Stock: watch 0.05/h, rest −0.1/h. |
| Rough sea | WMO sea state ≥ 4 *(guess)*: guns cannot be manned, bad-weather fatigue. |
| Automatic moves | Dive (or start submerged): the diesel crew moves to the electric room while it has slots (manual); bridge and gun crews go to the quarters (menu: nobody outside submerged). Surface: the men moved come back to the diesels *(guess: the manual names the dive only)*; an empty bridge gets a watch from the quarters (manual). Guns manned: the watch goes to the quarters; guns empty again: that watch returns (manual). |
| Orders | `crew::apply_command(state, unit, CrewCommand)`: `Man(c)` (men from the quarters until Normal or full; a gun station already full of men, as the crew config mans them at the start, is accepted rather than refused; other full rooms still give "compartment full"), `ToQuarters(c)`, `MoveCompartment { from, to }` (as many as needed, or all), `MoveMember { member, to }`, `BuryDead` (surfaced). Refusals (`CrewRefusal`, kept in the view) follow the game's messages: compartment / quarters full, no crew, same compartment, already in quarters, outside while submerged, guns in rough sea, watch and guns together, bury submerged, not accessible. |
| Morale | Wounded / killed (`Crew::wound`, `kill`): every man aboard changes by his rank's `Wounded` / `Dead`; a hit by one of the boat's torpedoes `TorpedoHit`; a ship it hit sinking `SunkShips`; clamped to `MoraleMin..Max` *(data values, use Likely)*. `MoraleStep`, `FatigueStep` unused (meaning unknown). |
| Health | `Crew::wound(member, hp)` lowers hit points (0 = dead); the dead keep their slot until buried. Wounded men in the quarters regain 1 hit point per hour *(guess)*. |
| Snapshot | `PlayerView::crew`: per compartment the men, slots, level, factor, the bar (effect / `Interval3`, 0..1; *guess*: the bars in the owner's screenshots of the original, 2026-12-11, are continuous) and mean fatigue; per man rank, qualifications, morale and fatigue as fractions of the rank's maximum, health. |

**Where efficiency applies** (`crew::efficiency(state, unit, System)`, 1.0 for units without
a crew; a factor of 0 means the system does not work). Together with the boat systems' health
(`damage::system_health`, 1.0 for ships), all *guess* in form:

| System | Effect |
|--------|--------|
| `Propulsion` (diesel room surfaced, electric room submerged) | Plant's maximum speed × min(efficiency, 1) × engine health (diesels surfaced, electric motors submerged) × propeller health (a High crew does not exceed the rating). |
| `Diving` (command room) | Ballast flood/blow rate and the helmsman's depth rate × efficiency; the dive planes' share of the depth rate × mean bow/stern plane health (wrecked planes: ballast only). |
| `Steering` (command room) | Rudder rate × efficiency × rudder health (0: the rudder stays where it is). |
| `BowReload` / `SternReload` | Reload work (the data's seconds) runs down at efficiency × bow/stern tube health per second; 0 stops the reload (`TubeView::reload_stopped`). `TubeReloaded` when done. |
| `Lookouts` (bridge surfaced, command room submerged) | Effective visual range × efficiency. |
| `Hydrophone` (radio room) | Hydrophone and sonar ranges × efficiency × set health (clamped to 1). |
| `Repair` (damage-control team) | The team's working rate where it is ("Damage control": sealing, repairs; the local crews at 0.5 × their factor on their own, manual); 0 while rigged for silent running (manual). `CrewCommand::Repair(Option<Compartment>)` sends it (handled by `damage::repair::assign`). While it seals or repairs the team counts as working (fatigue). |

Start crews (`real_missions_slice_wired`, slice Type VIIC, tier 3): stock every system High
(1.25) except the empty damage-control team; OAE torpedo rooms below Minimal (the roster keeps
the torpedo men in the quarters: no reloads until the player mans them), propulsion and
hydrophone Normal; GWX stern room and engines Normal, the rest High.

Crew orders go through the order stream (`Command::Crew`). Missions and the slice load the
player's crew (`mission::finish_scenario`).

Tests: `tests/crew.rs` (synthetic rules and roster: placement, the four states, system
factors, fatigue and rest rates, dive/surface and gun moves, rough sea, orders and refusals,
wounds and burial, snapshot, determinism over 4000 ticks); real data `tests/real_crew.rs`
(`real_crew`): all 12 rosters of each set load (stock, OAE, GWX; about 50 ms per set), the
`[COMPARTMENT]` keys are 13 distinct slot counts with rising thresholds, and every stock start
crew runs the diesels and the command room.

Wiring tests: `tests/wiring.rs` (synthetic crew, all compartments Normal): full ahead 120 s
8.05 m/s with or without the crew model, 0 with the diesel room empty, 3.65 with the diesels
at 50 %; a 60 s dive from 10 m reaches 34.1 m, 10.0 m with the control room empty, 24.0 m
with wrecked planes; the rudder after 2 s 9.0°, 0° unmanned, 4.5° at half rudder health;
reload 600 s (Normal), stopped with the room empty, 1200 s with half-health tubes; a merchant at
4 km seen after 18 s, never with the bridge empty; no hydrophone contact with the radio room
empty; a 0.1 m³/s leak stopped after 5526 s by the team, 11 052 s by the local crew, never
while silent; heavy boat; snapshot additions; realism; determinism over 900 s; real data
`real_missions_slice_wired`.
