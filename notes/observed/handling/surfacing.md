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
`src/crates/opensh-sim/src/physics/vertical.rs` (`EXHAUST_FLOAT`, `EXHAUST_RISE`,
`EXHAUST_EASE`, `exhaust_rate`), `physics/vertical_step.rs` (the exhaust alongside the HP
air once the deck is out), `physics/dive.rs` (`step_changeover`: the diesels back once she
counts as fully surfaced); test
`surfacing_back_at_trim_within_forty_seconds`
(`src/crates/opensh-sim/tests/it/physics.rs`); `documentation/simulation/depth.md`,
"Ballast".
