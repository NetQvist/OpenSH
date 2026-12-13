# Boat handling values per submarine type

What each submarine's data says about its handling, and what OpenSH derives from it
(`documentation/simulation/README.md`, "Per-boat handling"). Boats are named by type; values from
the unit's `.sim` (`notes/formats/sim/README.md`) and `.cfg` (`notes/formats/cfg.md`). The English museum
text's "Dive time" (`notes/formats/log.md`) is listed for reference only: it is description text the
game does not use (the owner, 2026-12-13, `notes/observed/handling/dive-sequence.md`).

| **Provenance** | Read through `opensh-sim::data` (`cargo test`, group `real_handling`: `real_handling_derived_terms`, `real_handling_table`) on stock, OAE and GWX, 2026-12-12. Observations: by an agent playing the original stock game (2026-12-12); owner input: the owner, 2026-12-12. |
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
  9.7°/s (the owner, 2026-12-12: about 40° and 10°/s on every boat). Centre of gravity:
  no longitudinal value in the data (`gc_height` is vertical); OpenSH assumes mid-length
  for every boat (the owner, 2026-12-12) and uses no lever from it.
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

| Type | Rudder gain | Plane gain | Submerged drag × VIIC | Inertia | Flood time s |
|---|---:|---:|---:|---:|---:|
| IIA | 1.00 | 1.00 | 2.5 | 0.55 | 4.5 |
| IID | 0.80 | 1.00 | 2.5 | 0.64 | 2.9 |
| VIIB | 1.00 | 0.92 | 1.0 | 1.00 | 6.3 |
| VIIC | 1 | 1 | 1 | 1 | 5.7 |
| IXB | 1.00 | 0.80 | 1.0 | 1.29 | 8.8 |
| IXC | 1.00 | 0.80 | 1.0 | 1.29 | 8.8 |
| IXD2 | 1.00 | 0.80 | 1.0 | 1.13 | 8.8 |
| XXI | 0.40 | 0.40 | 0.31 | 1.87 | 5.5 |

Every boat: rudder and stern planes 0.05 without wash, stern planes' share 0.5; bollard
speeds scale with each boat's flank speeds. The flood time (at the full rate; near the
surface the tanks fill at a third of it, `physics::dive::flood_share`) is the main ballast
(submerged less surfaced displacement) over `ManBT_flood_speed`, × 0.55 (the owner,
2026-12-13: what sets the dive; one constant fit so that the VIIC's 104 t / 10 000 gives
the 5.72 s fitted with the owner's filling curve to the owner's runs on the stock game at
1×, default realism, 2026-12-12, `notes/observed/handling/handling-response.md`, and the agent's
crash dive from 10 kt). OAE: IID 3.3 s, IIA 4.5, VIIC 6.6, IXC 6.9, IXD2 12.9; GWX: IID
2.9, IIA 4.5, VIIC 5.7, IXC 6.9, IXD2 8.6. Boats without a flood speed (OAE and GWX IIB,
OAE VIIC/41, the XXIII) keep the VIIC's 5.72 s. Until 2026-12-13 the flood time came from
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
| IIA | 165 / 145 m (4.0 / 3.5 L) | 18.7 s | 30.8 / 40.9 / 78.4 s |
| IID | 221 / 211 m (5.0 / 4.8 L) | 21.6 s | 10.4 / 18.3 / 51.7 s |
| VIIB | 270 / 250 m | 24.4 s | 19.3 / 29.4 / 60.9 s |
| VIIC | 272 / 248 m (4.0 / 3.7 L) | 21.4 s | 13.8 / 23.2 / 56.3 s |
| IXB | 311 / 278 m | 26.1 s | 28.2 / 39.7 / 74.1 s |
| IXC | 311 / 278 m (4.0 / 3.6 L) | 26.1 s | 31.9 / 43.9 / 78.2 s |
| IXD2 | 353 / 310 m | 28.9 s | 41.6 / 53.7 / 89.7 s |
| XXI | 776 / 1182 m (10.1 / 15.4 L) | 26.7 s | 8.3 / 17.8 / 35.4 s |

OAE and GWX give the same circles; their dive times differ by the periscope depths and OAE's
lower submerged drag on its IX and XXI.

Against observations (by an agent playing the original stock game, 2026-12-12; test
`real_handling_observed_classes`):
- Flank from a standstill: IXC within 0.8 kt, IIA within 1.3 kt (after the 2026-12-12
  refit of the power ramp and surfaced drag to the owner's VIIC runs).
- Crash dive from flank, before the fit (flood time 10 s × museum / 27 s, the submerged
  drag at once): IXC off by 26 m, IIA by 19.7 m; both went under far too soon. The
  observed boats slow on the surface first (IXC 18 → 10 kt in 30 s, IIA 13 → 8 kt in
  20 s), then go down at about 1 m/s. After the fit (motors on the surfaced hull while
  going down; flood time from the museum's dive time fit to these two and the VIIC): IXC
  within 3.7 m, IIA within 5.3 m (2026-12-13, keel datum and slope 2.3; were 4.1 / 5.4 m) (tolerance 6 m since the owner's later runs, which the
  model met within 0.6 m at 20 and 75 s, put the break-away about 5 s later than this
  series). Under the ballast law of 2026-12-13 (flood times IXC 20 s, IIA 10.2 s) they
  fail again: this series IXC 18.4 m off, IIA about 20 m; the owner's runs IXC 57.8 m
  at 75 s (observed 45), IIA 8.8 / 59.5 m at 20 / 75 s (observed 5 / 46). Open: the
  owner's rule against these observations.
- The VIIC's observed crash dive from 10 kt stays within 2.0 m (tolerance 2.5) and its
  other observed series are unchanged.

Owner figures (the owner, 2026-12-12, approximate, from play; checks only, below the
observations): VIIC tanks about 10 s, periscope depth 35-45 s, 50 m about
1.5 min; IID quickest, IX slowest; turning circle at flank about 300-400 m. Ours: VIIC
periscope depth 23.8 s from 10 kt (observed about 20 s); circle 272 m, slightly below the
owner's feel and on the 1940 trials' 270 m. (The owner's later timed runs,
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
blow. The owner's order IID, IIA, VIIC, IXs holds in stock; in OAE the VIIC (59.1 s, a
slower Standard and 96 t / 8 000) comes after the IXC (55.4 s), open; the test stops
there, before GWX.

Open:
- The XXI's circle (10 L surfaced, 15 L at 30 m) follows its `Rudders.drag` 0.02 through a
  linear law and is likely too wide.
- The ballast law against the observed IXC and IIA crash dives from flank (above).
