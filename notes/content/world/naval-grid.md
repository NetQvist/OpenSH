# Naval grid squares: where the large squares lie

| | |
|-|-|
| **Status** | Measurement of the printed map: the regular rows agree with the grid OpenSH uses (`opensh_campaign::grid`) within about 0.15°. The layout of the irregular squares is not on the printed map; the patrol pools of all three sets fit the one OpenSH uses (below). Low for rows and squares neither draws (`AP`..`AS`, `AA`..`AC`, `CL`, `CM`). |
| **Provenance** | (1) The stock install's printed campaign map, a 2834 × 2400 px picture file in its documentation folder, measured 2026-12-12 with a throw-away `cargo test` probe in `opensh-campaign` (crop, thin-line filter, line profiles; probe deleted). (2) The patrol pools of `data/Cfg/Flotilla.cfg` (stock, OAE, GWX; `../rules/flotillas.md`) against the world relief (`Map1`, sea below relief byte 46). (3) `notes/history/navigation-and-radio.md` (no new history source read). |
| **Used by** | `opensh_campaign::grid` (`BANDS`, `IRREGULAR`, `GridSquare::{parse, at, name_at, part, cells_in, squares_in}`); the navigation map's grid (`opensh::map::grid`); real-data check `real_campaign_grid_pool_sea` in `opensh-campaign/tests/it/real_career.rs`. |

No data file names a square's position: the patrol pools give names only, and no mission or
campaign file found ties a grid name to coordinates. The positions come from the printed map.

## Numbering (Confirmed by the printed map)
- Two letters name a large square; each digit picks one of its 3 × 3 parts in reading order
  (1 top left, 3 top right, 9 bottom right). The map's inset shows `ES` split 1..9 and
  `ES3` split into `ES31`..`ES39` in the same order.
- The letter `I` is skipped. The first letter rises southward (A far north .. G South
  Atlantic); the second runs west to east within a row.
- Unknown: the meaning of a third and fourth digit in the game (the map shows two levels; we
  continue the same 3 × 3 split one level down, an OpenSH choice; the history note is only
  consistent with it).

## The printed map is a plate carrée of the game's world (Confirmed)
- Registered on the world relief by matching its sea colour to the relief's sea (0.25°
  samples): `x = 2029 + 19.54 · lon`, `y = 1529.5 − 19.545 · lat` (pixels), the same within
  0.1 % in the north, middle, south, east and west parts; 91–98 % of the samples agree.
- Its border degree scale is drawn about 2 % smaller (19.12 px per degree) than the content;
  use the registration above, not the scale.

## Rows and widths (Likely)
Every measured square is 8.10° of latitude tall (158.4 px; 486 nm). Widths are a multiple of
a third of that: 8.10° near the equator, 10.80° in the C, D (north) and G (south) rows,
13.5° in the B and A rows, about 20.2° in the arctic row. Within a row the squares are
contiguous; rows are offset from each other.

| Row | North..south | Squares | West edge of the first | Width | Confidence |
|-----|-------------|---------|------------------------|-------|-----------|
| A (beyond the map) | 77.27..69.17 | AP..AS | −55.8 | 27.97 | Low (ours: the old fitted row) |
| A arctic | 69.17..61.06 | AA..AG (AD..AG drawn) | −104.66 | 20.16 | Likely (AA..AC Low) |
| A | 59.17..51.07 | AH..AJ | −66.89 | 13.49 | Likely |
| A | 60.97..52.87 | AK | −39.92 | 13.49 | Medium |
| A | 60.97..52.87 | AL | −26.41 | 10.42 | Medium (narrower on the map) |
| A | 60.9..52.8 | AM | −16.0 | 13.5 | Medium |
| A | 61.06..51.07 (outline) | AN | see below | see below | Low |
| A | 60.9..52.8 | AO | 9.5 | 14.5 | Medium |
| C Med north | 45.67..37.56 | CJ..CM (CJ, CK drawn) | 6.60 | 10.8 | Likely (CL, CM Low) |
| C Med south | 37.56..29.47 | CN..CO | 6.60 | 10.8 | Likely |
| B | 51.07..42.97 | BA..BH | −78.86 | 13.48 | Likely (BG, BH over land: Low) |
| C | 42.97..34.86 | CA..CE | −78.56 | 10.8 | Likely |
| C | 42.97..34.86 | CF | −24.56 | 9.62 | Likely (narrower on the map) |
| C | 42.97..34.86 | CG..CH | −14.94 | 10.75 | Likely |
| D | 34.86..26.76 | DA..DJ | −98.93 | 10.8 | Likely |
| D | 26.76..18.66 | DK..DU | −100.73 | 8.1 | Likely |
| (P) | 18.66..10.56 | PA (Pacific, one square) | −100.73 | 8.1 | Likely |
| E | 18.66..10.56 | EA..EK | −92.63 | 8.1 | Likely |
| E | 10.56..2.45 | EL..EW | −84.54 | 8.1 | Likely |
| F | 2.45..−5.65 | FA..FH | −52.15 | 8.1 | Likely |
| F | −5.65..−13.75 | FJ..FP | −42.27 | 8.1 | Likely |
| F | −13.75..−21.85 | FQ..FW | −42.27 | 8.1 | Likely |
| G | −21.85..−29.95 | GA..GJ | −52.15 | 8.1 | Likely |
| G | −29.95..−38.06 | GK..GR (GR not drawn) | −63.82 | 10.8 | Likely (GR Low) |

Measurement: each square's edges were fitted to the dark outline and its two inner 3 × 3
lines (±1 px = ±0.05°); the regular rows were then fitted as lattices (row pitch 158.36 px,
column pitch 158.3 px, or 4/3 and 5/3 of it). The map draws squares only over sea, so the
outlines step along coasts; edges over land are continued from the lattice.

Checks of the table: the history anchor CA contains New York. (The history note's
`AN1879`, near Scapa Flow, does not fit OpenSH's AN layout, where block 1 lies over
northern Scotland; the pools outrank it.) Gibraltar is in CG, the Azores in CE,
Freetown in ET, Halifax in BB, Reykjavik in AE. For the B, CG..CH, CJ and CN rows,
shifting a row north (0.9° steps up to 2.7°) or 0.6° east or west never puts their pool
squares more at sea than the measured place (survey with the pools of all three sets).

## The A row and the square AN
- The printed map draws two things for the North Sea row. The inner 3 × 3 lines of AH..AO
  fit squares 59.17..51.07. The outlines of AK..AN, however, run from 61.06 (the arctic
  row's south edge) down to 51.07.
- AN's inner layout is not in the data. OpenSH holds an irregular AN of its own
  (`opensh_campaign::grid::IRREGULAR`, 60.9..51.0 N in rows of 0.9°), with AM's east edge
  and AO's west edge stepping with it. The pools fit that layout: the pool squares never
  used (AN17, AN19, AN25, AN32, AN33, AN57, AN71, AN72, AN85) lie on land, and AN16 holds
  Scapa Flow. In it Hamburg and Kiel lie in AO, Wilhelmshaven (AN98) and Flensburg in AN.
- The pools alone could not decide the row's place: shifting a regular AN north by 0.9,
  1.8 or 2.7° changed the AN pool squares' use-weighted sea share only between 0.82 and
  0.86. The first patrol square AN47 now lies in the northern North Sea, at sea.

## Pool squares at sea (survey `real_campaign_grid_pool_sea`)
Distinct pool names per data set, the share of 7 × 7 sample points at sea:

| Set | Table | <25 % | 25–50 % | 50–75 % | ≥75 % | Use-weighted mean |
|-----|-------|------:|--------:|--------:|------:|------------------:|
| stock (581) | old fitted bands | 18 | 6 | 10 | 547 | 0.946 |
| stock | measured | 17 | 7 | 10 | 547 | 0.937 |
| OAE (1139) | old | 56 | 13 | 43 | 1027 | 0.922 |
| OAE | measured | 16 | 12 | 49 | 1062 | 0.925 |
| GWX (1146) | old | 55 | 12 | 18 | 1061 | 0.922 |
| GWX | measured | 18 | 11 | 17 | 1100 | 0.923 |
| stock | AN irregular (2026-12-12) | 9 | 7 | 10 | 555 | 0.943 |
| OAE | AN irregular | 12 | 11 | 55 | 1061 | 0.934 |
| GWX | AN irregular | 12 | 10 | 22 | 1102 | 0.932 |
| stock | fifteen irregular squares | 4 | 6 | 14 | 557 | 0.969 |
| OAE | fifteen irregular squares | 5 | 19 | 53 | 1062 | 0.948 |
| GWX | fifteen irregular squares | 6 | 11 | 25 | 1104 | 0.948 |

Every pool name of the three sets is a label of that last layout, though nine of its squares
leave numbers out (AL has no 43, 46 or 49, BG nothing above 66, CF no 11, 14 or 17): the pools
were written for it.

Squares less than half at sea: stock 24 → 24 → 16 → 10, OAE 69 → 28 → 23 → 24, GWX 67 → 29 →
22 → 17 (old bands → measured → irregular AN → fifteen irregular squares). The mods' squares
off West Africa (EU, EV, FO, FP, GH: about 40 on land before) all lie at sea now. The old
bands were fitted to the stock pools, so stock barely changes. What stays on land is
mostly coastal: Scottish and Irish squares (AM64, AM66, AM93), AN76 on the Essex coast,
BF61 (inland Brittany), BF89 and BF97 (Biscay coast), CJ22/CJ56 (Italian coast) and, in the
packs, the US coast (CA7x). The test requires every name placed and at most 2.5 % below half
on each set.

## Open questions
- Rows north of 69° (AP..AS of the mods' arctic pools) and the Black Sea squares (CL, CM)
  are not drawn on the printed map.
