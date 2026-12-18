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
first telegraph order a ship keeps its spawn speed (the helm shows the nearest step): its
AI's first throttle is the exact hold of that speed. The player's boat starts with the
data's way as momentum along her heading, her telegraph at Stop and her screws stopped, and
coasts until her first order; nothing sets an engine order from the start speed
(`step::step_submarine`; twoteam/answers_round9_boat.md stopcreep DIV 4.1 / B 1.13 (A for
the hull and the AI; A? for the player's telegraph)). A stock-valued VIIC spawned at 1 kt
submerged reads 0 kn after about 60 s and is at rest after about 500 s (test
`stop_at_spawn_coasts_to_rest`); an order given before her first tick winds the screws up
from rest.
`Command::Speed(m/s)` holds an exact speed instead: the throttle fraction is speed / the
current plant's maximum (diesels surfaced, electric submerged, recomputed when the plant
changes), clamped to the table's range (full astern … flank); `Helm::ordered_speed` keeps it
and the telegraph shows the nearest step. A `Telegraph` order (or a crash dive) cancels it.
AI helmsmen use it for leg speeds.

**Speed.** Per unit mass, `dv/dt = T(throttle) − D(v)` with drag `D(v) = κ·(v|v| + u_f·v)`
and thrust `T = D(throttle·v_max)` ahead (× the astern factor below when going astern):
thrust balances the drag at the ordered speed, so the steady ahead speed is exactly
`fraction × v_max` (propeller thrust ∝ rpm², rpm ∝ telegraph). A ship with power data has
the hull law `k·u(1 + u)` per unit mass, `k = P / (m·(V + 1)·V²)` from the data power `P`,
mass `m` and top speed `V` (`u_f` = 1 m/s; no added mass and no propulsive efficiency,
twoteam/answers_round9_boat.md confB B 1.13 (A)); without power data κ gives 90 s to 90 %
speed with the low-speed term `u_f = 0.3 m/s` *(guess, `simulation/physics-review-ships.md`)*,
proportional to κ, which ends a coast in finite time.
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
over a low speed). **The turn** of a submarine comes from forces alone, with no turn-rate
law and no turning term (twoteam/diving_spec_two_team.md 9.4, 9.5 (A); twoteam/
answers_round9_boat.md r7dive DIV 9.4 (A; A? for the figures); `step::{rudder_force,
turn_motion}`). The rudder's force follows the planes' law: the cross-flow at its place
`c = u·sin δ + v_r·cos δ` (`v_r` the stern's sideways speed there, the drift plus the turn
rate × the place, which lessens it as the stern swings out) gives `c(1 + |c|)` ×
`Rudders.drag` × the mass (× the aftmost section's wetted share), plus both screws' push ×
`Rudders.prop_fact` × sin δ, × the steering's health. It acts as a whole at the rudder's own
place (its first named part's offset from the centre of gravity, `Rudders.Objects`; else the
stern planes', *ours*): its `sin δ` part works against the way, its sideways part pushes the
hull bodily and gives the moment that turns her. Each section's sideways resistance, the
`.sim`'s `LR` line × the mass × its share × `w(1 + |w|)` at its own sideways speed `w`
(blended surfaced to submerged through the band), takes the drift and resists the turn; her
momentum does not turn with her (`−u·r`); the yaw inertia is `m·(L² + B²)/12`. Astern the
law takes the speed ahead negative, so she turns the other way; the screws' push counts only
ahead, when their race passes the rudder (A?). Without data (hand-built boats) `drag` 0.05 and
`LR` 0.3 / 0.2 (*ours*). The VIIC with the stock rudder hard over at flank (40°): 13.0 / 12.1 /
12.0 kn at 10 / 20 / 60 s (observed 14 / 12 / 12), a 285 m circle and the reciprocal in 73 s
from flank, 276 m and 184 s from slow (the trials 270 m, 70 s, 230 m, 143 s; test
`turning_matches_the_viic_trials`); the stock VIIC from the data 281 m surfaced and 250 m at
30 m (`real_handling_table`). Surface ships keep the Nomoto law and the turning term
`TURN_SPEED_LOSS` × the resistance coefficient × (turn rate × length)², *ours*.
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
tick until the speed ran to infinity. A computer-controlled ship's throttle follows one of
three laws (twoteam/answers_round9_boat.md confB B 1.13 (A; A? for the station reading),
`physics::SpeedLaw`): carrying out an order (an escort's or an evading ship's speed order,
a crew order), the share its present speed needs plus one unit of throttle per m/s of error
(`SHIP_SPEED_GAIN`); sailing its waypoints with no order (`ai.rs`), the fixed share of its
mission speed with no error term, so it gathers way by its power alone; keeping station in
a group within the rejoin distance (`convoy::station_throttle`), one unit per m/s of its
speed below the group's plus 0.01 per metre its station lies ahead along the group's path,
held to 0..1. A cargo ship (140 m, 14 225 t, 10 000 hp) reaches 90 % of 16.5 kt in 92 s
(test `acceleration_time_is_plausible`). Stock merchants
(`real_merchants_acceleration_table`, cruise = ⅔ of top speed, "full" = within 0.5 kn,
by an order): +1 kn after 3–23 s (median of 3 000–15 000 t 11 s), full after 17–319 s
(median 138 s). The stock C2 (`KLS`) from a stop told 7 kn (`real_merchants_c2_from_a_stop_by_law`):
by an order 7.0 kn after 60 s and 285 m in 85 s, sailing her waypoints 4.2 kn and 148 m,
keeping station 300 m behind a 7 kn group 11.5 kn and 425 m. The observation of an alerted
stock C2 (7 kn 60 s after a stop, about 200 m in 85 s) and the observer's rule of thumb (a
convoy visibly picks up within 1–2 min but reaches full speed only after 3–5 min) stay
recorded in `notes/observed/combat/sinking.md`.
Submarines use the diesels on the surface and the motors below; their mass is the `.sim`'s
plus the water they carry (no free-flooding or added mass, twoteam/diving_spec_two_team.md
9.5 (A), round 6); a flat battery gives no push.
A flooding ship's throttle is cut by (1 − 2 × the flooded share of its reserve), none from
half (`damage::speed_factor`; twoteam/answers_round9_boat.md confB B 1.13 (A)); a flooding
submarine's top speed falls by 0.7 × the share (*ours*). A ship's turn adds a drag
`κ·c·(r·L)²` (r turn rate, L length, c = 5 *(guess)*): a steady turn at drift ratio L/R
runs at `1/√(1 + c·(L/R)²)` of the straight speed.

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
106 m destroyer from 36 kt 33 s, 314 m (3.0 L); 140 m cargo ship from 16 kt 177 s,
779 m (5.6 L).

**Steering.** Ships turn by the Nomoto first order, `T·ṙ + r = r_s(δ)`, `T = T′·L/max(|u|,
0.5)`, with the steady rate `r_s = min(K′·u/L·δ, r_cap·δ/δ_max)`. Submarines turn by the
rudder's force (above); their Nomoto values below serve only their helmsman's anticipation
when steering to an ordered course (`Handling::helm_rudder`).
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
  1.5 kt, hard over). These calibrations no longer set a submarine's turn.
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
- *Propeller wash* (all boats; for the rudder superseded by the rudder's force above, which
  takes the screws' push × `prop_fact`). The rudder and the stern planes sit behind the screws: the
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
  more (their inertia). Under the rudder's force law a VIIC hard over for 10 s turns 12.6°
  kicked from rest surfaced and 5.3° at 30 m, about 1° drifting at 1 kt on stopped screws
  (the observer's "barely answers" kept in `notes/observed/handling/handling-response.md`);
  running astern at 4.2 kt she turns the other way at 0.97°/s. Tests
  (`tests/it/physics.rs`): `kicking_the_screws_swings_her` (kicked turn > 4 × the drifting
  one), `astern_rudder_is_weak`,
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
