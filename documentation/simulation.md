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
| Tick order | orders → AI (helmsmen, then escorts, which append their own orders) → collision avoidance → ramming → dive deferral for gun crews on deck (`guns::defer_dives`) → orders applied → physics → sea floor (`seabed`) → collisions → hazards (mines, nets, survivors: `hazards`) → aircraft (`air`) → weapons → guns → land defences (`land`) → ASW (depth charges, aircraft stores in the water) → damage → sensors → TDC → crew → mission script (`mission::script`), then attention (`step.rs`; attention only reads the tick's events). |
| Outputs | `SimEvent`s per tick; `Snapshot::capture` for render, UI and audio. |
| Realism | `SimState::realism` (`realism::Realism`, the 17 switches of `GameplaySettings.cfg`; default and mission default = the data's `[Normal]` preset: limited batteries, limited O2, realistic repair time, realistic sensors, dud torpedoes; stock 29 %, OAE 32 %, GWX 36 %). Set with `SimState::set_realism`: the TDC takes manual targeting, physics limited batteries (off: no drain); the rest (map contact updates, cameras, noise meter, officer assist) is for the game, shown as `PlayerView::realism`. `RealismSettings::load` gives the four presets and the percentage weights. |
| Snapshot for the screens | `UnitView`: `launcher` (a torpedo's boat), `category` (`ShipCategory` merchant / warship / submarine / other from the class and cfg `UnitType`), hull `length` and `beam`. `PlayerView`: `salvo_pending`, `reserves` (bow, stern), `realism`, `answered_telegraph` (`PhysicsState::answered`: the answering needle) and `ordered_rudder` (`PhysicsState::ordered_rudder`); per tube (`TubeView`) `guidance` (`GuidanceKind` straight / FaT / LuT / acoustic), `pattern_legs` (FaT data legs), `torpedo_speed` at the TDC speed setting, `solution` (the tube's own gyro angle, run time, distance, `solution_valid()` = gyro and range within limits; from its own mouth and facing, without the salvo fan), `reload_stopped`. |
| Randomness | Only from `SimState::seed`, mixed with tick and unit id (no global RNG, no call-order dependence). |
| Units | SI inside the simulation (m, s, kg, rad, m/s). Knots, feet, degrees only at the data and UI edges. |

## Performance

Measured with `stress_sim_tick_41_units` (`opensh-sim/tests/stress_sim.rs`, release, ignored;
the stock convoy single mission, 41 units, 30 simulated minutes without orders): µs per
tick for the whole step and per system (`step_probed` with a timing `StepProbe`; the
simulation itself reads no clock). Budget: 400 µs per tick. Before and after the work below,
same machine, same snapshot, run alternately (the machine was shared, so absolute values
vary by ±20 %):

| Set | Tick before → after | Physics | Sensors |
|-----|---------------------|---------|---------|
| stock | 550–560 → 200–230 | 285 → 77–83 | 210–220 → 80–92 |
| OAE | 465–670 → 220–233 | 240–340 → 78–83 | 180–270 → 98–101 |
| GWX | 490–610 → 165–195 | 235–305 → 63–73 | 205–245 → 62–75 |

Contacts gained and lost over the run are unchanged in every set (stock 1837/288, OAE
1265/79, GWX 1238/10).

- **Hull waves** (Physics → "Sea"): the three stations of a hull are evaluated in one pass
  over the components, one SIMD lane per point (`SurfaceAt::height_slope4`, only height and
  slope), bit-identical to three full samples; the per-tick rotation of the components runs
  four at a time (`sincos_turns4`) without the library remainder call. Same sampling rate,
  same components.
- **Visual sensors:** what a target shows (silhouette, top, crest masking, its light) and
  the observer's eye terms are computed once per tick instead of once per pair; a pair
  beyond a conservative bound of the effective range (squared distance first) skips the
  exact rule. Both are exact. A held contact in sight is re-evaluated every 5 ticks
  (`HELD_RECHECK_TICKS`, staggered by observer and target) and kept in sight in between:
  its loss is noticed at most 0.2 s late against the 60 s it is kept anyway. Contacts being
  gained are evaluated every tick (detection times unchanged). In a convoy by day nearly
  every pair is in sight, so the re-check carries most of the gain.
- **Acoustic sensors:** pairs beyond the set's own maximum range skip the exact geometry;
  no set is cloned per tick; target velocities once per tick. Exact.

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
| `depths` | cfg `[Properties]` `SurfaceDepth PeriscopeDepth SnorkelDepth CrashDepth MaxDepth TorpLaunchMaxDepth` (defaults = stock VIIC); `keel` (the gauge's datum) the model hull's lowest point, else the draught ("Depth datum") |
| `range_surfaced` / `range_submerged` | `.sim` `Ranges.Surfaced/Submerged` `miles`, `knots` |
| `rudder_drag` / `rudder_prop_fact` | `.sim` `Rudders.drag` / `prop_fact` (submarines: "Per-boat handling"; ships read, unused) |
| `dive_plane_drag` / `dive_plane_prop_fact` | `.sim` `Front_diveplane` / `Rear_diveplane` `drag` / `prop_fact` |
| `drag_surfaced` / `drag_submerged` | `.sim` `obj_Hydro.Surfaced/Submerged.drag` (`LR` used for the submerged drag factor) |
| `ballast_flood_speed` | `.sim` `Ballast.ManBT_flood_speed` (the main-tank flood time with the ballast) |
| `museum_dive_time` | the `Dive time:` field of the unit's English museum text (`<stem>_en.log`, `notes/formats/log.md`); description only, unused by the handling (the owner, 2026-12-13) |
| `handling` | `SubmarineHandling::derive` from the above ("Per-boat handling") |
| raw, unused yet | `gc_height` beyond roll, `drag.UD` |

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
unchanged. Surfaced (diesels) the hull drags 1.4 × the power-derived drag with
`u_f` = 2.0 m/s (`model::SURFACED_DRAG`, `SURFACED_LOW_SPEED_DRAG`) and the thrust law has
`u_b` = 2.3 m/s, `n` = 1 (`SURFACED_BOLLARD_SPEED`, `SURFACED_THRUST_EXPONENT`), all four
*tuning* to the owner's runs on the stock game at 1×, default realism, Type VIIC, 2026-12-12
(`notes/observed/handling-response.md`: ahead flank from a standstill 1 kn at 3 s, 7 at 6 s,
10 at 10 s, 13 at 13 s, 15 at 18 s, 16 at 31 s, then 17; all stop from flank 8 kn at 30 s,
4 kn at 60 s, still 2 kn at 150 s; a step settles in 15-30 s) and the agent's earlier flank
curve (`notes/observed/orders.md`). The data's power (3 200 hp) and mass (761 t) at η = 0.6
give only 0.20 m/s² of drag at flank and 10 kn 30 s after all stop; the observed coast needs
about 0.33 m/s², an efficiency near 1, so the factor is ours, not the data's (was
`u_b` = 3.3 m/s, `n` = 1.75 on the power drag alone). The electric motors raise their power
(∝ throttle³) by at most 1/15 per second, less what the speed gives at once
(`model::MOTOR_POWER_RAMP`, the merchants' law, *tuning*: standard to flank at 24 m shows 6 kn
for 7 s, then 7); the diesels have none (from rest 2 kn/s at once). Submerged (motors, and the diesels on the snorkel) constant power, `n` = 1,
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
Merchants (cfg `UnitType` 100–105) also raise their power slowly when they speed up
(`handling::MERCHANT_POWER_RAMP`, `power_at_once`): the throttle's power (∝ rpm³) rises at
most 1/240 per second, but at speed v the plant gives `1 − v/v_max` of full power at once
(slow, the steam already raised gives the full torque; the last knots need the full power)
*(tuning to the owner's rule of thumb, the owner, 2026-12-12, from play: a convoy visibly
picks up within 1–2 min but reaches full speed only after 3–5 min, longer for big tankers;
7 to 10 kn in 30 s looked wrong; the static thrust ratio above was checked against it: it
only shapes the start from low speed and stays, the C2's 6.9 kn at 60 s from a stop is
unchanged)*. Warships are not limited. Table `real_merchants_acceleration_table` (cruise =
⅔ of top speed, "full" = within 0.5 kn): stock small and medium merchants of 2000–4000 t
(KSS, KSQ, LST) 156–177 s from cruise to full (KSS 7 to 10 kn was about 40 s before), 4000–15 000 t 233–328 s
(median 302 s), +1 kn after 42–88 s (median 70 s); big tankers 406–625 s; the medians on
OAE 265 s and GWX 302 s. A few pack entries reach full only after 20 min or more (their data
power is low for their top speed and mass: OAE `HSL`, `KLCSC2SB1`, `KMCSAkita`, `PTL`, GWX
`LTMS`, `OTMS`).
Submarines use diesels/surfaced mass on the surface (reference point less than 0.5 m down)
and the electric plant/submerged mass × 1.24 below (the free-flooding water moves with the
boat, *historical*: VIIC about 1070 t against 865 t); a flat battery gives no thrust.
Flooding units get `v_max × damage.speed_factor`. Turning adds a drag `κ·c·(r·L)²` (r turn
rate, L length; c = 8.0 for submarines *(fit, below; 4.0 historical calibration, 3.0 before
the observed surfaced thrust law, which holds more speed in a turn)*, 5 for ships
*(guess)*): a steady turn at drift ratio L/R runs at `1/√(1 + c·(L/R)²)` of the straight
speed. The VIIC's c = 8 and T′ = 0.5 are *fit* (2026-12-13) to an observed hard turn
(`OpenSHData` wake/turn_flank, an agent playing the original stock game: 17 kn, 40° hard
over, 14 kn after 10 s, 12 kn from 20 s on; model 14.9 / 12.4 / 12.1 kn, test
`hard_turn_at_flank_loses_speed`); the turning circle itself not yet measured.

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
| Submarine diesel-electric | all boats | 2.00 *(observed by an agent playing the original stock game, 2026-12-12)* | 0 | 0.54 *(tuning to the owner's runs, 2026-12-12: Back full 7 kn, Back emergency 9 kn; model 7.1 / 8.9 kn, 90 % in 45 s, observed 30-45 s)* | own law (above) |

A unit spawned under way keeps its engines running even when an order arrives before its
first update. Crash stop from flank to dead in the water (test `crash_stop_by_machinery`):
106 m destroyer from 36 kt 154 s, 1096 m (10.3 L); 140 m cargo ship from 16.5 kt 546 s,
1719 m (12.3 L) (the static thrust ratio also strengthens the astern thrust while the
ship still runs ahead).

**Steering.** Nomoto first order, `T·ṙ + r = r_s(δ)`, `T = T′·L/max(|u|, 0.5)`, with the
steady rate `r_s = min(K′·u/L·δ, r_cap·δ/δ_max)`.
- *Submarines*: rudder hard over 40° at 9.7°/s both ways *(observed by an agent playing the original stock game (2026-12-12),
  `notes/observed/orders.md`; was 32° at 4.4°/s, historical; the owner's runs, 2026-12-12:
  about 10°/s, hard over about 8 s after the key, surfaced and submerged)*. Surfaced `K′(Fn) =
  K′₀/(1 + β·Fn)` (`Fn = u/√(gL)`), K′₀ = 1.17·32/40 = 0.936, β = 1.15, T′ = 1.0 (0.5 since 2026-12-13), turn
  drag c = 3.0: one *historical calibration* to the 1940 VIIC trials (trim A, 32° then
  their hard over; the gain is rescaled so the observed 40° hard over turns the same
  circles): circle 270 m entering at full and 230 m at slow, reciprocal heading after 70 s
  and 143 s; the model gives 274 m / 66 s and 232 m / 142 s (test
  `turning_matches_the_viic_trials`). Submerged `K′ = 1.54·32/40/(1 + 0.098·u_kt)`
  *(historical calibration*: VIIC submerged, port, 280 m at 8 kt, 205 m at 3 kt, 180 m at
  1.5 kt, hard over).
- *Per-boat handling* (`physics/handling.rs`, `SubmarineHandling`, derived at load by
  `data::load_entry`; one code path for every boat, no per-type cases). Every term is 1 (or
  the calibrated constant) for the stock VIIC, so the VIIC fits above and below are
  unchanged (test `viic_values_derive_the_anchor`; `real_handling_derived_terms` checks the
  loaded stock VIIC equals the anchor). A value missing from the data keeps the VIIC's.
  | Term | Law | Basis |
  |---|---|---|
  | Rudder gain (× K′, surfaced and submerged) | `Rudders.drag / 0.05` | *guess* |
  | Rudder and stern planes without wash | `prop_fact` (0.05 on every boat with data; 0 = no wash term) | data, Likely; the owner (2026-12-12): without wash about 20 × weaker |
  | Plane gain (× the path angle the planes hold) | `(Front + Rear diveplane drag) / 0.05` | *guess* |
  | Stern planes' share | `Rear / (Front + Rear)` drag (0.5 on every stock boat) | *guess* |
  | Bollard speeds of the thrust law | × flank / VIIC flank, surfaced and submerged | *guess* |
  | Submerged drag factor (6 on the VIIC) | × (`Submerged.drag.LR / Surfaced.drag.LR`) / (0.2/0.3), within 0.25-4 × | *guess* |
  | Yaw and pitch inertia (× T′, ÷ the planes' pitch rate, never quicker than the VIIC) | (mass / 761 t) × (67.4 m / L), within 0.25-4 | *guess* |
  | Main-tank flood time (full rate) | `0.55 s × (submerged − surfaced displacement) / ManBT_flood_speed` (t per 1 000 kg/s), within 2-60 s; without a flood speed the VIIC's 5.72 s | the owner (2026-12-13: the ballast and its flood rate set the dive, the museum's "Dive time" is unused text); 0.55 *fit* (the VIIC's 104 t / 10 000 to its 5.72 s); stock IID 2.9, IIA 4.5, VIIC 5.7, IX 8.8, XXI 5.5 s; the tanks fill at `dive::flood_share` of it (a third surfaced). Was 1.25 and 13 s before the filling curve. Was `13 s + 2.3 × (museum − 27 s)` fit to the IXC and IIA crash dives from flank, which now come out far too fast (open) |

  Per-boat values and the resulting table: `notes/content/boat-handling.md` (test
  `real_handling_table`, group `real_handling`).
- *Propeller wash* (all boats). The rudder and the stern planes sit behind the screws: the
  water over them is the hull's speed `u` plus the screws' wash `w` (the telegraph's
  share of the flank speed, astern × 0.5 and reversed, `model::wash_speed`; *guess* of
  the size), `q = s·u|u| + (1 − s)·w|w|` with `s` the surface's `prop_fact`. The rudder
  turns the boat by `q / max(|u|, 0.5)` capped at `max(|u|, min(1.5 m/s, √|q|))`
  (`KICK_SPEED`, *guess*); its time constant uses `max(|u|, √|q|)`. The bow planes see
  only `u²`, and only once the deck is under (folded on the surface); the stern planes
  see `q`. Owner description (the owner, 2026-12-12, from play), in our words: a kick of
  the screws swings a boat at rest while a drifting boat with the motors stopped barely
  answers; more revolutions bring the stern planes in almost at once; going astern the
  rudder is weak and may answer the wrong way; the bow planes need way; big boats show it
  more (their inertia). Tests (`tests/physics.rs`): `kicking_the_screws_swings_her`
  (kicked turn > 10 × the drifting one), `astern_rudder_is_weak`,
  `stern_planes_answer_the_screws`; `handling.rs` `rudder_flow_follows_the_screws`,
  `planes_flow_by_position`. Ships keep no wash term: their `prop_fact` (0.05 on most
  stock ships, 0, 0.02, 0.9 and -10 in some mod bodies) is read but unused.
- *Going down from the surface* (all boats): from the crash-dive order or the vents open
  with a depth below the surface ordered, the diesels stop and the motors drive the still
  surfaced hull at `v_diesel × ∛(P_electric / P_diesel)` (VIIC 10.5 kt, IXC 11.2 kt, IIA
  10.4 kt: the surfaced hull's drag the diesels' power and speed imply) until she is under;
  the battery drains meanwhile. Observed by an agent playing the original stock game
  (2026-12-12): crash-diving from flank, a IXC slows from 18 to 10 kt and a IIA from 13 to
  8 kt before the deck goes under.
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
`max`] *(data)*; an order at or above `surface` surfaces the boat. Forces are masses (+ = up):

*Depth datum* (`physics::Depths::{datum, keel_depth, reference_depth, surfaces}`, the one
conversion; physics, the gauge (`PlayerView::keel_depth`), orders, the periscope limit, the
seabed, collisions, damage and the radio rule use it). **The gauge reads the keel** (decided
2026-12-13, option B of three: A `SurfaceDepth` below the waterline, B the surfaced
draught, C a fitted offset). The reference point is the model origin, the waterline of the
surfaced boat (`notes/formats/dat.md`: y = 0); the gauge's zero lies `Depths::keel` below
it: the lowest point of the model's hull (its longest part), else the data's draught (cfg
`Draft`, `.sim` `Surfaced.draught`) when the model is missing or implausible (keel outside
2-15 % of the length; `data::model_keel`). Stock: VIIC 4.53 m (cfg 4.8), VIIB 4.53, IIA
3.81, IID 3.78, IX 4.95, IXD2 5.27, XXI 5.67; the packs' VIIC 4.58; their IXB/IXC models
carry an emblem 18 m down, the hull still gives 4.96. `SurfaceDepth` stays the shallowest
order (an order at or above it surfaces the boat).
Why B: the owner's figures (*the owner, 2026-12-13*, stock Type VIIC,
`notes/observed/periscope-exposure.md`): surfaced she draws about 4½ m; at 12 m on the gauge
the surfaced waterline mark is about 7½ m under; the tower top, about 6 m above the
waterline, is about 1½ m under at periscope depth and breaks the surface at about 10½ m;
the attack head housed is about level with the bridge, 5 m above the waterline mark,
fully raised 2½-3 m clear of calm water. The model gives 5.72 m for the tower top (10.25 m
on the gauge at the surface, 1.75 m under at 12 m) and 5.26 m for the housed head (2.79 m
out raised; observation scope 2.78 m). The agent's calm-sea readings agree: surfaced at a
standstill and at flank the VIIC reads 5 (4.53), a IXC 5 (4.95) and a IIA 4 (3.81; its
`SurfaceDepth` 5.0 would read 5). The earlier "surfaced reads 6 m" (*observed by an
agent playing the original stock game, 2026-12-12*, `orders.md`, `diving.md`) is a boat
30-60 s after surfacing from periscope depth, in the seaway of that mission: a freshly
surfaced boat rides about 1-1.5 m lower than her draught (HP air only, deck near awash)
and the seaway swings the gauge 4-7 m; not squat or a bow wave (the calm flank run reads
5), not gauge lag (steady for 30 s and more). Ours rides 0.4 m low after the HP blow
(gauge 4.9-5.2, `EXHAUST_SHARE` 30 %), open. The refit under B (only our tunings): the HP
blow now waits with the planes for the order's dead time (the owner: every depth order
starts with a delay; stopped at periscope depth the gauge does not move for about 10 s),
the flood-time law's slope 2.5 → 2.3 s per museum second (replaced by the ballast law the same day, "Per-boat handling"); the
agent's crash dive is replayed after its surfacing (as observed), and the owner's runs
hold (`notes/observed/handling-response.md`; tests `real_handling_response_*`,
`observed_*` in `tests/physics.rs`). The packs' `SurfaceDepth` 8-10 m no longer lifts
their boats. *Open:* "a third raised leaves about 1 m out" (the owner) does not follow from
the drawn head and the data's linear 5 m travel (stock VIIC −0.5 m at a third, 1 m out at
64 %); a swell of 1-2 m dipping the 2.8 m head "often" needs the boat's heave and pitch as
well as the crest.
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
  After a depth order given submerged the planes stay where they are for 7.2 s
  (`orders::PLANES_DELAY`, "Order execution"; 5 s for an order to surface,
  `SURFACE_PLANES_DELAY`, whose HP blow waits 7.2 s, `BLOW_DELAY`; a newer depth order
  meanwhile keeps them at least 4 s more, `PLANES_REORDER_DELAY`, was 4.4 s); under water
  the vents answer the order at once; on the surface the vents and the planes act at once,
  with the tower still out after half the delay ("The dive sequence"). Then the
  helmsman steers for the new one: a boat diving at 1.2 m/s goes on down about 20 s and 18 m
  after "maintain depth" and settles about 45 s after it *(tuning to the owner's runs on the
  stock game at 1×, default realism, Type VIIC, 2026-12-12: 17 m from 42 m, 15 m from 23 m,
  about 20 s, settled about a minute later)*.
- *The dive sequence* (`physics::dive`; the owner's account, 2026-12-13,
  `notes/observed/dive-sequence.md`). A make-depth order (P or a dial click; the crash dive
  stays its own order) runs as a sequence of plane, tank and engine states, all in
  `Row` and saved:
  - *Planes* (`PhysicsState::planes(id)` = [bow, stern] in rad, + rise; Snapshot
    `UnitView::planes`): the planesmen command `30° × w*/w_max` (`MAX_PLANE_ANGLE`) and the
    planes slew there at 3°/s (`STERN_PLANE_RATE`, *the owner*: about 10 s to the 30° stop;
    the bow planes at 6°/s, `BOW_PLANE_RATE`, *tuning* so that the owner's maintain-depth
    runs and the agent's dive from periscope depth hold with one dead time) × plane
    authority (at least a quarter). The
    path angle follows what the planes are set to (`deflection`, the planes weighted by
    their flow, `handling.plane_flows`), lagged 1.5 s (`PATH_TAU`, *tuning*), up to the
    same γ_max; descent and rise at most 1.28 m/s (`vertical::MAX_DEPTH_RATE`, *observed*
    1.2-1.24 m/s, `diving.md`; 1.28 *tuning* to the agent's rise from 145 m).
  - *Bow planes* (`PhysicsState::bow_planes_out(id)` 0 folded … 1 rigged out; Snapshot
    `UnitView::bow_planes_out`): folded while surfaced; they rig out over 8 s
    (`BOW_UNFOLD_TIME`, *the owner*) when a dive is ordered or the boat is submerged, and
    act only once fully out; they fold again on the surface once level (within 1°,
    `BOW_FOLD_ANGLE`, *guess*).
  - *Dive tank* (the negative tank; `PhysicsState::dive_tank(id)` 0..1, half at trim,
    `DIVE_TANK_TRIM`): floods full at a make-depth order from the surface to push her down,
    and is pumped back to half as she nears the depth (aims at the error ahead of
    `w·12 s`, `DIVE_TANK_LEAD`, across 3 m, `DIVE_TANK_BAND`, *tuning*; going down it only
    fills, coming up it empties only once she has stopped sinking). Below
    max(`PeriscopeDepth`, tower) + 3 m and in any order given submerged it only empties to
    help a rise: P from depth comes up on the planes and this tank, no main-ballast blow.
    A crash dive floods it full until periscope depth; surfacing leaves it at half.
  - *Main ballast*: the tanks fill at `flood_share(d) = 1 − (2/3)·e^(−d/26 m)` of the full
    rate (d the reference depth below the surfaced draught; `dive::flood_share`,
    `FLOOD_SHARE_SURFACED` 1/3, `FLOOD_SHARE_DEPTH` 26 m: *the owner*, 2026-12-13, "about
    1/3 surfaced, 1/2 around periscope depth, 3/4 by 30 m, approaching full deeper"; the
    exponential and its 26 m a *fit* through those points, within 0.01), in an ordinary
    and a crash dive alike; the full rate is the flood time above (VIIC 5.72 s, *tuning*).
    An ordinary dive floods at 0.4 of the crash dive's rate (`ORDINARY_FLOOD_SHARE`,
    *tuning*: the stock VIIC deck under at Standard in 20-30 s, P at slow under in 25-40 s),
    the crash dive at the full rate (`PhysicsState::main_flooded(id)`).
  - *Blow ballast* (`Command::BlowBallast`, key `E`, the HUD's emergency surface; an
    ordinary surfacing is `Depth(0)`): the HP blow starts at any depth (the same air moves
    less water deeper: × min(1, (10 + 6)/(10 + d)), Boyle), the planes stay at full rise
    and the hull at up to 15° (`vertical::BLOW_PITCH_CAP`) until the bow is out, then she
    levels; the ordinary rise keeps `RISE_PITCH_CAP` 12.5° and eases off. *The owner*,
    2026-12-13, screenshots: blown from 60 m about 15° bow-up through 47 and 18 m (19 s
    apart), the bow breaking at 9 m 6 s later, nearly level 7 s after. Model (test
    `real_handling_response_crash_and_blow_angles`): 15.0°, 47 to 18 m in 16.2 s, 18 to
    9 m in 4.4 s at 14°, level 5.7 s later, up 52 s after the order from 61.5 m.
  - *Crash dive planes*: held at full dive from the order until the helmsman starts to take
    the angle off before the depth (*the owner*, screenshots: hard over at 12 and 41 m,
    straight at the target); the path still follows the helmsman's rate, so the descent
    keeps the observed about 1.2 m/s (model: bow planes 30° at 12 and 41 m, 2.3° at 60 m).
    A crash dive is ignored below `CrashDepth` (`vertical::crash_allowed`; the owner).
  - *Stern pitch cap*: near the surface the bow goes down no further than keeps the screws'
    hub 0.5 m under (`vertical::stern_pitch_cap`, `SCREW_COVER` *guess*; the screws'
    position from the model, `SubmarineParams::screws`, `data::model_screws`: the mean of
    the nodes named for the propellers). *The owner*, 2026-12-13: a crash dive reaches at
    most about 14° bow-down while she sinks bodily; the screws never clear the water for
    seconds; the stern never rears while the bow is still on the surface. Test
    `real_handling_response_dive_attitude` (all sets; VIIC, IIA, IXC, XXI; crash dive and
    P; from flank and slow): steepest 12°, the screws' hub never above the water.
  - *Diesels to motors*: an ordinary dive from the surface keeps the diesels until 5 s
    after she is fully submerged (keel ≥ datum + tower; `DIESEL_CHANGEOVER`, *the owner*),
    then the motors take over; a crash dive too (*the owner*, 2026-12-13, engine sound).
    Surfacing, the motors drive the surfaced hull until 8 s after she is up, then the
    diesels (`DIESEL_RESTART`, *the owner*; test `diesels_through_a_crash_dive_and_surfacing`).
  - *Gun crews* leave the deck at the order (`guns::defer_dives`): an ordinary dive does
    not wait for them; a crash dive still waits ("Guns").
  - *The packs* (`Tuning::dive_waits_for_transfer`, profile `[TORPEDOES]
    DiveWaitsForTransfer`: OAE and GWX on, stock off; *the owner*): a surfaced boat moving
    torpedoes in from the deck canisters refuses a dive or crash dive
    (`physics::refuse_dives`, `SimEventKind::DiveRefused { unit, seconds, crash }`; the
    watch officer says the packs' "We must wait %2.0f minutes to dive.", the alarm line for
    a crash dive). Stock dives and pauses the transfer.
  - *Crew lines*: P (exactly the boat's `PeriscopeDepth`) is repeated as "Periscope
    depth", any other depth as "New depth N meters!" (`opensh` `speech::depth_order`).
  Measured (test `real_handling_response_dive_sequence`, all three sets; P from the
  surface at Standard; s from the order): stock VIIC deck under 26.0, fully under 43.2,
  periscope depth 48.1 at 13.6 kn, overshoot 0.11 m; at Flank 43.1 s; stopped 76.2 s;
  IID 30.3 s, IIA 42.0 s, IXC 59.0 s, XXI 47.7 s; from 50 m at Standard about 70 s, no
  blow. OAE IID 34.2, IIA 43.4, VIIC 60.7 (deck under 34.7), IXC 56.0 s (the VIIC and IXC
  about even, as the owner has them in OAE); GWX IID 30.3, IIA 43.6, VIIC 46.3, IXC 50.9 s.
  P at slow (6.8 kn, stock VIIC): under after 35.2 s; sinking per 10 s from the order 0.4,
  0.4, 0.4, 0.6, 4.3, 1.3 m. Crash dive from flank (stock VIIC, 17 kn): 16.5 kn at 2 s,
  12.3 at 6 s, 9.2 at 10 s, 8.2 at 14 s, 7.7 at 20 s (the owner's screenshots: 15 to 8 kn
  in about 15 s). Before the sequence (the motors at the
  order, the planes and tanks as one lagged path, museum flood times): VIIC 43.2 s at
  6.1 kn, stopped never (held at 6.2 m), IIA 59.8 s, IID 38.0 s, IXC 63.1 s, XXI 39.6 s,
  from 50 m 63.4 s.
- *Drift*: `w_b = ±√(2g|F|/(ρ·C_D·L·B))`, C_D = 1 *(tuning)*: stopped 1 t heavy 0.21 m/s,
  5 t 0.48 m/s. Dynamic lift `c_L·u²·m_sub` (c_L = 0.0012 s²/m², *tuning*: 10 t at 6 kt)
  carries out-of-trim weight that works against the helmsman.
- *Out of trim*: damage water (`damage.flooding × R`), the dive (negative) tank (0.4 % of
  m_sub, *historical* 3.5 t, ± half of it about the trim at half full; flooded in 5 s,
  blown in 10 s; "The dive sequence")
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
  (keel 7.1 m; it stays on the snorkel there). Wind limits (`Tuning::snorkel_wind`, the
  pack's `hsie.ini` (data) `Val20`/`Val21`: OAE 10 / 13 m/s, GWX 10 / 15 m/s; stock none):
  above the first the engine room answers at most Ahead Slow while snorkelling (the order
  stands; VIIC 2.4 kt = 0.40 of the snorkel's 6 kt), above the second the snorkel cannot be
  used (tests `tests/battery.rs`).
- *Ballast*: vents flood the main tanks in 5.72 s at the full rate, a third of it near the
  surface (`dive::flood_share`) *(tuning to the owner's runs on the stock game at 1×,
  default realism, Type VIIC, 2026-12-12: crash-diving from 10 kn awash about 15 s, fully
  under about 25 s, model 16.6 s / 25.0 s; the agent's crash dive from 10 kt within 1.3 m
  point by point; the IXC and IIA crash dives from flank too deep at 75 s, open; was 13 s
  at a flat rate, 10 s, observed by an agent
  playing the original stock game, `diving.md`, and before that 22 s)*. Surfacing: the
  boat rises bow up on the planes, the helmsman easing as for any depth with the deck out
  as his aim (1.3 m above the surfaced trim), and blows near the surface (above 6 m
  reference depth), or at once when the planes give less than 0.2 m/s or her out-of-trim weight (not
  the planes' own dive) sinks her faster than that; the blow waits 7.2 s after the order
  (`orders::BLOW_DELAY`; with the planes' dead time until 2026-12-13, "Depth datum"). HP air blows to 30 % flooded in 60 s at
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
- `CrashDive` = ordered depth `CrashDepth` less 8.5 m (`vertical::crash_level`,
  `CRASH_LEVEL_MARGIN`, 9 m until 2026-12-13; stock VIIC 61.5 m) + telegraph flank, levelled off harder than a
  normal depth (`CRASH_BRAKE_SHARE` 1.0 against 0.35), ends within 1 m of it *(tuning to
  the owner's runs, 2026-12-12: a VIIC crash-diving from 10 kn stops at about 58-61 m for
  the data's 70 m; model 61.5 m; whether the original reads the crash depth at another
  point of the hull or ends the dive early is not known)*. While damage says a boat is sinking, physics leaves its depth and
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
The crew's reply (`OrderAcknowledged`) comes at once, in the tick the order arrives
*(the owner's runs on the stock game at 1×, default realism, Type VIIC, 2026-12-12: every
order is acknowledged at once in the log; the agent's run saw the message about 2.7 s
later)*; the machinery waits. Delays at a normal crew: helm 4.0 s *(the owner's runs: the
rudder readout still for 4-5 s; was 2.75 s)*, telegraph 2.7 s, depth 0 s with the planes'
7.2 s dead time below, crash dive 2.7 s (the alarm, then the vents and the planes), snorkel
at once (not observed; was a 5 s *guess*); divided
by the station's crew efficiency (`crew::efficiency`: Steering, Propulsion, Diving) clamped
to 0.25–1.25 (an unmanned station answers four times slower). After a depth order the planes stay
where they are for `PLANES_DELAY` = 7.2 s (5 s for an order to surface, whose blow waits
7.2 s; a crash dive acts at once; on the surface the vents and planes act at once, with
the tower out after half of it; under water the ballast answers at once). *Sources*: no delay or response key in the `.sim`/`.cfg`; the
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

**Battery.** `dSoC/dt = −(u/u_ref)^3.1 / t_ref` while the motors drive, `u` = |throttle| ×
the electric flank speed (the motors' output, so nothing at stop, even while the boat
coasts) and `t_ref`, `u_ref` the endurance of `Ranges.Submerged` *(data)*, which comes out
exactly. The exponent 3.1 (power ∝ u³, nearly no Peukert loss, no hotel load) is fitted to
the owner, 2026-12-12 (stock VIIC; was Peukert 1.25 and a hotel load, *historical*). VIIC
simulated per telegraph step (`tests/battery.rs`): Slow 46.8 h / 142 nm, One-third
15.6 h / 68 nm (owner about 16 h / 68 nm), Standard 5.5 h / 33 nm (about 5½ h), Full 3.3 h /
24 nm, Flank 2.7 h / 21 nm (about 2¾ h / 20 nm), 4 kt 20.0 h / 80 nm (the data). Charge
while the diesels run (surfaced on diesels, or on the snorkel; `PhysicsState::diesels_running`):
one diesel charges flat out while the other drives, so the charge does not depend on the
speed and does not slow the boat (the owner); 25 %/h to half, then the rate falls with
the charge still missing (floor 0.47 of it): half after 2.0 h, 80 % after 3.8 h, full after
5.5 h (the owner: about 2, 4 and 5½ h). On the snorkel exactly as surfaced. The OAE and GWX
classes have their own `Ranges.Submerged` (*data*; e.g. GWX VIIC 59 nm at 4 kt), so their
table scales with it. No drain without `Realism::limited_batteries`. Fuel, HP air and the
air aboard: "Supplies". The
career's battery upgrades (`Energy` 1.15 / 1.30, `rules-boats.md`) are not applied yet.

**Diesel overload** (`damage::overload`; `Tuning::diesel_overload`, the pack's `hsie.ini`
(data) `Val9`..`Val16`, the same in OAE and GWX; stock none): each second the diesels run,
one fails with the chance `2e-4 × factor × s^exponent`, factor 1 / 4 / 8 and exponent 200 /
20 / 10 for 0 / 1 / 2 diesels already damaged, `s` the engine throttle as a share of flank
(our reading of the patch's "machine telegraph value"); chances below 1e-6 never damage.
Healthy diesels risk it only at Flank (mean about 80 min); Full (0.94) is below the floor.
A failed diesel drops to half health (a repairable "Damaged" engine, *guess*: the settings
give no harm), `EquipmentDamaged` and `SystemDamaged { Diesels }`.

**Type VIIC (stock) in the model** (tests `tests/physics.rs`, `physics/vertical.rs`,
`physics/handling.rs`): flank 17.0 kt surfaced, 7.6 kt submerged (steady within 2 %); 90 % of
flank from rest in 19 s without the crew's delay (140 m cargo ship: 198 s); all stop from
flank 7.9 / 4.6 / 1.5 kt at 30 / 60 / 150 s; turning circle at flank, hard over (40°), 274 m at 14.2 kt in the turn (3.1°/s,
heel 2.3°; history 270 m), at slow 229 m (history 230 m); reciprocal heading 66 s from
flank, 149 s from slow (history 70 s, 143 s); course change 90° at flank settles in 53 s;
planes settled at 2 / 4 / 6 kt: 0.06 / 0.46 / 0.95 m/s (these turning and planes figures
predate the 2026-12-12 refit); crash dive from 12 kt to periscope depth 22 s from the
order, levelled (61 m) after 71 s, hull 12° down; from 10 kt awash 14 s, fully under 26 s,
stops at 61 m.
**Observed curves** (observed by an agent playing the original stock game, 2026-12-12,
`notes/observed/orders.md`, `diving.md`; tests `observed_*`, crew delays on, times from the
key; the gauges show whole units; after the refit to the owner's runs, whose figures take
precedence, several tolerances were widened): ahead flank from rest surfaced in a calm sea within 0.72 kt (tolerance
1.0) of the observed series to 203 s (1 kt at 3.2 s, 10 kt at 8.5 s, 15 kt at 18.1 s, 17 kt
from 41.5 s; the telegraph answered between 2.2 and 3.2 s); ahead flank from 1 kt in a seaway
within 1.02 kt to 16.5 s and 1.20 kt to 243 s (tolerance 1.5; the test gives a head sea of
11.2 m/s wind in which the guessed wave speed loss leaves 15.2 kt, the observed mean 15.1); rudder hard to port and back within 1.1° (the series shifted by the owner's 4 s helm delay);
surfacing from periscope depth stopped within 2.4 m (tolerance 2.5); crash dive from 10 kt within 3.2 m (3.5); periscope depth from 58 m after it 6.8 m off (5; *open*: ours turns at
61 m and rises about 5 s early, the observed boat at 65 m; the owner's crash dive stops at
58-61 m; was within 3.5 m before the dive sequence of 2026-12-13); dive from periscope
depth within 3.7 m (4.5); dive from 13 m at flank and hold at 139 m within 0.04 m;
surfacing from 145 m within 2.4 m (turns at 158-160 m, rises at 1.2 m/s). The owner's playtest of OpenSH (2026-12-12; test `crash_dive_and_periscope_return_angles`): crash dive
from 17 kt surfaced, periscope depth after 19 s, 12° down, caught at 60 m (61.5 m: the
planes' delay), then 60 m to periscope depth in 64 s at 12.5° up, the angle eased to under
4° 2 m from the depth, 0.4 m above at most, no broach; the hull never changes faster than
2°/s. Real data (`real_submarine_dive_angles`, stock/OAE/GWX IIA, VIIC, IXC, XXI, from flank):
periscope depth after VIIC 21–22 s, IIA 37–41 s, IXC 42–45 s, XXI 14–16 s (the per-boat
flood times), 12° down and 12.5° up at most, caught at 60 m within 0.7 m (XXI 6.8 m:
fast down at 17 kt and the planes' delay), back to periscope depth in 61–67 s (XXI 50–51 s),
never more than 0.4 m (XXI 0.5 m) above it. Crew and damage (tests `tests/wiring.rs`): from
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
   *All stop from flank and astern steady speeds: the owner's runs on the stock game at 1×,
   default realism, Type VIIC, 2026-12-12 (`handling-response.md`); the full-astern stop
   is open.*
5. Telegraph response delay (engine spool-up) after an order. *Observed by an agent playing the original stock game
   (2026-12-12) (VIIC surfaced, flank).*
6. Rudder: hard-over angle, time from amidships to hard over. *Observed by an agent playing the original stock game (2026-12-12) (40°,
   9.7°/s, 2.7 s to the first movement); the owner's runs (2026-12-12): 4-5 s to the first
   movement, hard over about 8 s after the key, surfaced and submerged.*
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
    13 m on the gauge for the data's 12 m.* Settled 2026-12-13: the gauge reads the keel
    (the owner's figures; "Depth datum").
13. Battery: hours at 4 kt and at flank submerged; recharge time on the surface.
14. Heel in a hard turn surfaced and submerged; pitch when diving, in a crash dive and
    coming up to periscope depth (largest angle, how it eases off near the depth).
15. Order acknowledgement: time from a telegraph, rudder, depth and crash-dive order to
    the crew's reply and to the first response of the telegraph, rudder and planes; with a
    tired or thinned crew.

Open: the per-boat handling laws are guesses except the flood time (fit to two observed
boats; "Per-boat handling"); merchants use the VIIC's turning calibration; speed
with a flat battery; the snorkel's own noise and wake (it is as loud as a surfaced
boat on diesels); depth keeping on the snorkel in a heavy sea; `MaxDepth` is a helmsman limit only
(hull crushing belongs to damage); the observed IXC and IIA keep more way on the surface
after a crash-dive order than the model (IXC 17 / 14 kt at 10 / 15 s, ours 13 / 9 kt:
the model takes the submerged drag once the deck is awash); the snorkel delay is a guess and the delays with a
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
| `Waves attenuation` | 0.03 / 0.06 / 0.03, >= 0 | The smallest decay rate with depth (1/m): a dived boat's orbital motion takes each wave component × `exp(−max(k, a)·d)` (see Submerged below), so waves longer than 210 m (`k` < 0.03) decay as if they were 210 m long. A surface ship's (and an awash boat's surface share) motion × `exp(−max(a, k_p)·d)` of the reference-point depth (≈ 1 afloat). *Assumption:* the file gives no unit and the note leaves depth or speed open; 0.03 /m is the wavenumber `k = 2π/λ` of a 210 m wave, the longest waves of the strongest mission wind, whose orbital motion decays exactly as `exp(−k·d)`; a speed reading has no physical counterpart. Until 2026-12-13 it decayed the whole surface motion with the reference-point depth (0.83 at periscope depth): the owner found a dived boat moving far too much. |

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
exp(−max(attenuation, k_p)·depth)` afloat (semi-implicit Euler at the 1/20 s tick; a dived
boat: below). The stations are sampled
at 4 Hz (`SAMPLE_TICKS` = 5, phase spread by unit id) at the position and time of the next
sample (dead reckoning 0.25 s ahead) and interpolated linearly in between, so the input is
never late. Pitch ±20° and roll ±40° at most. The long hull's stations average out waves
shorter than itself: the C2 pitches about 0.4 times as much as the VIIC.

**Submerged and awash** (`WaveSea::mode_submarine`, `waves::Ride`; 2026-12-13, the owner:
"affected by waves even when fully submerged way too much"). A floating hull follows the
surface through its waterplane; a dived boat has none and moves with the water around it:
linear deep-water waves move a particle at depth `d` by `η·e^{−kd}` per component, so the
short sea dies within metres and only the long swell reaches periscope depth. Model:
- *Waterplane share* `w(d_ref)` (`waterplane_share`): 1 up to the surfaced tolerance
  (0.5 m), linearly to 0.1 when the deck is under (reference depth 1.3 m, `DECK_HEIGHT`,
  *historical* VIIC), then to 0 when the tower top goes under (the model's tower top, stock
  VIIC 5.72 m). `TOWER_WATERPLANE` 0.1 is a *guess* (tower about 3 × 8 m).
- *Excitation* `e = w·g_s·e_surface + (1 − w)·A·e_orbital`, `g_s` the afloat gain at the
  reference depth, `A` = `Waves amplitude`. `e_orbital`: the same three stations and
  formulas on the orbital displacement at the hull's centre (`d_c` = reference depth + half
  the surfaced draught; VIIC at periscope depth 9.8 m, at 50 m on the gauge 47.8 m),
  each component × `exp(−max(k, Waves attenuation)·d_c)` (`SurfaceAt::height_slope4_below`,
  components below 1e-4 skipped). Roll takes 0.2 of the orbital slope across
  (`SUBMERGED_ROLL_SHARE`, *guess*: the pressure on a round hull acts through its axis).
- *Damping* `ζ = w·ζ_surface + (1 − w)·(0.7, 0.7, 0.5)` (`SUBMERGED_DAMPING`, *guess*: no
  resonance once the waterplane is gone); periods as afloat.
- A surfaced boat (`w` = 1) and every surface ship ride exactly as before (bit-identical).
- Not sampled when `A·(w·f(d_ref) + (1 − w)·f(d_c))·H_s` < 1 cm, `f` = `exp(−max(a, k_p)·d)`.

Stock-like VIIC (tests `submerged_motion_decays_with_depth`, seed 11, 60 s + 300 s; heave
and pitch head to sea, roll beam on; RMS heave m / pitch ° / roll °), before → after:

| Wind (`H_s`) | Surfaced | Periscope depth (12 m) | 25 m | 50 m |
|--------------|----------|------------------------|------|------|
| 5 m/s (0.56 m) | 0.036 / 0.07 / 1.24 (unchanged) | 0.004 / 0.008 / 0.15 → 0.002 / 0.004 / 0.006 | 0 → 0 | 0 → 0 |
| 10 m/s (2.25 m) | 0.154 / 0.70 / 3.12 (unchanged) | 0.090 / 0.41 / 1.82 → 0.047 / 0.17 / 0.08 | 0.035 / 0.16 / 0.72 → 0.024 / 0.08 / 0.03 | 0.006 / 0.03 / 0.12 → 0.007 / 0.02 / 0.006 |
| 15 m/s (5.05 m) | 0.489 / 1.40 / 3.05 (unchanged) | 0.385 / 1.10 / 2.40 → 0.249 / 0.52 / 0.19 | 0.254 / 0.73 / 1.59 → 0.156 / 0.29 / 0.11 | 0.115 / 0.33 / 0.72 → 0.068 / 0.11 / 0.04 |

In the heavy sea the peak waves are about 180 m long (`k_p` 0.034): their orbital motion is
still 19 % at the hull's 48 m, so the heave at 50 m keeps 14 % of the surfaced heave (7 cm
RMS); pitch keeps 8 %, roll 1 %. The periscope at periscope depth dips more often in a storm
(the boat no longer rises with the crests): 13 % of the time at 15 m/s (was 8 %).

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
  stands at the model's head above the reference point (housed head + extension × travel,
  "Periscopes" Head; the fallback guess only for a class without a model) and moves with
  the boat's depth and heave. A VIIC at periscope depth heading into the sea is under water 0 % of the
  time at 5 and 10 m/s, 8 % at 15 m/s (test `periscope_dips_in_a_high_sea`).
- Broaching: a boat below the surface is seen while its tower top (the model's height above
  the calm reference point, `SubmarineParams::tower_height`, plus heave) is above the local water (`tower_exposure`); the
  silhouette height is the exposed part (at most 2.5 m).
- Crests hide low targets: range × `1 − k·0.6·min(1, H_s/(2·visible height))` (`k` = the
  visual waves factor, `wave_masking`; *guess* 0.6). At 15 m/s: a surfaced boat (2.5 m) × 0.52,
  a merchant (9 m) × 0.87.
- Hydrophone noise from the sea state: later (`[Hydrophone] Waves factor`).

**Cost and degradation policy.** Per sampled unit and tick 4.8 µs (release, 50 units
around the player at 15 m/s, `stress_sea_50_units`; 3 point queries of 512 components every
5 ticks plus the shared rotation of the components each tick; measured before the
four-lane query, which cuts the hull sampling by about 4×, see "Performance"); a unit not
sampled costs nothing measurable. The simulation never reads the time compression (ADR 0010), so the
policy depends on the state only:
- Sampled: the player's boat, and every unit within 15 km of it (`DETAIL_RANGE`; all units
  when there is no player). Beyond, the motion dies out with the hull damping (cosmetic,
  out of sight).
- Not sampled: boats deep enough that the estimate above × `H_s` < 1 cm (about 110 m at
  5 m/s, 185 m at 15 m/s), calm or unmodelled seas, torpedoes. A boat below the surfaced
  tolerance costs a second, decayed station query per sample (components decayed below
  1e-4 skipped, so it is cheaper the deeper).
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
(bilge keels); deck wetness; hydrophone and radar waves factors; the dived boat's motion is the
orbital displacement through the afloat response filter (no forces: added mass, the
planes and depth keeping are not modelled); the depth gauge reads the calm keel depth, so
it does not swing in a seaway (the original's swings 4–6 m surfaced, `notes/observed/orders.md`).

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
| `MissionMessage { critical }` | a mission message reaches the player (`SimEventKind::MissionMessage`) | 8 *(data: `RadioReport=8`, a radio message)*; 1 when marked critical *(guess)* |
| `MissionStatus { status }` | the mission is accomplished or failed (`MissionStatusChanged`; the boat's loss is `Sunk`) | 8 *(data: `RadioReport=8`)* |

Not raised: reaching an ordered course (it completes within about a minute and would undo a
compression the player just chose for a long leg); proximity of units the player has not
detected (the manual names proximity to ships or land as a cause; contacts cover ships
without revealing undetected ones; land has no model yet). The original's values read as
caps while a situation lasts; OpenSH only drops at the onset (the player may raise it again).
The caps come from `SimState::tuning.attention` (`tuning::AttentionCaps`; default the
constants above), which the game fills from the data set (`EnemyDetected`, `CriticalDamage`,
`RadioReport` for a reached depth and for mission messages and status changes,
`AttentionCaps::radio_report`; "Tuning").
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
| `equipment_repair_factor`, `realistic_repair_factor`, `repair_estimate_step` | damage control (equipment repairs only; every repair with realistic repair on; the page's compartment clocks) | 1, 2, none | `hsie.ini` `Val1` (packs: 60, data) else `[REPAIR] EquipmentFactor`; `[REPAIR] RealisticFactor`; `[REPAIR] EstimateStep` (OAE, GWX: 3600 s) |
| `silent_seepage` (`SilentSeepage { depth, rate }`) | damage (`boat_upkeep`: while rigged for silent running below `depth` keel, `rate` × √(keel / depth) m³/s seeps in, shared by the intact compartments; the boat grows heavy until the crew pumps anyway, "Physics") | none | `[REPAIR] SilentSeepageDepth`, `SilentSeepageRate` (OAE 100 m, 0.0002 m³/s = `damage::SILENT_SEEPAGE_RATE`, a guess) |
| `torpedo.failure_periods`, `torpedo.wave_depth_failure` | torpedo failures | history, off | `[TORPEDOES] FailurePeriods`, `WaveDepthFailure` |
| `storm_reload` | tube reloads (`weapons::reload_rates`: stop while wind ≥ `wind` and the boat's depth < `depth`) | none | `[TORPEDOES] StormReloadWind`, `StormReloadDepth` |
| `periscope_max_speed` | periscopes (lowered above it, "Periscopes") | none | `[SENSORS] PeriscopeMaxSpeed` (knots; OAE 7.5, GWX 7.0; the pack's `hsie.ini` `Val19`) |
| `periscope_blur_speed` | periscope view blurred above it ("Periscopes") | none | `[SENSORS] PeriscopeBlurSpeed` (knots; OAE 5.0, GWX 4.5; `hsie.ini` `Val18`) |
| `air` (`supplies::AirModel`) | the air aboard ("Supplies") | CO2, 40 h | `[AIR] OxygenModel`, `RenewableFactor`, `BottledFactor` (OAE oxygen, 3.5, 1; GWX oxygen, 2, 2.5; mod-pack documentation) |
| `night_visibility` | every visual range × (1 − (1 − value) × (1 − daylight)), for every observer: the player's lookouts and the enemy's (the owner's choice, 2026-12-12) | 1 | `[SENSORS] NightVisibility` (OAE and GWX 0.5; `hsie.ini` `Val2`) |

Per pack: `notes/content/oae-behaviour.md`, `gwx-behaviour.md`. Tests: `tuning.rs` unit
tests, `tests/tuning.rs`.

## Supplies

Module `supplies` (`src/crates/opensh-sim/src/supplies/`; one tick after the TDC, before
the crew). Fuel, compressed (HP) air and the air the crew breathes, for every submarine.
Everything starts full; `supplies::replenish` fills fuel, HP air, the oxygen bottles and the
battery and vents the boat (a base or a supply ship; nothing calls it at sea yet: OpenSH has
no docking or U-tanker resupply, and a career patrol ends in base and the next starts full).
Each realism switch off makes its supply unlimited (`GameplaySettings.cfg`; the `[Normal]`
preset limits only O2 of the three). Data and sources: `notes/content/rules-supplies.md`.

**Fuel** (`supplies::fuel`; `Realism::limited_fuel`). While the diesels run (surfaced on
diesels, or on the snorkel) the tank loses `(u / u_ref)^k / t_ref` per second, the battery
model's form: `u_ref` and the range `R_ref` of the boat's `Ranges.Surfaced` (*data*, the
`.sim`; one point per boat, 12 kt in every set), `t_ref = R_ref / u_ref`, `u` the engine
output as a speed (throttle × surfaced flank; on the snorkel the surfaced speed of the same
share of the motors' power, `V_s·(u/V_e)·∛(P_e/P_d)`), so the data's range at its speed
comes out exactly and the range at `u` is `R_ref·(u/u_ref)^(1−k)`. `k` = 2.47
(*historical*: the Type VIIC's 8 500 nm at 10 kt against the data's 6 500 nm at 12 kt).
VIIC (`real_supplies_viic_fuel_range`): stock 6 500 nm at 12 kt, 8 498 at 10, about 3 900 at
flank; OAE 7 830 / 10 237 nm; GWX 9 713 / 12 698 nm. A diesel charging the battery
(battery below full) burns 0.7 × the 12-kt rate on top (*guess*). Since the output, not the
speed made good, sets the burn, a head sea shortens the range. Dry tanks: no diesels, the
motors drive the surfaced hull on the battery (as when diving, `surfaced_motor_speed`), no
snorkel, no charging. Classes without `Ranges` in their `.sim` (OAE and GWX IIB, VIIC/41,
XIV, XXIII) never run dry. A damaged fuel tank (`Basic.cfg` slot `FuelTank`, equipment
health from "Damage control") leaks (1 − health) × 5 % of the tanks per hour
(`FUEL_LEAK_RATE`, *guess*).

**Compressed air** (`Realism::limited_compressed_air`). The store is the physics row's share
(`PhysicsState::air`; capacity: "Physics", vertical plane, *historical* 800 m³ free air on a
VIIC). Used by blowing the main tanks (physics, Boyle: more at depth; a stopped VIIC blowing
up from 50 m used 29 % of the bank in `tests/supplies.rs`), blowing the dive (negative)
tank (physics: its volume, `NEGATIVE_SHARE` of the mass, at the depth's pressure, on the
same free-air scale: about 1 % of a VIIC's bank at 20 m), each torpedo launch 1 % and each
diesel start 0.5 % of the capacity (*guesses*; the OAE manual names the three uses, no
amounts). The compressors refill it at 2 m³/min free air (*historical*) surfaced and on the
snorkel, × the compressor's health (`Basic.cfg` slot `Compressor`;
`supplies::compressor_health`); a damaged compressor also loses (1 − health) × 2 % of the
capacity per hour (`AIR_LEAK_RATE`, *guess*). Empty: neither the main tanks nor the dive
tank can be blown (a stopped boat stays down; she can still rise on the planes under way,
and the diesel exhaust finishes on the surface). Off: nothing is used.

**Breathing air** (`supplies::atmosphere`; `Realism::limited_o2`; `Tuning::air`, ADR 0019
step 3, no data). Submerged and not snorkelling the crew fouls the air at a rate `load` =
(men aboard / 50) / (submerged mass / 865 t) (the crew uses it, the hull's volume holds it;
the reference is the stock VIIC with 50 men, *guess*; a boat without a crew model counts
as the reference crew), × 1.25 while torpedoes are reloaded, × 1.25 while the crew repairs
or fights flooding, × 0.75 under silent running (*guesses*; the packs' documents give the
directions only). Surfaced or on the snorkel the boat is vented in 15 min (*guess*; mod-pack
documentation, clean-room rewrite, `gwx/stock-1.4-readme`: the stock patch made the snorkel renew
the air).
- **Stock (CO2)**: the CO2 level rises to 1 (the limit) in 40 h × `1/load` (mod-pack
  documentation, clean-room rewrite, `gwx/kc-manual`, about the stock game; to observe). The
  type-39 dial (`Dials.cfg` "CO2 level", 0..1) shows the level.
- **OAE and GWX (oxygen)**: 21 % falls to 17 % in 6 h × the renewable factor × `1/load`
  (the documents' "about 5–7 h" at factor 1), then the engineer opens the bottles, which
  hold 17 % for 50 h × the bottled factor × `1/load` (the documents: 30–100 h by boat type;
  50 h for the VIIC a *guess*) and are never refilled at sea; then the oxygen falls on at
  the renewable rate (floor 8 %). Factors (profile `[AIR]`): OAE 3.5 / 1 (21 h, 50 h), GWX
  2 / 2.5 (12 h, 125 h). Surfacing restores 21 %, not the bottles. The type-39 dial shows
  the bottled oxygen used (0 = full; GWX names it "O2 level" and runs it backwards,
  `RealVal=1,0`; *Likely*).
- **Effects** (*guesses*, `open-values.md`): distress 0 → 1 from CO2 0.75 → 1 or oxygen
  17 % → 13 %: every man aboard tires faster by 0.5 × distress of his fatigue span per hour
  (efficiency falls with fatigue, "Crew"); from distress 1 each man collapses with 2 % ×
  distress per hour, a collapse costing a quarter of his hit points (four kill).

Views: `PlayerView::supplies` (`SuppliesView`: fuel, HP air share, the air model and the
air (CO2, oxygen percent, bottles left), the type-39 dial value, distress, the range left
at the current output, the reported air reserve `oxygen_reserve` (stock 1 − CO2, the packs
the bottles left), `on_bottles` (the packs' breathing apparatus in use), the fuel tank's and
the compressor's health). The HUD's fuel (type 34),
compressed-air (type 35, the share on the dial's own kg/cm² scale: stock and OAE 0–200,
GWX 0–205) and type-39 dials and the command room's gauges show them
(`opensh/src/game_hud.rs`, `interior.rs`).

Tests: `supplies` unit tests (fuel law, timelines, breathing rate, torpedo air);
`tests/supplies.rs` (range at 12 and 10 kt, switches off, charging, dry tanks, blowing with
and without air, compressor refill surfaced and snorkelling, diesel start, stock CO2, the
packs' timelines, foul-air fatigue and losses); real data `real_supplies_viic_fuel_range`
(opensh-sim) and `real_supplies_*` (opensh: each set's air model and timelines with the
VIIC's roster crew).

**Engineer's reports** (`opensh/src/events.rs`, `speech.rs`; text only, the data has no
voice lines for them). Unasked, the chief reports fuel, HP air and the air reserve passing
50, 25 and 10 % downwards and empty (*our choice*; the OAE manual: half and critical
fuel), with the data's strings 4418–4425 ("Diesel fuel reserve down to %d%%", "Oxygen down
to %d%%", OAE "Resource balance of breathing cartridges %d%%", "Compressed air down to
%d%%" and the "out of" lines). Asked (`EventLog::engineer_report` with `SupplyReport`, the
chief's "Fuel Level", "CO2 Level" and "Compressed Air Level" menu entries 2819, 2821,
2822): fuel with "Range:" (string 113) in nautical miles at the current speed, "Oxygen
reserve %d%%" (4430) and "Compressed air reserve %d%%" (4431). Not yet bound to a key or a
station page.

Open: no docking or U-tanker resupply (the packs' 30 % top-up); the fuel range of a boat
carrying the snorkel equals its surfaced law; the engineer's report commands are not bound
to keys or the chief's station page.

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
With the weapons page's "Auto Loading" switch on (the start: the original reloads by
itself at the default settings, observed) a fired tube reloads from its own room's store,
taking the torpedo in the **last filled place** whatever its type (so the bow room's extra
places empty first; observed by an agent playing the original stock game, 2026-12-12; see
"Stores and moves"); with it off the tube stays empty until the player drags a torpedo in. A
reload takes
`load_time` *(data)* × 60 s *(fitted: stock 1.32 → 79 s with a fresh crew, the large late boat's 0.35
→ 21 s)* at the torpedo room's crew level, and 6 times as long with `RealisticReload` on
(`weapons::REALISTIC_RELOAD_FACTOR`). The room's speed by efficiency level is
`EfficiencyLevel::reload_speed`: High 1, Normal 2/3, Minimal 1/3, None 0 (nobody in the
room: no reload). So the stock medium boat reloads a tube in 120 s at a Normal crew with the
switch off (*observation*, `notes/observed/sinking.md`: two tubes fired together reported
ready after about 2 and 4 min; the anchor) and in about 8 min fresh, 12 min Normal, 24 min
Minimal with it on (the owner, 2026-12-12, from play: fresh about 8 min, a tired room about
12, a badly undermanned one about 24; the large late boat about 3.5 min). Fatigue and a
short crew lower the level (the men's effect, `1 − CoefFatigue·fatigue` each, against the
`[COMPARTMENT]` thresholds, see "Crew"), so they lengthen the reload. Each room reloads one
tube at a time, oldest first, and the bow and stern rooms work at the same time (observed
with the switch off; confirmed for the switch on by the owner, 2026-12-12, from play);
`TubeView::reload_seconds` includes the wait.

**Stores and moves** (`weapons::stores`; `Command::Weapons(WeaponsCommand)`). Each store is
a row of places from the `Basic.cfg` counts (`StoreSlots`: `ForeResIntern`, `ForeResExtra`,
`AftResIntern`, `ForeResExtern`, `AftResExtern`, *data*); the bow room's extra places
(`ForeResExtra`, the page's red "Extra Reserves": torpedoes under the forward room's floor
plates) are the **last places of the bow room's store**, loaded like the others (same reload
time and crew); the yearly entries fill them too (stock: 2 on the VII and IX types, 0 on
the II and XXI). Observed by an agent playing the original stock game (2026-12-12): a tube
reloaded by itself takes the last filled place; a torpedo pulled out of a tube goes to the
**first free place** (normal racks before the red ones); red places get no special
treatment on the page. `WeaponsCommand::AutoLoading(bool)` sets the switch (on: empty tubes
start reloading at once). `WeaponsCommand::Move { from, to }` (`StorePlace`: tube, bow/stern
store, bow/stern deck group, and the index) is a drag (`move_torpedo`); a refusal emits
`TorpedoMoveRefused { unit, reason }` (`TransferRefusal`; the game says "Transfer not
possible!", string 721, except for a drop on a loaded tube, which just springs back).
Rules (the owner, 2026-12-12, from play, and the observation above):
- **In port** (`stores::set_in_port`): anything, at once (not set by the game yet: the sim
  has no port state).
- **Same room, at sea**, also submerged: store → empty tube and tube → tube take one reload
  time in the room's queue (one tube at a time per room); tube → store (unloading, to swap a
  type) takes one reload time and is refused while the tube is at work (`Busy`) or the store
  has no place left (`NoRoom`; places promised to torpedoes on their way count as taken);
  store ↔ store places swap **at once**, red and normal alike, even during an attack; a drop
  on a loaded or working tube is refused (`Occupied`).
- **Bow ↔ stern**: never at sea (`OtherRoom`), the deck groups included (each group serves
  its own room).
- **Deck containers** ↔ their room's store (a container torpedo comes below whenever the
  room has a free place, a red one included; a store torpedo goes up to a free container):
  only surfaced (`NotSurfaced`), with no hostile ship, aircraft or surfaced boat held within
  `DECK_WORK_ENEMY_RANGE` *(guess 10 km)* (`EnemyNear`) and in a reasonable sea (`RoughSea`:
  the wind above the boat's `StormConditions` wind, see "Guns"; without that data a
  significant wave height above `TRANSFER_MAX_WAVE_HEIGHT`, *guess 1 m*). Whether weather
  blocks the move or only the crew's will is not known; OpenSH refuses and pauses. One torpedo
  at a time per boat (`Busy`), taking the transfer time of `weapons::load`
  (`xfer_time` *(data: 6.6 on every boat)* × 60 s = 6.6 min, 40 min with `RealisticReload`: the
  owner, 2026-12-12, from play: about 6½ and 40 min; at the normal rate whatever the crew,
  *guess*); the work pauses while deck work is not
  allowed. Containers never go straight into a tube or among
  themselves (`NotAllowed`). `weapons::start_transfer(state, unit, stern)` moves the first
  container torpedo of a group (API kept for tests).
Snapshot: `StoresView` (places as `Option<type index>`, `fore_extra`, `auto_loading`,
`transfer`). Tests: `tests/weapons.rs` `deck_transfer_*`, `auto_loading_*`, `moves_*`,
`a_refused_move_is_reported`, `deck_containers_*`; real data `tests/real_weapons_page.rs`.

**Fire.** `Command::Fire` succeeds if the tube is loaded and the boat's keel depth ≤
`TorpLaunchMaxDepth` (VIIC 20 m). The torpedo is spawned (kind `Torpedo`, its class added
to `SimState::classes` at the first shot) at the bow (stern) end of the hull, 3 m below the
boat's reference point *(guess)*, heading along the boat (stern tubes: reversed), and runs
at the set speed. The gyro angle (course − launch heading; for a stern tube measured from
the reversed heading, so a stern shot at a target ahead needs nearly 180° and ends on the
reversed heading ± the limit) is clamped to ±`max_turn_angle` *(data)*;
the depth setting to 3..25 m (manual: 3 m minimum running depth, 0-25 m dial). Events:
`TorpedoFired`.

**Run.** Per tick in 4 fixed sub-steps: turn toward the gyro course at `speed / 35 m`
*(observed turn radius: a 75° gyro angle turned within about 3 s at 30 kn on a small arc
close to the boat, by an agent playing the original stock game (2026-12-13),
`notes/observed/torpedo-camera.md`; the data has no torpedo turn rate; was a 100 m guess)*,
change depth at most along `max_dive_angle`, move along the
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
the gyro circle (`TURN_RADIUS`, 35 m, observed) in the programmed direction.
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

**Tube doors.** Each tube has an outer door (`weapons::Door { open, travel, hold }`,
saved with the tube): `travel` 0 shut .. 1 open moves at 1 / `DOOR_SECONDS` (5 s, *data*:
the model's door clip, `notes/formats/dat.md`) towards open while the door is ordered open
or held. `WeaponsCommand::TubeDoor { tube, open }` (the attack panel's `Q` / `W`, every tube
of the salvo selection at once: the owner, 2026-12-13, screenshots) orders it; an open order
for a tube being reloaded is ignored. A shot does not wait for the door (`auto_open` is true
in every set's data; the launch is not delayed): it orders the door open and holds it for
`EJECT_SECONDS` (1.2 s, *data* `eject_time`). A reload shuts it (`open` cleared); the
shutting takes the same 5 s *(guess: the clip played back)*. `UnitView::tube_doors` carries
the shares (`Launcher::doors`) for the model's doors.

**Launch depth.** With the keel below the class's `TorpLaunchMaxDepth`
(`depths.torpedo_launch`, *data*: II 16 m, VII and IX 20 m, XXI 50 m) a shot and an order to
open a door are refused: `SimEventKind::OrderRefused { reason: CrewRefusal::TooDeepToLaunch }`,
the weapons officer's "Too deep to launch torpedoes, sir!" (`en_menu.txt` 4527) with his
voiced clip (the owner, 2026-12-13, screenshot). Shutting is always allowed; a torpedo's
running depth is its own setting.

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
  the explosion's charge, so it breaks ships up to about 32 000 t, and a ship with keel data
  by her keel: 450 effect units at the keel box, `damage::keel`). A contact still fires
  the impact part.
- *Failures* with a mission date (`WeaponsConfig::date`, `YYYYMMDD`; `None` = no dated
  failures). The stock data has the `DudTorpedoes` switch but no rates, angle limits or
  sea-state sensitivity, so the model is the owner's (2026-12-12): no special 1939-41
  penalty; early torpedoes stay unreliable until 1943-07-01, then improve in one step. With
  the switch **off** the failure rates are a quarter (`OPTION_OFF_SCALE`,
  `Reliability::scaled`); depth error and circular runs are unchanged. Rolled at launch from
  the seed, the tick and the torpedo (`launch_faults`, `Faults`), per period
  (`reliability::reliability(date, propulsion)`):

  | Rate | Before 1943-07-01 | From 1943-07-01 | Source |
  |---|---|---|---|
  | Impact, hit within 40 degrees of square | 1/100 | 1/100 | owner |
  | Impact, 40-70 degrees off square | 1/3 | 1/20 | owner |
  | Impact, more than 70 degrees off square | always (bounces) | always | owner |
  | Magnetic premature, calm sea | 2 % | 1 % | owner: "rarely" *(figure guess)* |
  | Magnetic premature, heavy sea (H_s of 5 m and more) | 50 % | 10 % | owner: "a good share", "far steadier" *(figures guess)*; linear between |
  | Magnetic fails to sense | 10 % | 5 % | *guess* |
  | Depth error | +1.8 m: electric to 1942-02-09, steam to 1940-08-01 | none | history [C], [W] |

  `impact_dud_chance(square, middle, angle)` bands by the angle off square (90 degrees minus
  the track-to-hull angle); `premature_chance(r, H_s)` interpolates calm to heavy sea. A
  premature fires uniformly between the arming distance and the solution's run
  (`TorpedoPremature` + `Explosion` at the torpedo, which still damages a ship close by). The depth error adds to
  the set depth (so a G7e set at draught + 1.5 m passes under the magnetic range until
  1942: the historical "running deep"). A circular runner (0.5 % per shot *(guess)*) turns
  at its full rate from 75 m of run (`TorpedoCircling`) and can hit the boat that fired it
  once armed. `WeaponsConfig::dud_chance` adds a flat dud chance on top (tests, mods).
  A data set's own rates (`Tuning::torpedo.failure_periods`, profile key
  `[TORPEDOES] FailurePeriods`; OAE: 20/35 %, from July 1940 10/20 %, from July 1942 5/10 % (the pack's patch settings file, owner, 2026-12-12; the patch's own defaults 25/15, 10/10, 3/2 are GWX's optional values),
  mod-pack documentation (clean-room rewrite, `oae/hsie-patch-v16b1`)) replace the impact-dud and magnetic-failure columns
  (`dated_reliability`; they replace the middle impact band and the sense failure, the
  quarter applies after). With `WaveDepthFailure` (OAE) a torpedo set shallower than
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
35 m, observed) onto its course and runs straight; the course meeting a target on constant course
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
| Break | Ships without keel data (below): the hull girder breaks at damage ≥ hit points, on a contact hit rolling below 0.05 *(data: magazine, boiler, keel)*, or on a contact hit within 0.15 L of midships of a ship under 120 m past half its hit points *(guess; history: small escorts broke in two)*. A broken hull opens every bulkhead to 0.3 of its area and a hole of 0.3 × B × T at the break, at the keel *(guess)*. |
| Keel (`damage::keel`) | A ship whose model carries keel boxes breaks on a contact hit they cannot take *(data, observed)*. The keel zones are the `Zones.cfg` sections with `Category=Keel` (`KeelTable`: `HitPoints`, `Multiplier`, `Critical Chance`); the boxes are the `.zon` boxes of those zone ids, placed through the `.dat` node tree (on the root hull node, often also on the hidden halves `<hull>_F` / `<hull>_B`). A hit's strain on a box = effect at the box (the explosion falloff from the box, in effect units: one stock torpedo = 150 = charge 2000) × multiplier / hit points; the strains of a box's hits add up (`KeelState::load`: the zone's `HitPoints` are a pool, *data reading, Likely*) and a total ≥ 1 on any box breaks the keel (stock `NKeel` 120 hp × 5: one torpedo breaks a C2 within about 28 m of midships, not at its ends). Contact hits (a magnetic detonation under the keel is one, at 3 × the warhead, "Weapons") and cargo explosions inside the ship (`fire`, from the exploding zone's centre with its strength) load the keel. Such a ship breaks only by her keel or the critical roll: the hull's hit points, the short-hull rule and fire damage no longer break her *(data over the guesses; owner input, the owner, 2026-12-12, from play: in the packs one torpedo amidships rarely breaks a medium merchant)*. The ship is lost (`Sunk`, mode **break**) 2 s later (`BREAK_LOSS_DELAY`), whatever its flooding. A ship with both hull halves (`KeelData::sections`: each half's z span from its mesh bounds, the break at their meeting) has its sections drawn by the renderer ("Sinking ships" in `rendering.md`): its body stays level at its float height for 60 s (`SECTIONS_GONE`) and then goes down. The break starts fires (intensity 0.8) in every burn zone within 15 m of the hit: fuel zones (bunkers, oil cargo) as oil fires, the rest big, and a ship with any fuel zone spills burning oil on the sea at the break (`fire::break_fires`) *(guesses, after the same observation: fire and smoke on the break, then a fire on the water beside the sinking sections that outlasted them)*. Loaded per model at mission load (`keel::equip`, `equip_units`); `KeelState::of`, `has_sections`. Armour level ignored. |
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
and goes down by flooding. Owner input (the owner, 2026-12-12, from play; ranks above
guesses, below data): in the packs a single torpedo amidships rarely breaks a medium
merchant; she lists, settles and goes down slowly, often over many minutes, sometimes needing
a second torpedo; breaking her back mostly comes from a magnetic shot under the keel or a hit
that sets off cargo or ammunition. Per set (`tests/real_breakup.rs`,
`real_breakup_contact_against_magnetic`: merchant classes with keel boxes, one torpedo
amidships on contact 4 m down at the side against one 1.5 m under the keel):

| Set | Classes | Break on contact | Break under the keel | Medium (4000–12 000 t) on contact |
|---|---:|---:|---:|---:|
| Stock | 13 | 11 (85 %) | 13 (100 %) | 3 of 3 |
| OAE | 103 | 26 (25 %) | 101 (98 %) | 1 of 39 |
| GWX | 65 | 2 (3 %) | 64 (98 %) | 0 of 15 |

The C2 through the whole damage path (`real_breakup_c2_contact_cargo_magnetic`, 6 seeds,
120 s): stock breaks on contact every time; OAE and GWX never with freight; with ammunition
aboard (`CargoInt` 1) the hit hold cooks off every time (`AmmoForceMultiplyer` 1.5, *data*)
and its blast adds 0.67 (OAE) or 0.42 (GWX) of the keel's hit points to the torpedo's: OAE's
C2 breaks 6 of 6, GWX's 1 of 6 (the critical roll); under the keel all three break 6 of 6.
The data has no under-keel multiplier (the torpedo `.sim`'s `under_explosion` is an effect
link only), so `UNDER_KEEL_FACTOR` 3 stays a *guess*. A pack C2 hit once amidships with
freight (`real_breakup_pack_c2_settles_slowly`) lists 5–7° to the hit side within a minute
and settles slowly: OAE sinkage 1.7 m at 1 min, 2.3 m at 5, 2.5 m at 10, lost (founder)
after 16.6 min; GWX 1.7, 2.4, 2.5, 2.9 m at 1, 5, 10, 20 min, lost after 23.7 min. Not
observed in the original.

**Submarines** (unchanged model):

| Step | Rule |
|------|------|
| Hull | Displaced volume V = mass / 1.025 t/m³. Reserve buoyancy R = 0.12 V *(guess)*. Hit points 12 × (tonnes)^(2/3) (VIIC ≈ 1100) *(guess; `notes/history/asw.md`: the hull failed only within 3–6 m of a charge)*. Height: the tower top above the waterline from the model (`SubmarineParams::tower_height`, stock VIIC 5.72 m *(data)*; without a model 4.7 m *(historical: VIIC)*). Breach inflow 6 m³/s per 2000 charge at the hit's depth *(guess)* into the compartments the opening overlaps, kept as a breach the crew cannot seal (it scales with depth like leaks, "Damage control"); loss when the flooded volume reaches R. Not posed while alive (physics owns them). |
| Heavy boat | A dived submarine's depth rate loses 0.5 m/s × (flooded / R) × main-tank flood state *(guess)*: it settles below an ordered depth (40 % of R: 1.9 m deeper at slow) and surfaces later (blowing the tanks carries the water while R lasts: 99 s vs 87 s from 40 m). |
| Scripting | `set_system_health`, `set_equipment_health`, `set_compartment_damage`, `add_leak`, `add_breach`, `add_water`, `reserve_buoyancy` for scenario scripts and tests. |
| Boat compartments | Submarines get the 8 compartments of `Zones.cfg` (stern torpedo room, electric motors, diesels, aft quarters, control room, radio room, forward quarters, bow torpedo room; `damage::BOAT_COMPARTMENTS`), equal length, capacity weighted by each zone's `Flotability` *(data)*. Each boat takes its set's `HitPoints`, `Flotability` and `FloodingTime` of those sections with its equipment (`equipment::compartment_zones`, `BoatEquipment::compartments`, `DamageState::compartment_zones`) *(data: stock 200 hit points each; OAE and GWX 400 (control room, radio room, bow room, both engine rooms) and 450 (both quarters, stern room), flotability 20–35, flooding 80–140 s; `Armor Level` -1, no armour, in all three)*; a boat without loaded data keeps the stock values. |
| Shock (depth charges) | The damage of a depth charge comes from its damage record alone (`AmmoDamageInfo` of the library's damage-zone file, read by `AswLibrary::load` and `AirLibrary::load`; *data*: stock ship charge effect 170–230, `MinRadius` 4.5 m, `MaxRadius` 40 m; OAE 85–260 (`MinRadius` 6, `MaxRadius` 40) and 95–320 (8, 50); GWX's ship charges as stock; air charges stock 100–200 (1, 25), OAE as its ship charges, GWX 100–200 (1, 30) and the Japanese 170–220 (15, 25)); each charge rolls its effect uniformly in the record (`asw::Detonation`). On a boat (`damage::boat_depth_charge_damage`): effect × 4 hit points (`HULL_POINT_HIT_POINTS`: the stock VIIC's 250-point hull is about 1000 of ours) within `MinRadius` of the hull box, falling linearly to nothing at `MinRadius` + 0.183 × (`MaxRadius` − `MinRadius`) (`DC_DAMAGE_EDGE`), the same at any depth. The 0.183 is fitted on the stock charge to the owner, 2026-12-12 (a charge within about 4–5 m takes about 170–230 points off a hull of about 250, two lose the boat; at 8–10 m it barely gets through the plating, beyond about 11 m nothing; close misses add up for good; a dozen at 20 m leave the boat untouched, three at 8 m finish it): 11.0 m on stock, OAE 12.2 m and 15.7 m. The impulse (`explosion_impulse`) does no damage: it only jolts the boat (below). Damage adds to the hull and is never restored at sea; the compartments take their share by their distance ("Shock spread"), the equipment in and over them the same. Ships: effect × 2000 / 150 charge units (the shells' scale) with the explosion falloff below, nothing beyond `explosion_range`. |
| Jolt (depth charges) | A charge within its `explosion_range` of a boat jolts it (`asw::jolt_boats`): strength impulse / 1000 × (1 − d / range)² (*data* impulse: stock 1000, OAE ship charges 500 and air 200, GWX 750–1000 and 1500), a lurch of 4° roll away from the blast side, 2° pitch and 0.6 m/s heave away from it at full strength, then two smaller kicks after 0.6 s (0.4 of it) and 1.5 s (0.2) (the owner, 2026-12-12: the boat lurches, then a couple of smaller kicks a moment later; sizes and delays *guesses*). Physics lets roll, pitch and vertical speed lag back. `AswState::jolt(unit, tick)` gives the shake (0..1, fading over 1 s) for the camera and the interior. Test `the_impulse_only_jolts`: 7 m from the hull, impulse 1000 and 500 do the same damage (integrity 0.455), the lurch 3.5° and 1.7° of roll; 15 m from the hull no damage, still a 2° lurch. |
| Shells | A shell below the waterline hits the compartment (and its equipment) with its charge and the bridge and guns over it with 0.1 of it; above the waterline the casing takes 0.1 and the bridge, guns and snorkel over it the full charge *(guess)*. Fire damages the compartment and the equipment inside. Shell hits on the player's or another boat follow the softer rule in "Guns", "Hits" (`boat_shell_hit`). |
| Holes (flooding) | The original's rule (the owner, 2026-12-13; *data*: `Zones.cfg` `Critic Flotation`, `FloodingTime`, `Flotability` per compartment): a blast under water (depth charge, mine) holes every compartment it damages by the damage it does there (`Row::open_to_sea`; on a dived boat every hit counts as at the waterline); water comes in once the holed share passes the zone's `Critic Flotation` (stock 0.1–0.3, packs 0.01–0.03), never into a compartment of `Flotability` 0, at holed share × the compartment's volume / its `FloodingTime` (a whole hole fills it in `FloodingTime`, 10 % in ten times that; `Row::hole_inflow`), the same at any depth (the owner, 2026-12-13: flooding does not get faster with depth), until the compartment is full; `Leak` when a compartment starts taking water. The structure repair closes the hole with the damage (`hole` never above `zone_damage`); below `Critic Flotation` the water stops (`LeakStopped`). A compartment at its hit points floods regardless (`Compartments`). Shared with the shell path (`shell_hole`): `Row::open_to_sea`, `hole_share`, `hole_inflow`, `sea_inflow` (all inflow of a compartment). Scripted leaks (`add_leak`) still decay by the crew's sealing ("Damage control"). Before 2026-12-13 a shock opened a leak of 0.05 m³/s per 1000 charge units *(guess)* that the crew sealed: pack mines left the boat at 0.65 and afloat. `pumping(id)`. |
| Shock spread | The owner, 2026-12-13: a charge or mine damages every compartment by the distance from the blast to that compartment's nearest part (`compartment_distances`: eight equal lengths along the hull box, stern first, *guess* for the boxes), with the record's effect × the hull's taper (`depth_charge_fall`: full within `MinRadius`, linear to nothing at `MinRadius` + 0.183 × (`MaxRadius` − `MinRadius`); the owner's "steadily out to `MaxRadius`" is not used because it would put a 20 m charge at more than half a compartment, against his "a dozen at 20 m do nothing") against its own `HitPoints`: share 0.5 × effect × fall / `HitPoints` (`SHOCK_ZONE_SHARE`, *guess*: the owner's stock rule `depth_charges_by_distance` holds for 0.4–0.6 and fails at 0.8). The hull keeps its own share (`boat_depth_charge_damage`). Before 2026-12-13 the nearest compartment took the hull's share and its two neighbours half. |
| Compartments | Compartment damage ≥ 2.5 × its `Zones.cfg` hit points (stock 200 → 500, packs 400–450 → 1000–1125) destroys it: it floods in its `FloodingTime` (stock 120 s, packs 80–140 s) *(data)*, `CompartmentDestroyed` *(manual: a destroyed pressure-hull compartment loses the boat)*; the flooding exceeds the reserve buoyancy and the boat is lost. |
| Equipment | Each boat carries the equipment of its `Basic.cfg` `[SUBMARINEn]` section (`damage::equipment`: slot, location, zone, `TimeRecovery` (kept, not used for repair times)), with `Zones.cfg` hit points × 2.5 and `Destructible` *(data × guess)*; until the game loads it (`damage::load_equipment`, from `crew::load_player_crew`) a boat has the stock Type VII table (`BoatEquipment::type_vii`). Items in the pressure hull sit in their compartment; the bridge's (periscopes, antennas) and the flak's over the control room, the deck gun's and the snorkel over the forward quarters *(guess)*. An item at its hit points is destroyed if `Destructible` (tubes, rudders, deck gun; not repairable at sea), else not working. `EquipmentDamaged { slot, status, health }` on each status change (functional, damaged, not working ≤ 30 % health, destroyed; strings 556–559). |
| Systems | 12 aggregate systems (`damage::BoatSystem`: hydrophone, sonar, diesels, electric motors, batteries, pumps, bow and stern planes, rudder, propellers, bow and stern tubes) read the mean working health of their items (an item at ≤ 30 % or destroyed counts 0; `equipment::system_of`); `SystemDamaged { health }` once per system hit. `system_health(id, system)` 0..1; hydrophone and sonar health scale their ranges. |
| Crush depth | `crush_depth` (where the sea starts to wear the hull) = `MaxDepth` *(data)* × (0.8 − 0.77 × hull damage share); below it the hull loses 0.017 × (excess / `MaxDepth`)^1.7 of its hit points per second, gradual wear until the hull is gone, then the boat is lost at once (broken hull); `CrushDepth` every 10 s. Fitted to the owner, 2026-12-12 (stock VIIC, `MaxDepth` 300 m, rated 150 m): no damage until about 240 m; at about 80 % hull from about 195 m (model 194 m), at half hull about 125 m (125 m); holding 300 m she lasts 3½–4 min (225 s), 350 m about 2 min (121 s) (`tests/pressure.rs`). Classes and data sets scale with their `MaxDepth` (OAE VIIC 280 m → 224 m). Confirmed by the owner, 2026-12-13 (keep it): the boat cfg's `CrashDepth` (stock 70 m, packs 80 m) is only the crash-dive order's target and does nothing to the hull, and the `Crash Depth` keys in `Zones.cfg` belong to surface ships' flooding zones, not the boat's compartments (`notes/observed/hazards.md`). The depth of the crew's "critical depth" / "too deep" calls is not in the data (the message tables give priorities only): 0.9 × and 1 × the crush depth *(guess)*. |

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
| Who works | Each location's own crew (crew compartment of the same id) at its strength `Crew::strength`: the men's effect now (fatigue, morale, wounds, deaths, moves) over that of the men placed there at the start, fresh and healthy (a compartment nobody manned at the start: over its slots of unit-effect men; 1 without a crew model). The work speed is in proportion (the owner, 2026-12-12): two thirds of the crew ≈ ×1.5 time, a third ≈ ×3, unmanned: no repair. The damage-control team (crew compartment 11) adds `TEAM_BONUS` (1, *guess*) × its strength where it works (the stock rosters place nobody in it, so by default only the compartment crews repair; observed by an agent playing the original stock game, 2026-12-12: the team box held one icon and stayed empty). Leak sealing keeps its own rates (below). Nobody works while rigged for silent running (manual) unless the crew pumps anyway (`physics::PhysicsState::pumps_anyway`), outside the pressure hull while submerged, in a destroyed compartment or one ≥ 90 % flooded *(guess)*. |
| The team's place | The player's order (`CrewCommand::Repair(Some(location))`) while work waits there; else the most urgent reachable place: leaks first, then structure beyond 30 % damage, then equipment beyond 30 % (or not working), then the rest by damage. `RepairTeamMoved`. Refusals: `Submerged` for the bridge, deck gun and flak under water (string 109), `NoCrewAvailable` without a live team member (string 504), `NotAccessible` for a place the boat lacks. `CrewCommand::Repair(None)` returns to automatic. |
| Leaks first | A location with a leak only seals it: the leak decays with time constant 600 s / the best worker's rate (the team's efficiency, or the local crew at 0.5 × its efficiency factor) *(guess; Normal team: 0.1 m³/s sealed in 5526 s)*, `LeakStopped` below 10⁻⁵ m³/s; the same in every set and with either realism setting. Breaches (torpedo and shell openings) are not sealed at sea. |
| Repairs | Then the structure, then the most damaged item, all at one basic pace (the owner, 2026-12-12): a full fresh compartment crew repairs damage share `d` to whole in `base_time(d)` = 150 s × d + 30 s × max(0, d − 0.7) (stock, realistic repair off: 15 s at 10 %, 45 s at 30 %, 105 s at 70 %, 150 s at 95 %, the owner's ~15 s / ~45 s / ~1¾ min / ~2½ min exactly; 159 s whole). The form: linear at 150 s per whole item, the last 30 % of a wrecked item 1.2 times slower; the four points fix nothing finer. Per tick the share falls by speed × dt / (pace × modifiers), pace 150 s (180 s beyond 70 %). Modifiers: (1) "Realistic repair time" (realism option, strings 2315/2345; off on Easy, on in the Normal, Hard and Realistic presets) × `Tuning::realistic_repair_factor` = 2 for every repair; (2) the crew's speed (above); (3) the team on top; (4) equipment only (not structure, not leaks) × `Tuning::equipment_repair_factor`: stock 1, OAE and GWX 60 from the pack's `hsie.ini` `Val1` (data), so a 10 % / 30 % / 70 % / 95 % item takes 15 min / 45 min / 1¾ h / 2½ h (realistic on: 30 min / 1½ h / 3½ h / 5 h). The item's `TimeRecovery` class (1–3, data) is not used for the time: the owner gives one pace for every repair (the class's meaning stays Likely, `rules-damage-zones.md`). Repairs run on game time (one tick of `DT`), so time compression speeds them up in real time. `CompartmentRepaired`, `EquipmentRepaired { slot }`. Destroyed items and compartments are not repaired at sea in any set: they wait for port. |
| Page clocks | A location's clock (`LocationView::repair_time`, the page data's "clock damage till 30 %") is the time until its leaks are sealed and its shown damage (the larger of structure and the mean of its equipment) is down to 30 %, the crew working in the order above; `LocationView::estimate` is what the page shows: rounded up to whole `Tuning::repair_estimate_step`s (OAE and GWX: one hour, so even a short job reads "01:00", `hh:mm`, mod-pack documentation (clean-room rewrite) and the owner, 2026-12-12); stock shows the time as it is (`mm:ss`, `h:mm:ss` from an hour). Flooding clocks are never rounded. `EquipmentView::repair_time` is an item's time to whole. |
| Pumps | The bilge pumps deliver 0.05 m³/s × pump health / (1 + keel / 150 m), nothing below 210 m (`PUMP_LIMIT_DEPTH`, the owner 2026-12-13: the pumps have a depth limit, a flooded boat must come shallower; no data value in any set, *estimate*: twice the history's 105 m head) *(guess; history: the VIIC main ballast pump 80 m³/h at the surface, 30 m³/h against 105 m head, which this curve gives with 63 m; the milder guess keeps `tests/asw.rs`' silent boat savable)*, from the fullest intact compartment, plus the trim pumps' share ("Physics"). Stopped while silent unless the boat must pump. Blowing the tanks is physics'. |
| Reports | `FloodingChanged { level }` when a compartment's flooding level rises (leaking, light ≥ 5 %, serious ≥ 30 %, critical ≥ 70 % *(guess)*; strings 570–574); `FloodingUncontrolled` when the inflow the crew cannot stop (breaches, destroyed compartments) exceeds what the pumps could remove at this depth (string 4518), again after it fell under 90 % of it. |

Numbers (`tests/damage_control.rs`, VIIC-sized stand-in, its three-man command room): the
main pump repaired from 10 / 30 / 70 / 95 % damage in 15 / 45 / 105 / 150 s with realistic
repair off and twice that with it on (page estimate and run agree); with the packs' factor
60 the pump at 30 % reads 45 min (1½ h realistic) while the command room's structure at
30 % still takes 45 s; one man dead ×1.5, two ×3, three: no repair; the full team sent
there halves the time and repairs in an empty room. A stock charge 22 m off a boat at
60 m opens one leak that the team seals in 4450 s (the local crew alone 8880 s); a breach
of 0.03 m³/s (at 50 m) is held by the pumps down to 67 m, at 30 m nothing stays, at 120 m
it is reported uncontrolled and the boat fills. On the data (`opensh/tests/it/real_repair.rs`,
the slice's VIIC and data crew, all three sets): the factor read from the data, the pump
at 30 % 45 s × factor, the command room's structure at 30 % 45 s in every set. History
has repairs at sea from hours (re-welding a seam, 3–4 h) to two days (tanks) and dock
work for batteries and structure (`notes/history/uboat-damage-and-losses.md`): the packs'
60-fold times come close to it, stock does not. The observed quick repairs (≤ 8–11 s at
the default realism, realistic repair on) fit damage of about 3 % on this curve; the
owner's 10 s at about 7 % is the same curve with realistic repair off
(`notes/observed/repair.md`). Still to observe: a timed repair of a known damage with
realistic repair on and off (`open-values.md`). Before tuning the quick repairs (17–55 s
in the shelling runs against about 10 s observed) compare like with like (the owner,
2026-12-12): the realism option "Realistic repair time" and the packs' `hsie.ini` repair
factor (`Val1`, 60) both stretch repairs a lot, so the observed run's settings must be
matched first.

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
| Burning oil | An oil fire on a zone holed below the waterline, on a flooding ship, or a keel break on a ship with any fuel zone (at the break, `break_fires`) spills burning oil: a patch at the waterline that spreads at 0.3 m/s to 0.4 × the ship's length, burns 90 s at full intensity and dies down over 150 s, out about 4 min after the spill (`OIL_BURN`, `OIL_FADE`, *open values*: observed only that it still burned about 80 s after the C2's loss, after her sections had gone, `notes/observed/sinking.md`; were 1 h and 10 min, far too long in play). A burning zone that goes under also spills, but oil from a ship whose patch still burns within its reach feeds that patch (one fire on the water per wreck, its clock not restarted). At most 64 patches. A sunk ship's hull fires go out as their zones go under (`a_sunk_ships_fires_and_burning_oil_end`). |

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

**Lifeboats and the crew leaving a sinking ship.** See "Hazards and aftermath" (survivors:
OAE and GWX only; stock has no lifeboat models).

Gaps: fires use no oxygen; a burning ship does not light up other ships near it; deck cargo (`CargoExt`) does not change the zones.

## Sensors

Module `sensors` (`src/crates/opensh-sim/src/sensors.rs`). Visual (lookouts, bridge,
periscope) below; hydrophone and active sonar in `sensors::acoustic` (next table); the
boats' radar, radar warning receivers and sonar decoys in `sensors::radar`, `::warning`,
`::decoy` ("Radar, warning receivers and decoys"). Constants: `VisualConfig::load(vfs)` reads `data/Cfg/Sim.cfg`
`[Visual]`, `Sensors.cfg` `Visual ...`, `Contacts.cfg` and the sensor libraries'
`Periscope` (`Sensors.dat`) and `AI_Visual` (`AI_Sensors.dat`) sets (defaults = stock);
`asw::equip` (the mission loader) applies it with the acoustic constants. Environment:
`SensorEnvironment { daylight 0..1, visibility m, sea_state 0..9 }` in
`state.sensors.environment` (default: day, 20 km, sea state 2); the daylight comes from the
mission's sky clock ("Daylight" below), the rest is set by the game.

| Step | Rule |
|------|------|
| Observers | Live ships (eye at 0.6 × mast *(guess)*, ≥ 5 m; mast from the cfg *(data)*) and submarines: surfaced (depth ≤ 0.5 m) bridge eye 5 m *(guess; historical VIIC tower top 4.7 m above the waterline agrees: notes/history/uboat-performance.md)*; submerged only through a raised periscope whose head clears the water, eye = the head's height (1 m fully raised at periscope depth, "Periscopes"), range capped at the `Periscope` set's `MaxRange` *(data: `Sensors.dat`, stock and OAE 6000 m, GWX 5000 m)*; otherwise blind. |
| Targets | Ships; submarines surfaced, or submerged by a tower breaking the waves or by their raised periscopes ("Periscopes"), whichever shows the larger area; torpedoes and wrecks below the surface are invisible. Silhouette: length × visible height (ships 0.4 × mast, boats 2.5 m *(guesses)*) side on, beam × height end on, blended by the `aspect` weight (0.9). AI observers (ships, aircraft, AI boats) do not see a target lower than the `AI_Visual` set's `MinHeight` *(data: `AI_Sensors.dat`, stock 0, OAE and GWX 0.1 m)*: a periscope head just breaking the surface. |
| Range | nominal 20 000 m (`Contacts.cfg` long range; no visual range in the data *(guess)*) × `range factor` 0.5 × √(area / `Enemy surface factor` 400 m²) (0.02..3) × (1 + `enemy speed` 0.2 × speed / 15 kt, ≤ 2) × (eye / 5 m)^(0.5 × `sensor height factor`) × fog (k = fog × family fog: blend to min(range, visibility)) × light (1 − k × (1 − daylight), k = 0.8; a ship or a surfaced boat is seen as by daylight 0.7, `SILHOUETTE_NIGHT_LIGHT`, but only out to 3 km, `SILHOUETTE_NIGHT_RANGE` (its outline against the night horizon), both fitted to the night escort observation, "Escorts at night"; beyond, the night's own light, raised by fires and star shells) × waves (1 − k × 0.5 × sea state / 9, k = 0.8); capped by the geometric horizon 3570 m × (√eye + √top). |
| Time | t = `Detection time` 0.5 s × (1 + range / (`Sensitivity` 0.01 × effective range)) (`Sim.cfg`: at sensitivity × range the time doubles; linear reading *(guess)*). Progress builds at 1/t per second while in range and fades out of range (a full progress in 60 s, `PROGRESS_FADE` *(guess)*: a periscope raised again soon is seen sooner); at 1 → `ContactGained`. |
| Keeping | A held contact stays while in range (re-evaluated every 5 ticks, "Performance"); out of range (or the observer blind) it is kept `Decay Time For Precise Sensor Contacts` (60 s) with its last position, then `ContactLost`; a dead observer loses its contacts at once. Within `Visual decay time` (200 s) after a loss, detection runs `already tracking modifier` (600) times faster. |
| Output | `contacts_of(observer)`: held contacts, true bearing and horizontal range (exact) to the last known position; `holds(observer, target)`. Deterministic, no randomness. |

History (`notes/history/visibility.md`): convoys were usually first sighted at 10–15 nm
(18–28 km); no allowed source gives single-ship, night or periscope sighting ranges, so the
nominal range stays the data's long contact range.

Numbers (stock values, small merchant 78 m stopped, broadside): effective range from a
surfaced boat's bridge 11.3 km by clear day (12.7 km at 9 kt), from the periscope 7.6 km
(capped at the data's 6 km);
detection at 4 km after 18 s. Clear moonless night (daylight 0.14 from the sky clock):
0.31 × the day range, 3.5 km; at full darkness (daylight 0) 2.3 km by the light, raised to
the 3 km hull outline (`SILHOUETTE_NIGHT_RANGE`); fog bounds it as by day. A surfaced boat
seen from that merchant: 7.3 km by day, 3 km (the outline) by a clear night.

To measure in the original: first-sighting range and delay of a merchant by day, dusk, night,
fog; periscope vs bridge; how long a contact stays on the map after it is out of sight;
detection of a surfaced boat by escorts. Open: whether the data's detection is
probabilistic per check (`already tracking modifier` reads as a probability multiplier);
the real visual range per sensor (`.sns` links `AI_Visual`/`Periscope`); moonlight and
the eye-height factor's form; the mods' crew-efficiency sensor weights (our crew factor
scales the visual range: `Lookouts`, see "Crew"). Combined weights are clamped to
0..1, so the mods' light factors (5.0) make full darkness (daylight 0) blind; the sky clock
gives a clear moonless night 0.14 and an overcast one 0.04 (below), so periscopes stay
faintly visible at night. Real-data check:
`real_sensors_visual_config` (stock equals the defaults; OAE/GWX values as in the notes).

### Daylight

Module `sensors::daylight` (`src/crates/opensh-sim/src/sensors/daylight.rs`). The simulation
computes the light itself: `SensorState::sky` holds a `SkyClock { start (Julian Day UT),
origin (mission frame), cloud_cover }`, set by the mission loader (`mission::sky_clock` in
`build_scenario`, so missions and campaign patrols, and in the slice scenarios) from the
mission's start time (taken as UTC, as for the sky), the frame's origin and the `Clouds` /
`Precip` levels. `daylight::update` runs first in every tick (before the AI, whose escorts
read the night) and, every 10 simulated seconds (counted from the tick, so deterministic),
sets `environment.daylight` from the sun and moon at the player's position (else the
origin): `opensh_core::astro::sky_state`, the call the renderer's sky makes (`opensh::sky`),
so picture and sensors share one sun. Every consumer reads that daylight: the visual range's
light term, `night_visibility` (`hsie.ini`), the hull silhouette floor, periscope heads,
torpedo wakes, burning ships' and star shells' light, the escorts' night tactics. Headless
and window runs agree by construction (both step the same state with `step`). Without a
clock (`sky = None`: hand-built states, tests) the daylight stays as set.

| Step | Rule |
|------|------|
| Sun | Horizontal illuminance on a clear day by the geometric sun elevation, log-linear between points *(approximate public figures)*: −18° 10⁻⁴ lux (nothing beyond the starlight), −12° 0.01, −6° 3, −0.8° (sunset) 400, 5° 6300, 10° 16 000, 20° 40 000, 30° 71 000, 60° 100 000, 90° 112 000 lux. |
| Moon | 0.25 lux at the zenith for a full moon *(public figure)* × the phase's brightness (magnitude 0.026 ψ + 4·10⁻⁹ ψ⁴ for the phase angle ψ°, a standard fit: a quarter moon about 0.09 of the full) × sin(elevation); nothing below the horizon. |
| Sky | Starlight and airglow 0.001 lux *(public figure)*. |
| Clouds | Cover from `Clouds` 0/1/2 = 0, 0.5, 1 and at least 0.85 with `Precip` (the renderer's reading); the deck passes 0.2 of the light *(guess)*: light × (1 − cover × 0.8). The cover follows the changing weather ("Weather"). |
| Daylight | (log₁₀ lux + 4) / 7, clamped to 0..1: 0.0001 lux (an overcast moonless night) = 0, 1000 lux (a dull day) = 1 *(guesses)*. Day under any sky 1; sunset 0.94; end of civil twilight 0.64; end of nautical twilight 0.29; clear moonless night 0.14, overcast 0.04; high full moon 0.48. |

Not modelled: per-observer light (one light for the scene; the sun moves a fraction of a
degree across it), the moon's glitter
path and the bright western sky silhouetting ships after sunset. Tests:
`sensors::daylight` unit tests (dawn through the twilights, moon, clouds, the clock),
`tests/mission.rs` (a night mission is dark without setting), `opensh` `sky.rs` (the sim's
sun is the drawn sun; dusk) and `tests/it/sim_slice.rs` (a night start in the headless loop).

### Visibility

`SensorEnvironment::visibility` (m) is the sea-level visibility of the weather now:
`opensh_core::visibility` (Koschmieder: the distance at which a dark object keeps 2 % of
its contrast), the one mapping the renderer draws its fog with
(`opensh_render::Weather::effective_visibility_m` delegates to it). The fog level's
visibility (`Fog` 0..3 = 20, 5, 1.5, 0.5 km *(guesses)*), rain or snow by `Precip` (heavy
rain 1.5 km, heavy snow 0.5 km *(guesses)*; snow in the Arctic sea type outside June to
September) and wind spray (from 11 m/s, full at 25 m/s: 2.5 km *(guesses)*) add as
extinctions. The mission loader sets it (`mission::weather_visibility`, the header's
`SeaType` and month); the game sets the renderer's own number (`opensh::sky::
sensor_visibility`: the sea region at the origin, the wind after `--wind`) in the headless
and window paths alike, and hands it to the watch officer's log (`EventLog::set_visibility`;
far convoys as smoke below 10 km), which feeds the mods' HUD visibility report
(`HudModel::visibility`, `Fog_*` levels, `opensh_ui::hud::fog_level`). While the weather
changes, the weather step rewrites it from the conditions (the region's snow rule kept) and
the log takes the snapshot's `WeatherView::visibility_m` (`EventLog::observe`); deterministic
either way. The fog term of
the range ("Sensors", Range) caps every observer by it (the data's fog weights are 1 or
more in all three sets, so the cap is full): lookouts, AI ships and aircraft, periscopes
both ways. Heavy fog (500 m) means a ship is sighted inside about 500 m and not at 700 m
(`tests/mission.rs::heavy_fog_limits_sighting_to_the_fog_range`). Not modelled: fog patches.

### Weather

Module `weather` (`src/crates/opensh-sim/src/weather.rs`), state `SimState::weather`
(`Option<DynamicWeather>`, `None` = the old fixed environment), first in the step
(`weather::update`). Two layers: the **levels** (the mission editor's `Fog` 0..3, `Clouds`
0..2, `Precip` 0..2, wind m/s and heading) are re-drawn every weather interval, and the
**conditions** (fog visibility, cloud cover, the deck's weight, precipitation intensity,
wind, and the sea's wind) follow them at bounded rates, so nothing jumps.

| Step | Rule |
|------|------|
| Rules | `WeatherRules::from_header`: the mission's `WeatherRndInterval` (hours, the editor's 2–96; *data*) and `FogRand`/`CloudsRand`/`PrecipRand`/`WindRand` (0 none, 1 small, 2 large; *data*). All zero: the weather never changes (most stock missions). Campaign patrols (`opensh::campaign::patrol_scenario`): the random campaign layer's starting weather and its interval (5 h in all three sets, *data*), changing freely (`Drift::Patrol`). The owner (2026-12-13): the weather changes every few hours in a patrol, and each pack limits how long fog and storms last. |
| Missions | `Drift::Mission`: each level moves at most one step per change, at most `reach` from its start (small 1, large 2; wind 3 / 6 m/s, steps 2 / 3 m/s); a change happens with chance 0.5 / 0.7 *(guesses; the editor's words: how far an item may drift from its start)*. Wind heading has no variation key and stays. |
| Patrols | `Drift::Patrol`: wind a random walk pulled 0.3 of the way to the region's mean (Atlantic 10/8/6 m/s winter/spring-autumn/summer, Mediterranean 6/5/4, Arctic 11/9/7 *(guesses on public climate figures)*), heading ±30°; clouds and rain follow the wind; fog forms by the region's chance (0.02–0.15) in light wind and clears from 8 m/s *(guesses)*. Wind at most 15 m/s (the editor's and OAE's maximum, *data*). |
| Pack limits | `Tuning::bad_weather` (`hsie.ini` `Val22`/`Val23`, *data*: OAE fog 1 / storm 3 intervals, GWX 3 / 5): after that many intervals in a row fog clears and a storm (wind ≥ 12 m/s, `STORM_WIND` *guess*) breaks to ≤ 10 m/s and at most medium rain. These packs also start the weather timer at a random point of the first interval (GWX's notes); stock starts it at the full interval. |
| Rates | Wind 2 m/s per hour, heading 15°/h, fog visibility by e-folds over 30 min (a full fog in about half an hour), cloud cover 0.5/h, rain 1 level per 20 min *(guesses)*. |
| Sea | The sea's wind lags the weather's: first-order, rising with τ = 3 h, falling with 6 h *(guesses: a sea builds faster than it lies down)*; the simulation's `Sea` is rebuilt when it moved by 0.25 m/s or 2° (`SEA_STEP`); the wave field keeps its per-cell random numbers, so the surface grows rather than jumps. Everything reading `state.sea` (hull motion, guns' rough-sea limit, snorkel bands, storm reload, the packs' shallow-running torpedo failure `WaveDepthFailure`) follows it. |
| Sensors | Each simulated second the conditions write `SensorEnvironment::visibility` (fog, rain or snow, spray: "Visibility") and the sky's cloud cover ("Daylight") when they moved. |
| Report | A change whose severity (fog + clouds/2 + precip + wind/5) moves by 0.5 or more emits `SimEventKind::WeatherChanged { worse, levels }`: the navigator's "The weather is improving!" / "The weather is changing for the worse!" (strings 4714 / 4715 and their voice lines, *data*) and the weather summary (string 4128 with the set's level names 4100–4122, *data*). |
| Save | `weather/save.rs`: the rules, start, target, conditions, next change, forced changes, runs (the `Persist` trait, "sim weather"). Restore resumes the same sequence. |
| Testing | `DynamicWeather::force(tick, levels)` sets the target at a tick (`--weather-at "t=0:fog; t=2400:storm"`); the conditions still follow at their rates. |

Not built: ships slowing in storms (the owner, 2026-12-13: no memory of AI convoys changing
speed with the weather; unobserved). Gun crews kept off the deck gun and flak at the storm
limit read `state.sea` (the lagged sea wind); `weather::wind_speed(state)` gives the
weather's own wind for a one-line switch in `guns::manning`. The spotted pop-up is not gated
by the weather yet. Tests: `weather::tests` (intervals, bounded rates, variation reach,
fixed weather, sea steps, pack limits, patrol determinism, save, Arctic snow) and
`opensh` `tests/it/real_weather.rs` (30 winter days of patrol weather in the three sets:
144 changes, wind ≤ 15 m/s, the packs' fog and storm lengths).

### Periscopes

Module `sensors::periscope` (`src/crates/opensh-sim/src/sensors/periscope.rs`), state in
`state.sensors.periscopes`. Data (`notes/content/rules-sensors.md`, "Periscope detection"):
every boat has an attack and an observation periscope (`Basic.cfg` equipment slots 0/1,
`.sns` `O02`/`O03` → `Periscope`); the original raises them a step or all the way
(`Rise_periscope`, `Rise_whole_periscope`, ...: PgUp/PgDn and Insert/Delete, Ctrl = whole);
the manual: the attack head is small and hard to see, the observation head large, and a
raised periscope is the easier to see the higher it stands, so it is kept low and up no
longer than needed. The conning tower's `.sim` gives each periscope's travel and raise time
(`obj_Extensible` `max_height`, `ext_time`; `notes/formats/sim.md`): stock every boat 5 m in
10 s; OAE 5 m in 10 s (IX observation 5.5 m); GWX VIIC attack 5 m in 16.7 s and observation
2.5 m in 8.3 s, IIA 5 / 16.7 and 3 / 8.3, IX 5 / 16.7 both. The masts move 1.3 times
faster than `ext_time` says (`RAISE_SPEED_FACTOR`; stock 5 m in 7.7 s, 0.65 m/s): observed by
an agent playing the original stock game (2026-12-13, `notes/observed/periscope-raise.md`),
the stock attack head rose about 0.65 m/s, and no reading of the data gives that (the
conflict in `open-values.md`). No data file gives a periscope's
seen size or a detection probability: those numbers below are guesses (`open-values.md`).

| Step | Rule |
|------|------|
| State | Per boat and scope a `Mast { extension 0..1, ordered }`; boats spawn with both lowered. `Command::Periscope { scope, extension }` orders a share of the travel (a damaged scope, equipment health 0, stays down). Masts move over their `ext_time` / `RAISE_SPEED_FACTOR` (`MastSpec::full_time`, loaded per class by `periscope::load_masts` from the boat's assembled model, the last tower of its `.eqp`, into `SubmarineParams::masts`; a class without tower data, e.g. the synthetic test boats, uses the stock 5 m / 10 s). An order may stop a mast part way (`Command::Periscope` with the present share: the game's `periscope stop`, `Action::PeriscopeStop`). AI boats raise the attack periscope at periscope depth and lower it deeper. |
| Head | Height above the reference point = the model's housed head (the tube's top at rest, `MastSpec::housed_head`) + extension × `max_height`, the same head the renderer draws (`World::mast_head`); above the local water = that − depth + heave − wave surface. A class without a model: 1 m above the water fully raised at the ordered periscope depth (`PERISCOPE_EYE_HEIGHT`, *guess*) less (1 − extension) × travel. With the data a stock VIIC at 12 m on the gauge (reference 7.47 m deep under the keel datum) holds its raised head 5.26 + 5 − 7.47 ≈ 2.8 m above the water: the owner's 2½-3 m (2026-12-13; "Depth datum"). |
| Lowering | A raised periscope is lowered when its fully raised head would be more than 2 m under while the boat sinks faster than 0.15 m/s (`AUTO_LOWER_SINK_RATE`, *guess*: the boat dives; held at a depth the player can raise it with the head under water, which shows the water, owner's report 2026-12-12), when it stops working, the boat dies, or above `Tuning::periscope_max_speed` (OAE 7.5 kn, GWX 7.0 kn; stock none). Above `Tuning::periscope_blur_speed` (OAE 5.0 kn, GWX 4.5 kn; stock none) `PeriscopeView::blurred` is set: the game says the view is blurred and blurs the scene (`opensh::periscope::scene_blur`, `Renderer::set_scene_blur`). Values: the pack's `hsie.ini` (data; `Val19`, `Val18`), read in `opensh::profile::load_tuning`; profile stand-ins `[SENSORS] PeriscopeMaxSpeed` / `PeriscopeBlurSpeed` only when the file is missing. A raise these rules refuse (the mast down) or a raised scope they lower is reported once per order for the player's boat (`SimEventKind::PeriscopeStopped { scope, reason: StopReason::{TooFast { limit }, Diving, Damaged}, refused }`); the game logs it (`game.md`, "Event log"). The owner's "can't raise the periscope on a XXI" (2026-12-13, OAE) was this speed limit: the XXI goes 17 kn submerged and coasts down slowly (from flank, still 9-10 kn a minute after Ahead Slow), and the raise was refused without a word. Real data (`real_periscopes_rise_on_every_boat`, stock/OAE/GWX, all 53 submarine classes held stopped at their periscope depth): both scopes rise in their `ext_time`; classes without tower data (OAE/GWX Type XIV and XXIII, GWX's AI VIIC/41, foreign boats) use the fallback; raised attack head out of the water: XXI stock 1.23 m, OAE 2.61 m, GWX 0.61 m. |
| Own view | Through the higher raised working periscope with its head above the water (eye = head height, ≥ 0.1 m); blind while a wave covers it. `PlayerView::periscopes` (`PeriscopeView { extension, ordered, head_height, head_above_reference, sees, working, blurred }`). The station's picture agrees: its camera sits at `head_above_reference` (under the sea level when the head is under: the under-water look); black only while lowered or out of action (`game.md` Periscope and TDC). |
| Exposure | What the enemy's eyes see: each raised head above the water, an equivalent area of 6 m² (attack) or 12 m² (observation) per metre of head out of the water (head, standard and swirl, not their geometric size), plus the feather of a moving boat, 2.5 m² × speed² (m/s), × (1 − sea state / 6) (lost among the white caps) *(guesses, set by the owner's rule of thumb below)*; top and visible height = the head. Merchants' lookouts see a periscope at half a warship's range (`MERCHANT_PERISCOPE_LOOKOUT` *(guess, same rule)*). It runs through the visual model above (area against `Enemy surface factor`, the speed weight, light, fog, waves and crest masking, horizon), so the data sets' factors apply: OAE's `Enemy surface factor` 100 m² (stock 400, GWX 350) doubles a periscope's range against stock. Detection accumulates over the exposure time (the detection time grows with range; progress fades while the scope is down). Radar: a periscope echo only while a head is above the water. |

Calibration: the owner's rule of thumb (2026-12-12, from play; a rule of thumb, not data):
by day in a calm sea an alert escort usually spots a periscope left up longer than a quick
look inside about 1000–1500 m, sooner when the boat makes more than 3–4 kn; looks of
10–20 s with the head barely clear at creeping speed usually pass unseen; night, heavy seas
and poor visibility shrink the distances a great deal; merchant lookouts are much less sharp
than escorts'. Numbers (`tests/periscope.rs`; stock factors, a stopped escort with a 20 m
mast, day, sea state 2, attack periscope fully raised): at 1200 m sighted after 43 s at
2 kn and 29 s at 5 kn; at 2000 m after 45 s at 5 kn, never at 2 kn; 15 s looks every 90 s at
2 kn: never; at night (daylight 0.1) or in sea state 6 not at 1200 m (at night seen at
400 m); a cargo ship not at 1200 m, at 500 m yes; head raised to 0.25 m: not at 1200 m; a
stopped periscope not at 2000 m. These use the synthetic boat (head 1 m out fully raised, 10 s
raise; 1200 m: 46.5 s at 2 kn, 32.8 s at 5 kn; 2000 m at 5 kn: 48.8 s; 20 s looks every 90 s
at 2 kn: never); a data boat's head stands higher (row "Head"). OAE's `Enemy surface factor` makes a periscope about
twice as visible as stock.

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
| Noise | `radiated_noise` = max((speed / 15 kt)², 0.001); warships × min(1, speed / 15 kt)^1.45 (`WARSHIP_QUIET_EXPONENT`: turbines quiet when slow) *(guess, fitted to the owner's account below)*; × 0.5 submerged (electric) *(guess)*; × 2 above the cavitation speed 4 kt × √(1 + keel / 10 m) *(guess)*; × 0.25 rigged for silent running *(guess)*. `unit_noise` (what the enemy hears): a snorkelling boat counts as on diesels (not × 0.5), and running pumps add 0.1 *(guess; review item 2: slow and noisy)*. `PlayerView.noise` uses it. |
| Hydrophone | Range = set range × `range factor` × min(1, noise / sea noise)^(`noise factor` × family) × (1 − `speed` × min(own speed / 15 kt, 2)^1.5) × hydrophone health; sea noise = 1 + waves × family waves × max(0, sea state − 2)² *(form and exponents guesses, fitted to the owner's account below)*. Bearing and elevation windows of the set; AI sets hear only targets 10 m or more below the sea. Time as visual (`Detection time` 1 s, `Sensitivity` 0.03). |
| Sonar | Only while pinging (`set_sonar_active`; escorts ping when they hunt). Range = set range × (echo area / `surface` 200 m²)^(0.25 × `aspect`) (side area L × B, end area B²) × (1 − (own speed / 20 kt)⁴) × waves × sonar health, capped at the set range. Elevation window 90..100° → blind closer than ≈ 5.7 × depth difference *(data)*; time 20 s × (1 + r / (0.03 × range)). |
| Keeping | A held track stays `Decay` 150 s (`Sensors.cfg`) after the last detection; an interrupted track's progress fades over one detection time *(guess)*. Fixes: `hydrophone_fix`, `sonar_fix` (`Fix { position, velocity, at }`); hydrophone fixes are bearing-only for the AI (range drawn 0.6..1.4 ×, `asw`). |
| Disturbance | Each detonation deafens both sets within 400 m for `Tuning::disturbance_time` (stock 60 s *(guess; manual: explosions spoil the acoustics for a while)*; OAE: its tuning file's duration *(data)*). With `Tuning::hydrophone_deaf_on_snorkel` (OAE) a boat's hydrophone hears nothing while its diesels run on the snorkel. |
| Player reports | `SoundContact { observer, contact }` when the boat's hydrophone gains a hostile contact and when its description changes (≥ 120 s apart): `SoundContactView { target, bearing (relative), class (Merchant/Warship by unit type), speed (Stationary/Slow/Medium/Fast/VeryFast by `Contacts.cfg` thresholds), closing, range (Short ≤ 1 km / Medium ≤ 3 km / Long) }` — the manual's "Warship, moving fast, moving away, bearing 014, long range". |
| Pinged | An escort's ping reaching the player (within 1.5 × the sonar range): `Pinged { by, target }`, at most every 180 s *(from third-party gameplay video 1, ADR 0017, `notes/observed/video1-message-log.md`: an old stock-game recording, about 15 years old, patch level unknown, so it ranks below our own and the agent's observations; the report repeats about every 3 game minutes)*. |
| Player sonar | `Command::SonarPing { bearing }` (one ping): `SonarEcho { bearing, range ± 10 % }` per target in the beam; every hostile hydrophone within 1.5 × range hears it at once. |
| Silent running | `Command::SilentRunning(bool)`: noise × 0.25; if faster than slow, the boat is put to `Slow` (`asw::expand_orders`). |

Hydrophone calibration: the owner's account (2026-12-12; ranks above guesses, below the data
and observations): a merchant at 7–9 kn in calm water is heard out to about 8–12 km; a convoy
no further than its loudest ship; a destroyer at 17 kn or more at the set's full 20 km, at
5 kn on a search about 3 km; rough seas cut ranges further; own speed: no sudden deafness,
about 1/5 of the reach lost at 8 kn and 1/2 at 15 kn. With the stock constants (noise factor
× family 0.5, so range ∝ speed) the boat's 20 km set gives: merchant 7 / 8 / 9 kn 9.3 / 10.7 /
12.0 km; destroyer 17 kn 20 km, 5 kn 3.0 km; merchant 8 kn 10.7 km calm, 6.6 km at sea state
6, 5.0 km at 8; own speed 8 kn × 0.81, 15 kn × 0.50 (`tests/hydrophone.rs`). Each ship is
heard on its own noise (no summing), so a convoy is heard as far as its loudest ship. Before
this change the own-speed term was linear (8 kn × 0.73) and the waves term at most × 0.9.
The data's own values (`Sim.cfg` `[Hydrophone]`, `Sensors.cfg`) still set the factors; the
added exponents only shape them.

Tests: `tests/asw.rs` (2 kt boat heard at 400 m but not 900 m, 7 kt at 1500 m not 2500 m,
silent 2 kt only at 200 m; sonar gains a stopped boat at 1000 m in ≈ 190 s, not under the
beam at 200 m nor at 4500 m; player report of a merchant abeam); unit tests in the module.

To measure in the original: hydrophone ranges by speed and depth, the effect of silent
running, sonar gain time and blind range, how often "pinging us" repeats.

### Radar, warning receivers and decoys

Modules `sensors::library` (the sets and the fit), `sensors::radar`, `sensors::warning`,
`sensors::decoy` (`src/crates/opensh-sim/src/sensors/`). Data: `notes/content/boat-electronics.md`.
Owner's rules (the owner, 2026-12-13): radar and each warning receiver are fits bought for
renown with date windows; a receiver reports only that enemy radar is out there and
roughly whether it grows stronger, no bearing (Metox no more precise than that); Bold draws
escorts on active sonar for a short while, hydrophone listeners not for long, nothing against
a ship right overhead; own radar reports only contacts within its sweep and range and lets
enemy receivers pick the boat up.

**Library and fit.** `ElectronicsLibrary::load(vfs)` reads `data/Library/Sensors.dat`
`SensorData` controllers of `SensorType` 1 (radar) and 4 (warning receiver), named by the
set's root node *(data: the packs put the controller on a child node)*; `MaxRange`,
`PreciseRange`, `Surface`, `SweepPeriod`, `SweepArc` (beam), `ProbInsideArc`, `Revolving`,
the `Bearing` windows (relative, clockwise; merged across north: the fixed forward array
±20°), sensor heights. Decoys: `Sensors.sim` `BoldType1..5` nodes, each an `amun_Bold`
(`life_time` in minutes, 5 / 7.5 / 10 / 12.5 / 15 *(data: matches the menu descriptions'
"3–5 .. 12–15 minutes")*, `surface` 250–350 m², `noise` 0) with a `wpn_BoldsLauncher`
(`bolds_count` 10, `eject_speed` 5 m/s). Names the tables use but `Sensors.dat` lacks are
looked for in the other library files (`resolve_missing`; the packs' FuMB 37 sets are not
found: "missing.md"). Enemy radars: `AI_Sensors.dat` radar sets with their `MinSurface`.
`EquipmentTable` reads `Basic.cfg` `[EQUIP4]` (radar), `[EQUIP5]` (receivers), `[EQUIP6]`
(decoys): menu string id, date, per boat type/version the set name. The boat's fit is the
career's `fit::BoatFit` (`SimState::fit`, slots `Radar`, `RadarWarningReceiver`,
`DecoyLauncher`) or, without a career, `BoatFit::year_default` (`[SUBMARINE_AMMO<n>]`
`Radar_<year>0` etc.). `library::equip(vfs, state, date)` (the mission loader, after
`asw::equip`) loads all and fits the player's boats; `library::refit(state)` re-applies a
changed `SimState::fit`; `fit_unit` fits one boat (a radar slot holding a receiver set, GWX's
`FuMO391`, fits the receiver).

| Step | Rule |
|------|------|
| Radar on/off | `Command::Radar(RadarCommand::Power(bool))`; off at the start. Works only surfaced (depth ≤ 0.5 m) with set (slot 6) and aerial (slot 3) health > 0; health = min of the two × the radio crew's efficiency when `Sensors.cfg` `Radar uses crew efficiency` is true *(data: packs true, stock false)*. |
| Sweep | All-round sets turn once per `SweepPeriod` (15 s); sets with windows sweep them forth and back over one period (GEMA 5 s). `RadarCommand::Focus { bearing }` rests the beam on a relative bearing (clamped into the windows; dwell 1 s per check, `FOCUS_DWELL` *(guess)*); `Sweep` resumes. |
| Range | max range × `Radar` family `range factor` × (echo / `Surface`)^¼ (≤ 1) × (1 − 0.5 × clutter) × health, capped by the radar horizon 4120 m × (√aerial + √target top). Echo: ships length × 0.4 × mast side on (end on by `aspect`), surfaced boats length × 2.5 m, a snorkel 0.5 m², a raised periscope 0.1 m², aircraft 16 m² (`air`). Aerial 6 m *(guess: tower top)*. `clutter` 0..1 is the weather hook (`RadarState::clutter`, set by the weather; 0 now). |
| Detection | A target is checked when the beam crosses its bearing; it is gained with `ProbInsideArc` (0.95) per crossing → `RadarContact` event (once per new track). Tracks are held for max(family `decay` 150 s, 2 periods) after the last echo. Only contacts inside the windows and range: the fixed forward array sees nothing abeam. |
| Emission | A radar on and working radiates (`RadarState::emitting`): enemy receivers hear it as a metre-band set. |
| Receiver | On from the start (`Command::RadarWarning(bool)`). Hears every enemy radar on and in range (ships' `asw` sets, aircraft radars, AI boats' radars) of a band it covers, out to its `MaxRange` × the `Radar Warning` family factor (1) × health (slot 40 × radio crew where the data says so); aerial up only surfaced (snorkel-head sets also snorkelling). Scans every `SweepPeriod`. Reports `RadarSignal` with the number of radars heard, a strength 0..1 (1 − range / reach of the strongest) and its trend since the last report (`New`, `Stronger` past +0.05, `Steady`, `Weaker`; `TREND_STEP` *(guess)*); a new signal at once, a stronger one at most once a minute (`REPORT_INTERVAL` *(guess)*). **No bearing.** Signals drop after the family's decay (30 s). |
| Bands | Enemy sets by their data `MinSurface`: 1.5 → metre waves, 0.3 → 10 cm, 0.03 → 3 cm *(our reading; history agrees: ASV I/II metre, ASV III and Type 271 10 cm)*; `MinSurface` 0 (stock generic set) metre *(guess)*. Receivers by name: Metox and Borkum metre *(data descriptions: Borkum 3–0.75 m; history: Metox ~1.5 m)*, Naxos 10 cm *(description 9–12 cm)*, Tunis 3 cm *(description)* and 10 cm *(guess)*; others (packs' snorkel sets, GWX's) all bands *(guess)*. |
| Decoy launch | `Command::LaunchDecoy`: refused (`DecoyRefused`) when not fitted, none left, surfaced, launcher (slot 42) destroyed, or within 10 s of the last (`RELOAD_TIME` *(guess)*). A decoy leaves the stern at `eject_speed` and stops in 4 s (`STOP_TIME` *(guess)*), keeps the boat's depth, works `life_time` minutes (`DecoyLaunched`, `DecoyExpired`). |
| Decoy lure | In the acoustic update: an escort whose sonar or hydrophone would gain or hold the boat while one of her decoys is in the water and itself within the set's arc and range (sonar: the decoy's `surface` as the echo) may take the decoy for the boat. Chance per escort and decoy d / (d + b), d = decoy echo, b = the boat's echo area (one roll per pair: `fooled`), then the fix lands on the decoy (the nearest such decoy): sonar for up to 120 s from the first time it took that decoy (`SONAR_LURE_TIME`), after which that pair cannot fool again; a hydrophone only in the first 20 s after the launch (`HYDROPHONE_LURE_TIME`: the fresh bubbling). Never when the escort is within 250 m of the boat horizontally (`OVERHEAD_RANGE`). *(Guesses: rule and times.)* |
| Saves | `RadarState`, `WarningState`, `DecoyState` persist (`sensors/save.rs`): radar on, working, mode, sweep phase, beam, tracks, clutter; receiver on, signals, strength, trend, last report; launcher rounds and last launch, decoys in the water, the lured pairs, the id counter. The sets come back from the fit. |

Escorts need no change: the lure sits in the acoustic sensors' fix, which the escorts'
hunt reads (`asw` untouched). The AI has no warning receivers in the data, so no AI unit
reacts to the player's radar (missing.md). Views: `PlayerView::radar`, `radar_warning`,
`decoys`; `radar::view`, `warning::view`, `decoy::view`.

Numbers (stock): GEMA sees a merchant 7.5 km ahead, a periscope 1.7 km; Metox hears a metric
escort radar at 4 km and nothing of 10 cm sets; Naxos 10 cm sets at 7.5 km. In the scenario
test (escort pinging at 1.2 km, boat 60 m down launching one decoy and creeping off) the
escort's sonar sat on the decoy in 7 of 8 seeds, its first pattern still landed within
70–110 m of the boat. Tests: `tests/electronics.rs` (scenarios), `tests/real_electronics.rs`
(group `real_electronics`: sets, fits by boat and date, ranges, the player's fit, all three
sets).

## Missions

Module `mission` (`src/crates/opensh-sim/src/mission/`; format: `notes/formats/mis.md`).

| Step | Rule |
|------|------|
| Parse | `mission::mis::parse(bytes)` on the shared INI dialect (line comments only). Keeps `[Mission]` (date, time, weather, title), `[Group N]` + `[Group N.Unit M]`, `[Unit N]`, their waypoints, `[MapZone N]`, `[Objective N]`, `[Trigger N]` and `[Event N]` (unknown kinds kept as `Other(code)`). Random groups, ordnance and map notes are only counted (`LoadReport::ignored_sections`). Never panics; a unit without class or position is dropped and counted (`malformed`). |
| Origin | The player's start (`Commander=1`), else the first unit, else 0 E / 0 N, at sea level. `Scenario::origin_lat_lon` is its latitude/longitude. |
| Frame | `mission_frame_position(origin, Long, Lat, Height)` = `origin.delta_to(WorldPos::from_mission(..))` (`opensh-core::coords`, ADR 0014): map metres, wrapped across the date line, `y` = height. |
| Units | Type 0..199 ship, 200..299 submarine, 300..305 aircraft (routes in `air`, see Aircraft); other types (land, ordnance) are skipped (`unsupported`), type 406 units become air bases. Skipped as well: mission date outside `GameEntryDate`..`GameExitDate` (`out_of_service`). Units with `DelayMin > 0` are spawned **dormant** (`delayed`, not skipped): not alive and `removed` until their delay runs out or a spawn event wakes them (see "Mission script"); a group waits whole with its command unit (the data puts `DelayMin` only on command units, 27/27). The data's only start delay is 99 days (`mission::UNTIL_SPAWNED_MIN`, the editor's "until spawned"); it holds a unit or group only when a spawn event names it or its group, else they are in play from the start (*Likely*: the academy's convoy, gun and torpedo courses hold their convoy or large merchant so without any event, yet their briefings, primary objectives and messages need them; `notes/formats/mis.md`). Before this the convoy course's whole convoy, escorts included, stayed out of play, and before the mission script only its command unit was skipped. The player's boat never waits. Classes come from `data::UnitCatalog` (built once per load; `load_mission_with` shares one), cached per class name; a class that fails to load skips its units with one warning (`missing_classes`). The class decides ship or submarine. Submarine classes get their torpedo fit for the mission year (`weapons::load_submarine_fit`, registered before the first spawn; missing fit: warning, no tubes). |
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
intervals, formations of random groups.

Real data (`tests/real_missions.rs`, release): every single mission loads. Stock 20 missions,
328 units spawned (aircraft included), 24 held back (dormant groups and units), 6 skipped
(out of service); OAE 7 / 137 / 0 / 3; GWX 153 / 2919 / 60 / 49 (one mission's 4-unit group, in two copies, has the 99-day delay without an event and is now in play) (40 units of 14 classes not
found, 9 out of service). The gun and air libraries load once per `UnitCatalog`
(`UnitCatalog::combat_libraries`) and gun fits once per class per mission.

### Mission script

Module `mission::script` (`MissionScript` in `SimState::mission`, built by `build_scenario`;
`None` for built-in scenarios and campaign patrols). Layouts, counts and evidence:
`notes/formats/mis.md` ("[Objective N]", "[Trigger N]", "[Event N]", "Mission script
survey"). Runs every tick after the crew and before attention (`script::update`), in file
and id order, without randomness.

| Step | Rule |
|------|------|
| Names | Resolved once at load: zones (centre in the mission frame, `Radius` in km *(Likely)*, optional `MinHeight`/`MaxHeight` band), objectives and triggers by name, unit `Name`s and `GroupName`s to the ids they spawned as. A name that resolves to nothing makes its trigger never fire and its event never run; listed in `ScriptReport::unresolved` (GWX: 20, translations naming the English objective). Unknown kinds go to `ScriptReport::unknown_kinds` (data: none). |
| Deaths | Every ship, boat or aircraft that is not alive and not `removed` is recorded once (`KillRecord`: name, class, kind, category, side, tons, tick). Tons: the class cfg `Displacement` (as the career counts it; `class_displacement`), else the hull mass. Removed units (dormant, landed, streamed out, deleted) are not deaths. |
| Credit | A death is the player's (`by_player`) when the player's torpedo (`TorpedoFired` by the player, or its run's shooter), shell (`ShellHit` shooter) or hull (`Collision`) ever hit it, or the player shot the aircraft down (`AircraftDestroyed by`) *(ours: the sim has no other attribution)*. |
| Dormant | Held-back units (a 99-day delay only with a spawn event, "Missions") wake when `DelayMin` minutes have passed or an instance event with `Cmd` bit 1 names them or their group: alive, not removed, `spawned` = now, where they were placed, with their route; `MissionUnitsEntered`. `Cmd` bit 2 removes them (`remove_units`; never in the data). |
| Objectives | Complete by their own goal: destroy `No` units of a class (any cause, class name case-insensitive), the player's boat inside the zone, or the player's tonnage of the `TonnageType` (0 any ship, 1 merchants, 2 warships and submarines; *Likely*) reaching `Tonnage`. Events can show (`Cmd` bit 1), fail (bit 2, *Likely*) or complete (bit 4) them. `ObjType` 0 primary, 1 secondary, 2 hidden until shown, 3 bonus: hidden until completed *(Likely)*. Each change: `ObjectiveChanged`. |
| Triggers | Latch when their condition first holds *(ours)*: zone (the player's boat in the circle and band), time (`Time` minutes since the start, *Likely*; negative fires at once), objective (`ObjState` 0 = completed *(Likely)*, 1 = failed *(guess)*, -1 = unset, never fires *(Likely)*: the data's one -1 names the mission's title, not an objective), unit destroyed (any unit of that name), class destroyed (`No` of the class), tonnage (the player's, by `TonnageType`). |
| Events | Run once *(ours)* when **all** their triggers have fired *(Likely, strong: `notes/formats/mis.md`)*, in file order. Objectives, triggers and events repeat in the tick until nothing changes, so chains settle at once. |
| Messages | `MissionMessage` and `MissionScript::messages`. `RepeatedUntilReceived`: held until the boat can listen (surfaced or within 1 m of periscope depth, the career radio's rule, *ours*); otherwise delivered at once. `Critical` is passed on. |
| Status | `BoatLost` (the player's boat dead: the mission ends, `ended = BoatLost`, nothing more is evaluated), else `Failed` (a primary failed), else `Accomplished` (at least one primary, all complete; play may go on), else `InProgress`; changes give `MissionStatusChanged`. The player leaving: `MissionScript::end(EndReason::Quit, tick)`. |
| Renown | The sum of `RenownAwarded` of the completed objectives (`renown()`); each class's cfg `RenownAwarded` (`class_renown`, `renown_awarded(unit)`) for the debriefing's `kill_awards` (the academy's exam score, `game.md`). |

`mission::debrief::Debriefing::of(state, end)` gathers what the end page shows: status and
end reason, time played, the shown objectives (primary first) with their state, the player's
kills, tons sunk and units lost per side (every loss, whoever caused it, as the summary page
lists them), the player's crew at the start and now (healthy / wounded / dead), renown
(`documentation/game.md`, "Debriefing").

Tests: `tests/mission_script.rs` (one per trigger and action kind on synthetic missions,
end states, debriefing, determinism); real data `real_missions_script_kinds` (every single,
academy and multiplayer mission of the three sets loads with its script; kinds listed),
`real_missions_scripted_win_and_loss` (the stock battleship mission won by scripted torpedo
hits on the objective's ship and lost by the boat being sunk; stock, OAE, GWX),
`real_missions_spawn_event_enters_air_groups` (the stock air-cover mission's three air
groups enter at 5 minutes).

Career patrols keep their own objectives (`opensh_campaign::career::PatrolTracker`: reach
grid, patrol the grid for hours, return): they work on grid squares and campaign time in the
campaign crate, not on a mission file, and the campaign has no mission script, so they are
not run through this evaluator (`documentation/campaign.md`).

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
| Zig-zag | `Route::zigzag`: legs of (course offset, seconds) cycled from the route's first tick; `ZigZag::standard()` is ±30° for 4 minutes each; `ZigZag::evasive()` ±30° for 2 minutes each, an alerted merchant's run (below) *(guess: the data has no zig-zag, evasion or merchant crew values; the `.cfg` files of stock, OAE and GWX were searched)*. |
| Alarm | `ai::alarm`, after `damage` each tick: a live AI ship is alerted (`AiState::alerted`, `alerted_since`, `alert`) by rounds fired at it, a shell hit on it, any damage to it, or an explosion within 2000 m *(guesses)*; a torpedo launch alone alerts nobody (observed by an agent playing the original stock game, 2026-12-12: a C2 steaming at 6-7 kn still made 7 kn 32 s after a torpedo was fired at it from 500 m and was hit amidships; the 5000 m launch alarm, a guess, is gone). An armed merchant (a surface gun) is also alerted when it holds a surfaced hostile boat in sight within its guns' reach (`guns::surface_reach`: the longest surface mount's range, capped at `[AI Cannons] Max fire range`); an unarmed one only by the attacks above. Observed by an agent playing the original stock game (2026-12-12): in four test missions a stopped armed C2 900 m from the surfaced boat reported "Enemy ship engaging us" at the mission start, before any shot, fired within seconds and got under way at once (stern-on, 1099 m about 85 s after the shot; OpenSH runs about 200 m in the 85 s after the alarm). An alerted merchant's helmsman orders flank speed; alerted merchants may open fire ("Guns"). Each attack also records where its threat was (`AiState::threat`: the unit that fired, an explosion unless it is the ship's own hit within 0.75 L), updated by a hostile boat the ship holds in sight. An alerted *unarmed* merchant on a helmsman's route (not a convoy member: the convoy steers those) runs: it steers straight away from the threat to 10 km (`ai::FLEE_RANGE` *(guess)*), then its route's course, always on `ZigZag::evasive` legs (phase 37 s × unit index), the owner's rule of thumb (2026-12-12, from play: unarmed merchants almost always turn away, run and zig-zag); armed merchants keep their course and fight (observed below). Unarmed merchants are still not alerted by the sight of a surfaced boat (observed, "Ramming" and `notes/observed/sinking.md`: a C2 kept 7 kn and its heading with the boat surfaced 500 m off). Observed by an agent playing the original stock game (2026-12-12): a stopped C2 opened fire as the boat fired a torpedo at 900 m and made 7 kn 60 s later, its heading unchanged; OpenSH's ship physics reaches 6.9 kn on stock, 6.7 kn on the packs (the steam plants' static thrust ratio is fitted to it, "Physics"; 3.5 kn before). Tests `tests/shelling.rs`, `real_shelling`. |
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
The owner's rule of thumb (the owner, 2026-12-12, from play): unarmed merchants almost
always turn away, run and zig-zag rather than come at the boat; a merchant rams rarely,
mostly when the boat sits a few hundred metres off her bow; escorts are the ones that come
at it. So:

- *Merchants* (cfg `UnitType` 100–105, no surface gun, on a helmsman's route) ram only
  opportunistically: a hostile (not neutral) surfaced submarine they hold
  (`sensors.holds`, visual) within 400 m (`ram::OPPORTUNITY_RANGE`) and within 25° of the
  bow (`BOW_ARC`, on her course) *(guesses within the rule of thumb)*. She runs at flank
  speed for the intercept point and keeps the target while it stays surfaced, held, within
  800 m and 60° of the bow (`MERCHANT_GIVE_UP`, `GIVE_UP_ARC` *(guesses)*), re-evaluated
  once a second (staggered); then the route's course and speed come back
  (`AvoidState::wanted`). Ramming overrides avoidance. Armed merchants fight with their gun
  instead (observed by an agent playing the original stock game, 2026-12-12: an armed C2
  shelled a stopped boat at 900 m for ten minutes and never closed; `tests/shelling.rs`).
  Attacked, an unarmed merchant runs and zig-zags ("AI", Alarm).
- *Escorts* ram through the escort AI ("Escorts and depth charges", Ramming) with the same
  steering, `ram::steer`.

Steering (`ram::steer`): aim at the intercept point (`intercept_course`: lead on the boat's
present velocity; straight at it if it cannot be caught). A pure pursuit of a heavy hull
overshoots (its turn goes on for the yaw time after the rudder eases) and passes the boat,
or circles it when the boat lies inside its turning circle, so the rammer steers the tangent
from its turning circle to the point (`turn_in_course`, `φ = θ_c ± asin(R/d_c)`, the circle
of the hard-over diameter `2L/(K′·δ_max)` set 0.5 × speed × yaw time ahead for the lag
*(guess)*); a point within 15° of the bow it runs at directly; a point inside the circle
makes it open out, straight away from the boat, to 1.75 turning diameters (`ram::OPEN_OUT`
*(guess)*), then turn back in on the tangent and a straight run; nearly astern (beyond 150°)
it always turns to starboard. Queries `state.ram.target(id)`, `state.ram.opening(id)`,
`UnitView::ramming`; the impact is `collision`'s.

Tests `tests/ram.rs` (an 8 kt, 11 kt-flank 140 m cargo ship and a stopped boat): a boat
300–400 m off her bow is rammed within 2 min (`merchant_rams_a_boat_close_off_her_bow`); a
boat abeam, astern, on the bow at 900 m or 1.3–1.6 km off is never taken, and one 1.4 km
dead ahead only once it is within the opportunity range
(`merchant_does_not_turn_in_from_afar_or_abeam`); attacked, she runs from a boat on her beam
at flank speed on zig-zag legs and never turns in (`attacked_merchant_runs_and_zigzags`);
an escort rams a boat 150 m abeam, inside its circle (`escort_rams_a_boat_close_abeam`); a
neutral merchant leaves the boat alone, and when the boat dives the merchant gives up and
comes back to her course.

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
| Detection | Eyes: the visual model with the aircraft's height as eye height, capped at the `AI_Visual` set's 8000 m *(data)*. Radar: the class's `.sns` set on the date (`AI_Sensors.dat` `MaxRange`, `MinSurface` *(data: ASV I 8 km / 1.5 m², III 12 km / 0.3, VII 16 km / 0.03)*). Echo = surfaced length × 2.5 m, snorkel 0.5 m², a raised periscope head above the water 0.1 m² *(guesses)*; seen if echo ≥ `MinSurface`, out to max range × min(1, (echo / (16 × MinSurface))^¼) *(radar equation shape, guess)* and the radar horizon 4120 (√h + √h_target); detection builds over 5 s × (1 + r / r_max) *(guess)*. |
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
| Mount data | `type` 0 surface / 1 anti-aircraft; `shell_speed`; `recoil_time` = between rounds of a clip, `clip_size`, `reload_time` = between clips (a clip of 1: the reload is the round time) *(data: 8.8 cm 4 s, 2 cm 20 rounds at 0.215 s + 5.5 s)*; `Range` at `angle`; traverse arc and speed; `ammo_storage` AP / HE / AA / SS rounds *(data: 8.8 cm 120 / 0 / 40 / 5)*. Without data: stand-ins (`GunParams::stand_in_*`). A rate the data leaves out comes from the bore (`fallback_round_time`, *guesses* after historical practical rates: 20 mm 0.25 s a round, 37–40 mm 0.6 s, 3-inch 3 s, 4-inch 4 s, 4.7–5.5-inch 5 s, 6-inch 7.5 s, 8-inch 10 s, heavier 30 s; no bore: AA 0.6 s, surface 5 s): a missing `recoil_time` within a clip, and a one-round clip with neither `recoil_time` nor `reload_time` (none of the firing mounts of the three sets needs it; before, a missing `recoil_time` was 1 s). `Fire.effect` names the muzzle effect (the particle library's `$MGun_muzzle_flash`, `$Gun_muzzle_flash`, `$Big_muzzle_flash`, …; `GunParams::muzzle_effect`), which the game sounds as the gun's report (`documentation/audio.md`). |
| Props | The mods fit directors, range finders, radar aerials, torpedo-tube props and sirens as `wpn_Cannon` mounts so they train on targets: rounds in the magazine but no shell link (*data*: OAE 51, GWX 30 of the library mounts, stock none; e.g. 60 s "reload", `recoil_time` 0, a 50 m/s "shell"). A magazine slot without a shell never fires (`GunParams::fires`, `pick_ammo`); such mounts still train and are left out of a ship's gun reach (`surface_reach`). Before, they fired: an OAE Bourrasque's range finders loosed a round a minute each with the big gun's report. |
| Ballistics | Quadratic drag k fitted per gun so the range at the data's angle equals the data's range (`RangeTable`, 0.25° steps); time of flight and descent angle by range *(physics; 8.8 cm: 2 km in about 3 s)*. |
| Stations | Boats: deck and flak (crew compartments of the same names). Usable surfaced, manned (crew model: efficiency > 0; without a crew model the `Man` order's flag), no dive pending. A boat not surfaced cannot man, lay or fire them, and her `Man` flags clear however she went under (a forced dive or flooding as well as a dive order), so the guns are manned again after surfacing (`guns::tests`). Ships: always manned; aircraft: always. |
| Weather limit | The order to man a gun is refused while the wind is above the boat's `StormConditions` wind (`.cfg` `[Properties]`, `<max wind m/s>,<max rain 0..1>`; *data*: stock 7 m/s on every boat, OAE 7–13, GWX 8–13; `guns::manning`, read by `equip`): one cutoff, no gradual penalty, and men already at the guns stay and fire (the owner, 2026-12-12, from play: not washed off). Refusals: the gunner's "Cannot man the deck gun! Sea is too rough, sir!" / "... flak gun! ..." (strings 712 / 713, `CrewRefusal::DeckGunRoughSea` / `FlakRoughSea`); moving men to the guns on the crew page: "Cannot man the guns while in rough waters!" (404). That the key is the deck-work limit is our reading (*Likely*; the data's comment names the two values, the sets' readme calls them the boats' storm parameters). The rain value is read, not used (no rain in the simulation). Without the data or a modelled sea: WMO sea state 4 and above (`GUN_SEA_LIMIT`, *guess*). |
| Orders | `Command::Guns(GunCommand)`: `Man { station, manned }` (with a crew = the crew order `Man`/`ToQuarters`), `Target { station, target }`, `Mode { station, Hold / FireAtWill }`, `Ammo { station, kind }`. The player's boat starts on Hold; AI units fire at will. A shell type other than the one in the breech (an `Ammo` order, or the ordered kind running out) costs one reload cycle (the clip reload; a one-round clip: its round time) before the first round of the new type (the owner, 2026-12-12, from play); nothing before the first round. |
| Targets | Ordered target first (any ship, surfaced boat or, for flak, aircraft); fire at will: the player's flak → nearest held hostile aircraft within 2.5 km *(guess)*; player deck gun → nearest held hostile ship within 5 km *(guess)*; AI surface guns → held surfaced hostile boats within `Sim.cfg [AI Cannons] Max fire range` *(data: stock 6000 m, OAE 20 000 m, GWX 31 000 m)*; AI ships' AA guns have one open-fire distance, `[AI AA guns] Max fire range` *(data: stock 1000 m, OAE 2500 m, GWX 3500 m)*, for aircraft and a surfaced boat alike, aircraft first (the owner, 2026-12-13, `notes/observed/flak.md`). The AI's open-fire distances are not held back by the gun's rated range: a round aimed beyond it flies at the table's longest range and falls short in the water (the player's guns stay within their range). Merchants hold fire until alerted (`ai::alarm`: attacked, or, if armed, on sighting a surfaced hostile boat within their guns' reach; observed: an armed merchant engaged the surfaced boat before any shot). Inside the mount's training arc. Ammunition: the ordered kind, else HE → AP → AA against ships, AA → HE → AP against aircraft. |
| Laying | On a new target: training time (arc / traverse speed) + 5 s *(guess)*, a range estimate error σ = 5 % of the range *(guess)* that halves with every round (spotting the fall of shot). Rate × crew efficiency (at least ¼). |
| Surface fire | Errors: across σ = r (0.002 + 0.001 × sea state) + 0.1 × crossing travel in flight; along σ = r (0.005 + 0.003 × sea state) *(guesses)*; both ÷ crew factor. Height at the target = 0.5 m aim + along error × tan descent. Hit if within the presented half width (aspect-weighted length/beam) and between 1 m below the waterline and the top (ships 0.4 × hull height; boats casing 1.3 m *(historical)*, tower within ±4 m up to its top from the model, `SubmarineParams::tower_height`: stock VIIC 5.72 m *(data)*, else 4.7 m *(historical)*); else a splash where the round meets the water. The fate is drawn when fired and applied at the arrival tick (`Shell.impact`). |
| Hits | Charge = effect (uniform MinEF..MaxEF) × reference charge / 150 *(the data's torpedo effect mean, so one torpedo = 150)*; hole diameter from the gun's calibre (`GunParams::calibre`, *data*: the bore in the library name, `88mm`, `2cm`, `5in38`, `4_7Inch`): 1 calibre for AP (solid shot punches about its bore), 3 calibres for HE, AA and star (a burst in plating) *(guesses: 20 mm AP 0.0003 m², 8.8 cm AP 0.006 m², HE 0.055 m², 5-inch AP 0.013 m²; was `MinRadius`, which gave 20 mm 0.07 m² and 8.8 cm HE 0.79 m²)*; without a calibre in the name `MinRadius` *(guess)*. Ships: structure damage = 0.1 × charge (`damage::SHELL_STRUCTURE`, *guess, tuned so a small merchant takes 50–70 hits*) plus a breach at the hit point if at or below the waterline band; boats (`damage::boat_shell_hit`): a hit below the 0.5 m waterline band (`SHELL_WATERLINE_BAND`; the boat's saddle tanks and pressure hull stand at the waterline) damages the compartment there by the round's effect on the zone's `HitPoints` scale (effect × share through the armour × 2.5, `shell_compartment_damage`; *data*: every boat zone's `Multiplier` is 1 and the zones carry no other hole or flooding factor, so an OAE 5-inch effect of 300 through 0.75 of the armour takes about 0.6 of a 400-point compartment) and one item inside it 0.1 × charge; only that waterline damage, from hits 0.2 m up or lower, makes the compartment's hole (the shared `Row::hole`, saved, which only shell and shock add to), and water comes in by the zones' rule past `Critic Flotation` (the owner, 2026-12-13: the hole grows only by hits at or below the waterline; the battery and fuel zones, `Flotability` 0, never flood and no shell reaches them: the hull's eight strips are the floodable rooms); above the band the casing or tower takes the burst: its gear and men, never the compartment or the hull's points (the owner, 2026-12-13; `SHELL_CASING_LIMIT`, the casing's share of a compartment, is gone). **Armour:** a round's penetration is held against the hull's armour level × the armour factor with the equipment's share rule (2026-12-13; *data*: the round's `AmmoDamageInfo` `AP`; the class `.zon` `ColisionableObject` `ArmorLevel` — Type VIIC stock 25, OAE and GWX 10; `Zones.cfg` "armour compared with the projectile's penetration", `[Global Params] Armor Level Factor` 4 and `Penetration Threshold` 0.2 in every set: stock 100, the packs 40; `damage::equipment::HullArmour`, `DamageState::hull_share`, loaded with the player's equipment): AP at or above it, all of the round's hull damage; short of it the share AP / (level × 4) while that is at least 0.2; under that none. Stock: 20 mm (AP 9) nothing, 8.8 cm and 3-inch (22) 0.22, 4-inch and 4.7-inch (25) a quarter, the 8-inch coastal twin (50) half, 15-inch (65) 0.65; the packs: OAE 20 mm (11) 0.275, GWX 20 mm (9) 0.225. Until 2026-12-13 the round's damage effect was held against level × factor, which kept every stock round but the 14- and 15-inch off the stock hull; the owner (2026-12-13): stock shore batteries hurt the hull. A round short of the threshold does no hull, compartment or leak damage and wounds nobody inside; it can still damage the bridge, flak and deck gun items and wound the men there (the owner, 2026-12-13: a hit that fails the armour check does no hull-integrity damage; 20 mm alone never sinks a surfaced boat in any set, boats are lost to main guns, ramming or diving too damaged). **Equipment armour:** each item's zone carries its own `Armor Level` (`Zones.cfg`, *data*; stock / OAE: periscopes 25 / 5, motors 25 / 10, bow tubes 20 / 5, hydrophone and UZO 15 / 5, radio, radar and pumps 10 / 5), held against the round's effect × the same factor (`EquipmentDef::armour`, `equipment::Penetration` from `[Global Params]`): a round reaching armour × factor does its full damage to the item; short of it, the share effect / (armour × factor) while that is at least the `Penetration Threshold` (0.2 in every set), none below *(our reading of the threshold; the owner: in stock light rounds mostly glance off, under OAE's thin equipment armour the boat is torn apart outside the pressure hull but stays afloat)*. The stand-in Type VII table carries no armour. The same file's `Hit_Points` (VIIC stock 250, packs 500) × 4 (`HULL_POINT_HIT_POINTS`) becomes the hull's hit points. A round that gets through wears the hull by its effect × its share × 4 only when it lands in a hull compartment: the strip of upper hull at the waterline (below 0.5 m, `SHELL_WATERLINE_BAND`) or under water; a tower or casing hit damages the bridge, flak or deck-gun gear and may wound the men there but takes nothing from the hull or its compartments (the owner, 2026-12-13: hull integrity falls only when a round that passes the armour lands in a hull compartment). At most 0.1 of the hull per minute since the first hit plus one (`SHELL_WEAR_STOPGAP`: **a stopgap, not a value**; without it OAE's merchant guns sank the boat in 2–4 min on every seed, against the owner's 3–5 min badly hurt; to be replaced by an observed OAE run); worn to its hit points the hull is holed beyond saving and floods as a broken one. A hit at the waterline (below 0.2 m, `SHELL_WATERLINE_HOLE`, *guess*) holes its compartment to the sea by the compartment damage it did (`Row::open_to_sea`, shared with the depth-charge shock); water comes in by the zones' rule (the owner, 2026-12-13; *data*: each set's `Zones.cfg` `Critic Flotation`, `FloodingTime`, `Flotability`; `Row::hole_inflow`): only once the holed share passes `Critic Flotation` (stock 0.1–0.3, the packs 0.01–0.03), then at the holed share × the compartment's volume / `FloodingTime` (stock 120 s, the packs 80–140 s); a compartment without flotation never floods; a destroyed one floods whatever height it was hit at. Hits higher up damage the compartment and its gear without opening it. Solid shot strikes down to 0.2 m below the waterline (`guns::UNDERWATER_HIT`, *guess*, was 1 m); rounds well short splash. The old opening guesses (`SHELL_PRESSURE_HULL`, `SHELL_OPENING_MAX`, `SHELL_CASING_CHARGE`) are gone. One exposed item (bridge, flak, deck gun) takes 0.25 ×; shells start no fires on a boat. Every hull hit may wound (chance 0.15 × effect / 5, at most 0.5, `guns::wound_crew`): a tower hit a man on the bridge or at the flak, a casing hit one at the deck gun, a hit below the casing one in the compartment behind it *(all guesses; fitted on stock to the observation and checked on the packs against the owner's ceiling, see the numbers below)*. Aircraft rounds hit only above the water. |
| AI gunnery | AI ships' rounds (not the player's, not aircraft) take the data's spread instead of the crew errors across the line of fire: a uniform angle within ± `Max error angle` *(data: `[AI Cannons]` stock 3°, OAE 4°, GWX 3°; `[AI AA guns]` 5°)* × the crew's spread factor plus the sea term. **Rate of fire** (the owner, 2026-12-13, `notes/observed/flak.md`), in three layers: the gun's round time within a volley, ready-use load and reload (data, above); before each volley a random pause, uniform up to `Max fire wait` *(data: cannons stock 12 s, OAE / GWX 6 s; AA stock 7 s, OAE 4 s, GWX 6 s)* × the crew's pause factor, after the reload; a volley is at most 10 rounds (`VOLLEY_MAX`), so a long flak magazine fires in bursts of 10 with a pause between. **Crew rating** (the owner, 2026-12-13): the mission unit's `CrewRating` 0–4 (default 3) → skill (r + 1) / 5 = 0.2 / 0.4 / 0.6 / 0.8 / 1.0, one skill per unit for its guns and its ASW crew (`asw::Skill::from_rating`, `asw::crew_skill`, set by the mission loader through `asw::set_crew_rating`); pause factor 1.2 − skill = 1.0 / 0.8 / 0.6 / 0.4 / 0.2 (`skill_pause_factor`); spread factor 1 − skill = 0.8 / 0.6 / 0.4 / 0.2 / 0, elite dead on (`skill_error_factor`). On a surfaced boat they lay, for each volley, on a random point of what she shows above the water (the owner, 2026-12-13, `notes/observed/flak.md`; `guns::silhouette_aim`, shore batteries alike): the conning tower with its platforms (8 m long, `TOWER_HALF`, from the casing at 1.3 m to the model's tower top) or the casing and upper-hull strip (her length, waterline to 1.3 m), each by its area seen from the side (a VIIC: about a quarter tower), the volley's rounds scattered round it by the bearing error above and a vertical error σ = 0.0015 rad × range (`AI_ELEVATION_ERROR`) for the default rating, scaled by the spread factor over the default's (green 4 ×, elite none) *(guesses: without it every round fell at the waterline and none reached the bridge)*. **Damaged mounts:** a badly damaged mount (health ≤ 0.3, `MOUNT_DISABLED`) fires its ready-use load and falls silent, reloading only once repaired (the owner, 2026-12-13). A boat's mount takes the lowest health of its station's equipment (deck gun, flak); a ship's mount loses charge / 500 of its health when a hull hit strikes it, 15 % of hull hits striking one mount at random (`MOUNT_HIT_CHANCE`, `MOUNT_HIT_POINTS`, *guesses*; ships have no mount positions). A hull hit lands on the first part of the outline along the line of fire (the tower for boat hits above the casing). `AiGunnery::load` reads `Sim.cfg` when `equip` first loads the library. |
| Player stock | The player's boat is stocked from `data/Cfg/Basic.cfg`, not from the guns' magazines (`guns::stock`): its `[SUBMARINE_AMMOn]` row for the year names the deck gun's (`M01`) and the flak mounts' (`A01`, `A02`, …) `[AMMO_TYPEn]`, whose `AP`/`HE`/`AA`/`SS` give the rounds *(data: stock 8.8 cm 40 AP / 160 HE / 40 star, 2 cm 1000; OAE 8.8 cm 0 / 220 / 20; GWX 17 / 208 / 0)*; a kind the gun has no shell for stays empty, one the type does not list gets none. Observed by an agent playing the original stock game (2026-12-12): the deck gun's page shows 40 of the chosen kind, the flak's 1000. Test `real_shelling_player_gun_stock`. |
| Air fire | Hit probability = 1 − exp(−a²/2σ²), a = √(area/π) (+ half the round's `MaxRadius` for AA rounds), σ = d (0.05 + 0.001 × sea state) + 0.25 × crossing travel in flight *(guesses; a few per cent of rounds hit at 1 km, historical order of magnitude for hand-trained light flak)*, ÷ crew factor; hit → `air::hit` with the round's effect. Misses burst in the air near the aircraft. |
| Diving | A crash dive with men at a station waits 15 s (deck gun), 8 s (flak), 20 s (both) *(guesses; historical crash dives took 25–40 s, longer with gun crews on deck)*: guns stop, the crews go below (`DeckClearing { unit, seconds }`), then the order is given. An ordinary dive (`Depth` below the surface) does not wait: the guns stop and the crews go below at the order, the boat taking some 20 s to get her deck under (the owner, 2026-12-13, `notes/observed/dive-sequence.md`). |

Outputs: `guns.mounts(id)` (`Mount`: gun, station, rounds per slot, `target()`, `fired`),
`guns::station_views(state, id)` → `StationView { station, guns, manned, ready, mode,
target, ammo, rounds, firing, clip, loaded }` for the gun page; `guns.shells` (`Shell`: origin, end,
fired/impact ticks, outcome) for tracers and splashes; `guns.clearing(id, tick)`. Events:
`GunFired { unit, mount, position, target, time }`, `ShellHit { shooter, target, position }`,
`ShellBurst { position, air }`, `DeckClearing`. The crew's guns-firing flags
(`Crew::set_guns_firing`) follow the player's stations.

Numbers. Synthetic (`tests/guns.rs`): stand-in 8.8 cm against a stopped 78 m merchant
(2300 t) broadside at 1.5 km: 52–71 rounds, nearly all hits, sunk after 3.5–5 min; a 4-inch
on a stand-in escort against a stopped surfaced boat at 1.5 km, 5 min, 10 seeds: 69 hits in
294 rounds (at 3 km the laying on the tower gives about 1 hit in 270).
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
900 m, 10 min, 4 seeds, default veteran crew): afloat at 6 min; a boat still afloat at 10 min
is level with no compartment destroyed (one seed of four is lost between 6 and 10 min, which
the owner, 2026-12-13, finds right against a veteran crew). Real data
(`real_shelling_ten_minutes_at_900_m`, seeds 1–4, the slice's VIIC and C2, stopped broadside
at 900 m, the boat surfaced and stopped; the C2 sees the boat, is alerted about 15 s in and
makes 7 kt 60 s later; a stock C2 has no gun in its `.eqp`, so the stock Liberty's 4.7-inch
stands in, as the observed stock merchant had one deck gun; each boat with its set's
compartment hit points, hull armour and hull points). Times are the first hit / first leak /
first casualty; then integrity, flooding and men down at 3, 5 and 10 min:
- stock (armour 100; the 4.7-inch's effect 12–30 never reaches it): 67–73 rounds, 7–8 hits,
  first hit 54–126 s, no leak, men down on 3 of 4 seeds (bridge and deck crews); integrity
  1.00 throughout. Observed by an agent playing the original stock game (2026-12-12): first
  damage at 3–6 min, hull 93 % at about 5 min, 83 % with flooding at about 6 min, still 83 %
  at 9 min; another run 90 % at 13 min. **Open conflict**: with the owner's armour rule and
  the data no stock merchant round can touch the hull, yet the observed hull lost 7–17 %
  (perhaps the original compares the round's penetration, 20–25, with the armour level 25,
  or the observed hull figure counts something else).
- OAE (armour 40; 5-inch AP 35–400, HE 80–250, 3-inch AP 10–250, 20 mm 5–40): 1770–1900
  rounds, 89–118 hits; first hit 19–38 s, leak 118–258 s, casualty 41–109 s; integrity
  0.66–0.81 at 3 min, 0.49–0.62 at 5 min, 0.12–0.41 at 10 min, afloat on every seed; held
  by the stopgap (without it sunk at 118–241 s).
- GWX (armour 40; 5-inch AP 20–80, HE 17–45, 3-inch AP 8–50, 20 mm 0.3–7): 1770–1850
  rounds, 101–133 hits; first hit 28–51 s, leak 119–239 s on 3 seeds, casualty 28–92 s;
  integrity 0.83–0.96 at 3 min, 0.69–0.87 at 5 min, 0.41–0.87 at 10 min; afloat. Lighter
  than the owner's ceiling (its 20 mm never and its 5-inch only sometimes reach the armour).
- `real_shelling_dive_after_hits` (dive to 40 m at Standard 90 s in): stock 0–2 hits before
  she is under, OAE 24–29, GWX 17–29; every boat survives but one GWX seed (sunk at 575 s).
- With the crew-rated rate of fire and spread (2026-12-13, first reading, since replaced
  by the owner's table; the default rating 3 laid within 0.44 of `Max error angle`): stock 74–80
  rounds, 14–17 hits, integrity 1.00; OAE 917–1554 rounds, 202–264 hits, first hit 17–23 s,
  leak 68–141 s, integrity 0.65–0.79 at 3 min, 0.22–0.60 at 5 min, 0.00–0.22 at 10 min,
  **sunk at 342 s and 514 s on 2 of 4 seeds** (within the owner's ceiling of not lost
  before 5 min, past the earlier "afloat on every seed"; the stopgap is not refitted); GWX
  1465–1498 rounds, 184–219 hits, integrity 0.83–0.96 / 0.59–0.77 / 0.22–0.50, afloat. Dive
  test: stock 3–4 hits before she is under, OAE 46–77 (one seed sunk at 227 s), GWX 35–53.
  The figures above are from before.
- With the owner's crew table (2026-12-13; default rating 3: skill 0.8, spread 0.2 of the
  angle, pause up to 0.4 of `Max fire wait`): stock 89–90 rounds, 22–29 hits, integrity
  1.00; OAE 895–1531 rounds, 338–558 hits, first hit 17–18 s, leak 39–109 s, integrity
  0.65–0.69 at 3 min, **sunk on every seed: 234, 263, 461, 491 s** (two before 5 min, the
  test's ceiling, so `real_shelling_ten_minutes_at_900_m` fails on OAE; the owner finds a
  loss after 6–9 min right; the stopgap is not tuned to it); GWX 1100–1717 rounds, 416–506
  hits, integrity 0.70–0.77 / 0.50–0.59 / 0.05–0.25, afloat. Dive test: stock 5–10 hits
  before she is under; OAE 152–162, every boat lost after the dive (316–605 s; the test's
  "usually survives" fails); GWX passes.
- Unchanged by the equipment armour and the shared skill scale (2026-12-13): the hull
  figures are the same to the round. The 20 mm never passes the hull armour (OAE effect
  5–40 against 40); every hull and leak loss comes from the merchant's 5-inch and 3-inch
  (in OAE seed 1, 49 such hits of 558), which a veteran crew now lays within 0.2 of the
  error angle.
- With the penetration rule for the hull (2026-12-13, Armour above; before it the same
  run gave stock 1.00 throughout, OAE sunk at 234–491 s, GWX 0.05–0.25 at 10 min and
  afloat): stock 89–90 rounds, 22–29 hits, first leak 55–247 s, integrity 0.65–0.88 at
  3 min, 0.67–0.73 at 5 min, **0.51–0.62 at 10 min** (no flooding to speak of, afloat and
  level; below the test's 0.75 bar from the observed 7–17 %: the stock check fails); OAE
  661–1223 rounds, 229–473 hits, integrity 0.32–0.63 at 3 min, sunk at 205–452 s (seed 4
  at 205 s, 5 s inside the 210 s floor: fails); GWX 1029–1515 rounds, 394–486 hits,
  integrity 0.65 at 3 min, 0.45 at 5 min, 0.00–0.17 at 10 min, sunk on 2 of 4 seeds
  (522, 588 s). Dive test: stock 5–10 hits before she is under, the hull 0.85–0.94 (was
  1.00); OAE 153–157, every boat lost after the dive; GWX one seed afloat. Comparing `AP`
  with the level alone (no factor, tried first): stock 0.02–0.33 at 10 min and one seed
  sunk after the dive, OAE sunk at 191–218 s.
- With the owner's aim and hit rules on top (2026-12-13: a silhouette point per volley;
  tower and casing hits spare the hull): stock 89–90 rounds, 22–28 hits, integrity
  0.69–0.81 / 0.44–0.70 / **0.31–0.51** at 3 / 5 / 10 min, afloat, level; OAE sunk at
  106–121 s on every seed; GWX sunk at 240–302 s on every seed. Most hull loss now comes
  from rounds at and under the waterline (the vertical error σ ≈ 1.4 m at 900 m spills
  many aim points on the 1.3 m hull strip into the water: leaks, a *guess* to revisit).
  The checks fail on the stock 0.75 bar and the OAE 210 s / GWX 300 s floors.
- With the zones' flooding rule for waterline hits (2026-12-13, Hits above) and the
  casing sparing the compartments: stock 89–90 rounds, 15–22 hits, **no leak on any
  seed**, integrity 0.71–0.86 / 0.50–0.77 / 0.40–0.65 at 3 / 5 / 10 min (all hull wear;
  below the 0.75 bar); OAE sunk at 106–122 s on every seed (one 5-inch hit at the
  waterline holes up to half a compartment: 0.1 × charge against 1000 points, past the
  0.01 `Critic Flotation`); GWX sunk at 266–354 s on every seed (below the 300 s floor on
  two). Dive test passes on every set; Dover (stock, 2 min) 2 hits, hull 0.861.
- With the hole made by the hit's own compartment damage (effect on the `HitPoints`
  scale, no extra factor) and casing hits no longer wearing a boat's hull points (they
  did, through the ships' structure branch): stock 89–90 rounds, 15–22 hits, no leak,
  integrity 0.94–1.00 / 0.94–0.96 / 0.88–0.96 at 3 / 5 / 10 min; OAE 937–1354 rounds,
  184–272 hits, first leak 22–51 s, sunk at 276–495 s on three seeds, afloat at ten
  minutes on one (0.22 integrity, 0.78 flooded); GWX 1696–1763 rounds, 273–324 hits,
  leaks from 52–184 s but never past the flooding mark, afloat on every seed (0.28–0.35
  integrity). All checks pass. Hits at the waterline are a minority (an OAE trace over
  four seeds: 33 of 234 hits, 1 in 7, land 0.2 m up or lower), but each holes a
  400-point compartment by up to about 0.6, so a pack boat floods only after several.

Escort rates of fire (`real_gunfire_escort_rates`: every escort class, cfg `UnitType` 3–4,
its 1942-06 fit, stopped broadside 900 m from the stopped, surfaced boat, 120 s; every
mount stays within its data's ceiling, fires at least the full loads the slowest (green)
crew would fire between its first and last round, and props fire nothing).
`real_gunfire_open_fire_distances` checks each set's `Sim.cfg` triples and that a
destroyer's light flak fires 300 m inside `[AI AA guns] Max fire range` and not 400 m beyond
it while the main guns fire at both (stock also at 1.5 km: main guns only).

With the owner's crew table (2026-12-13, default veteran crews, pause up to 0.4 of `Max fire
wait`): per mount stock 4.7-inch singles 11–12 rounds a minute, 4-inch twins 16–18; OAE
4-inch twins 21–25, 4.7-inch twins 17.5, 5-inch singles 6; 20 mm stock 75–248, OAE 243–365,
GWX 143–235; 2-pdr quadruples 107–224; 40 mm twins 61–124. Whole ships: stock 185–1077
rounds a minute (8.7 rounds/s, up to 48 in one second); OAE 18–1151 (6.7, up to 37); GWX
5–1802 (7.0, up to 66). `real_gunfire_open_fire_distances` with the boat stopped: stock and
OAE escorts see her and fire as at 6 kn (fewer rounds); the GWX destroyer does not see a
stopped boat at 3.2 or 3.9 km and fires nothing (ships fire only at what their lookouts
hold).

With the first reading of the rate model (2026-12-13; default crews): stock 4.7-inch singles 9–11 rounds a
minute, 4-inch twins 13–15; OAE 4-inch twins 20–22, 4.7-inch twins 16–18, 5-inch singles
(Type 34) 5; GWX alike. Light flak fell most: 20 mm stock 68–194, OAE 147–313 (GE
quadruples), GWX 127–206; 2-pdr quadruples 82–207; 40 mm twins 50–110. Whole ships: stock
154–937 rounds a minute (7.5 rounds/s on average, up to 48 in one second); OAE 15–1015 (6.0
rounds/s, up to 36); GWX 4–1545 (6.0 rounds/s, up to 65). Before the rate model (the pause
drawn up to `Max fire wait` including the reload, no volley cap), per mount, rounds a minute: stock 4.7-inch singles 8–9 (data 3 s a round), 4-inch
twins 13–15; OAE 4-inch twins (Hunt, `4inMk19`: clip 2, 1 s + 2 s) 21–23, 4.7-inch twins
19, 5-inch singles (Type 34, 10 s) 6.5; light flak 20 mm 260–330, 2-pdr quadruple 320, 40 mm
twins 90. Whole ships: stock 257–1188 rounds a minute (16 classes, 10 rounds/s on average,
up to 60 in one second); OAE 20–1475 (23 classes, 8.4 rounds/s, up to 51); GWX 5–2149 (31
classes, 7.8 rounds/s, up to 90, the GWX Fletcher's seven 20 mm). Before the props fix the
same, plus the OAE and GWX props firing (2 rounds in 120 s per range finder).

To measure in the original: rate of fire of the deck gun and flak with a normal crew, hit
rates by range and sea state, how many hits sink a merchant, damage of shell hits to the
boat, the time gun crews need before a dive.

## Land defences

Module `land` (`src/crates/opensh-sim/src/land.rs`; the campaign side in `campaign.md`, "The
living world"). Coast batteries, flak sites and searchlights of the campaign's land layer
near the boat, kept in their own table (`state.land`, not units: they neither move nor take
damage yet). The game adds a land group's sites when it streams in
(`land::add_sites(state, vfs, &LandCatalog, date, &specs)`, specs from
`opensh_campaign::world::land::site_specs`) and drops them when it leaves
(`land::remove_group`). Saved as `land`.

| Item | Rule |
|------|------|
| Sites | Every land-layer unit but air bases (`Type` 406) and naval bases (407). Its guns: the class's `data/Land/<F>/<F>.eqp` links and `.sim` guns on the date (`GunLibrary::unit_guns`, as ships; *data*: stock `CDBunker*` carry 15-inch, 8-inch and 4.7-inch twin or single mounts, `CDAAPlatform` flak by its loadout). Kind: a class named `*SearchLight*` is a searchlight (no guns in any set); a site with only anti-aircraft mounts is flak; else a battery. Side, crew rating, position from the layer (*data*). |
| Fire | Batteries and flak fire at the nearest surfaced hostile submarine within the lower of the gun's range and `[AI Cannons]` (flak: `[AI AA guns]`) `Max fire range` (*data*, as ships), each gun at its round time plus the AI's pause before each volley as for ships (uniform up to `Max fire wait` × the crew's pause factor, a volley being the clip, at most 10 rounds; *data*), spread over the volley's rounds. They fire only at a boat seen. Every land unit's `.sns` links the AI's visual set (*data*), so a site sees out to `AI_Sensors.dat` `AI_Visual` `MaxRange` (*data*: stock 8000 m, OAE 9000, GWX 17 000) within the visibility; in the dark (daylight below the visual model's 0.7, `sensors::SILHOUETTE_NIGHT_LIGHT`) only a hull's silhouette out to 3 km (`sensors::SILHOUETTE_NIGHT_RANGE`, the visual model's night rule, fitted to an observation). A searchlight does not help them see (the owner, 2026-12-13): it comes on once the boat is spotted ("Searchlights" below). The owner (2026-12-13, `notes/observed/campaign-world.md`): shore batteries and flak open up on a surfaced boat in range. |
| Shells | Fired from the ground height at the site (the world relief through the simulation's sea-floor source, *data*); without a relief 15 m (`SITE_HEIGHT_M`, *guess*). Time of flight from the gun's ballistics. Each volley lays on a random point of the boat's silhouette above the water, as ships' guns (`guns::silhouette_aim`; the owner, 2026-12-13). The fall round it: uniform across the line ± range × tan(`Max error angle` × the crew's spread factor), along it ± twice that (*guess*); within the boat's outline across (the tower's span for an aim point above the casing, else the hull's) and her half-length along plus 10 m (`FALL_BAND_M`), a hit at that place on her (`LandShellHit`, then `damage::shell_hit` with the gun's damage record, armour rules as for ships' guns); else a splash (`ShellBurst`). Every round: `LandGunFired`. |

Numbers (`opensh-campaign` `tests/it/real_world.rs`, `real_world_land_defences`): stock 121
land groups with 267 sites (173 batteries, 94 searchlights, all Allied; no flak sites), OAE
677 and GWX 958 sites (batteries, flak and searchlights of the Allies, the Axis and
neutrals). A surfaced Type VIIC stopped 4 km off a stock battery near Dover for 2 minutes
by day drew 127 rounds and 7 hits; off a pack battery in Shetland 41 rounds, 1 to 4 hits
(hull figures with the penetration rule of 2026-12-13 under Guns "Hits": stock 0.767 after the
7 hits, was 1.0; OAE 0.900, GWX 0.855). At night 1.5 km off a searchlight of each set the
site sees the boat (the night silhouette) and its light burns on her within 10 s.

## Searchlights

Module `searchlight` (`src/crates/opensh-sim/src/searchlight.rs`; state `state.searchlights`,
saved as `searchlights`). The rule is the owner's (2026-12-13,
`notes/observed/campaign-world.md`), the same in all three sets and for ships and the shore:

| Item | Rule |
|------|------|
| Lights | A ship's: one per `L` mount of her `.eqp` on the date and loadout (*data*: `REF_small`, `REF_big`, `GE_SL_75cm` links; stock 33 sea classes, escorts, cruisers, battleships, carriers, PT boats), registered by `guns::equip_units`. A shore light: one per searchlight site (`land::add_sites`). |
| On | Only in the dark (daylight below 0.7, as the visual model), when a contact its owner has **spotted** is within 2 km (`REACH_M`, the owner): a ship's held sensor contact, a site's sight (`land`). It takes the nearest such contact (hostile ships, surfaced submarines) and goes dark when none is left within reach or by day. Spotting comes first; the light helps nobody see (night spotting stays the lookouts' `Sim.cfg` `[Visual]` and the sites' sight). The data's `restr_dist = 200` under the turret blocks' `Debug` is not the reach (the owner). |
| Sweep | Back and forth round the contact's bearing: ± 45° while only vaguely sighted, ± 22° once firmly identified (the owner); "firmly identified" is held 20 s (`IDENTIFY_S`, *guess*: the simulation keeps no identification level); one sweep there and back 8 s (*guess*). |
| Picture | `searchlight::beams(state)`: each burning light's origin (a ship's 10 m above her waterline, a site's 5 m above its ground, *guesses*), direction with the sweep, reach. The game passes them through `CombatView::searchlights` to the renderer (`opensh_render::SearchBeam`): a glare at the lamp, a pale cone (1.5° half-angle, *guess*) fading with distance, ending on the sea or at the reach, and a light where it falls. |

Numbers (`opensh-sim` `tests/real_gunfire.rs`, `real_gunfire_escort_searchlights`): stock 32
of 56 ship classes carry lights (the `BB*` up to 6, destroyers 1–3), OAE 79 of 200, GWX 111
of 186. A destroyer 1500 m from a surfaced boat at night lights her once her lookouts hold
her (stock C class 33 s, OAE 27 s, GWX A&B 46 s), never by day. The campaign's land test
(`real_world_land_defences`) checks one light per searchlight site.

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
| Triggers | A fresh fix (≤ 5 s), acted on after the crew's reaction delay: visual, radar or sonar → Attack (if armed and the fix is then ≤ 120 s old), hydrophone (or an older fix) → Investigate; a contact once noticed is acted on even if it fades during the delay (a boat heard for a few seconds as she slips past is investigated at her last datum; it used to be forgotten, test `a_brief_hydrophone_contact_is_investigated`); a torpedo hit on own side within 5 km → Investigate at the hit; a partner's call → Investigate at its datum. |
| Fixes | Best of sonar (exact), visual and radar (exact), hydrophone (bearing exact, range × 0.6..1.4, redrawn every 30 s); a partner's fix when better (voice radio). |
| Radar | Ships with a dated `.sns` `R` link (`Type271`, `Type286`, `TypeSG` ...: `AI_Sensors.dat` `Type` 1 `MaxRange`, `MinSurface` *(data)*) sweep once a second: a surfaced boat (echo length × 2.5 m) or a raised periscope head above the water (0.1 m²) within `air::radar_range` and the radar horizon 4120 m × (√aerial + √target), aerial 0.8 × mast *(guess)*; detection time 5 s × (1 + r / range), track dropped 30 s after the last echo *(guesses, as the aircraft's)*. |
| Depth | Set from the range at which the sonar lost the boat under its beam (< 800 m): r × tan 10° + own keel; else the charges' default depth *(data: 25 m)*; ± the crew's depth error. |
| Attack | Approach at 15 kt *(historical)* (≤ 0.8 × max) to the lead point (boat's velocity × time to go) plus the crew's aim error; release when the aim is half a pattern length astern; pattern = the doctrine's 6 or 10 charges, racks alternate one every 3 s off the stern, each thrower fires once mid-pattern at its middle throw range (stock 75 m) to its side; every second charge 15 m deeper. `DepthChargesInWater { escort, count }` at release. Then open out to 800 m and re-attack if the fix is ≤ 120 s old, else search from the dead-reckoned datum. An approach without a release for 600 s runs out and comes in again (no escort circles a datum). Out of charges → search. |
| Creeping attack | Doctrine from June 1943, with a partner: the escort holding its own sonar fix becomes `Direct` (holds 1000 m off, slow, pinging); the partner attacks with its sonar off at 5 kt *(historical: [SON] about 5 kt)* on the director's fix, a pattern of 2 × the doctrine's charges spaced 25 m *(guesses)*. When the partner is done the director attacks itself. |
| Hedgehog | Fits with `Hhog` (`guns.sim` `wpn_Hedgehog` *(data)*: 10 salvos, `max_range` 172 m, ring `diameter` 61 m, reload 180 s; bomb `DC_X_H`: 7.3 m/s, contact only, range 30 m, impulse 1000). Used instead of a pattern when loaded and the sonar fix is ≤ 20 s old *(guess)*: approach at ≤ 10 kt *(guess)*, fire when the lead point is at the throw range within 20° of the bow; 24 bombs *(historical [HH])* land on the ring; `HedgehogFired { escort, position, count }`. Bombs sink and explode only on a hull (box length × beam, −8..+3 m about the boat's reference *(guess)*), else vanish below 400 m without a sound (manual: no blind zone from misses). |
| Coordination | From 1941 *(doctrine)* an escort that starts a hunt calls the nearest free escort of its side within 12 km *(guess)*: `EscortCalled { escort, by }`; in a convoy only while hunters ≤ the doctrine's share of its escorts (⅓, from 1943 ½; at least 1). Partners share their best fix. |
| Give up | After `Lost contact time` *(data: stock 15 min, OAE and GWX 30)* × doctrine persistence (1 / 1.2 / 1.3) × crew (0.25 + 1.75 × skill^4.2, `PERSISTENCE_EXPONENT`: green 0.25, 0.4: 0.29, 0.6: 0.46, veteran 0.94, elite 2; refitted 2026-12-13 for the even skill steps so the stock veteran's give-up times hold, was 0.25 + 1.75 × skill² on the old scale) without a fix, counted from the start of the search *(guesses fitted to the owner's rule of thumb, the owner, 2026-12-12, from play: in stock a destroyer with your datum usually hunts 10–30 min, then gives up and rejoins; elite crews in the big mods can keep at it for hours; was 1 / 2 / 4 × (0.5 + 0.5 × skill), a stock veteran searched 51 min in 1943)*. Test `escorts_give_up_a_lost_hunt_by_data_date_and_crew` (time from losing the boat to the give-up, the attack on the last datum included): stock veteran 26.1 / 28.9 / 30.3 min in 1940 / 1941 / 1943 (on the old scale 25.6 / 28.9 / 30.5; the even steps with the old exponent gave 28.6 / 31.9 / 33.6), a green crew 16.6 min (1941; was 17.8), an elite crew with the packs' 30 min in 1943 90 min (was 90); a convoy escort also when farther than the doctrine's leash (6 / 12 / 25 km) from its station without a fresh contact. `EscortGaveUp { escort }`; the convoy (or the helmsman) brings it back. |
| Star shells | At night (daylight < 0.3 *(guess)*) a hunting escort fires one star shell a minute *(guess)* over its datum within 6000 m (`Sim.cfg [AI Cannons] Max fire range` *(data)*) while its guns carry `SS` rounds *(data)*; under the Raspberry doctrine (Feb 1942 - May 1943, [WATU]) the escorts of a torpedoed ship's convoy on patrol fire one 1500 m outward. `StarShell { escort, position }`; `AswState::illumination` lights targets within 1500 m for 60 s, taking up to 70 % of the darkness away *(guesses)*; the visual sensors use it like a fire's glow. |
| Crew | `CrewRating` 0..4 → skill (r + 1) / 5 = 0.2 / 0.4 / 0.6 / 0.8 / 1 (the owner, 2026-12-13: one rating, one skill for the guns and the escort crew; was the air bases' 0.2 / 0.35 / 0.5 / 0.7 / 1 of `CrewAI.cfg`): reaction delay 60 s × (1 − skill) (veteran 12 s, was 18 s), aim error 20 m + 150 m × (1 − skill) (veteran 50 m, was 65 m), depth error ± 30 m × (1 − skill) (veteran 6 m, was 9 m), search time × (0.25 + 1.75 × skill^4.2) *(guesses)*. `asw::set_crew_rating` (the mission loader calls it). |
| Charges | `launch` sets the depth ± the charge's precision *(data: ± 5 m)*, min 2 m; `DepthChargeLaunched`. They sink at the fall speed *(data: 3 m/s)* and detonate at their depth, measured from the still sea level (y = 0), within one tick's sink (0.15 m; test `a_charge_goes_off_at_its_set_depth_after_sinking_there`: 10–150 m settings go off at exactly the setting after depth / 3 m/s) (or on the bottom later): `Explosion` (impulse *(data: 1000)*, `DepthChargeDetonated { position, strength, range }`), acoustic disturbance. Damage: see Damage, shock. |
| Ramming | A surfaced boat with a fresh fix within 4 km *(guess)*: the escort comes at it at its maximum speed in every mode but patrol, steering the turning-circle tangent onto the intercept point and opening out from a boat inside its circle (`ram::steer`, "Ramming"; it used to aim one closing time ahead and could circle a boat close abeam) (`notes/manual/enemy-threats.md`: surfaced boats face ramming; the owner, 2026-12-12, from play: escorts are the ones that really come at you). `state.ram.target(escort)` shows it. Merchants ram only a boat close off the bow ("Ramming"). |
| Randomness | Precision and hydrophone range draws from `SimState::seed` (`damage::unit_random`). |

Doctrine (`asw::Doctrine::for_date`, from `AswState::date` = the `equip` date; history in
`notes/history/convoy-escort-practice.md`, `asw.md`):

| | to 1940 | 1941 | 1942 | from Jan 1943 | from Jun 1943 |
|-|-|-|-|-|-|
| Pattern | 6 | 6 | 10 | 10 | 10 | 
| Call a partner | no | yes | yes | yes | yes |
| Creeping attack | no | no | no | no | yes |
| Search persistence | 1 | 1.2 | 1.2 | 1.3 | 1.3 |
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
fit on 1941-06-01: `Type123P`, `Type128A`, 2 K-guns, 2 racks) 1500 m ahead of the merchant
on its course and speed. `mission::slice_scenario` is unchanged. The class comes from
`asw::slice_escort_class`: `COFlower`; else a corvette (`UnitType` 1) whose class id starts
with it (OAE: `COFlowerV2`, 1 rack and 1 K-gun); else the data's first corvette by class id;
the stand-in (no model in a data set without the stock corvette's folder, drawn as the
missing-model box) only when the data has no corvette.

Numbers (`tests/asw.rs`): a stopped escort with a boat creeping at 5 kt, 60 m deep, 1000 m
away: first charge after 353 s, 10 charges, pattern centre 91 m from the boat. Real data
(`tests/real_asw.rs`, group `real_asw`): stock 2 charges / 4 launchers, OAE 8 / 27, GWX
3 / 21; all three load the slice escort scenario with an escort whose model is in the set
(stock and GWX `COFlower`, OAE `COFlowerV2`).

Ramming (`tests/asw.rs`): a stopped escort sights a stopped surfaced boat 2 km off and
rams it after 299 s at 16 kt closing: the boat breaks (integrity 0), the escort keeps 0.75.

**Escorts at night** (test `real_asw_night_surfaced_boat`, stock). Observed by an agent
playing the original stock game (2026-12-12): a clear, calm, moonless night, two destroyers
2.5 and 5.5 km north of a surfaced Type VIIC steaming east at 6 kn with a convoy, the boat
coming north at one third (9–10 kn); the first star shell rose about 64 s after the start,
"We're under attack" came at 70–76 s, hits from about 80 s, a searchlight on the escort at
about 150 s, the boat was lost after 190–240 s (three tries); a boat that dived at the first
sighting was not attacked. OpenSH with the stock destroyer (`DDCClass`, its 1941 guns with
star shells; no radar on the date) and the same geometry, daylight 0: sighted after 44 s at
2289 m, star shell at 62 s, first round 59 s, first hit 87–160 s, the boat lost after 207 s
(three seeds; test bounds: seen ≤ 90 s, star shell and gunfire ≤ 120 s, a hit within 2 min of
the first round, lost ≤ 300 s). Before the fit the stock light term (`1 − 0.8 × (1 −
daylight)`, 0.2 at full dark) gave a sighting only after 348 s at 1342 m; the fit is
`sensors::SILHOUETTE_NIGHT_LIGHT` = 0.7 within `SILHOUETTE_NIGHT_RANGE` = 3 km (the floor
was first unlimited and let a dark tanker be seen from 13 km, as far as a burning one; the
range cap keeps a fire's light meaningful): a hull above the water (a ship, a surfaced boat) is
seen by at least that light, its silhouette against the night sky's horizon ("Sensors",
Range), while periscope heads keep the full darkness (the owner's rule of thumb that night
shrinks periscope sightings a great deal stands; `tests/periscope.rs` unchanged). The sim now
computes its daylight from the mission's clock ("Daylight"); the observed night is about
0.14 there (starlight), below the silhouette floor, so the fit stands; overcast and moonlit
nights are open to observation. Not modelled yet (effects and game, later pass): the star shell's light
in the sky (a soft white disc with a halo, sinking slowly, about half a minute, then the
next) and the lit sea and hulls under it; the escort's searchlight (a bright disc and beam,
the hull lit round it; since 2026-12-13 the sim drives ships' lights, "Searchlights"); muzzle flashes and splashes at
night; the boat's "under attack" and damage message lines; the contact dialog that comes back
after it is answered.

**The academy's convoy course** (test group `real_academy`, stock). The owner's report
(2026-12-12): surfaced at speed by day in plain view of two escorts 1–3 km off, the boat was
never attacked. The course's own pages expect the opposite ("The enemy will attack you";
escorts hunt a detected boat with hydrophones and depth charges). Causes: the convoy group's
command unit carries the 99-day "until spawned" delay with no event to spawn it, so the
mission script kept the whole convoy, escorts included, out of play ("Missions"); and a
contact heard only briefly was forgotten before the crew's reaction delay ran. Now
(seed 1, June 1939 at 19:35, daylight 0.93): both escorts (a Hunt-class destroyer with 40
charges, crew rating 1; an armed trawler without charges in the 1939 fit) are in play; a
boat surfaced at full speed is sighted at 50 s (990 m), hit by the destroyer's guns from 69 s,
hunted from 90 s, and the destroyer comes within 300 m at 643 s (it opens out from a boat
inside its turning circle first: about 2.5 km, "Ramming") and rams; a boat that dives to 60 m
silent at slow after the sighting is still hunted, with the sonar, 5 minutes later; a boat
that stays at 30 m at slow gets a 6-charge pattern 111 s after diving. The trawler shells a
surfaced boat but, without charges, keeps its station. A sweep over the academy courses and
the English single missions (each boat surfaced and stopped 1500 m abeam of the nearest
hostile escort, day, calm) finds every mission with hostile escorts engaging within 30 s;
the other academy courses and the harbour raid have no hostile escorts at the start.

Checks against the owner's rule of thumb (the owner, 2026-12-12, from play: a stock
destroyer with your datum hunts 10–30 min, then gives up; elite crews in the big mods for
hours; active sonar reliably holds the boat inside about 1500–2000 m; at periscope depth the
boat is exposed to lookouts and noisier moving fast; going deep to 100 m does not hide it in
stock, slow and silent does far more), `tests/asw.rs`: give-up times above
(`escorts_give_up_a_lost_hunt_by_data_date_and_crew`); the generic sonar gains a boat 80 m
deep broadside at 1500 m in 270 s and holds it while it opens to 2100 m
(`active_sonar_holds_the_boat_inside_two_kilometres`); a raised attack scope at 5 kt 1200 m
off is sighted and hunted after 47 s, the same boat 100 m down is not seen, and at 7 kt the
screw cavitates at periscope depth (noise × 2 against 100 m)
(`periscope_depth_exposes_the_boat_and_fast_is_loud`); the hydrophone hears a 5 kt boat
as far at 100 m as at 20 m (1383 m), rigged silent at 2 kt only 277 m, and the sonar gains a
boat 100 m down at 1500 m (`depth_alone_does_not_hide_the_boat_slow_and_silent_does`). No
data value was changed: all four already held except the give-up times.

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
| Station keeping | Every member steers the guide's velocity + its station error / 180 s (≤ 2 kt; escorts 4 kt); farther than 2.5 km (`rejoin_distance`) it runs straight for the station's lead point at full speed (escorts 95 %). Speeds are planned with what the ship can make now (flank × the flooding's `DamageState::speed_factor`) and ordered as a share of the undamaged flank speed, as the engines take them (a ship at 0.6 makes 0.6 × the speed ordered). Inside the rejoin distance a ship faster than the convoy always closes, so an escort regains its station in a time bounded by its speed over the convoy's (test `escort_regains_its_station_from_the_rejoin_boundary`: from 2.5 km ± 50 m astern or ahead, whole or flooded to 0.6 and 0.5 of flank, back within 300 m in 16-71 min at 7 kt). |
| Screen | Escorts (members with launchers or a sonar) within 1 km of their station (`weave_distance`, *guess*; farther off they steer straight for it) weave about their station course: legs of 210 s *(historical: 15-17 changes in a ~57 min plan, [ASW])* at ±θ with cos θ = wanted speed / weave speed; weave speed = wanted + 2 kt, at least 12 kt *(historical [ASW])*, at most 90 % of flank, legs never wider than 60°. Their sonar sweeps on station *(historical [CWA])*. A hunting escort is the escort AI's (`asw`); back on patrol it rejoins. |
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

Real data (`opensh-campaign/tests/it/real_convoy.rs`, group `real_convoy`, `--ignored`,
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
  "Sinking motion"; without a floor at 150 m, `WRECK_REST_DEPTH`) and stays there; its oil
  slick and debris stay on the surface ("Hazards and aftermath", "Aftermath").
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
floor; two runs are identical. Real data (`opensh` `tests/it/real_seabed.rs`): see `game.md`.

## Collisions

Module `collision` (`src/crates/opensh-sim/src/collision.rs`), run after physics.
- *Shapes*: every live ship and submarine is an oriented box, length × beam at its heading
  *(data: cfg Length/Width)*. Vertically a ship runs from its keel (`−draught`) to 0.8 ×
  draught above the waterline *(guess)*; a submarine from its keel to its tower top above
  the surfaced waterline, from the boat's model (`SubmarineParams::tower_height`: the
  highest point of the tower carrying the periscopes, masts left out; stock VIIC 5.72 m
  *(data)*; a class without a model 4.7 m *(historical, VIIC)*). So a deep boat passes
  under a keel and a boat at periscope depth (stock VIIC tower top 1.75 m down) is hit by a
  ship of more than 1.75 m draught. The data's `.zon` damage boxes are not used yet: they sit in the model's node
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
  A boat in a collision with a ship takes its hull damage × `Tuning::boat_collision_factor`
  (*data*: the pack's `hsie.ini` `Val17`, OAE 16, GWX 8; stock 1; `opensh::profile` reads
  it, with the profile key `[REPAIR] BoatCollisionFactor` as the stand-in when the file is
  missing); the ship's damage is unchanged. Test
  `the_collision_factor_scales_the_boats_damage_only` (2 kt ram: the boat loses 0.038 at
  factor 1, 0.307 at 8).
- *Event*: `SimEventKind::Collision { a, b, speed }` (closing speed, m/s) once per contact;
  `Damaged` for each unit damaged; attention `Collision { other }` for the player.
- *Sea floor*: see "Sea floor" (`seabed`).

Tests (`tests/collision.rs`): head-on 8 + 8 kt (two 14 000 t cargo ships, 8.2 m/s
closing): both stop and back off slightly, integrity 0.32 each, both afloat; glancing
(parallel, 0.13 m/s closing): integrity 0.998; a cargo ship crossing over a boat at 30 m
keel: no contact; at periscope depth (keel 12 m): hit and broken.

## Hazards and aftermath

Module `hazards` (`src/crates/opensh-sim/src/hazards/`: `field` minefields and nets, `survivors`,
`save`), run after collisions. What the original does: the owner's account
(`notes/observed/hazards.md`, the owner, 2026-12-13): minefields guard harbour approaches and
channels, touching a mine does heavy damage and often sinks the boat; nets block entrances at
depth, stop and damage the boat, the way past is the gap or over on the surface; a sinking
ship puts out lifeboats and men in the water that drift for a while, atmosphere only (no
pickup). Values: `open-values.md` (Hazards).

- *Fields* (`HazardState::add_field`, `fields()`): the missions' `[OrdnanceUnit N]`
  (`add_mission_fields`, the mission loader) and the campaign layers' ordnance active at the
  patrol's start (`opensh::hazards::add_campaign_fields`) become `Field`s: kind (minefield
  `Type` 500 / net 501), owner (`Side`, else the roster's side of its `Origin`), the line of
  points (a net from the entity's `Long`/`Lat` through its waypoints; a minefield through its
  waypoints, the waypoint `Radius` in km its width there), `Density` (percent of squares
  holding a mine, *Likely*),
  the depth band `HeightIntervalMin/Max` and a net's `Height` (its top). A field with no
  line (or no density) is dropped: 2 stock, 2 OAE, 8 GWX of 124 / 503 / 580
  (`notes/formats/mis.md`).
- *Mines* are not stored: `mines_near(state, c, radius)` draws them for the field's squares
  along each segment (side = the minefield object's `SquareLength`, *data*: 20 m in all
  sets, `MineFieldDummy.dat`; the owner, 2026-12-13: squares that fill with mines): a square
  holds a mine with the chance `Density`/100 (over 100: one more for the whole part), at a
  random place in it and a random depth in the band (on the floor where that is shallower),
  all from a hash of the scenario seed, field and square. The same mine therefore comes back
  at the same place every time. A stock harbour field (75, 0.3 km wide) has about 560 mines a
  km of length.
- *Contact*: moored contact mines only, in every set (the owner). A submarine whose hull box
  (keel to tower top, length × beam) comes within the mine's body radius (from
  `NavalMine.dat`, 1.91 m) of a live mine of a field whose owner is hostile to it sets it
  off: `MineDetonated { unit, position }` and an `Explosion` at the mine. Its damage is the
  mine's own record (*data*: `NavalMine.zon` `Explossive` `AmmoDamageInfo`, stock and GWX
  effect 200–320, full-damage radius 2 m, outer 40 m; OAE 150–200, 10 m, 40 m; the owner
  gives the same), the effect rolled in its range and applied by `damage` exactly as a depth
  charge's record (`boat_depth_charge_damage`: full within `MinRadius`, falling to the
  hull-damage edge; ships `ship_depth_charge_effect` out to `MaxRadius`). The mine is
  remembered as gone (`detonated()`); this tick's blasts are `blasts()`. Own and neutral
  fields do nothing; ships are not affected. No detection: no report, no sound contact, not
  on the map (the owner); the crew learns of a mine when it goes off.
- *Nets*: the panels (87.4 m each, from `AntiSubNet.dat`) hang from the net's `Height`
  (+0.69 m) 37.15 m down or to the floor. A surfaced boat passes over (owner). A submerged
  boat whose hull box overlaps the net's line and depth is pushed back to the side its centre
  is on and stopped while closing; once per contact `NetContact { unit, position, speed }`
  and, from 50 kJ, a contact hit of `NET_DAMAGE_SHARE` (10 %) of the collision rule's charge
  for that energy (`damage::collision_hit`; *guess*: no damage record for a net in any
  set). Under the net's bottom it passes; the gap between two nets is open water.
- *Survivors* (`survivors()`; `hazards::data`): only when the data has the lifeboat models
  (`HazardConfig::survivors`, OAE and GWX; stock has none, the owner). A ship that sinks
  puts out the lifeboats its `.val` names (*data*: one `Lifeboat<size>` node creating a
  group of `Main_dummyLB.dat` with 1-5 slots of two boats: 2-10 boats; 46 OAE and 91 GWX
  ship models; other ships none; `HazardConfig::lifeboats_of`) and `round(L/20)` (2-8) men
  in the water (*guess*: in the packs they come from debris pieces landing in the water,
  which the simulation does not model) beside its hull, alternating sides. A lifeboat moves
  straight away from the wreck at its raft's mover speed and is gone when the mover's track
  ends (*data*: 325 m in 7200 s, GWX's second raft 540 m); a man floats where he is for
  20 min (*guess*); at most 96 at once. Event `SurvivorsLaunched { ship, position,
  lifeboats, swimmers, seen }` (`seen`: the player holds the ship as a contact). No pickup
  (owner).
- *Aftermath*: a wreck rests on the floor (`damage`, "Sinking motion"; "Sea floor"); the oil
  slick and debris from `fire` stay; survivors as above.
- *View*: `Snapshot.hazards: HazardView { mines (within 400 m of the player), nets (panels
  within 3 km: position at the panel's root, heading along the line), survivors (kind,
  position, heading, variant) }`.
- *Config*: `HazardConfig::load(vfs)` (`equip` in the mission loader) measures the mine and
  the net panel, reads the mine's damage record, the square side, the ships' lifeboat
  groups and the rafts' drift; stock values without the files.
- *Visible under water*: `visible_under_water(vfs, file, node)` reads a node's (or its
  nearest descendant's) `VisibleUnderWater` `Under` flag for the renderer (mine and net:
  true).
- *Saves*: section `hazards` (fields, set-off mines, net contacts, survivors, launched ships;
  the config is rebuilt).
- *Not done*: campaign fields are those of the patrol's start date; ships are not affected
  by mines or nets; the rowing boat of a lifeboat group is drawn as a raft.

Tests: unit (`hazards/tests.rs`, `field.rs`): a dense field sets off mines and damages the
boat; own fields and mines out of the depth band do nothing; a submerged boat into a net is
held between 60 and 70 m with one `NetContact` and damage, a surfaced one passes, one at
60 m passes under; a sinking puts out its 4 lifeboats and 6 men, the boats gone after their 2 h; none
without the models; the view lists mines and 12 net panels; save round trip; the cell
generator is deterministic, fills half the squares at density 50 and lifts mines onto a
shallow floor; a ship without a lifeboat group puts out only men; lifeboats drift 13-23 m in
5 min, men stay. Real data (`tests/real_hazards.rs`, three sets): the models measure as
above in all sets; mine records stock / GWX 200-320, 2 / 40 m, OAE 150-200, 10 / 40 m,
square 20 m, mine and net visible under water; 46 OAE and 91 GWX ship models with 2-10
lifeboats, rafts 326 m / 7200 s (GWX second 540 m); every ordnance unit reads (counts in
`notes/formats/mis.md`); the slice boat at 3 m/s and 28 m keel into a field of density 75
sets off a mine after 218-224 s: integrity stock 0.19, OAE 0.61, GWX 0.58; running on
at 28 m without orders, three minutes later stock and GWX are lost (after a second mine) and
OAE (0.22, two mines) is sinking past 83 m; into a net it is held 466 m north, speed 0, integrity 0.96-0.98; a sunk
merchant (`NKLS_`) puts out 11 survivors (4 lifeboats) in OAE and GWX, none in stock.

Point-blank survey (`real_hazards_point_blank_survey`; the owner, 2026-12-13: a mine hit is a
depth charge at point-blank range): each set's ship charge (170–230) and mine at the boat's
centre, surfaced and at 25 / 60 m, seeds 1–4, 20 min, with the zones' flooding rule, the
per-compartment spread and no depth factor; the damage-control team is manned before the
blast in every case (rerun 2026-12-13 so surfaced and dived compare fairly). Holding the
depth after the hit loses the boat in every set and case (the damage water makes it heavy
and it sinks past the crush depth the damage has lowered). Hit dived, then surfacing at
standard speed: one mine or charge is survived in OAE and GWX (0/4 lost) and in stock 0–2/4
for a charge, 2–4/4 for a mine; two (2 min apart) lose OAE on 0–3 of 4, GWX on 1–4, stock
always. Hit on the surface: OAE 0/4 lost to one or two; GWX 4/4 to one mine or one charge;
stock 3/4 to a mine, 0/4 to a charge. The team on the surface is 3 men in GWX and 4 in stock
against 8 in OAE (and 8 dived in every set; why the surfaced crew gives fewer men is not yet
checked), and that, more than the blast, is why surfaced GWX and stock boats fare worse than dived ones here. Not yet
as the owner says: GWX should usually be lost to one mine even when surfacing, and a boat hit
on the surface should fare better than one hit dived.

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
| Slots | Observed on the crew screen per type in the owner's screenshots of the original (2026-12-12, `notes/observed/crew-screen.md`; leader seat + places): `[II, VII, IX, XXI]` bridge 5, radio 2, command 6 (CE, NO, WP + 3), diesel and electric 7/9/9/11, bow torpedo 11/15/15/13, bow quarters 15/17/17/17, stern quarters 7/9/13/17, stern torpedo –/7/9/–, deck gun –/3/3/–, flak –/1/2/– (VIIB 1939, IXC 1943: follows the fit). Team 11 (1 + 10), observed on a Type VIIC's crew page by an agent playing the original stock game (the owner, 2026-12-13: the reference), the other types the same *(guess)*; its thresholds from the data's next larger row (12 men: 6.1 / 7.8 / 16). |
| Effect of a man | `QualEffect` of his rank if he holds the compartment's qualification, else 1 *(guess: key name; manual: specialists raise efficiency)*; × `1 − CoefFatigue·fatigue` × `1 − CoefMorale·(MoraleMax − morale)` *(guess: key names)*; wounded × 0.5 *(guess)*, dead 0. Qualification per compartment: bridge watch, radio radioman, command helmsman, engines machinist, torpedo rooms torpedoman, quarters medic, guns gunner / flak gunner, team repair *(data: roster petty officers carry the matching one)*. |
| Efficiency | Sum of the men's effect against the `[COMPARTMENT]` row whose `NumberOfCrew` equals the compartment's slots (next larger, else largest): below `Interval1` None, to `Interval2` Minimal, to `Interval3` Normal, else High *(data; key = slot count: Likely)*. The bridge officer leads the three top stations: the deck gun and flak add `BRIDGE_OFFICER_SHARE` (0.84, *fitted* to the owner's bars, 2026-12-13) × his effect there; a gun is None without a man at its own places (the owner, 2026-12-13, confirmed in play: officer + one man works the deck gun, the officer alone not the flak). `EfficiencyLevel::factor`: None 0, Minimal 0.5, Normal 1, High 1.25 *(guess)*. |
| Fatigue | Per 10 minutes (`FATIGUE_RATE_SECONDS` = 600; the owner, 2026-12-12; the data's rates fit it), `k` = 0 surfaced, 1 submerged *(Likely)*: `RegularFactor<c><k>`, + `SpecificFactor<c><k>` while the compartment works, + `BadWeather<c>` surfaced in rough sea; clamped to the rank's `FatigueMin..Max`. Working: bridge, radio, command always; diesel surfaced with the telegraph off stop; electric submerged with it off stop; torpedo rooms while a tube of the room reloads; guns while firing and the team while repairing (hooks `Crew::set_guns_firing`, `set_repairing`). Quarters: rest recovers the rank's `FatigueStep` per 10 min (seaman about 30 min from the maximum, petty officer 50 min, officer 2 h; owner), the quarters' negative `SpecificFactor` if the rank has no step. Stock: hard station 0.05 per 10 min (worn out in 100 min), quiet 0.01 (8.3 h); `BadWeather` 0.02 in rough sea surfaced. |
| Rough sea | WMO sea state ≥ 4 *(guess)*: guns cannot be manned, bad-weather fatigue. |
| Automatic moves | Dive (or start submerged): the diesel crew moves to the electric room while it has slots (manual); bridge and gun crews go to the quarters (menu: nobody outside submerged). Surface: the men moved come back to the diesels *(guess: the manual names the dive only)*; an empty bridge gets a watch from the quarters (manual). Guns manned: the watch goes to the quarters, its officer staying (observed, `notes/observed/crew-screen.md`); guns empty again: that watch returns (manual). |
| Orders | `crew::apply_command(state, unit, CrewCommand)`: `Man(c)` (men from the quarters until Normal or full; the damage-control team every place (1 + 10, the owner), from the quarters, then the bridge watch (its officer stays) and the gun crews, so surfaced and dived give the same team (filling to Normal left 4 / 3 men surfaced in stock / GWX, whose deck crews held the rest, against 8 dived); a gun station already full of men, as the crew config mans them at the start, is accepted rather than refused; other full rooms still give "compartment full"), `ToQuarters(c)`, `MoveCompartment { from, to }` (as many as needed, or all), `MoveMember { member, to }`, `BuryDead` (surfaced), `Station(c)` (the crew page's double click on a top title: every place of the bridge, deck gun or flak from the quarters, qualified men first, officers not taken; the bridge sends the gun crews below, a gun the watch but its officer; the owner, 2026-12-13, screenshots; other compartments as `Man`). Refusals (`CrewRefusal`, kept in the view) follow the game's messages: compartment / quarters full, no crew, same compartment, already in quarters, outside while submerged, guns in rough sea, watch and guns together, bury submerged, not accessible. |
| Officers' posts | `crew::posts`: roster `Index` 5 the watch officer (bridge), 3 / 13 / 8 the CE / NO / WP (command room) *(guess: order)*. `Crew::at_post(Post)`: the officer alive in his post's compartment (a post nobody holds counts as held). `refuse_orders` (before the orders are applied) drops helm orders (telegraph, speed, course, rudder, depth, crash dive) while the CE is away (`NoHelmsman`, string 4970) and fire at will at a fitted gun that is not crewed (`DeckGunNotCrewed` 647 "Not enough crew on Forward Deck room, sir!", `FlakNotActive` 655 "Flak Gun not active, sir!"), each with `SimEventKind::OrderRefused`; nothing else changes (the owner, 2026-12-13, screenshots and play). `CrewView::away` lists the posts not held. |
| Morale | Wounded / killed (`Crew::wound`, `kill`): every man aboard changes by his rank's `Wounded` / `Dead`; a hit by one of the boat's torpedoes `TorpedoHit`; a ship it hit sinking `SunkShips`; clamped to `MoraleMin..Max` *(data values, use Likely)*. `MoraleStep` unused (meaning unknown); `FatigueStep` is the quarters' recovery. |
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
| `Repair` (damage-control team) | The team's efficiency where it is: its place and leak sealing ("Damage control"; the local crews seal at 0.5 × their factor on their own, manual); repairs scale with `Crew::strength` instead (the compartment's crew, the team's on top); 0 while rigged for silent running (manual). `CrewCommand::Repair(Option<Compartment>)` sends it (handled by `damage::repair::assign`). While it seals or repairs the team counts as working (fatigue). |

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
