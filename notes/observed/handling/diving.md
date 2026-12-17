# Diving, depth keeping and surfacing (as observed)

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; interpretation marked "(our note)" |
| **Provenance** | Observed by an agent playing the original stock game (2026-12-12). Screenshots local only (not in git). |

Stock data, default realism, 1024×768, time compression 1×. A stock single mission with a
Type VIIC; destroyers were near (sonar contact reported). Readings are the numbers under the
bottom-right gauges (speed kt, rudder, depth m: whole numbers) and the message lines. From the
crash dive on the view is the external camera beside the own boat, side view (stern left).
Shots about every 5.1 s; times are seconds after the key press. The readings below are our own
from each shot (two lists in the observation's own summary are shifted by one shot).

## Sequence

| Step | Key | Times (s) | Depth (m) | Speed (kt) |
|---|---|---|---|---|
| Surface + ahead full from 12 m at 4 kt | S, then 4 | 0, 10.1, 20.3, 30.5, 40.5, 50.6, 60.7 | 12, 11, 8, 7, 6, 6, 6 | 4, 3, 6, 7, 9, 10, 10 |
| Crash dive, surfaced at 10 kt | C | 0.1, 5.2, 10.3, 15.3, 20.6, 25.8, 30.9, 36.0, 41.2, 46.2, 51.3, 56.3, 61.4 | 6, 6, 7, 8, 13, 18, 24, 29, 35, 41, 47, 53, 58 | 10, 10, 10, 9, 7, 6, 6, 6, 7, 7, 7, 7, 7 |
| Periscope depth from 58 m | P | 0.1, 5.2, 10.2, 15.3, 20.5, 25.6, 30.6, 35.7, 40.7, 45.8, 50.8, 56.2, 61.3, 66.5, 71.6, 76.8, 82.1, 87.2, 92.4 | 58, 62, 64, 65, 62, 58, 52, 46, 40, 34, 28, 22, 19, 16, 15, 14, 14, 13, 13 | 7, then 8 from 76.8 s |
| Dive from 13 m | D | 0, 5.3, 10.4, 15.6, 21.0, 26.2, 31.5, 36.7, 41.8, 47.0, 52.1, 57.3, 62.3, 67.4, 72.5, 77.8, 82.8, 88.0, 93.1, 98.1, 103.2, 108.2, 113.3, 118.4, 123.6 | 13, 13, 12, 14, 17, 22, 28, 34, 40, 46, 53, 59, 65, 71, 77, 84, 90, 96, 102, 108, 114, 120, 127, 133, 139 | 8, 8, then 7 |
| Maintain depth, 0.1 s after the last dive shot | A | 5.0 | 145 | 7 |
| Surface, 5.1 s after A | S | 0, 5.1, 10.2, …, 121.7 (every 5.1 s) | 145, 151, 157, 160, 160, 157, 152, 146, 140, 134, 127, 121, 115, 109, 103, 96, 90, 84, 77, 71, 65, 59, 52, 46, 39 | 7 |

Messages: "Ahead full", "Crash dive", "Periscope depth", "Dive" (each first seen in the
shot about 5 s after its key, orange while new); while the depth changes the chief reports
every 10 m ("Current depth 50 meters", …, "160 meters"). Maintain depth is answered with the
depth at that moment ("Current depth 139 meters").

## Hull angle in the side view

Deck line measured on the full-size shots; the camera is near broadside, so near the true
trim but not exact. Our measurement of crashdive 56.3 s: 11° bow down.

| Shot | Depth (m) | Hull angle |
|---|---|---|
| crash dive 46.2 s | 41 | 11–12° bow down |
| crash dive 56.3 s | 53 | 11–12° bow down |
| periscope 5.2 s | 62 | about 6° bow down |
| periscope 20.5 s | 62 | about 11° bow up |
| periscope 30.6 s | 52 | 12–13° bow up |
| periscope 40.7 s | 40 | 12–13° bow up |

From periscope 50.8 s the camera is above the water. The surfaced boat at 10 kt (side view
3 s before the crash dive) lies level.

## What this shows (our note)
- **Depth rate.** Steady 1.2 m/s down (dive, 7 kt shown) and up (from 145 m and from 58 m,
  1.24 m/s), 1.0–1.2 m/s in the crash dive at 6–7 kt. With the boat at the submerged flank
  (7.6 kt; the gauge shows 8 when level, 7 while steep) that is a path about 18° steep, while
  the hull is pitched only 11–13°: the path is steeper than the hull.
- **Response to depth orders.** The message comes within 5 s, but the depth rate does not
  change for about 9–10 s: the dive from 13 m starts after about 9 s and reaches 1.2 m/s at
  about 29 s; after "maintain depth" at 139 m the boat sank on at 1.2 m/s for at least 15 s
  (the surface order came 5.1 s after it); it turned at 160 m about 18 s after the surface
  order and rose at 1.2 m/s from about 30 s. The hull angle answers sooner (6° down 5.2 s
  after the periscope-depth order, from 11–12°).
- **Crash dive from 10 kt.** Barely deeper for 10 s (awash at about 10–15 s, the deck under
  by 15 s), periscope depth (12–13 m) at about 20 s, then 1.0–1.2 m/s; the speed falls from
  10 to 6 kt within about 10 s of going under, then recovers to 7.
- The crash dive had slowed to 1.0 m/s by 58 m; after the periscope-depth order it went on
  to 65 m. A crash dive left alone settles at the data's `CrashDepth` (70 m) on the gauge
  (the observer, 2026-12-13, `dive-sequence.md`).
- **Periscope depth** is held at 13 m on the gauge (the data's `PeriscopeDepth` is 12 m),
  easing from about 22 m (0.6 m/s at 9 m to go).
- **Dive (D)** does not stop by itself: still 1.2 m/s at 139 m (the data's `MaxDepth` is
  300 m).
- **Surface from 145 m** at 7 kt rises at the planes' rate (no early blow visible); still at
  39 m after 2 min.

## A mission that starts submerged

Observed by an agent playing the original stock game (2026-12-12): the stock single mission
whose VIIC has `Height=-12` starts the boat submerged at about 12 m on the gauge (and the
dive run from it starts at 13 m). So a submarine's negative `Height` is her gauge (keel)
depth, the depth a periscope-depth order holds (our note; test
`real_missions_submerged_start_on_the_gauge`).

## Crash dives from speed

Observed by an agent playing the original stock game (2026-12-12), clean surfaced boats in
a calm sea, the gauge's whole metres and knots about every 5 s:

| Boat, start | Depth (m) | Speed (kn) |
|---|---|---|
| VIIC, flank (16 kn, 25 s after ahead flank from rest), at 0, 10, 20, 31, 41, 51, 61 s | 5, 6, 8, 14, 25, 36, 39 (floor) | 16, 15, 11, 6, 6, 6, 5 |
| VIIC, ahead standard (10-13 kn), every 5 s | 5, 5, 5, 6, 7, 9, 14, 19, 25, 31, 37, 43, 49; on to 70 m and held | 6-8 submerged |
| IXC, flank, every 5 s | 5, 5, 5, 6, 7, 8, 9, 10, 12, 14, 17, 22, 27, 33, 39, 45 | 18, 18, 17, 14, 12, 11, 10, 7, 5, 5, 6, 6, 7, 7, 7, 7 |
| IIA, flank, every 5 s | 4, 4, 4, 4, 5, 5, 7, 11, 15, 19, 22, 26, 31, 36, 41, 46 | 13, 12, 11, 9, 8, 8, 8, 4, 4, 4, 5, 6, 6, 6, 6, 6 |

"Current depth 10 meters" and so on every 10 m on the way down. The first recorded crash
dive (from 10 kn, 6, 7, 8, 13, 18 m every 5 s) came 65 s after surfacing with the gauge on
6 m (a fresh boat reads 5): her tanks were not yet blown dry, so she got under sooner
(our note). The run's shot times (`times.txt`) put the crash dive key 66.1 s after the
surface order from 12 m. Our own surfacing has the tanks dry by 60 s, so the tests built
on this run (`crash_dive`, `crash_dive_and_periscope_return_angles`,
`observed_crash_dive_and_periscope_depth`) set the start state instead: the main tanks
75 % full, the least water at which our VIIC floats reading 6 m (keel 5.5 m, 0.97 m below
her trim keel of 4.53 m; all of them flooded would put her awash at 5.83 m). The crash dive
is very sensitive to it: from 75 % the model follows the recorded dive within 2.2 m, from
87 % within 3.8 m, from full within 6.2 m (our note). In OpenSH these are tests `real_handling_response_crash_dive` (VIIC) and
`real_handling_observed_classes` (IXC, IIA).

## Not yet observed
- A dive from the surface without the crash alarm (normal dive), and to a given depth (40 m).
  Tried in the session of 2026-12-12 but not done: the small depth gauge of the command-room
  view reads only 0–25 m, so a 40 m order cannot be clicked on it (try the large depth
  gauge, the map or a keyboard order).
- Surfacing from 50 m and the final approach to the surface; the boat's posture surfacing.
- Hull angles in a normal dive and near periscope depth.
- Depth rate at other speeds (slow, standard) and stopped.

## OpenSH use
`src/crates/opensh-sim/src/physics/vertical.rs` (`PATH_CAP` 19.5°, `ORDERED_PITCH` 14° and
`HULL_SETTLE_FLOW`, `MAX_DIVE_RATE` 1.15 m/s, `MAX_DEPTH_RATE` 1.28 m/s, `PITCH_RATE` 2°/s,
`dive.rs` `PLANE_DRAG`, `PATH_TAU`, the blows in `surfacing.md`),
`physics/orders.rs` (`ACK_DEPTH`, `PLANES_DELAY` 6.5 s, `ACK_CRASH`), `physics/model.rs`
(`SUBMERGED_DRAG`); regression tests `observed_*` in
`src/crates/opensh-sim/tests/it/physics.rs`; the periscope-depth run from 58 m as the
reference for `real_handling_response_crash_then_periscope` (P ordered during a crash dive;
`tests/it/real_handling_response.rs`); `documentation/simulation/physics.md`, "Physics".

## Specification used (2026-12-17)

The two-team diving specification now sets the dive model where it and these records
disagree; the records stay as observed. Our build follows twoteam/diving_spec_two_team.md:
the engines' line at the `.sim`'s submerged draught + 1.5 m (4.1 (A); stock VIIC 7.9 m), one
main-ballast flood rate for crash and ordinary dives (`ManBT_flood_speed` as litres a second
times the pressure share, 2.2 (A)) and 3°/s for both pairs of planes (3.1 (A)). Against the
crash dive from 10 kt above: the depths stay within 1.3 m, but our way falls later (11.5 kt
to 20 s, then 5.9 kt by 31 s, against the recorded 9 and 7 kn at 15 and 20 s); the rise from
145 m comes up within 3.5 m. The disagreement is on the analysis team's question list
(`tools/local/twoteam/questions-for-analysis-team.md`, r2boat).

## Specification used (2026-12-17, planes, tanks and resistance)

With the specification's plane laws (3.2, 3.3), dive tank (2.4, 3.5, 4.4) and the hull's
rising resistance (4.1) the records above are met as follows (stock VIIC; old build in
brackets): the dive from periscope depth within 2.75 m (1.95), the rise from 145 m within
2.06 m (3.51), the crash dive from 10 kt within 2.51 m (1.21) and its replay within 1.01 m
(1.47), P after a crash dive within 1.82 m (1.70); "surface and ahead full" from 12 m is up
2.8 m early at 20 s (2.0). The hull settles at 11.7-12.7° in a crash dive and a blow from
60 m (the records' 14-15° bow up in the blow are past the specification's ordered 14°; not
asserted). The bow planes at 41 / 57 / 60 m of a crash dive to 70 m: 30 / 3 / 1.9° (observed
27.5 / - / 0). The crash dive from flank still keeps her way until the deck is under (17 kt
at 20 s against the recorded 11; old build the same): the main ballast floods at a third of
its rate at the surfaced draught (2.2), so she is under only after about 30 s. The
disagreements are on the analysis team's question list (dive2).
