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
`observed_crash_dive_and_periscope_depth`) set the start state instead: the least water at
which our VIIC floats reading 6 m (keel 5.5 m; since round 6 the gauge's datum is the
data's surfaced draught, 4.8 m, and the main tanks' share is 0.7 m of the 1.6 m band, about
44 %; before, 75 % against a model keel of 4.53 m). The crash dive is very sensitive to it
(round 4: from 75 % within 2.2 m, from 87 % within 3.8 m, from full within 6.2 m; our note). In OpenSH these are tests `real_handling_response_crash_dive` (VIIC) and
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
`src/crates/opensh-sim/src/physics/vertical.rs` (`ORDERED_PITCH` 14°, the stern planes'
easing, the planes' force, the hull's six sections, its mass and pitch inertia),
`vertical_step.rs` (`motion`), `step.rs` (`surge`: the screws' push and the resistance
ahead), `dive.rs` (the dive tank's depth keeping), the blows in `surfacing.md`,
`physics/orders.rs` (`ACK_DEPTH`, `PLANES_DELAY` 6.5 s, `ACK_CRASH`); regression tests `observed_*` in
`src/crates/opensh-sim/tests/it/physics.rs`; the periscope-depth run from 58 m as the
reference for `real_handling_response_crash_then_periscope` (P ordered during a crash dive;
`tests/it/real_handling_response.rs`); `documentation/simulation/depth.md`, "Planes and
the hull's motion".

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

## Specification used (2026-12-18, round 4: the planes' force and the hull's resistance)

The analysis team's round-4 answers (twoteam/answers_round4_dive.md, folded into
twoteam/diving_spec_two_team.md 2.4, 3.1, 3.3, 3.5, 4.1, 5.1, 5.3, 9.3, 9.4 (A)) replace the
fitted path caps (19.5° / 20.5°, 1.15 / 1.28 m/s, 2°/s pitch rate, the planes' drag rule)
with forces: each pair of planes pushes with `c·(1 + c)·drag·mass` at its cross-flow, the
stern planes add thrust × `prop_fact`, the hull's eight sections meet the `UD` resistance
by their own keel depth, the buoyancy at half the submerged draught rights her against the
weight at `gc_height`, and the stern planes ease by the pitch rate. The records above stay
as observed; where they now disagree, the specification decides and the gap is on the
analysis team's question list (`tools/local/twoteam/questions-for-analysis-team.md`, r4dive).
What the specification leaves open was fitted to these records: the planes' places (bow
0.2, stern 0.48 of the length from midships) and the heave and pitch inertia (half the
submerged mass); the reserve buoyancy is spread along the hull over the resistance band
(without it a crash dive from flank pitched past 30°).

Stock VIIC, round 4 against the build before it (in brackets): the crash dive from 10 kt
within 5.2 m, about 5 m behind at 20 s (2.5 m), and its replay within 5.9 m (1.0); the dive
from periscope depth within 5.1 m, about 5 m behind at 80 s (2.75); the rise from 145 m
turns about 6 s later and 5 m deeper and climbs at 1.18 against 1.24 m/s, ending 18.1 m
behind (2.1); P after a crash dive within 8.4 m, about 6 s behind on the way up (1.8);
"surface and ahead full" from 12 m within 1.4 m (2.8); surfacing from periscope depth within
1.0 m. The hull settles at 13.2-13.3° in a crash dive (11.7-12.7°; observed 11-12°) and
rises at 13.0° (observed 12-13°). The crash dive's way at 31-36 s is about 4 kn against the
recorded 6 kn (within 1 kn before): the planes' drag, now part of their force, takes it off.
The catch at 60 m after a crash dive goes 4.6 m past (under 2 m). The bow planes at 41 / 57
/ 60 m of a crash dive to 70 m: 30 / 1.3 / -2.9° (observed 27.5 / - / 0).

Real-data runs (`real_handling*`, ignored tests; the build before in brackets): the stock
VIIC crash from flank keeps 13.4 kn at 20 s and 11.8 kn at 31 s (16.7 and 16.3; recorded 11
and 6) and is at 6.1 m keel at 31 s (8.0; recorded 14); from standard 5.9 m at 30 s and
37.8 m at 60 s (6.2 and 38.0; recorded 14 and 49). The IXC crash dive from flank: depth
within 5.7 m (7.7), speed within 6.8 kn (10.7). The slow dive onto the floor: 10.4 m at 78 s
and 26.9 m at 156 s (26.3 and 44.4; recorded 16 and 32). D from 13 m starts to change after
18.2 s (recorded 12.5; within its tolerance before) and is at 134 m at 123.6 s (recorded
139); P from 58 m reaches 13-14 m after 85 s (recorded 70); S from 43 m starts up after
15.8 s and rises at 0.74 m/s (recorded 10 s and 1 m/s); S from 145 m sinks a further 21.7 m
(recorded 15). P 20 s into a crash dive from flank is level at periscope depth only after
117 s (the test's limit 80 s). The stock IID's motors engage 39.8 s after the dive order
(35.5).

## Specification used (2026-12-18, round 4 follow-up: the reserve buoyancy over the band)

The reserve buoyancy now follows twoteam/diving_spec_two_team.md 4.1 (A) as a force too:
the sections' mean share of the band (surfaced to submerged draught, counted from the
surfaced trim) is the reserve under water, where before only its spread along the hull
(the righting) used the band and the whole buoyancy came under over a fixed 1.3 m from the
trim. The two had disagreed: at full main ballast the force called her neutral with the
keel 0.6 m short of the band's end, where the spread still held her level. The fitted
values stay (planes 0.2 / 0.48 of the length, half the submerged mass): a heavier hull (1 to
2) meets the observer's 40-60 s to periscope depth (55 s at 2) but takes the recorded
maintain-depth catches at 23 and 42 m 5-9 m and 10-15 s further, and the true bow place
(0.42) gives 16-17° crash dives.

Stock VIIC against the records (round 4 in brackets): the crash dive from flank 14.1 /
25.3 / 37.9 m at 31 / 41 / 51 s (6.1 / 14.7 / 26.4; recorded 14 / 25 / 36), its way 8.5 /
6.8 / 7.3 kn (recorded 6 each); from standard 12.7 m at 30 s and 49.4 m at 60 s (5.9 and
37.8; recorded 14 and 49), within 1.5 m every 5 s from 20 s on; the crash dive from 10 kt
to periscope depth after 29.5 s (39.0; recorded 27-28; the museum figure 27); steepest 13.3°
bow down (13.6). The ordinary dive to periscope depth at standard 68.2 s (73.6; the
observer's 40-60 s), IID / IIA / VIIC / IXC 66.3 / 83.0 / 68.2 / 81.7 s (the observer's order
IID, IIA, VIIC, IXC: the IIA's way falls to 2 kn while the diesels hand over); the slow
dive onto the floor 6.1 / 16.8 / 33.7 m at 30 / 78 / 156 s (recorded 6 / 16 / 32); D from 13 m
starts to change after 18.2 s (recorded 12.5); P from 58 m at 13-14 m after 85 s (recorded
70); S from 43 m starts up after 15.8 s (recorded 10); S from 145 m sinks a further 21.7 m
(recorded 15); the maintain-depth catches at 23 and 42 m go 17.4 and 18.0 m past
(recorded 15 and 17). The packs' boats come down faster too (crash dive from 10 kt to
periscope depth: OAE IXD2 61.3 s, 74.8 before; OAE XXIII to 50 m 90 s, 157.5 before).

P ordered 20 s into a stock crash dive (the stock fault, 4.4 (A): the dive tank stays
flooded and only the pumps empty it): she hangs at 12.8 m after 150 s and is level within
a metre of 12 m after about 120 s, as the record's P from 58 m hung at 13-14 m; with the
packs' fix (OAE, GWX) level at periscope depth 30-55 s after the order, 85-90 s from some
45 m. A stopped boat ends within the dead band of her order, in every set 0.5-0.65 m off it (a
signal under 0.05 of 12 m sets the dive tank to half, 2.4 (A); round 4 had stock 12.46 m
for 12 and OAE 12.46 m for 13).

## Specification used (2026-12-18, round 6: the hull, its mass and the screws)

The analysis team's round-6 answers (twoteam/answers_round6_hull.md, answers_round6_keeping.md,
folded into twoteam/diving_spec_two_team.md 1.5, 2.3, 3.1, 3.3, 4.1, 9.4, 9.5 (A)) replace the
round-4 fit: six hull sections by `fr_ratio`, buoyancy by the band at each section's immersed
middle against the weight at the centre of gravity, the whole mass (the `.sim`'s in long tons
plus all the water) and pitch inertia m(L² + T²)/12 (nothing halved), the planes at their model
nodes (VIIC bow 24.5 m forward, stern 28.9 m aft; were 0.2 / 0.48 of the length), the
resistance ahead per section at its buoyancy point, the screws' push the plant's power at its
own revolutions' law over the speed, the gauge's datum the data's surfaced draught (4.8 m, was
the model keel 4.53). The records above stay as observed; where they now disagree the
specification decides and the gap is on the analysis team's question list
(`tools/local/twoteam/questions-for-analysis-team.md`, r6dive).

Stock VIIC, round 6 against the records (round 4 follow-up in brackets): the crash dive from
flank 13.5 / 27.5 / 41.4 m at 31 / 41 / 51 s (14.1 / 25.3 / 37.9; recorded 14 / 25 / 36), its
way 9.0 / 6.6 / 7.0 kn (8.5 / 6.8 / 7.3; recorded 6 each), 12.6 kn at 20 s (recorded 11); the
steepest 16.1° bow down, settling at 14.2° (13.3°; observed about 14°), the screws' hub at
least 1.45 m under; from standard 6.2 / 12.1 / 25.5 / 39.5 / 52.7 m at 20 / 30 / 40 / 50 / 60 s
(recorded 6 / 14 / 25 / 37 / 49); the crash dive from 10 kt to periscope depth after 30.2 s
(29.5; recorded 27-28). The ordinary dive to periscope depth at standard (within 0.5 m)
63.0 s (68.2; the observer's 40-60 s), IID / IIA / VIIC / IXC 79.7 / 151.1 / 63.0 / 80.4 s
(66.3 / 83.0 / 68.2 / 81.7): the IIA's way falls to about 4 kn while the diesels hand over and
she then stops about 0.5 m short of 10.5 m in the dead band, closing it only slowly. The
recorded runs as tests (`tests/it/physics.rs`, a VIIC-like test boat): the crash dive from
10 kt within 2.8 m; D from 13 m starts down about 5 s later than recorded and then sinks at
the recorded 1.2 m/s, about 8 m behind from 60 s on (within 8.2 m); S from 145 m turns about
10 s later and 9 m deeper and climbs at the recorded 1.2 m/s, about 20 m behind (within
20.7 m); P from 58 m in a crash dive turns at about 67 m and is up to 9.6 m behind at
30-45 s; "surface and ahead full" from 12 m within 1.5 m. The test boat's crash dive pitches
to about 19.5° and is caught at 60 m 6.8 m past; bow up about 14.4° in a rise (observed 11-13°).

