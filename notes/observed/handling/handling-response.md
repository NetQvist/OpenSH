# Handling response: speed, rudder and depth orders (the observer's estimates)

| | |
|-|-|
| **Status** | Estimates from play, not timings (the observer, 2026-12-13: every figure the observer gave is an estimate); a recorded run (`diving.md`, `orders.md`) takes precedence where they overlap; interpretation marked "(our note)" |
| **Provenance** | The observer's runs on the stock game at 1×, default realism, Type VIIC unless stated, 2026-12-12. Reported as figures, no screenshots in the repository. |

Readings are the gauges (whole knots, metres and degrees) and the message log. Times are
seconds after the key.

## Orders in general
- Every order shows in the message log at once; the boat itself answers only after a
  delay (speed, rudder and depth alike).
- (our note) The agent's run of the same day (`orders.md`) saw the message line about 2.7 s
  after the key; the observer's figures are estimates, the recorded run is the reference.

## Speed
- Ahead flank from a standstill, surfaced: 1 kn at 3 s, 7 kn at 6 s, 10 at 10 s, 13 at 13 s,
  15 at 18 s, 16 at 31 s, 17 kn later on.
- A change from one telegraph step to the next settles in 15–30 s.
- Submerged the change shows later: standard to flank at 24 m stayed at 6 kn for 7 s before
  the gauge showed 7.
- Slowing down takes much longer than speeding up: all stop from 17 kn (flank) gives 8 kn at
  30 s, 4 kn at 60 s and still 2 kn at 150 s.
- Astern builds up over 30–45 s: Back full 7 kn, Back emergency 9 kn.
- Steady speeds surfaced: Slow 7, One third 10, Standard 13, Full 16, Flank 17 kn. At
  periscope depth: 3, 4, 6, 7 and 8 kn.
- Type IXC: 18 kn at flank after about 45 s. Type IIA: 13 kn after about 35 s.
- (our note) The steady speeds are about the data's telegraph fractions of the flank speed,
  the gauge rounding them; Standard surfaced (0.80 × 17 = 13.6 kn) shows 13, so the boat
  makes a little less (the timed series in `orders.md`, "Every telegraph step"). Astern the boat
  makes about 0.8 of the data's fraction (Back full −0.53, Back emergency −0.66 of 17 kn
  would be 9 and 11 kn).

## Rudder
- After a rudder order the readout shows nothing for 4–5 s, then the rudder swings at about
  10°/s to the full 40°, which it reaches about 8 s after the key. The same surfaced and
  submerged.
- The wake visibly bends into an arc within about 10 s. Heel was not measured.

## Depth orders
Every depth order starts with a delay; holding a depth overshoots.
- **Dive (D):** the depth barely changes for 10–15 s, then the boat sinks at 0.9–1.2 m/s and
  does not stop by itself (it went on to 139 m).
- **Maintain depth (A):** the boat goes on sinking for about 20 s, then comes back up. The
  overshoot was 9 m when A was pressed at 10 m, 15 m from 23 m and 17 m from 42 m. About a
  minute later it settles within 1–2 m of the depth where A was pressed.
- **Periscope depth (P):** from the surface the boat is under after about 20 s, then sinks
  about 1 m per 10 s and holds 12 m after about 2 min. From 58 m it first sinks another
  7 m, then rises at about 1.2 m/s and holds 13–14 m from about 70 s.
- **Surface (S):** from 43 m the depth holds for about 10 s, then the boat rises at about
  1 m/s and is surfaced after about 65 s. From about 145 m it went on sinking another 15 m
  before it turned up.
- **Crash dive (C):** a Type VIIC at 10 kn is awash after about 15 s, fully under after
  about 25 s (estimates), and was at about 58–61 m when the run ended (the observer, 2026-12-13: left
  alone she goes on to `CrashDepth`, 70 m on the gauge, `dive-sequence.md`). Straight from flank a IXC and a IIA barely changed
  depth for 20–30 s while their speed fell. The "45–46 m after 75 s" first given here was an
  estimate, not a measurement (the observer, 2026-12-13, `dive-sequence.md`, "Crash dives by
  class": the IXC a few metres behind the VIIC at 75 s, the IIA level or slightly ahead).

## What this shows (our note)
- The order's delay is on the machinery, not on the log: speed about 2.7 s, rudder 4–5 s,
  the planes about 7 s.
- The all-stop coast is far quicker than the data's engine power and mass imply at a
  usual propulsive efficiency (`documentation/simulation/physics.md`, "Speed").
- The periscope-depth run from 58 m (the agent's run, `diving.md`) found the boat still
  going down at about 1 m/s at 58 m, as expected of a crash dive that settles at 70 m
  (`dive-sequence.md`, "The crash dive's target").
- Speeds were not given for the depth runs (D, A, P, S).
- The depths are gauge readings, the keel (the observer, 2026-12-13, `periscope-exposure.md`:
  zero about 4½ m below the surfaced waterline on the VIIC); refit to that datum on
  2026-12-13 (`documentation/simulation/depth.md`, "Depth datum").

## Charging and speed (the observer, 2026-12-12)
- One diesel charges while the other drives: the charge did not depend on the speed, and
  charging did not slow the boat (flank on the surface stayed at the data's 17 kt).

### Specification used (2026-12-17)
twoteam/behaviour_spec_two_team.md 1.3 and diving_spec_two_team.md 6.2 (A?) say that with both
diesels healthy and a charge running only one diesel drives, so a VIIC makes about 14 kt
instead of 17 surfaced and about 10 kt snorkelling, rising in a step once the battery is full.
Our build follows the specification (half the diesels' power: about 13½ kt surfaced, 9.8 kt
on the snorkel; round 6's screws 13.2 kt surfaced); this observation stays recorded and the
disagreement is on the analysis team's question list (dive2).

### Specification used (2026-12-18, round 6: the screws' push and the charge)
The screws now push with the plant's power at the revolutions of its own law over the speed,
against the hull's `k·u·(1 + u)` (twoteam/diving_spec_two_team.md 4.1, 9.4, 9.5 (A), round 6);
the fitted surfaced drag, bollard and motor-ramp terms are gone. The stock VIIC surfaced,
ahead flank from a standstill: 3.2 / 8.2 / 11.7 / 13.2 / 14.8 / 16.4 kn at 3 / 6 / 10 / 13 /
18 / 31 s (recorded above 1 / 7 / 10 / 13 / 15 / 16): quicker in the first seconds (the push
over a low speed); all stop from flank 7.8 / 4.7 / 1.8 kn at 30 / 60 / 150 s (recorded 8 / 4 /
2), met without a fit. The charge follows the law ½·P_e·r(r − c²) into the battery's energy
for the data's submerged range (behaviour_spec 1.3 (A), round 6): half after 2.16 h, 80 %
after 3.84 h, full after 5.51 h (the observer: about 2, 4 and 5½ h; the fitted curve before
gave 2.0 / 3.8 / 5.5 h), the same at any speed.

### Specification used (2026-12-18, conformance review, confB)
- The battery drains per screw ½·P_e·r³(1 + r) with the revolutions of the submerged hull's
  law (behaviour_spec 1.2 (A)); the fitted exponent 3.1 is gone. Stock VIIC per telegraph
  step: one-third 16.2 h, standard 5.7 h, flank 2.8 h, 4 kt 20.0 h (observed about 16 h, 5½ h,
  2¾ h, kept).
- No rule takes way in waves (behaviour_spec 1.12 (A)): the guessed wave speed loss that met
  the seaway run of `orders.md` (observed 14–16 kt, mean 15.1, against 17 kt calm) is gone, and
  the model holds 16.8 kt there. The observation stays recorded; the disagreement is a
  question for the analysis team.

### Specification used (2026-12-18, round 7: the hull's arms, the datum, the turn)
Round 7 (twoteam/answers_round7_dive.md, answers_round8_dive.md) places the planes from the
centre of gravity at `fr_ratio` of the hull part's box (the stock VIIC's, IX's and XXI's arms
unchanged; the II boats' 12.4 / 16.9 m against 14.0 / 15.4 m), the sections over that box's
length, the drawn model by the datum, the ships' masses in long tons, the exhaust blow by
the revolutions, and the turn's speed loss by the sideways flow, the rudder's drag and the
side-by-side sections. Re-measured on the stock data (`real_handling_response`, the
`observed_*` and `surfacing_*` tests), new against observed, the observations kept above:
- Crash dive from flank (VIIC): keel 13.4 / 27.3 / 41.2 m at 31 / 41 / 51 s (recorded 14 /
  25 / 36; before 13.5 / 27.5 / 41.4), 9.0 / 6.6 / 7.0 kn (recorded 6 / 6 / 6), steepest
  16.1° (observed about 14°), fully under after 27.7 s; to the crash depth 69.8 m (70).
- Periscope depth during a crash dive (VIIC, P 5-40 s into it): level at 12 m 35-44 s after
  P at 5-10 s, 122.6 s at 20 s, 141.5 s at 40 s (stock's fault, as before); P from 58 m at
  13-14 m after 80.4 s (observed about 70 s), sinking 8.8 m further (observed 7).
- The ordinary dive to periscope depth at Standard (VIIC): 63.0 s (observed 40-60 s); IID /
  IIA / IXC / XXI 79.3 / 155.1 / 80.4 / 56.7 s; P at slow under after 25.0 s (observed
  32.5), at 12 m by 120 s (observed about 2 min).
- Surfacing: from 43 m the deck out after 69.8 s (observed about 65 s); from 12 m the gauge
  12, 10, 6, 6, 6, 6 m at 10-60 s (recorded 12, 11, 8, 7, 6, 6, 6 at 0-60 s), back within
  0.5 m of the trim after about 115 s (the observer's ruling 30-40 s; `surfacing.md`).
- Charge (untouched by round 7): half after 2.16 h, 80 % after 3.84 h, full after 5.51 h
  (the observer about 2, 4 and 5½ h).
- The hard turn at flank: 12.8 / 12.1 / 12.1 kn at 10 / 20 / 60 s (observed 14 / 12 / 12,
  `notes/observed/presentation/wake.md`).

### Specification used (2026-12-19, round 9: the turn by forces, the start under way)
Round 9 (twoteam/answers_round9_boat.md) turns a submarine by the rudder's force alone (the
planes' law at the rudder's own place, against the sections' sideways resistance and the yaw
inertia; no turn-rate law), starts the player's boat at Stop with her screws stopped, takes
the snorkel head from the mounted equipment, the sections' resistance by the local wave
surface, and pitches the drawn model about the centre of gravity. Re-measured on the stock
data (`real_handling_response`, `real_handling_table`, the `observed_*` tests), new against
observed, the observations kept above:
- Crash dive from flank (VIIC): unchanged, keel 13.4 / 27.3 / 41.2 m at 31 / 41 / 51 s
  (recorded 14 / 25 / 36), 9.0 / 6.6 / 7.0 kn (recorded 6 / 6 / 6), fully under after
  27.7 s, the crash depth 69.8 m (70); to periscope depth from 10 kt 30.3 s (observed
  27-28 s).
- Periscope depth during a crash dive: unchanged, 122.6 s at P 20 s, 141.5 s at 40 s; P from
  58 m at 13-14 m after 80.4 s (observed about 70 s), sinking 8.7 m further (observed 7).
- The ordinary dive to periscope depth at Standard (VIIC): 63.0 s (observed 40-60 s); P at
  slow under after 25.0 s (observed 32.5), keel 11.8 m at 120 s (observed 12).
- Surfacing from 43 m: the deck out after 70.0 s (observed about 65 s).
- Rudder: first movement 4.0 s (observed 4.5), hard over 8.0 s (observed 8).
- The hard turn at flank: 13.0 / 12.1 / 12.0 kn at 10 / 20 / 60 s (observed 14 / 12 / 12);
  the circle with the stock rudder 285 m and the reciprocal in 73 s from flank, 276 m and
  184 s from slow (the trials 270 m / 70 s, 230 m / 143 s); the stock VIIC from the data
  281 m surfaced, 250 m at 30 m.
- The helm at low speed: hard over for 10 s, kicked from rest 12.6° surfaced and 5.3° at
  30 m, drifting at 1 kt on stopped screws about 1° (the observer: kicked swings at once,
  drifting barely answers; under the rudder's law the drifting turn is a fifth to a twelfth
  of the kicked one, not a twentieth); astern at 4.2 kt she turns the other way at 0.97°/s.
- Flank in a head sea (11.2 m/s): 14.9-16.1 kn from 31 s on (observed 14-16, mean 15.1;
  before 16.8 kn).
- Crush at 300 m keel (VIIC, held there whole): lost after 58.9 s, at 350 m after 39.4 s
  (the damage rule unchanged; twoteam/answers_round9_boat.md confB DIV 8.3 (A): no factor).

## A mission started under way, in OpenSH (the observer, 2026-12-18)
- Observed in OpenSH, not the original: the GWX naval academy's torpedo course (the
  player's VIIB `Speed=1`, `Height=-12` in the mission file) started dived with the engine
  telegraph at Stop, the readout at 1 kt and a cloud of bubbles at the screws. (our note)
  OpenSH then held her spawn speed as a hidden engine order while the telegraph showed the
  nearest step. Answered (twoteam/answers_round9_boat.md stopcreep DIV 4.1 / B 1.13 (A; A?
  for the player's telegraph)): the start's way is momentum only and nothing sets an engine
  order from it; the player's boat shows Stop with her screws stopped and coasts to rest on
  the resistance ahead, an AI unit's first throttle holds its mission speed
  (`documentation/simulation/physics.md`, "Telegraph").

## Not yet observed
- The speed in the depth runs; maintain depth from a dive at a known speed.
- Heel in a hard turn; the rudder and the telegraph with a thinned crew.
- Down steps of the telegraph (Full to Standard and lower) timed; astern submerged.

## OpenSH use
`src/crates/opensh-sim/src/physics/orders.rs` (`ACK_HELM` 4 s, `ACK_ENGINES` 2.7 s,
`ACK_DEPTH` 0 with `PLANES_DELAY` 7.2 s, `ACK_CRASH` 2.7 s; the acknowledgement event at
once), `physics/step.rs` (`surge`: the screws' push and the hull's resistance ahead),
`physics/model.rs` (`charge_power`, `battery_energy`),
`physics/handling.rs` (`SUBMARINE_ASTERN_SPEED`), `physics/vertical.rs` (`FLOOD_TIME` 7.9 s,
`crash_level`, `CRASH_BRAKE_SHARE`); test group `real_handling_response`
(`src/crates/opensh-sim/tests/it/real_handling_response.rs`); `documentation/simulation/physics.md`,
"Physics".
