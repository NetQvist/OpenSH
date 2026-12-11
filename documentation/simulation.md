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
| Tick order | orders (AI appends its own) → physics → weapons → damage → sensors (`step.rs`). |
| Outputs | `SimEvent`s per tick; `Snapshot::capture` for render, UI and audio. |
| Randomness | Only from `SimState::seed`, mixed with tick and unit id (no global RNG, no call-order dependence). |
| Units | SI inside the simulation (m, s, kg, rad, m/s). Knots, feet, degrees only at the data and UI edges. |

## Who moves what
- `physics`: ships and submarines (engines, rudder, speed, turning, depth, diving, pitch/roll).
- `weapons`: torpedoes (run, depth keeping, range, hit tests against hulls).
- `damage`: reacts to hit events; hull integrity, flooding, sinking (it may drive the
  sinking motion of a wreck through `bodies`).
- `sensors`: contacts (visual first).
- `ai`: orders for AI units (waypoints).

## Unit data

Module `data` (`src/crates/opensh-sim/src/data.rs`; notes: `notes/content/units.md`,
`submarines.md`, `roster.md`, `notes/formats/sim.md`, `cfg.md`).

- **Names.** `.mis` `Class=` values are class ids: the unit cfg's `[Unit] ClassName`, not
  the folder name. `UnitCatalog::build(vfs)` scans `data/Sea/*/` (ships) and
  `data/Submarine/*/` (submarines), one cfg per folder (`<Folder>.cfg` first). `find`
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
| `propulsion.max_speed` | `.sim` `Propulsion.max_speed`, else cfg `MaxSpeed` (knots) |
| `propulsion.power` / `rpm` | `.sim` `Propulsion.eng_power` (horsepower: stock VIIC 3200, Fletcher 60000, matching historical shp; Likely) / `eng_rpm` |
| `telegraph` | cfg `[EngineProperties]` (submarines); ships: the stock table |
| `SubmarineParams.electric` | `.sim` `E_propulsion.max_speed` (else cfg `MaxSpeedSubmerged`), `eng_power`, `eng_rpm` |
| `submerged_mass` | `.sim` `Submerged.displacement`, else 1.14 × mass |
| `depths` | cfg `[Properties]` `SurfaceDepth PeriscopeDepth SnorkelDepth CrashDepth MaxDepth TorpLaunchMaxDepth` (defaults = stock VIIC) |
| `range_surfaced` / `range_submerged` | `.sim` `Ranges.Surfaced/Submerged` `miles`, `knots` |
| raw, unused yet | `drag_surfaced/submerged` (`drag.LR/UD`), `rudder_drag`, `gc_height`, `dive_plane_drag`, `ballast_flood_speed` |

- The `.sim` speed wins over the cfg because the mods retune it there: OAE and GWX keep the
  VIIC cfg at 17.0 kt but the `.sim` says 17.7 / 18.2 kt (modders change what has an
  effect; still to be confirmed in the original, see below).
- Real-data group `real_units` (`tests/real_units.rs`): every unit loads — stock 64
  (56 ships, 8 submarines), OAE 222 (200 / 22), GWX 209 (186 / 23), 0 failures, all with a
  model; 7 / 7 / 10 without power data (default time constant). Stock VIIC: 17.0 / 7.6 kt,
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
table. The engine throttle follows the telegraph at 0.2 of flank per second *(guess)*. Until the
first telegraph order a unit keeps its spawn speed (the helm shows the nearest step).

**Speed.** Per unit mass, `dv/dt = D(throttle·v_max) − D(v)` with drag
`D(v) = κ·v|v| + λ·v`: thrust balances the drag at the ordered speed, so the steady speed is
exactly `fraction × v_max` (propeller thrust ∝ rpm², rpm ∝ telegraph). `κ = η·P /
(m·(1+a)·v_max³)` from the data power `P` and mass `m` (η = 0.6 propulsive efficiency,
a = 0.1 added mass, both *(guess)*); without power data κ gives 90 s to 90 % speed
*(guess)*. `λ = 1/150 s` *(guess)* lets a stopped ship lose its last knots in minutes. Submarines use diesels/surfaced mass on the
surface (reference point less than 0.5 m down) and the electric plant/submerged mass
below; a flat battery gives no thrust. Flooding units get `v_max × damage.speed_factor`.

**Steering.** Rudder slews at 32° in 7.3 s (4.4°/s) to ±32° (hard over) *(historical:
notes/history/uboat-performance.md; Type VIIC, used for every ship)*. Turn rate: Nomoto first
order, `T·ṙ + r = K·δ` with `K = K′·u/L`, `T = T′·L/max(|u|, 0.5)` (public ship-manoeuvring
model), K′ = 0.89 *(historical calibration: the VIIC's 270 m circle at full speed, 32°)*,
T′ = 1.5 *(guess)*. Steady turning diameter `2L/(K′·δ)`, independent of speed: 4.0 L at
hard over (history: the VIIC's circle shrinks from 270 m at full to 230 m at slow). The course helmsman wants the rate
`min(r_max, √(2α|e|), |e|/(0.8·t))` (t = T + rudder travel time, α = r_max/(2t)) and orders
the rudder for it plus damping on the rate error *(guess: 2, 0.8, 2)*: no overshoot (tests: VIIC and a 140 m
cargo ship, 2°–135° course changes, < 0.5°).

**Depth (submarines).** Keel depth (the depth gauge) = reference-point depth +
`depths.surface`; the reference point is at sea level when surfaced (assumption for the
renderer: the model origin sits at the surfaced waterline). Ordered depth is clamped to
[`surface`, `max`] *(data)*. Depth helmsman: wanted vertical speed = error / 16 s, limited to
`(0.25 + u·sin 8°) m/s` (ballast + planes; × 1.6 in a crash dive; downward × the flooded
fraction of the main tanks). Tanks flood in 90 s (crash dive 60 s) and blow in 20 s; the
vertical speed lags 4 s behind (critically damped, no overshoot). All *(guess)*: no
historical flooding times were found; the crash-dive values are calibrated to the
manual's 27 s *(data)*, which the historical 25–30 s agrees with; history gives about
0.46 m/s depth change once submerged (speed not stated) vs the model's 0.7 m/s at standard. Surfacing aims 1 m above
sea level so the boat arrives; it never rises above y = 0. `CrashDive` = ordered depth
`CrashDepth` (manual: to 70 m at flank) + telegraph flank, ends within 1 m of it. While
damage says a boat is sinking, physics leaves its depth and attitude alone.

**Attitude (cosmetic).** Pitch = atan(vertical speed / max(|u|, 2 m/s)), ±15°, 3 s lag
(history: 12–15° normal dive angle). Heel = (u·r/g) rad, outward on the surface, inward
submerged, ±10°, 4 s lag *(guess)*. Surface ships
have no heave: physics never writes their height, and leaves pitch/roll to damage while
they flood or sink.

**Battery.** Drains submerged as `(|u|/u_ref)³ / (range/u_ref)` per second (`Ranges.Submerged`,
VIIC 80 nm at 4 kt → 20 h at 4 kt, 2.9 h at 7.6 kt *(data)*); recharges on the surface in
8 h *(guess; no historical figure found)*. No fuel model yet.

**Type VIIC (stock) in the model** (tests `tests/physics.rs`): flank 17.0 kt surfaced,
7.6 kt submerged (steady within 2 %); 90 % of flank from rest in 58 s (140 m cargo ship:
180 s); flank to 0.5 kt with engines stopped in 326 s; turning circle at flank, hard over,
271 m (3.7°/s, heel 3.3°; history 270 m); course change 90° at flank settles in 71 s; dive at standard to
periscope depth 47 s, to 50 m 127 s; surfacing from 50 m 81 s; crash dive from 12 kt to
periscope depth 25 s (manual "dive time" 27 s), to 69 m 99 s.

**To measure black-box in the original** (each *tuning* constant in `model.rs` stands for
one of these):
1. Which max speed applies when cfg and `.sim` differ (mod VIIC: cfg 17.0, `.sim` 17.7 /
   18.2 kt): steady flank speed of a mod VIIC.
2. Steady speed at every telegraph step, ahead and astern (confirms the fraction table and
   the step ↔ key mapping; is `BackEmergency` reachable?).
3. Time from all stop to 90 % of flank, surfaced and submerged (VIIC; a large merchant).
4. Coasting: time from flank to 1 kt after all stop; stopping time with full astern.
5. Telegraph response delay (engine spool-up) after an order.
6. Rudder: hard-over angle, time from amidships to hard over.
7. Turning circle diameter and time for 360° at hard over at flank, standard and slow,
   surfaced and submerged (is the diameter speed-independent?); speed loss in the turn.
8. Overshoot and time of the helmsman for 10°, 90°, 180° course changes.
9. Normal dive: time from surfaced to periscope depth and to 50 m at standard; vertical
   speed at depth vs speed; max dive angle.
10. Crash dive: time to periscope depth and to crash depth from surfaced at 12 kt and at
    flank (manual dive time VIIC 27 s, II 25–35 s, IX 35–42 s, XXI 25 s).
11. Surfacing time from 50 m and from periscope depth; emergency surface.
12. Depth reading when surfaced (does the gauge show `SurfaceDepth`?).
13. Battery: hours at 4 kt and at flank submerged; recharge time on the surface.
14. Heel in a hard turn surfaced and submerged; pitch when diving.

Open: rudder/plane drag and `drag.LR/UD` are unused (no speed loss in turns); speed
with a flat battery; snorkel, silent running, fuel; `MaxDepth` is a helmsman limit only
(hull crushing belongs to damage).

## Weapons

Module `weapons` (`src/crates/opensh-sim/src/weapons/`: `mod.rs` table, orders and tick;
`run.rs` torpedo motion and hull test; `load.rs` data). Slice model: straight-running
torpedoes; pattern (FaT/LuT) and acoustic torpedoes are loaded with their extra values but
run straight for now. Values marked *(guess)* are not in the data, the manual or history;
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
unit, and no reliable historical reload time was found)*: stock 1.32 → 792 s, the type XXI 0.35 →
210 s, OAE 1.271 → 763 s. External containers are listed but not used yet.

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
torpedo set deeper than the draught passes under (only the impact pistol is modelled).
The earliest contact counts. Before 150 m of run *(historical: notes/history/torpedoes.md;
arming impeller issued to U-boats; the data and manual give none)* the shooter cannot be hit and any other contact is a `TorpedoDud`. An armed
contact is a `TorpedoDud` with probability `WeaponsConfig::dud_chance` (default 0: the data
has the `DudTorpedoes` switch but no rate; history: 30–35 % of attacks failed in the 1940
Norwegian campaign, about 2 % defects for British torpedoes, so no single default; roll from seed, tick and torpedo id), otherwise
`TorpedoHit` plus `Explosion { strength: impulse }` at the contact point.

**To measure black-box in the original:** torpedo speed and run time per setting (check
that range/speed holds), gyro turn radius, arming distance (shortest range that still
detonates), tube reload time per boat (and with `RealisticReload` off), transfer time from
external containers, dud rate with `DudTorpedoes` on, the minimum running depth, the depth
a torpedo leaves the tube at, the launch-depth limit, and whether a torpedo set just below
the keel hits with the impact pistol.

**Open:** magnetic pistol and premature detonations; pattern and acoustic guidance;
salvos and spread; external reserve transfer (surfaced only); torpedo model path is the
whole library `.dat` (`UnitClass::model`), the torpedo's root node name is the class name
suffix; no event for a refused fire order.

## Damage

Module `damage` (`src/crates/opensh-sim/src/damage.rs`). Slice model: one hull per unit,
split lengthwise into equal watertight compartments. Data used: hull length, beam, draught,
mass and cfg `Mast` from `physics::ShipParams`; the stock torpedo charge (`.sim`
`amun_Torpedo.Detonating.impulse` = 2000) as the reference for every damage constant;
`Zones.cfg` `Critical Chance` (0.05). Everything else is a **guess**, marked *(guess)*, to
be measured black-box (`instructions/original-install.md`); the structural constants are
calibrated to historical aggregates (`notes/history/sinking.md`: one hit sank about half of
the ships hit, two hits about nine in ten; about 70 % of the ships sunk went down within
15 minutes). History for heights: `notes/history/uboat-performance.md`.

| Step | Rule |
|------|------|
| Hull | Displaced volume V = mass / 1.025 t/m³. Reserve buoyancy R = 0.35 V for ships, 0.12 V for submarines *(guess)*. Compartments n = round(length / 15 m), 3..16 *(guess)*; each holds (V + R) × 0.85 / n (permeability 0.85). Structural hit points = 6 × (tonnes)^(2/3) for ships (one torpedo breaks up to about 6100 t, two up to 17 000 t, three up to 32 000 t), 30 × (tonnes)^(2/3) for submarines *(guess, calibrated to history)*. Height: cfg `Mast` *(data)*, else 0.15 × length + 8 m (8..45 m) *(guess; stock merchants fit within ±3 m)*; submarines 4.7 m *(historical: VIIC tower top above the waterline)*. |
| Hits | This tick's `TorpedoHit` takes the charge of the `Explosion` at its point (weapons emits both; fallback: the torpedo class impulse) and that explosion spares the hit unit. Every other live ship/submarine gets each `Explosion` with falloff: full within 5 m of the hull box, then × (5 / d)², ignored below 20 (e.g. 2000 reaches 50 m; 100 at 100 m does nothing). |
| Structure | Effective charge adds to the damage; damage ≥ hit points, or a contact hit rolling below 0.05 (magazine, boiler, cargo), breaks the hull: every compartment floods in 180 s *(guess: buoyancy gone in under a minute)*. |
| Breach | Explosions below 1 m above the sea open 1.6 × ∛charge metres of hull (20 m for a torpedo) around the nearest hull point; inflow 6 m³/s per 2000 charge *(guess)*, shared by the compartments the opening overlaps. Constant inflow until a compartment is full (no pumps yet). |
| Afloat | Surface ships settle (flooded volume / waterplane 0.8 × L × B), trim (moment / (V × L² / 12T)) and list (15 % of the flooding off-centre to the breached side, ≤ 12°); damage writes `y`, `pitch`, `roll` of flooding ships after physics each tick. Submarines are not posed while alive (physics owns them). `speed_factor()` (1 − 0.7 × flooding) is offered to physics. |
| Loss | Flooded volume ≥ R → `Sunk`, `alive = false`. |
| Sinking motion | Founder: over 60 s + 0.02 s/t (60..600 s) the wreck settles to deck awash (freeboard ≈ 0.45 × draught + 1 m), trims 8..20° by the end that flooded (a seeded coin if level) and lists 5..20° to the breached side. Plunge: accelerates down at 0.15 m/s² to 3 m/s, trim steepens to 1.8×. Rest at 150 m (or 50 m below a deeper start) until the sea floor is known. Way decays with 30 s time constant. |
| Events | `Damaged { integrity }` once per hit unit and tick; integrity = min(1 − damage/hit points, 1 − flooded/R). `Sunk` once. |
| Randomness | Critical roll, coin flips and trim/list magnitudes from `SimState::seed` hashed with tick, unit id and a per-use salt (`damage::mix`, SplitMix64). |

Numbers (tests `tests/damage.rs`): a stock-sized small merchant (78 m, 2325 t) hit by one
torpedo breaks, loses its buoyancy after 39 s and is under water (mast below the surface)
160 s after the hit. A 150 m, 7900 t cargo ship survives one torpedo (floods two
compartments, settles) and sinks from two hits apart. A 140 m, 14 900 t C2-like freighter
survives one hit; two hits in the same spot break it: buoyancy gone after 46 s, under water
after 422 s. The slice merchant (KLS, two G7a hits 1 s apart): hull 43 % → 0 %, `Sunk` 48 s
after the second hit, wreck at rest well before 15 min. Founder times: 106 s (2325 t),
218 s (7900 t), 540 s (24 000 t).

**Damage zones later:** `Hull` and the compartment vector are the seam. The `.zon` boxes
(`Boxes[].Type` = `Zones.cfg` zone id, `notes/formats/zon.md`) become the compartments: each
with its own position range, `HitPoints`, `Armor Level` (penetration), `Flotability` (its
share of R instead of equal shares), `FloodingTime` (instead of the charge-scaled inflow),
`Critical`/`Critical Chance`, `Crash Depth` and effects; hits pick zones by box test instead
of the length overlap. The boat's compartments add crew, systems and repair
(`notes/content/rules-damage-zones.md`). The events and the public queries
(`integrity`, `flooding`, `compartments`) stay.

To measure in the original: time from one torpedo hit to the sinking message and to
disappearance for a small merchant, a large cargo ship and a tanker; how many hits each needs;
trim/list direction; whether near misses damage.

## Sensors

Module `sensors` (`src/crates/opensh-sim/src/sensors.rs`). Visual only (lookouts, bridge,
periscope); hydrophone, radar and sonar later (the same track machinery takes other range
and time functions). Constants: `VisualConfig::load(vfs)` reads `data/Cfg/Sim.cfg`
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
the eye-height factor's form; crew efficiency (mods). Combined weights are clamped to
0..1, so the mods' light factors (5.0) make full darkness (daylight 0) blind: the game must
pass a small night daylight (moon, stars) until night light is modelled. Real-data check:
`real_sensors_visual_config` (stock equals the defaults; OAE/GWX values as in the notes).

## Missions

Module `mission` (`src/crates/opensh-sim/src/mission/`; format: `notes/formats/mis.md`).

| Step | Rule |
|------|------|
| Parse | `mission::mis::parse(bytes)` on the shared INI dialect (line comments only). Keeps `[Mission]` (date, time, weather, title), `[Group N]` + `[Group N.Unit M]`, `[Unit N]`, their waypoints and `[Objective N]`. Random groups, ordnance, map zones/notes, triggers and events are only counted (`LoadReport::ignored_sections`). Never panics; a unit without class or position is dropped and counted (`malformed`). |
| Origin | The player's start (`Commander=1`), else the first unit, else 0 E / 0 N, at sea level. `Scenario::origin_lat_lon` is its latitude/longitude. |
| Frame | `mission_frame_position(origin, Long, Lat, Height)` = `origin.delta_to(WorldPos::from_mission(..))` (`opensh-core::coords`, ADR 0014): map metres, wrapped across the date line, `y` = height. |
| Units | Type 0..199 ship, 200..299 submarine; other types (aircraft, land, ordnance) are skipped (`unsupported`). Skipped as well: mission date outside `GameEntryDate`..`GameExitDate` (`out_of_service`), `DelayMin > 0` (`delayed`; spawn events not supported). Classes come from `data::UnitCatalog` (built once per load; `load_mission_with` shares one), cached per class name; a class that fails to load skips its units with one warning (`missing_classes`). The class decides ship or submarine. Submarine classes get their torpedo fit for the mission year (`weapons::load_submarine_fit`, registered before the first spawn; missing fit: warning, no tubes). |
| Spawn | Position as above, heading from `Heading` (degrees), speed from `Speed` (knots), side 0 neutral / 1 Allies / 2 Axis. The first commander submarine is the player and gets no helmsman. |
| AI | Every other unit gets a `Route`: its waypoints (map metres → frame), speeds per waypoint (knots → m/s; `Speed=0` keeps the current speed *(guess; 10 of 500 stock ship waypoints)*), `Loop` = 0-based waypoint index jumped to with `LoopProbability` % (stock: every `Loop` is 0, 42/42; GWX 81/98), hold course at the end. A group member without waypoints follows the command unit's path shifted by its start offset (keeps station). Submarines below the surface get a depth order (`-Height`). |
| Time | `Year`..`Minute` taken as UTC (local vs UTC not known). |

Not applied yet: `RandStartRadius` and waypoint `Radius` (units unknown), `DeleteOnLastWaypoint`
(units are never removed; they hold course), `CfgDate` versions, cargo, crew rating, report
intervals, formations of random groups. Objectives are parsed but not evaluated.

Real data (`tests/real_missions.rs`, release): every single mission loads. Stock 20 missions,
322 units spawned, 36 skipped (30 aircraft/land, 6 out of service), 8 s; OAE 7 / 134 / 6,
3 s; GWX 153 / 2758 / 270 (221 unsupported type, 40 units of 14 classes not found, 9 out of
service), 61 s. Most of the time is VFS listing in the class and fit loaders.

### Slice scenario
`slice_scenario(vfs, seed)`: origin 50 N 20 W, 1941-06-01 12:00 UTC. Player `SSTypeVIIC`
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
| Speed | The leg speed (route's initial speed, then each reached waypoint's speed) → the ahead telegraph whose `fraction × max speed` (class `Telegraph` table; electric maximum when submerged) is nearest; `Stop` below 0.05 m/s. Exact speeds need a speed command (not in the core contract). |
| Arrival | Within `arrival_radius` (default 250 m), or abaft the beam within 4 × that (so a unit with a wide turning circle does not orbit it). |
| Jumps | A waypoint's `Jump { to, probability }` is taken when a roll < probability; the roll is SplitMix64 of seed, tick, unit and waypoint index (no RNG state). |
| End | `Hold` (default: keep course and speed), `Stop` (telegraph stop), `Loop` (back to waypoint 0). No waypoints = hold the spawn heading at the initial speed. |
| Zig-zag | `Route::zigzag`: legs of (course offset, seconds) cycled from the route's first tick; `ZigZag::standard()` is ±30° for 4 minutes each. For merchant evasion later. |

Tests: `tests/ai.rs` (stand-in kinematics for the helmsman alone, plus runs through the real
tick including the slice merchant crossing the bow) and `tests/mission.rs` (synthetic
`.mis`, malformed input, frame conversion, slice scenario).
