# Orders: acknowledgement and response (as observed)

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; interpretation marked "(our note)" |
| **Provenance** | Observed by an agent playing the original stock game (2026-12-12). Screenshots local only (not in git). |

Stock data, default realism, 1024×768, time compression 1×. A stock single mission with a
Type VIIC, command room view (F2); readings are the numbers under the three gauges at the
bottom right (telegraph, rudder, depth) and the message lines. Destroyers were near: about
16:05 game time, during the rudder test, the boat was hit (messages "We're taking damage",
"Diesel Engines damaged", "Bow Dive Planes damaged"), so the speed fell during that test. The
gauges show whole knots, metres and degrees. Times are seconds after the key press.

## Ahead flank from about 1 kt, surfaced (key 5)

All stop and surface were ordered 60 s before; the boat was surfaced at 1 kt.

| t (s) | 0 | 1.1 | 2.2 | 3.2 | 4.3 | 5.3 | 6.4 | 7.5 | 8.6 | 9.7 | 10.8 | 11.9 | 13.0 | 14.1 | 15.3 | 16.5 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| speed (kt) | 1 | 1 | 1 | 1 | 3 | 5 | 6 | 8 | 9 | 10 | 10 | 11 | 11 | 12 | 12 | 13 |

Then every 15.1 s from 16.5 s to 243.4 s: 13, 14, 15, 15, 15, 16, 15, 16, 16, 15, 16, 14, 14,
15, 15, 15 kt, the depth reading swinging 4–6 m (a seaway). The data's flank is 17 kt.

- Message "Ahead flank" and the telegraph needle: not yet at 2.2 s; at 3.2 s the message is
  there (orange while new) and the needle is half-way from stop to the forward side; at 4.3 s
  the needle is at the full-ahead field and the speed is rising (3 kt).
- (our note) The crew answers about 2.7 s after the key (between 2.2 and 3.2 s, the same as the
  rudder below); the needle takes about a second; the speed rises at once, about 1.7 kt/s up
  to 10 kt, then slower (0.4 kt/s at 11–13 kt, 13 → 15 kt in 30 s). In this sea the boat held
  14–16 kt, below the data's 17 kt (in a calm sea it makes 17 kt, next section).

## Ahead flank from a complete standstill, calm sea (key 5)

A separate test run (same stock data and settings): a Type VIIC surfaced and at 0 kt in a
calm sea at noon, command room view. Our readings of the speed field in every shot (they
agree with the observation's own list):

| t (s) | 0–2.2 | 3.2 | 4.3 | 5.4 | 6.4 | 7.5 | 8.5 | 9.6 | 10.7 | 11.7 | 12.8 | 13.9 | 14.9 | 16.0 | 17.1 | 18.1–21.3 | 31.5 | 41.5–202.8 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| speed (kt) | 0 | 1 | 3 | 5 | 7 | 8 | 10 | 10 | 11 | 12 | 13 | 13 | 13 | 14 | 14 | 15 | 16 | 17 |

(The late shots come every 10.1 s from 21.4 s; we read 41.5, 102.0 and 202.8 s ourselves,
17 kt each, and the observation lists 17 for all of them.) The depth gauge reads 5 m
throughout, the rudder 0.

- The 2.2 s shot has no message and the telegraph needle still at stop; the 3.2 s shot
  shows the message "Ahead flank" and the needle already at the full-ahead field, with
  1 kt on the readout.
- (our note) Same answer delay as from 1 kt (between 2.2 and 3.2 s). The boat moves at once:
  about 2 kt/s from 3 to 10 kt, then about 0.8 kt/s to 13 kt, 0.35 kt/s to 15 kt, and the
  last 2 kt take about 20 s more; the data's flank (17 kt) is shown from about 40 s on and
  held. In the seaway of the run above the same boat was 1–2 kt slower from 6 s on and
  never held 17 kt.

## Rudder hard to port (key `[`), then amidships (key `'`), at flank surfaced

| t (s) | 0–2.7 | 3.3 | 4.0 | 4.7 | 5.3 | 6.0 | 6.6 | 7.3 → |
|---|---|---|---|---|---|---|---|---|
| rudder (° port) | 0 | 6 | 12 | 19 | 25 | 32 | 38 | 40 |

Amidships, 16 s later:

| t (s) | 0–2.6 | 3.3 | 4.0 | 4.7 | 5.4 | 6.1 | 6.8 | 7.5 → |
|---|---|---|---|---|---|---|---|---|
| rudder (° port) | 40 | 35 | 28 | 21 | 15 | 8 | 1 | 0 |

- The message ("Hard to port", "Rudder amidships") first shows in the 3.3 s shot, with the
  first movement; not in the 2.7 s (2.6 s) shot.
- Hard over is **40°** (the readout stops there).
- (our note) Linear fit: the rudder starts at 2.7 s (port) and 2.8 s (amidships) and moves
  9.7°/s both ways.

## Surfacing from periscope depth at 4 kt (all stop, then surface)

| t (s) | 0.1 | 10.2 | 20.3 | 30.4 | 40.4 | 50.5 | 60.6 |
|---|---|---|---|---|---|---|---|
| depth (m) | 12 | 12 | 9 | 6 | 6 | 6 | 6 |
| speed (kt) | 4 | 3 | 2 | 2 | 2 | 2 | 1 |

Messages "All stop", "Surface the boat". A surfaced Type VIIC reads 6 m (4–7 m in a seaway;
the data's `SurfaceDepth` is 5.8 m).
- (our note, 2026-12-13) The gauge reads the keel, about 4½ m surfaced in calm water (the
  observer's figures, `periscope-exposure.md`): 6 m here is the boat riding about 1–1½ m low
  in the first minute after surfacing, in this mission's seaway.

## Every telegraph step, surfaced, calm sea (15 s readings)

Observed by an agent playing the original stock game (2026-12-12): a single mission set up
for this, Type VIIC surfaced in a calm sea at noon, open Atlantic, command room (F2). Each
step held 3 minutes (the back steps 2), one after the other without stopping between; the
speed field read every 15 s from the key (the game clock kept pace with real time).

| Key, order | Speed every 15 s from the key (kt) | Steady |
|---|---|---|
| 1 Ahead slow (from 0) | 0, 4, 6, 6, 6, 7, 7, 7, … | 7 from 75 s |
| 2 Ahead one third | 7, 8, 9, 9, 9, 10, 10, … | 10 from 75 s |
| 3 Ahead standard | 10, 12, 13, 13, … | 13 from 30 s |
| 4 Ahead full | 13, 15, 16, 16, … | 16 from 30 s |
| 5 Ahead flank | 16, 16, 17, 17, … | 17 from 30 s |
| 6 Back slow (after 2 min of all stop from flank) | 2, 1, 2, 3, 3, 3, 3, 3, 4 | still rising at 120 s, about 4 |
| 7 Back standard | 4, 4, 5, 5, 5, 5, 6, 6, 6 | 6 from 105 s |

The field has no sign: astern reads as a plain number of knots. The 1 at 15 s after Back
slow is the turn from 2 kt ahead to astern. A second run, same set-up:

| Order | Readings (kt) | Result |
|---|---|---|
| All stop from 17 kt flank, every 10 s | 17, 13, 10, 8, 6, 5, 4, 4, 3, 3, 3, 2, 2, 2, 2, 2 | 8 at 30 s, 4 at 60 s, still 2 after 150 s |
| 8 Back full (from 2 kt ahead), every 15 s | 2, 4, 6, 7, 7, 7, 7, 7, 7 | 7 astern from 45 s |
| 9 Back emergency, every 15 s | 7, 8, 9, 9, 9, 9, 9, 7, 9 | 9 astern from 30 s (one 7 at 105 s) |

- (our note) The readout rounds to whole knots, it does not cut: submerged flank reads 8
  with the data's `MaxSpeedSubmerged` 7.6, slow 7 for 0.40 × 17 = 6.8. With rounding the
  steady standard is below 13.5 kt, not the 0.80 × 17 = 13.6 of the data's fraction; the
  navigation map's waypoint labels at ahead standard fit about 13.45–13.5 kt
  (`../ui/navigation-map.md`). A steady speed about 1 % under the fraction × flank (between
  0.74 % and 1.3 %) fits all ten steady readings surfaced and submerged.

## Diving to periscope depth, and the steps submerged

Observed by an agent playing the original stock game (2026-12-12), same mission: after a
minute of all stop, ahead one third (`2`) and periscope depth (`P`), read every 10 s:

| t (s) | 0 | 10 | 20 | 30 | 40 | 50 | 60 | 70 | 80 | 90 | 100 | 110 | 120 | 130 | 140 | 150 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| depth (m) | 5 | 5 | 6 | 6 | 7 | 8 | 9 | 9 | 10 | 11 | 11 | 11 | 12 | 12 | 12 | 12 |
| speed (kt) | 3 | 3 | 2 | 1 | 1 | 1 | 1 | 2 | 3 | 4 | 4 | … | | | | |

The boat leaves the surface after about 20 s, sinks about 1 m per 10 s and holds 12 m from
about 2 minutes; the speed drops to 1 kt while it goes under, then builds up to 4 kt. Each
ahead step then held 3 minutes at 12 m, read every 15 s: slow 4, 4, 3, 3 (3 from 30 s); one
third 3, 4, 4 (4 from 15 s); standard 4, 6, 6 (6 from 15 s); full 6, 7, 7 (7 from 15 s);
flank 7, 7, 8, 8 (8 from 30 s).

## Not yet observed
- A depth order to a given depth such as 40 m (the bottom-bar depth gauge only reads 0–25 m;
  try the D key, the map or the command-room gauge).
- Hard over at flank in a calm sea: speed in the turn and time to the reciprocal heading.
- Telegraph and rudder timings submerged, and with a thin or tired crew.

## OpenSH use
The player's order shows on the order indicators at once; the message, the crew's reply and
the answering needle follow at the observed times above, and the rudder, engines and planes
from then on at their observed rates.
`src/crates/opensh-sim/src/physics/orders.rs` (`ACK_HELM` 2.75 s, `ACK_ENGINES` 2.7 s),
`physics/model.rs` (`THROTTLE_RATE` 2/s, `SURFACED_BOLLARD_SPEED` 3.3 m/s and
`SURFACED_THRUST_EXPONENT` 1.75 surfaced, `BOLLARD_SPEED` submerged, `MAX_RUDDER` 40°,
`RUDDER_RATE` 9.7°/s); regression tests `observed_*` in `src/crates/opensh-sim/tests/it/physics.rs`;
`documentation/simulation/physics.md`, "Physics".
