# Physics: telegraph, speed, machinery, steering

## Physics

Module `physics` (`src/crates/opensh-sim/src/physics/`: `mod.rs` table and tick, `orders.rs`
crew-executed orders and dive refusals, `step.rs` ships' and submarines' motion (drive
mode, snorkel, steering, heel), `engine.rs` engines and battery, `vertical_step.rs` the
submarine's vertical plane per tick in phases (setup, ballast, trim, planes, motion),
`vertical.rs` and `model.rs` constants and pure functions, `params.rs` class parameters). Moves live ships
and submarines; torpedoes are `weapons`'. Plain `f64`, units in id order, no maps: two
runs are equal bit for bit (test `deterministic_bit_for_bit`).

**Telegraph.** `EngineOrder` → signed fraction of flank speed from cfg `[EngineProperties]`:
`EmergencyAstern` = `BackEmergency`, `FullAstern` = `BackFull`, `HalfAstern` =
`BackStandard`, `SlowAstern` = `BackSlow`, `Stop` = `AllStop`, `Slow` = `AheadSlow`,
`OneThird` = `AheadOneThird`, `Standard` = `AheadStandard`, `Full` = `AheadFull`, `Flank` =
`AheadFlank` (stock −0.66, −0.53, −0.40, −0.26, 0, 0.40, 0.57, 0.80, 0.94, 1.0, the same
astern values in OAE and GWX; OAE ahead 0.2 / 0.4 / 0.6 / 0.85). Four astern steps, as the
data's keyboard file (keys 6–9) and the four red sectors of the telegraph dial; emergency
astern has the largest astern fraction, so the most power, speed and battery drain. Ships
use the stock table. The engine throttle follows the telegraph at the machinery's rate (below; a
submarine's stop to flank in 0.5 s, *observed in the original stock game*, `notes/observed/handling/orders.md`). Until the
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
*(guess)*. The low-speed term `u_f = 0.3 m/s` *(guess, `simulation/physics-review-ships.md`)* is
proportional to κ, so it never outweighs the power drag at service speed but ends a coast in
finite time (it replaced a fixed `λ = 1/150 s`, which stopped a heavy ship far too soon).
Submarines' engines give more thrust below the ordered speed:
`T(throttle)·(|v_t|/max(|v|, u_b))^n`, the full `T` at and above it, so the steady speeds are
unchanged. A submarine's steady speed is 0.99 of the fraction × the data's flank
(`model::STEADY_SPEED_SHARE`, *tuning*: the readout rounds, and all ten recorded steady
readings fit 0.74-1.3 % under it; ahead standard reads 13 kn, not 13.6). Surfaced (diesels) the hull drags 1.4 × the power-derived drag with
`u_f` = 2.0 m/s (`model::SURFACED_DRAG`, `SURFACED_LOW_SPEED_DRAG`) and the thrust law has
`u_b` = 2.3 m/s at flank, scaled with the ordered speed (`SpeedDynamics::bollard_follows_order`:
every step pulls the same multiple of its steady thrust from rest; *tuning* to ahead slow
from rest 0, 4, 6, 6, 6, 7, 7 kn every 15 s and the astern series below), `n` = 1
(`SURFACED_BOLLARD_SPEED`, `SURFACED_THRUST_EXPONENT`), all four
*tuning* to observed runs on the stock game at 1×, default realism, Type VIIC
(`notes/observed/handling/handling-response.md`: ahead flank from a standstill 1 kn at 3 s, 7 at 6 s,
10 at 10 s, 13 at 13 s, 15 at 18 s, 16 at 31 s, then 17; all stop from flank 8 kn at 30 s,
4 kn at 60 s, still 2 kn at 150 s; a step settles in 15-30 s) and the observed earlier flank
curve (`notes/observed/handling/orders.md`). The data's power (3 200 hp) and mass (761 t) at η = 0.6
give only 0.20 m/s² of drag at flank and 10 kn 30 s after all stop; the observed coast needs
about 0.33 m/s², an efficiency near 1, so the factor is ours, not the data's (was
`u_b` = 3.3 m/s, `n` = 1.75 on the power drag alone). The electric motors raise their power
(∝ throttle³) by at most 1/15 per second, less what the speed gives at once
(`model::MOTOR_POWER_RAMP`, the merchants' law, *tuning*: standard to flank at 24 m shows 6 kn
for 7 s, then 7); the diesels have none (from rest 2 kn/s at once). Submerged (motors, and the diesels on the snorkel) constant power, `n` = 1,
`u_b` = 1.7 m/s (`model::BOLLARD_SPEED`, *tuning*, kept for the submerged fits). Submerged their drag
(and so the electric thrust) is × 6 (`model::SUBMERGED_DRAG`, *tuning* to the loss
of way from 10 to 6-7 kt within 10 s of going under in a crash dive, observed in the original stock game, `notes/observed/handling/diving.md`).
Surface ships use the constant-power law (`n` = 1) with `u_b = v_max / r`, `r` the
machinery's static thrust ratio (thrust at rest over thrust at the ordered speed,
`Machinery::static_thrust_ratio`): 2.0 for steam plants and turbo-electric drives, 1 (no
gain, the rpm² law) for diesels. Steam: *tuning* to the observation (in
the original stock game, `notes/observed/combat/sinking.md`) of an alerted stock C2
that made 7 kt 60 s after starting from a stop (OpenSH 6.9 kt on stock, 6.7 kt on OAE and
GWX, test `real_shelling_merchant_gets_under_way`; the rpm² law alone gave 3.5 kt); the
turbines and turbo-electric drives keep it, the diesels' 1 is a *guess* (torque-limited
plants). A cargo ship (140 m, 14 225 t, 10 000 hp) reaches 90 % of 16.5 kt in 198 s (was
369 s).
Merchants (cfg `UnitType` 100–105) also raise their power slowly when they speed up
(`handling::MERCHANT_POWER_RAMP`, `power_at_once`): the throttle's power (∝ rpm³) rises at
most 1/240 per second, but at speed v the plant gives `1 − v/v_max` of full power at once
(slow, the steam already raised gives the full torque; the last knots need the full power)
*(tuning to the observed rule of thumb: a convoy visibly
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
speed. The VIIC's c = 8 and T′ = 0.5 are *fit* to an observed hard turn
(`OpenSHData` wake/turn_flank, the original stock game: 17 kn, 40° hard
over, 14 kn after 10 s, 12 kn from 20 s on; model 14.9 / 12.4 / 12.1 kn, test
`hard_turn_at_flank_loses_speed`); the turning circle itself not yet measured.

**Machinery** (`physics/handling.rs`; type from the cfg `UnitType`, no data value).
The throttle follows the telegraph at a per-machinery rate; reversing passes through stop
and waits there the reversing time; astern thrust is a share of ahead *(guess /
naval-architecture, `simulation/physics-review-ships.md`)*:

| Machinery | Types | Throttle /s | Reverse wait | Astern | Static thrust |
|---|---|---:|---:|---:|---:|
| Triple-expansion steam | corvette, frigate, minesweeper/-layer, cargo and others | 0.10 | 10 s | 0.8 | 2.0 *(fit to the C2 observed in the original stock game)* |
| Geared turbines | destroyer (escort), cruisers, carriers, battleships, liners, auxiliary cruiser | 0.05 | 30 s | 0.5 | 2.0 |
| Turbo-electric | tanker | 0.08 | 15 s | 0.7 | 2.0 |
| Diesel | patrol craft | 0.08 | 20 s | 0.7 | 1.0 |
| Submarine diesel-electric | all boats | 2.00 *(observed in the original stock game)* | 0 | by speed: 0.82 of the data's speed at the fraction (`SUBMARINE_ASTERN_SPEED`, `SpeedDynamics::astern_speed`; *tuning* to the recorded Back slow about 4 kn, Back standard 6, Back full 7, Back emergency 9 and the reversals from 2 kn ahead; test `real_handling_response_stop_and_astern`) | own law (above) |

A unit spawned under way keeps its engines running even when an order arrives before its
first update. Crash stop from flank to dead in the water (test `crash_stop_by_machinery`):
106 m destroyer from 36 kt 154 s, 1096 m (10.3 L); 140 m cargo ship from 16.5 kt 546 s,
1719 m (12.3 L) (the static thrust ratio also strengthens the astern thrust while the
ship still runs ahead).

**Steering.** Nomoto first order, `T·ṙ + r = r_s(δ)`, `T = T′·L/max(|u|, 0.5)`, with the
steady rate `r_s = min(K′·u/L·δ, r_cap·δ/δ_max)`.
- *Submarines*: rudder hard over 40° at 9.7°/s both ways *(observed in the original stock game,
  `notes/observed/handling/orders.md`; observed runs:
  about 10°/s, hard over about 8 s after the key, surfaced and submerged)*. Surfaced `K′(Fn) =
  K′₀/(1 + β·Fn)` (`Fn = u/√(gL)`), K′₀ = 1.17·32/40 = 0.936, β = 1.15, T′ = 0.5, turn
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
  | Rudder and stern planes without wash | `prop_fact` (0.05 on every boat with data; 0 = no wash term) | data, Likely; observed: without wash about 20 × weaker |
  | Plane gain, stern planes' share (printed only; the depth model uses each pair's `drag` in its force, `depth.md` "Planes and the hull's motion") | `(Front + Rear diveplane drag) / 0.05`, `Rear / (Front + Rear)` | *guess* |
  | Bollard speeds of the thrust law | × flank / VIIC flank, surfaced and submerged | *guess* |
  | Submerged drag factor (6 on the VIIC) | × (`Submerged.drag.LR / Surfaced.drag.LR`) / (0.2/0.3), within 0.25-4 × | *guess* |
  | Yaw and pitch inertia (× T′, ÷ the planes' pitch rate, never quicker than the VIIC) | (mass / 761 t) × (67.4 m / L), within 0.25-4 | *guess* |
  | Main-tank flood time (full rate) | `0.41 s × (submerged − surfaced displacement) / ManBT_flood_speed` (t per 1 000 kg/s), within 2-60 s; without a flood speed the VIIC's 4.29 s | observed (the ballast and its flood rate set the dive, the museum's "Dive time" is unused text); 0.41 *fit* (the VIIC's 104 t / 10 000 to its 4.29 s; was 0.55 and 5.72 s before the near-surface refit, `depth.md` "Ballast"); stock IID 2.2, IIA 3.4, VIIC 4.3, VIIB 4.8, IX 6.6, XXI 4.1 s; the tanks fill at `dive::flood_share` of it (a third surfaced). Was 1.25 and 13 s before the filling curve. Was `13 s + 2.3 × (museum − 27 s)` fit to the IXC and IIA crash dives from flank, which now come out far too fast (open) |

  Per-boat values and the resulting table: `notes/content/units/boat-handling.md` (test
  `real_handling_table`, group `real_handling`).
- *Propeller wash* (all boats). The rudder and the stern planes sit behind the screws: the
  water over them is the hull's speed `u` plus the screws' wash `w` (the telegraph's
  share of the flank speed, astern × 0.5 and reversed, `model::wash_speed`; *guess* of
  the size), `q = s·u|u| + (1 − s)·w|w|` with `s` the surface's `prop_fact`. The rudder
  turns the boat by `q / max(|u|, 0.5)` capped at `max(|u|, min(1.5 m/s, √|q|))`
  (`KICK_SPEED`, *guess*); its time constant uses `max(|u|, √|q|)`. The bow planes see
  only `u²`, and only once the deck is under (folded on the surface); the stern planes
  see `q`. Observed description, in our words: a kick of
  the screws swings a boat at rest while a drifting boat with the motors stopped barely
  answers; more revolutions bring the stern planes in almost at once; going astern the
  rudder is weak and may answer the wrong way; the bow planes need way; big boats show it
  more (their inertia). Tests (`tests/it/physics.rs`): `kicking_the_screws_swings_her`
  (kicked turn > 10 × the drifting one), `astern_rudder_is_weak`,
  `stern_planes_answer_the_screws`; `handling.rs` `rudder_flow_follows_the_screws`,
  `planes_flow_by_position`. Ships keep no wash term: their `prop_fact` (0.05 on most
  stock ships, 0, 0.02, 0.9 and -10 in some mod bodies) is read but unused.
- *Going down from the surface* (all boats): the diesels fade out as the keel passes the
  boat's `SurfaceDepth`, nothing drives her for a few seconds, then the motors take over
  (`simulation/depth.md`, "Diesels and motors"); off the diesels with the deck still out the
  motors drive the surfaced hull at `v_diesel × ∛(P_electric / P_diesel)` (VIIC 10.5 kt,
  IXC 11.2 kt, IIA 10.4 kt: the surfaced hull's drag the diesels' power and speed imply).
  Observed in the original stock game: crash-diving from flank, a IXC slows from 18 to
  10 kt and a IIA from 13 to 8 kt before the deck goes under.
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
