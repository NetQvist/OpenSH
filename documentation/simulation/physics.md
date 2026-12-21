# Physics: telegraph, speed, machinery, steering

## Physics

Module `physics` (`src/crates/opensh-sim/src/physics/`: `mod.rs` table and tick, `orders.rs`
crew-executed orders and dive refusals, `step.rs` ships' and submarines' motion (drive
mode, snorkel, steering, heel), `engine.rs` engines and battery, `vertical_step.rs` the
submarine's vertical plane per tick in phases (setup, ballast, trim, planes, motion),
`vertical.rs` and `model.rs` constants and pure functions, `params.rs` class parameters,
`shafts.rs` ships' shaft revolutions). Moves live ships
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
submarine's stop to flank in 0.5 s). Until the
first telegraph order a ship keeps its spawn speed (the helm shows the nearest step): its
AI's first throttle is the exact hold of that speed. The player's boat starts with the
data's way as momentum along her heading, her telegraph at Stop and her screws stopped, and
coasts until her first order; nothing sets an engine order from the start speed
(`step::step_submarine`; the player's telegraph a *guess*). A stock-valued VIIC spawned at 1 kt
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
mass `m` and top speed `V` (`u_f` = 1 m/s; no added mass and no propulsive efficiency);
without power data κ gives 90 s to 90 %
speed with the low-speed term `u_f = 0.3 m/s` *(guess, `simulation/physics-review-ships.md`)*,
proportional to κ, which ends a coast in finite time.
Submarines do not use this law: their screws push with the plant's power over the speed
through the water against the six hull sections' resistance `k·u·(1 + u)`, `k` from the
plant's power and top speed (`step::surge`, `simulation/depth/dive-sequence.md` "Diesels and motors"). Their mass is the `.sim`'s in
long tons plus the water carried, no added mass. A submarine's steady speed is 0.99 of the
fraction × the data's flank (`model::STEADY_SPEED_SHARE`, *tuning*: the readout rounds, and
all ten reference steady readings fit 0.74-1.3 % under it; ahead standard reads 13 kn, not
13.6). The stock VIIC surfaced: ahead flank from a standstill 3.2 / 8.2 /
11.7 / 13.2 / 14.8 / 16.4 kn at 3 / 6 / 10 / 13 / 18 / 31 s (reference 1, 7, 10, 13, 15,
16), all stop from flank 7.8 / 4.7 / 1.8 kn at 30 / 60 / 150 s (reference 8, 4, 2): the
law meets the coast without a fit; the start is quicker in the first seconds (the push
over a low speed). **The turn** of a submarine comes from forces alone, with no turn-rate
law and no turning term (the figures a *guess*; `step::{rudder_force,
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
ahead, when their race passes the rudder. Without data (hand-built boats) `drag` 0.05 and
`LR` 0.3 / 0.2 (*ours*). The VIIC with the stock rudder hard over at flank (40°): 13.0 / 12.1 /
12.0 kn at 10 / 20 / 60 s (target 14 / 12 / 12), a 285 m circle and the reciprocal in 73 s
from flank, 276 m and 184 s from slow (the trials 270 m, 70 s, 230 m, 143 s; test
`turning_matches_the_viic_trials`); the stock VIIC from the data 281 m surfaced and 250 m at
30 m (`real_handling_table`). Surface ships turn by the same law ("Steering", below).
Surface ships (`engine::step_ship_engine`; the times a *guess*): the screws' revolution share follows the order within about a second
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
three laws (the station reading a *guess*;
`physics::SpeedLaw`): carrying out an order (an escort's or an evading ship's speed order,
a crew order, collision avoidance's stop or backing off, `AvoidState::braking`), the share its present speed needs plus one unit of throttle per m/s of error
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
keeping station 300 m behind a 7 kn group 11.5 kn and 425 m. The targets: an alerted
stock C2 7 kn 60 s after a stop, about 200 m in 85 s; a
convoy visibly picks up within 1–2 min but reaches full speed only after 3–5 min.
Submarines use the diesels on the surface and the motors below; their mass is the `.sim`'s
plus the water they carry (no free-flooding or added mass); a flat battery gives no push.
A damaged ship's top speed is her screws' revolution share by their engine rooms' damage ×
(1 − 2 × her zones' flooding), none from half (`damage::speed_factor`, `damage-ships.md`
Machinery); a flooding
submarine's top speed falls by 0.7 × the share (*ours*). A turn costs way only through the
hull's forces ("Steering"); there is no turning term.

**Machinery** (no data value). No rule reads a machinery type: surface ships' engines
follow the one law above and every hull turns by her forces ("Steering"). A submarine's
throttle follows the telegraph at 2.0 of flank a second, reversing through stop at once; astern by speed: 0.82 of the data's speed at the
fraction (`SUBMARINE_ASTERN_SPEED`, `SpeedDynamics::astern_speed`; *tuning* to the reference
Back slow about 4 kn, Back standard 6, Back full 7, Back emergency 9 and the reversals from
2 kn ahead; test `real_handling_response_stop_and_astern`).

A unit spawned under way keeps its way even when an order arrives before its first update
(a ship its engines too). Run-down shafts stand still below 0.01 rpm (`step::REST_RPM`, *ours*),
so a stopped boat shows no screw wash. Crash stop from flank to dead in the water (test `crash_stop_by_machinery`):
106 m destroyer from 36 kt 33 s, 314 m (3.0 L); 140 m cargo ship from 16 kt 177 s,
779 m (5.6 L).

**Shaft speed (ships).** A ship's screws (`physics::shafts`, after the motion's step each
tick) turn at a target from her engine throttle `r` by the revolutions law (*reference*):
rated rpm × `((|s| + 1) s² / ((V + 1) V²))^⅓ × sign(s)`, `s = r·V`, `V` her top speed in
m/s (`.sim` `Propulsion.max_speed`, *data*): the cube root of the hull law's power share
(`model::motor_revolutions`, the same hull law the boats' screws, battery drain and fuel
burn use), so full ahead turns the rated revolutions and a third about 0.35 of them (more than linear,
the more so the slower the ship). Rated rpm: `.sim` `Propulsion.eng_rpm` (*data*), else
the flank knots × 8 (*our choice*, `ShipParams::rated_rpm`). The target is × the share her
damage leaves her engines (`damage::speed_factor`: her screws' revolution share by their
engine rooms' wreck × her flooding's cut, the share her push takes); none with the engines
out or once she is lost. The shafts follow it exponentially with the boats' 1 s time
constant (`dive::SHAFT_TAU`, *reference*; 63 % of a change in a second), so an engine out
or a lost ship's run down rather than stop, and settle on it within 0.01 rpm (*ours*).
Nothing else cuts them: screws out of the water keep turning. A ship out of play follows
once a simulated second. Saved per ship (`PhysicsState::ship_shafts`); a ship's first step,
or a save without them, starts them at their target. `UnitView::shaft_rpm` shows them and
`UnitView::shaft_share` their share of the rated revolutions (the wash, smoke and engine
sounds); the enemy hears the engine throttle (`snapshot::shaft_share`). Tests in
`physics/shafts.rs`.

**Steering.** Every hull turns by the rudder's force against her sections' sideways
resistance (above; `handling::HullSteer`, `step::{rudder_force, side_forces, turn_motion}`),
with no turn-rate law and no turning term. What differs is the helmsman's anticipation when
steering to an ordered course (`Handling::helm_rudder`): a surface ship's comes from her own
forces, a submarine's from the Nomoto values below.
- *Submarines*: rudder hard over 40° at 9.7°/s both ways *(target:
  about 10°/s, hard over about 8 s after the key, surfaced and submerged)*. Surfaced `K′(Fn) =
  K′₀/(1 + β·Fn)` (`Fn = u/√(gL)`), K′₀ = 1.17·32/40 = 0.936, β = 1.15, T′ = 0.5: one
  *historical calibration* to the 1940 VIIC trials (trim A, 32° then
  their hard over; the gain is rescaled so the 40° hard over turns the same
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
  | Rudder and stern planes without wash | `prop_fact` (0.05 on every boat with data; 0 = no wash term) | data, Likely; without wash about 20 × weaker |
  | Plane gain, stern planes' share (printed only; the depth model uses each pair's `drag` in its force, `depth/planes-and-hull-motion.md` "Planes and the hull's motion") | `(Front + Rear diveplane drag) / 0.05`, `Rear / (Front + Rear)` | *guess* |
  | Yaw and pitch inertia (× T′, ÷ the planes' pitch rate, never quicker than the VIIC) | (mass / 761 t) × (67.4 m / L), within 0.25-4 | *guess* |
  | Main-tank flood time (full rate) | `0.41 s × (submerged − surfaced displacement) / ManBT_flood_speed` (t per 1 000 kg/s), within 2-60 s; without a flood speed the VIIC's 4.29 s | the ballast and its flood rate set the dive (the museum's "Dive time" is unused text); 0.41 *fit* (the VIIC's 104 t / 10 000 to its 4.29 s; was 0.55 and 5.72 s before the near-surface refit, `depth/trim-snorkel-and-crash-dive.md` "Ballast"); stock IID 2.2, IIA 3.4, VIIC 4.3, VIIB 4.8, IX 6.6, XXI 4.1 s; the tanks fill at `dive::flood_share` of it (a third surfaced). Was 1.25 and 13 s before the filling curve. Was `13 s + 2.3 × (museum − 27 s)` fit to the IXC and IIA crash dives from flank, which now come out far too fast (open) |

  Per-boat values and the resulting table: test
  `real_handling_table` (group `real_handling`).
- *Propeller wash* (all boats; for the rudder superseded by the rudder's force above, which
  takes the screws' push × `prop_fact`). The rudder and the stern planes sit behind the screws: the
  water over them is the hull's speed `u` plus the screws' wash `w` (the telegraph's
  share of the flank speed, astern × 0.5 and reversed, `model::wash_speed`; *guess* of
  the size), `q = s·u|u| + (1 − s)·w|w|` with `s` the surface's `prop_fact`. The rudder
  turns the boat by `q / max(|u|, 0.5)` capped at `max(|u|, min(1.5 m/s, √|q|))`
  (`KICK_SPEED`, *guess*); its time constant uses `max(|u|, √|q|)`. The bow planes see
  only `u²`, and only once the deck is under (folded on the surface); the stern planes
  see `q`. The target behaviour: a kick of
  the screws swings a boat at rest while a drifting boat with the motors stopped barely
  answers; more revolutions bring the stern planes in almost at once; going astern the
  rudder is weak and may answer the wrong way; the bow planes need way; big boats show it
  more (their inertia). Under the rudder's force law a VIIC hard over for 10 s turns 12.6°
  kicked from rest surfaced and 5.3° at 30 m, about 1° drifting at 1 kt on stopped screws;
  running astern at 4.2 kt she turns the other way at 0.97°/s. Tests
  (`tests/it/physics.rs`): `kicking_the_screws_swings_her` (kicked turn > 4 × the drifting
  one), `astern_rudder_is_weak`,
  `stern_planes_answer_the_screws`; `handling.rs` `rudder_flow_follows_the_screws`,
  `planes_flow_by_position`. Ships take the screws' push × their `prop_fact` in the
  rudder's force (*Ships*, below).
- *Going down from the surface* (all boats): the diesels fade out as the keel passes the
  boat's `SurfaceDepth`, nothing drives her for a few seconds, then the motors take over
  (`simulation/depth/dive-sequence.md`, "Diesels and motors"); off the diesels with the deck still out the
  motors drive the surfaced hull at the speed their power holds against its resistance
  (`k·u(1 + u)` with the diesels' `k`; VIIC about 10.5 kt, IXC 11.2 kt, IIA 10.4 kt).
  Target: crash-diving from flank, a IXC slows from 18 to
  10 kt and a IIA from 13 to 8 kt before the deck goes under.
- *Ships* (`step::ship_turn`; one law for every type, no type table): the rudder's force
  and the sections' resistance as for the boats, with the screws' push of the step
  (`step::ship_push`, the engines' law) and the way the turn costs taken from the speed the
  engines give: the rudder's force × sin δ, the side-by-side sections' forward flows
  differing by the turn rate × a quarter of the beam (her own resistance law ahead) and the
  drift turning into her heading (`v·r`).

| Term | Value | Basis |
|---|---|---|
| Rudder limit and rate | ±40°, 10°/s (`SHIP_MAX_RUDDER`, `SHIP_RUDDER_RATE`) | *reference* |
| Rudder drag | `Rudders.drag` (stock ships 0.03; OAE 0.02-0.04; one GWX battleship 0.135); none in the data: 0.03 | *data*; fallback *ours* |
| Screws' push on the rudder | `Rudders.prop_fact` (0.05 on most ships; 0 on some mod bodies); below 0 (one GWX battleship's −10) read as 0 | *data*; the floor *ours* |
| Sideways resistance | the surfaced `LR` line (stock ships 0.5; mod bodies 0.1-0.8); none in the data: 0.5 | *data*; fallback *ours* |
| Rudder's place | 0.43 of the length aft of the centre of gravity (`RUDDER_PLACE_SHARE`): a ship's parameters carry no rudder part | *ours* |
| Sections | six, the forward three her `.sim`'s `obj_Hydro.fr_ratio` of the length (`hull_sections`); none in the data: a half | *data*; fallback *ours* |
| Rudder out of the water | its point (half the draught under her waterline at its place, *ours*) above the water the hull meets there (the drawn sea × `Waves amplitude` and its slope, as her sections; `waves::WaveView::hull_surface`), her hull at her buoyant body's calm heave and trim plus its wave motion (a flooded ship trimmed by the bow lifts her rudder, in a calm sea too; `step::rudder_wet_in`): drag × 0.00123 | *reference* |
| Rudder efficiency | the steering share the tick passes (`Hurt::steering`) scales the force, not the rudder's rate; a ship's is 1 − the mean wreck of her `Zones.cfg` `Rudders` boxes (`handling::ship_rudder_health`; test `a_wrecked_rudder_zone_slows_a_ships_turn`: half wrecked, a small merchant's hard-over rate falls from 0.76 to 0.59°/s; wrecked, she does not turn) | *reference* |

  A C2-like hull (140.5 × 19.5 m, 14 225 t, 10 000 hp, 16.5 kt, stock lines) hard over from
  flank: tactical diameter 853 m (6.1 L), 180° in 326 s, 0.47 of her speed after 120 s; a
  destroyer-like hull (115 × 14 m, 2 325 t, 60 000 hp, 36 kt): 639 m (5.6 L), 77 s, 0.71
  (test `ship_hulls_turn_by_their_forces_and_lose_way`; residuals in
  `open-values/motion.md`).

The course helmsman wants the rate `min(r_max, √(2α|e|), |e|/(0.8·t))` (t = T + rudder
travel time, α = r_max/(2t)) plus damping on the rate error *(guess: 2, 0.8, 2)*, within
hard over's rate, and orders the rudder whose steady turn gives it. A ship's `r_max` is her
steady turn hard over at her present speed and `T` the slower mode of her sideways and
turning motion about straight running, both solved from her own forces
(`HullSteer::steady_turn`, `yaw_time`), and her rudder is found on her own steady-turn curve
(`HullSteer::rudder_for_rate`); a submarine's come from the Nomoto values, her rudder by
the linear gain. No overshoot and no endless swing (tests: VIIC and a 140 m cargo ship,
2°–135° course changes, < 0.5°; `ship_helm_settles_without_endless_swing`, a C2-like and a
destroyer-like hull, 2°–170°, none past the course). Out of play (`kinematic`) a ship or
boat turns at her own steady hard-over rate at her speed, with her steering share, and
loses the way that steady turn costs (`HullSteer::steady_turn_loss`: the same terms at
the steady drift and rate, × the square of the share of hard over's rate turned, *ours*),
her speed following a ship's way law of play (`engine::ship_way`, a boat's too) (test
`a_far_ship_loses_way_in_a_turn_as_one_in_play`: a 130 m cargo ship hard over at flank
settles at 5.3 kn in and out of play).
