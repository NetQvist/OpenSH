# Sea floor: settling, crash dive and running aground (stock)

| | |
|-|-|
| **Status** | Confirmed (gauge readings from screenshots); times Likely (about 5 s spacing) |
| **Provenance** | observed by an agent playing the original stock game (2026-12-12); stock data, set-up below. |

Observed by an agent playing the original stock game (2026-12-12). Default single-mission
realism, time compression 1×, a Type VIIC alone in a test single mission (calm, noon).
Times are seconds after the key named, from screenshots about every 5 s; depth and speed
are the gauge's whole metres and knots. The water depth was found from the navigator's
"Depth under keel" report.

## Settle onto about 58 m at ahead standard

Surfaced and stopped, ahead standard, dive (`D`) 3 s later; time from `D`.

| s after D | 0-16 | 21 / 26 | 31 / 36 | 41 | 47 / 52 / 57 | 62 / 67 | 72 / 77 / 82 | 87 / 93 | 98 | 103 / 108 | 113-133 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| depth (m) | 5 | 6 / 6 | 7 / 8 | 12 | 16 / 20 / 24 | 28 / 32 | 36 / 40 / 45 | 49 / 53 | 57 | 58 / 59 | 58 |
| speed (kn) | 1, 7, 10, 10 | 9 / 9 | 8 / 9 | 7 | 6 / 5 / 5 | 5 | 5 | 5 | 5 | 4 | 4 |

- "Current depth 10 / 20 / 30 / 40 / 50 meters" at 41, 52, 67, 77 and 93 s (as the gauge
  passes each multiple of 10 m).
- The bottom between 53 and 57 m, 93-98 s after D: at once "Bow Torpedo damaged, sir!",
  "Hull damaged, sir!", "We're taking damage, sir!", then "Bow Quarters damaged" and
  repairs. No "shallow waters" line. She stops at 58 m without bouncing and creeps along
  the bottom at 4 kn. Hull integrity 97 % (100 % before), one lightly damaged bow section.
  "Depth under keel is 1 meters!" afterwards.
- Surface from the bottom: 58, 58, 58, 58, 60, 58, 52 m every 5 s (loose after 20-30 s),
  more damage lines meanwhile.
- A first try at ahead slow: 4 kn surfaced falling to 2 kn submerged, about 0.2 m/s down:
  6 m at 30 s, 16 m at 78 s, 32 m at 156 s, still going down.

## Crash dive at flank onto about 39 m

Ahead flank from rest, crash dive (`C`) 25 s later; time from `C`.

| s after C | 0 | 10 | 20 | 31 | 41 | 51 | 61 | 71-153 |
|---|---|---|---|---|---|---|---|---|
| depth (m) | 5 | 6 | 8 | 14 | 25 | 36 | 39 | 39, 38, 38 … |
| speed (kn) | 16 | 15 | 11 | 6 | 6 | 6 | 5 | 5 |

- "Current depth 10 / 20 / 30 meters" at 31, 41, 51 s. At 61 s "Hull damaged, sir!", "We're
  taking damage, sir!"; she levels at 38-39 m at 5 kn, telegraph still on flank. Hull
  integrity 93 %, the front third marked.

## Aground surfaced at ahead one third (10 kn)

Heading for a beach at 10 kn: 4 kn at the impact, 1 kn for 25 s, the gauge 4, 3, 2, 1 m (the
bow lifts onto the sand); new damage reported every few seconds; 27 % hull integrity about
110 s after the impact, crew casualties (many men marked wounded on the damage page); about
100 s after the impact the crew calls "Medic!" and "Men down on the deck!"; "U-Boat
destroyed by collision." 130-140 s after it.

## Specification used (2026-12-18)

The damage of a bottom contact now follows twoteam/behaviour_spec_two_team.md 6.18 (A) (the
sea bed and land): the energy the hull loses × the collision factor (10) ÷ its own mass, so
½·v² × 10 whatever the hull, damaging above 0.1 (from about 0.14 m/s instead of our earlier
0.5 m/s guess). The item leaves the figure's unit open and asks to calibrate by damage, so the
charge per unit of figure (5, `SEABED_CHARGE_PER_FIGURE`) is fitted to the two records above:
at our 1.2 m/s settle about 96 % hull integrity (recorded 97 %), at our 1.6 m/s crash dive
about 93 % (recorded 93 %); computed from the rule (confA2, 2026-12-18), not yet measured in
a real-data run. The records stay as they are; no disagreement with the item.

## OpenSH use
`src/crates/opensh-sim/src/seabed.rs` (`impact_figure`, `SEABED_CHARGE_PER_FIGURE`,
`SUB_CHARGE` for the outside gear, `FRICTION_TIME`, `POUND_INTERVAL`, `POUND_SHARE`), `damage/hits.rs` (`seabed_hit`), `physics/dive.rs` (`ordinary_tank_wanted`:
the slow dive's rate below periscope depth, the specification's depth keeping; the slow dive
reaches 26.3 / 44.3 m at 78 / 156 s against the recorded 16 / 32 m, on the analysis team's
question list, dive2), the gamesound reports
(`opensh-gamesound/src/events/reports.rs`; the casualty calls in `events/observe.rs`); test `real_handling_response_sea_floor`
(`src/crates/opensh-sim/tests/it/real_handling_response.rs`);
`documentation/simulation/sea-floor.md`.
