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
  14–16 kt, below the data's 17 kt.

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

## Not yet observed
- A depth order to a given depth such as 40 m (the bottom-bar depth gauge only reads 0–25 m;
  try the D key, the map or the command-room gauge).
- Steady flank and the acceleration in calm water; every telegraph step's steady speed.
- Telegraph and rudder timings submerged, and with a thin or tired crew.

## OpenSH use
The player's order shows on the order indicators at once; the message, the crew's reply and
the answering needle follow at the observed times above, and the rudder, engines and planes
from then on at their observed rates.
`src/crates/opensh-sim/src/physics/orders.rs` (`ACK_HELM` 2.75 s, `ACK_ENGINES` 2.7 s),
`physics/model.rs` (`THROTTLE_RATE`, `BOLLARD_SPEED`, `MAX_RUDDER` 40°, `RUDDER_RATE`
9.7°/s); regression tests `observed_*` in `src/crates/opensh-sim/tests/physics.rs`;
`documentation/simulation.md`, "Physics".
