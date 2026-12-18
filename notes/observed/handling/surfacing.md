# Surfacing: how soon she is back at her waterline

| | |
|-|-|
| **Status** | The recorded run (observed) wins; the observer's earlier account withdrawn; interpretation marked "(our note)" |
| **Provenance** | The surfacing run: observed by an agent playing the original stock game (2026-12-12, `diving.md`). The observer's ruling on it: the observer, 2026-12-13. Every figure the observer gave earlier in words is an estimate, not a timing. |

## The record
A stock Type VIIC at 12 m and 4 kt, surface ordered, then ahead full (`diving.md`): the
gauge read 12, 11, 8, 7, 6, 6, 6 m at 0, 10, 20, 30, 40, 50 and 60 s.

## The observer's ruling (the observer, 2026-12-13)
- She reached 6 m by about 40 s and stayed there. Had she ridden a metre low through the
  first minute, the gauge would have read 7 at 50–60 s.
- So after surfacing from periscope depth she is back at her normal waterline within about
  30–40 s of the order; anything left after that is under about 0.5 m, inside the gauge's
  rounding.
- A boat still riding low dives faster (sound physics); with so short a phase a crash dive
  60–65 s after surfacing gains almost nothing.
- Withdrawn as estimates contradicted by the run: "about 1–1.5 m low for a minute or more"
  and "about two minutes to dry" (the observer's earlier account of the same day).
- Not settled: a blow from deep, or surfacing with damage or flooding, might stay low
  longer; nothing is recorded. The record's quick recovery stands for every surfacing until
  a run covers it.

## What this shows (our note)
- The gauge reads the keel; 6 m is 5.5–6.5 m on a boat whose draught is 4.5 m. The steady
  6 m of the record is the rounding and the seaway of that mission (`orders.md`: 4–7 m in
  a seaway), not a boat riding low.

## Not yet observed
- A blow from deep, an emergency blow, and surfacing with flooding, timed on the gauge.

## OpenSH use
`src/crates/opensh-sim/src/physics/vertical.rs` (`EXHAUST_RATE`, `EXHAUST_AIR_STOP`,
`air_blow_rate`), `physics/vertical_step.rs` (`ballast`: the specification's ordinary and
emergency blows), `physics/dive.rs` (`step_changeover`: the diesels back once she
counts as fully surfaced); test
`surfacing_back_at_trim_within_forty_seconds`
(`src/crates/opensh-sim/tests/it/physics.rs`); `documentation/simulation/depth.md`,
"Ballast".

## Specification used (2026-12-17, the tanks and blows)

The ordinary surfacing now follows twoteam/diving_spec_two_team.md 5.1 (A): compressed air at
no more than 12 atm only with the keel shallower than 2.5 × the submerged draught, the
diesels' exhaust (800 l/s at full throttle) once they run with the keel shallower than 10 m,
and no air while the exhaust gives more than 300 l/s. The record above (back at the
waterline within 30-40 s) stays as observed: with the specification's rates a VIIC at Full
rides about 1 m low at 40 s (tanks 0.79 full) and is within 0.5 m of her waterline after
about 100 s; the gauge still reads 5-6 m from 20 s on. The disagreement is on the analysis
team's question list (dive2). The emergency blow (5.2) gives about a tenth of the reserve at
depth; the ordinary blow does nothing deeper than its line.

## Specification used (2026-12-18, round 6: the band and the datum)

With the round-6 hull (twoteam/answers_round6_hull.md: buoyancy by the band per section, the
gauge's datum the data's surfaced draught, 4.8 m) a stock VIIC surfacing from periscope depth
at standard has her deck out after about 27 s, reads 6 m (keel 6.0-6.1 m) from 30 to 50 s,
5.9 at 60 s, and is within 0.5 m of her waterline (5.3 m) after about 120 s, the main tanks
then a third full (the ordinary blow's rates, 5.1 (A)). The record above (back within 30-40 s)
stays as observed; the gap is on the analysis team's question list (dive2, r6dive).


## The gap traced to the blow rate (our note)

A run of the surfacing test (`surfacing_back_at_trim_within_forty_seconds`, calm sea, no
waves; the coordinator, 2026-12-18) shows where the 120 s comes from. Starting steady at a
12 m keel with full tanks, at Full the gauge reads 12, 12, 10, 6, 6, 6, 6 m at 0-60 s against
the record's 12, 11, 8, 7, 6, 6, 6: the rise itself fits. After that she rides exactly as
much water as the main tanks still hold: 0.82 full at 40 s, 0.54 at 80 s, 0.25 at 120 s,
about 0.7 % a second at Full and at Stop alike, the ordinary blow's rates of
twoteam/diving_spec_two_team.md 5.1 (A). Back within 0.5 m of the data's 4.8 m by 30-40 s
would need three to four times that rate.

The record cannot tell the two readings apart: with the waterline at the data's 4.8 m (gauge
5), the original's own 6 m at 40-60 s fits a boat about 1 m low just as well as one fully
blown in a seaway, and the record ends at 60 s. The observer's ruling above stays as
recorded; the blow rate near the surface is on the analysis team's question list (r6dive,
DIV 5.1). A timed run to 3 minutes in a calm sea, noting when the gauge first reads 5 m,
would settle it.
