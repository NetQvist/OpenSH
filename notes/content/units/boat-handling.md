# Boat handling values per submarine type

What each submarine's data says about its handling, and what OpenSH derives from it
(`documentation/simulation/README.md`, "Per-boat handling"). Boats are named by type; values from
the unit's `.sim` (`notes/formats/sim/README.md`) and `.cfg` (`notes/formats/cfg.md`). The English museum
text's "Dive time" (`notes/formats/log.md`) is listed for reference only: it is description text the
game does not use (the observer, 2026-12-13, `notes/observed/handling/dive-sequence.md`).

| **Provenance** | Read through `opensh-sim::data` (`cargo test`, group `real_handling`: `real_handling_derived_terms`, `real_handling_table`) on stock, OAE and GWX, 2026-12-12. Observations: by an agent playing the original stock game (2026-12-12); observer input: the observer, 2026-12-12. |
|---|---|

## Data (stock)

| Type | Length m | Surf / sub t | Flank kt surf / sub | Diesel / electric hp | `Rudders.drag` | Plane drag front / rear | `ManBT_flood_speed` | Museum dive time s |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| IIA | 40.9 | 254 / 303 | 13.0 / 6.9 | 700 / 360 | 0.05 | 0.025 / 0.025 | 6 000 | 35 |
| IID | 43.9 | 316 / 364 | 12.7 / 7.9 | 700 / 410 | 0.04 | 0.025 / 0.025 | 9 000 | 25 |
| VIIB | 66.5 | 753 / 857 | 17.2 / 8.0 | 2 800 / 750 | 0.05 | 0.023 / 0.023 | 9 000 | 30 |
| VIIC | 67.4 | 761 / 865 | 17.0 / 7.6 | 3 200 / 750 | 0.05 | 0.025 / 0.025 | 10 000 | 27 |
| IXB | 76.9 | 1 120 / 1 232 | 18.3 / 7.3 | 4 400 / 1 000 | 0.05 | 0.02 / 0.02 | 7 000 | 35 |
| IXC | 76.9 | 1 120 / 1 232 | 18.3 / 7.3 | 4 400 / 1 000 | 0.05 | 0.02 / 0.02 | 7 000 | 37 |
| IXD2 | 87.7 | 1 120 / 1 232 | 19.3 / 6.9 (cfg) | 4 400 / 1 000 | 0.05 | 0.02 / 0.02 | 7 000 | 42 |
| XXI | 76.7 | 1 621 / 1 819 | 15.6 / 17.2 | 4 400 / 5 000 | 0.02 | 0.01 / 0.01 | 20 000 | 25 |

- `prop_fact`: 0.05 on the rudders and stern planes of every boat with that data, 0 on
  every bow plane (read as the authority left without the screws' wash; 0 = no wash term).
- Hull drag `LR`: 0.3 surfaced on every stock boat but the XXI (0.97); 0.2 submerged
  (Type II 0.5).
- Rudder angle and rate: no data value; every boat uses the observed VIIC's 40° and
  9.7°/s (the observer, 2026-12-12: about 40° and 10°/s on every boat). Centre of gravity:
  no longitudinal value in the data (`gc_height` is vertical); OpenSH assumes mid-length
  for every boat (the observer, 2026-12-12) and uses no lever from it.
- The museum's dive times (description text, not used) are the same in all three sets for
  the boats they share; the mods add boats with 9-42 s.

### Set differences

- OAE: VIIC 769 t, 2 800 hp, flood speed 8 000; its IX, XXI, XIV and IIB carry a
  submerged `LR` of 0.05 (less drag under water than stock); periscope depth 13 m, crash
  depth 80 m.
- GWX: VIIC periscope depth 11 m, crash depth 80 m; one ship body holds `prop_fact` -10.
- Many mod AI-only boats have a bare `unit_Ship` tree (no planes, flood speed or electric
  plant): they keep the VIIC's handling terms.

## Derived terms (stock)

| Type | Rudder gain | Plane gain | Inertia | Flood time s |
|---|---:|---:|---:|---:|
| IIA | 1.00 | 1.00 | 0.55 | 3.4 |
| IID | 0.80 | 1.00 | 0.64 | 2.2 |
| VIIB | 1.00 | 0.92 | 1.00 | 4.8 |
| VIIC | 1 | 1 | 1 | 4.3 |
| IXB | 1.00 | 0.80 | 1.29 | 6.6 |
| IXC | 1.00 | 0.80 | 1.29 | 6.6 |
| IXD2 | 1.00 | 0.80 | 1.13 | 6.6 |
| XXI | 0.40 | 0.40 | 1.87 | 4.1 |

Every boat: rudder and stern planes 0.05 without wash, stern planes' share 0.5 (the speed
law has no bollard terms since round 6: the screws' push follows the plant's power,
`documentation/simulation/depth.md`). The flood time (at the full rate; near the
surface the tanks fill at a third of it, `physics::dive::flood_share`) is the main ballast
(submerged less surfaced displacement) over `ManBT_flood_speed`, × 0.41 (the observer,
2026-12-13: what sets the dive; one constant fit so that the VIIC's 104 t / 10 000 gives
the 4.29 s fitted with the observer's filling curve to the observer's estimates from play on the stock game at
1×, default realism, 2026-12-12, `notes/observed/handling/handling-response.md`, the agent's
crash dive from 10 kt a minute after surfacing and a clean surfaced crash dive from 17 kt;
was × 0.55 and 5.72 s until the near-surface refit, when the tanks still held 40 % at the
agent's crash order). OAE: IID 2.5 s, IIA 3.4, VIIC 4.9, IXC 5.1, IXD2 9.7; GWX: IID
2.2, IIA 3.4, VIIC 4.3, IXC 5.1, IXD2 6.4. Boats without a flood speed (OAE and GWX IIB,
OAE VIIC/41, the XXIII) keep the VIIC's 4.29 s. Until 2026-12-13 the flood time came from
the museum's dive time (`13 s + 2.3 × (museum − 27 s)`, IIA 31.4 s, IXC 36 s), fit to the
IXC and IIA crash dives from flank; under the ballast law those dives are far too fast
(below). Before the filling curve (same day) the constant was 1.25 and the VIIC 13 s.

## The model against the data and observations

Stock, test `real_handling_table` (turning circle at flank, hard over; time to 90 % of
flank from rest surfaced; crash dive from flank: deck under (keel 1.3 m below the surfaced
trim), periscope depth, 50 m; periscope depth in gauge terms under the keel datum of
2026-12-13):

| Type | Circle surfaced / at 30 m | 90 % flank | Deck under / periscope depth / 50 m |
|---|---:|---:|---:|
| IIA | 160 / 137 m (3.9 / 3.3 L) | 18.7 s | 12.0 / 20.9 / 57.9 s |
| IID | 216 / 201 m (4.9 / 4.6 L) | 21.6 s | 8.9 / 17.7 / 50.3 s |
| VIIB | 261 / 235 m | 24.4 s | 14.2 / 24.0 / 54.7 s |
| VIIC | 264 / 234 m (3.9 / 3.5 L) | 21.4 s | 13.4 / 22.7 / 55.0 s |
| IXB | 301 / 262 m | 26.1 s | 17.4 / 28.3 / 62.0 s |
| IXC | 301 / 262 m (3.9 / 3.4 L) | 26.1 s | 17.4 / 28.3 / 62.0 s |
| IXD2 | 342 / 293 m | 28.9 s | 18.0 / 28.3 / 63.8 s |
| XXI | 769 / 1166 m (10.0 / 15.2 L) | 26.7 s | 11.6 / 23.3 / 51.5 s |

OAE and GWX give the same circles; their dive times differ by the periscope depths and OAE's
lower submerged drag on its IX and XXI.

Round 9 (2026-12-19; the turn by the rudder's force at its own place, twoteam/
answers_round9_boat.md r7dive DIV 9.4 (A)), stock, the same test (the dive columns as the
current dive law gives them):

| Type | Circle surfaced / at 30 m | 90 % flank | Deck under / periscope depth / 50 m |
|---|---:|---:|---:|
| IIA | 190 / 214 m (4.6 / 5.2 L) | 19.5 s | 22.5 / 36.1 / 78.3 s |
| IID | 208 / 240 m (4.7 / 5.5 L) | 22.5 s | 17.2 / 27.1 / 62.9 s |
| VIIB | 281 / 252 m (4.2 / 3.8 L) | 24.1 s | 20.3 / 32.4 / 61.3 s |
| VIIC | 281 / 250 m (4.2 / 3.7 L) | 21.3 s | 19.6 / 29.8 / 57.7 s |
| IXB, IXC | 328 / 287 m (4.3 / 3.7 L) | 25.5 s | 21.3 / 38.5 / 75.3 s |
| IXD2 | 359 / 314 m (4.1 / 3.6 L) | 27.9 s | 20.9 / 39.8 / 78.0 s |
| XXI | 763 / 427 m (9.9 / 5.6 L) | 26.7 s | 20.1 / 33.4 / 54.6 s |

Against observations (by an agent playing the original stock game, 2026-12-12; test
`real_handling_observed_classes`):
- Flank from a standstill: IXC within 0.8 kt, IIA within 1.3 kt (after the 2026-12-12
  refit of the power ramp and surfaced drag to the observer's VIIC runs).
- Crash dive from flank: the agent's depth series (IXC and IIA barely deeper for 20-30 s,
  45 and 46 m at 75 s) and the same figures in the observer's figures of 2026-12-12 are
  estimates, not measurements (the observer, 2026-12-13,
  `notes/observed/handling/dive-sequence.md`, "Crash dives by class"); the test prints
  them only. The observer's relation instead: not clearly different, the IXC a few metres
  behind the VIIC at 75 s (sluggish in the first seconds), the IIA level or slightly ahead
  (under first); the gap from getting under. Model under the ballast law (test
  `real_handling_response_crash_dive`, from flank): VIIC 67.4 m at 75 s, IXC 63.4 m (4.0 m
  behind), IIA 65.5 m (1.9 m behind; her motors make 6.9 kt to the VIIC's 7.6); fully
  under VIIC 21.0 s, IXC 26.5 s, IIA 18.8 s. Each class's ballast (submerged less surfaced
  displacement) and `ManBT_flood_speed` set its flood time, and every class fills at the
  same near-surface share (`physics::dive::flood_share`); no per-boat constant. The
  observed boats keep more way on the surface (IXC 18 → 10 kt in 30 s, IIA 13 → 8 kt in
  20 s; open).
- The VIIC's observed crash dive from 10 kt a minute after surfacing stays within 3.25 m
  (tolerance 3.5; `notes/observed/handling/surfacing.md`).

Observer figures (the observer, 2026-12-12, approximate, from play; checks only, below the
observations): VIIC tanks about 10 s, periscope depth 35-45 s, 50 m about
1.5 min; IID quickest, IX slowest; turning circle at flank about 300-400 m. Ours: VIIC
periscope depth 23.1 s from 10 kt (observed about 20 s); circle 272 m, slightly below the
observer's feel and on the 1940 trials' 270 m. (The observer's later timed runs,
`notes/observed/handling/handling-response.md`, supersede these figures where they overlap.)

Periscope depth (P) from the surface at Standard (the dive sequence of 2026-12-13,
`notes/observed/handling/dive-sequence.md`; test `real_handling_response_dive_sequence`; s from the
order: deck under / fully under / motors / periscope depth, overshoot):

| Type | Stock | OAE |
|---|---|---|
| IID | 16.4 / 24.6 / 29.6 / 29.1 s, 0.42 m | 33.0 s, 0.24 m |
| IIA | 25.6 / 36.1 / 41.1 / 40.5 s, 0.16 m | 42.4 s, 0.11 m |
| VIIC | 25.8 / 42.4 / 47.4 / 47.8 s, 0.07 m | 34.3 / 50.5 / 55.6 / 59.1 s, 0.02 m |
| IXC | 31.7 / 52.2 / 57.3 / 56.6 s, 0.48 m | 55.4 s, 0.06 m |
| XXI | 25.1 / 40.2 / 45.2 / 45.3 s, 0.65 m | |

The stock VIIC at Flank 42.2 s, stopped 75.8 s; from 50 m at Standard 69.1 s without a
blow. The observer's order IID, IIA, VIIC, IXs holds in stock; in OAE the VIIC (59.1 s, a
slower Standard and 96 t / 8 000) comes after the IXC (55.4 s), open; the test stops
there, before GWX.

Open:
- The XXI's circle (10 L surfaced, 5.6 L at 30 m under the rudder's force) follows its
  `Rudders.drag` 0.02 and is likely too wide surfaced.
