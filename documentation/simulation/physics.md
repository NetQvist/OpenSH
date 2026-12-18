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
first telegraph order a ship keeps its spawn speed (the helm shows the nearest step). A
submarine starts with the data's way but her engines answer the step her telegraph shows,
the nearest one (`step::step_submarine`, *our reading*: the start's engine order is a
question for the analysis team): a boat spawned at 1 kt submerged shows Stop, her screws
stand and she coasts against the resistance ahead alone (below; a stock-valued VIIC reads
0 kn after about 60 s and is at rest after about 500 s, test `stop_at_spawn_coasts_to_rest`),
and a stock VIIC spawned at 5 kt submerged shows Ahead One Third and settles at its 4.3 kn.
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
Submarines do not use this law: their screws push with the plant's power over the speed
through the water against the six hull sections' resistance `k·u·(1 + u)`, `k` from the
plant's power and top speed (twoteam/diving_spec_two_team.md 4.1, 9.4, 9.5 (A), round 6;
`step::surge`, `simulation/depth.md` "Diesels and motors"). Their mass is the `.sim`'s in
long tons plus the water carried, no added mass. A submarine's steady speed is 0.99 of the
fraction × the data's flank (`model::STEADY_SPEED_SHARE`, *tuning*: the readout rounds, and
all ten recorded steady readings fit 0.74-1.3 % under it; ahead standard reads 13 kn, not
13.6). The stock VIIC surfaced (`notes/observed/handling/handling-response.md`, observed by
an agent playing the original stock game, kept): ahead flank from a standstill 3.2 / 8.2 /
11.7 / 13.2 / 14.8 / 16.4 kn at 3 / 6 / 10 / 13 / 18 / 31 s (recorded 1, 7, 10, 13, 15,
16), all stop from flank 7.8 / 4.7 / 1.8 kn at 30 / 60 / 150 s (recorded 8, 4, 2): the
law meets the coast without a fit; the start is quicker in the first seconds (the push
over a low speed). **In a turn** there is no turning term (twoteam/diving_spec_two_team.md
9.4 (A; A? the sizes), round 7; `step::{rudder_force, turn_sway}`): her momentum does not
turn with her, so a sideways speed builds (`−u·r` a second) and each section's sideways
resistance, the `.sim`'s `LR` line × the mass × its share × `w(1 + |w|)` at its own sideways
speed `w` (blended surfaced to submerged through the band), takes it, the turn costing
`r·v` of the way; the rudder pushes along its normal with the cross-flow at its place
(`u·sin δ` plus the stern's sideways speed × cos δ; the planes' law with `Rudders.drag` ×
the mass, plus both screws' push × `Rudders.prop_fact` × sin δ; at the stern planes' place,
*ours*), of which `sin δ` works against the way; and the side-by-side sections meet flows
ahead differing by the turn rate × a quarter of the beam. The stock VIIC hard over at flank
(rudder 40°): 12.8 / 12.1 / 12.1 kn at 10 / 20 / 60 s (observed 14 / 12 / 12; the former
fitted turning term gave 14.9 / 12.4 / 12.1), a 266 m circle and the reciprocal in 71 s
from flank (0.72 of the speed), 229 m and 160 s from slow (0.69; the trials 270 m, 70 s,
230 m, 143 s). Surface ships keep the turning term `TURN_SPEED_LOSS` × the resistance
coefficient × (turn rate × length)², *ours*.
Surface ships (`engine::step_ship_engine`; twoteam/behaviour_spec_two_team.md 1.13 (A; A?
for the times)): the screws' revolution share follows the order within about a second
(`SHIP_SCREW_RATE`), with no slow raising of steam or power, no rate per machinery, no wait
when reversing and no separate rule for merchants. The push is constant power: the power
that holds the revolutions' steady speed `v_t = r·v_max` (the resistance there times `v_t`)
over the speed through the water (at least 0.1 m/s), astern 0.9 of it (`SHIP_ASTERN`), held
to the `.sim`'s `Propulsion.max_force` × the weight where that is not 0 (no stock, OAE or GWX
ship holds one: all 0, so no cap). So a ship from rest gathers way quickly at first and then
more slowly, and settles at the ordered speed. A step never carries the speed across the
revolutions' steady speed (*ours*): a stiff unit, much power on little mass (OAE's float
planes on the water: 3.7 MW on 20 t for 2 kt), would otherwise overshoot it further each
tick until the speed ran to infinity. A computer-controlled ship's speed order asks
for the share its present speed needs plus one unit of throttle per m/s of error
(`SHIP_SPEED_GAIN`), so a large change is taken at full revolutions until the speed comes
near. A cargo ship (140 m, 14 225 t, 10 000 hp, with the hull's added mass) reaches 90 % of
16.5 kt in 160 s (the spec's A? estimate without added mass about 90 s). Stock merchants
(`real_merchants_acceleration_table`, cruise = ⅔ of top speed, "full" = within 0.5 kn):
+1 kn after 5–39 s (median of 3 000–15 000 t 18 s), full after 27–546 s (median 229 s), and
from a stop the C2 (`KLS`) makes 10.8 kt after 60 s. The observation of an alerted stock C2
that made 7 kt 60 s after a stop and the observer's rule of thumb (a convoy visibly picks up
within 1–2 min but reaches full speed only after 3–5 min) stay recorded in
`notes/observed/combat/sinking.md`; the spec's law is followed and the disagreement is with
the analysis team (the spec suggests a cap at work, but no data set holds one).
Submarines use the diesels on the surface and the motors below; their mass is the `.sim`'s
plus the water they carry (no free-flooding or added mass, twoteam/diving_spec_two_team.md
9.5 (A), round 6); a flat battery gives no push.
Flooding units get `v_max × damage.speed_factor`. Turning adds a drag `κ·c·(r·L)²` (r turn
rate, L length; c = 8.0 for submarines *(fit, below; 4.0 historical calibration, 3.0 before
the observed surfaced thrust law, which holds more speed in a turn)*, 5 for ships
*(guess)*): a steady turn at drift ratio L/R runs at `1/√(1 + c·(L/R)²)` of the straight
speed. The VIIC's c = 8 and T′ = 0.5 are *fit* to an observed hard turn
(`OpenSHData` wake/turn_flank, the original stock game: 17 kn, 40° hard
over, 14 kn after 10 s, 12 kn from 20 s on; model 14.9 / 12.4 / 12.1 kn, test
`hard_turn_at_flank_loses_speed`); the turning circle itself not yet measured.

**Machinery** (`physics/handling.rs`; type from the cfg `UnitType`, no data value). The
type (triple-expansion steam, geared turbines, turbo-electric, diesel, submarine) now sets
only the turning (below); surface ships' engines follow the one law above. A submarine's
throttle follows the telegraph at 2.0 of flank a second *(observed in the original stock
game)*, reversing through stop at once; astern by speed: 0.82 of the data's speed at the
fraction (`SUBMARINE_ASTERN_SPEED`, `SpeedDynamics::astern_speed`; *tuning* to the recorded
Back slow about 4 kn, Back standard 6, Back full 7, Back emergency 9 and the reversals from
2 kn ahead; test `real_handling_response_stop_and_astern`).

A unit spawned under way keeps its way even when an order arrives before its first update
(a ship its engines too). Run-down shafts stand still below 0.01 rpm (`step::REST_RPM`, *ours*),
so a stopped boat shows no screw wash. Crash stop from flank to dead in the water (test `crash_stop_by_machinery`):
106 m destroyer from 36 kt 60 s, 574 m (5.4 L); 140 m cargo ship from 16.5 kt 331 s,
1441 m (10.3 L).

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
  motors drive the surfaced hull at the speed their power holds against its resistance
  (`k·u(1 + u)` with the diesels' `k`; VIIC about 10.5 kt, IXC 11.2 kt, IIA 10.4 kt).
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
