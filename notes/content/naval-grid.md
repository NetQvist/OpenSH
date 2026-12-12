# Naval grid squares: where the large squares lie

| | |
|-|-|
| **Status** | Likely for the measured rows (map-measured, pools fit, in-game lines agree within 0.05°); Medium for the vertical place of `AK`..`AO`; Low for rows and squares the map does not draw (`AP`..`AS`, `AA`..`AC`, `CL`, `CM`, `GR`). Confidence per claim below. |
| **Provenance** | (1) The stock install's printed campaign map, a 2834 × 2400 px picture in its documentation folder (`notes/manual/campaign-map.md`), measured 2026-12-12 with a throw-away `cargo test` probe in `opensh-campaign` (crop, thin-line filter, line profiles; probe deleted). (2) The user's in-game screenshot of the navigation map at Wilhelmshaven, `tools/local/observations/2026-12-11/sub-screens/2026-12-11_19-24-53.jpg` (local only; `notes/observed/stations.md`), re-measured. (3) The patrol pools of `data/Cfg/Flotilla.cfg` (stock, OAE, GWX; `rules-flotillas.md`) against the world relief (`Map1`, sea below relief byte 46). (4) `notes/history/navigation-and-radio.md` (no new history source read). |
| **Used by** | `opensh_campaign::grid` (`BANDS`, `GridSquare::{parse, at, name_at, part}`); real-data check `real_campaign_grid_pool_sea` in `opensh-campaign/tests/real_career.rs`. |

No data file names a square's position: the patrol pools give names only, and no mission or
campaign file found ties a grid name to coordinates. The positions come from the two maps.

## Numbering (Confirmed by the printed map)
- Two letters name a large square; each digit picks one of its 3 × 3 parts in reading order
  (1 top left, 3 top right, 9 bottom right). The map's inset shows `ES` split 1..9 and
  `ES3` split into `ES31`..`ES39` in the same order.
- The letter `I` is skipped. The first letter rises southward (A far north .. G South
  Atlantic); the second runs west to east within a row.
- Unknown: the meaning of a third and fourth digit in the game (the map shows two levels; we
  continue the same 3 × 3 split, as the history note describes).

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
| A | 60.97..52.87 | AM..AO | −15.99 | 13.527 | Medium (lines in-game) |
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

Checks of the table: the history anchors hold (CA contains New York; `AN1879` lies just
south-east of Scapa Flow, east of northern Scotland). Gibraltar is in CG, the Azores in CE,
Freetown in ET, Halifax in BB, Reykjavik in AE. For the B, CG..CH, CJ and CN rows,
shifting a row north (0.9° steps up to 2.7°) or 0.6° east or west never puts their pool
squares more at sea than the measured place (survey with the pools of all three sets).

## The A row (Medium)
- The printed map draws two things for the North Sea row. The inner 3 × 3 lines of AH..AO
  fit squares 59.17..51.07. The outlines of AK..AN, however, run from 61.06 (the arctic
  row's south edge) down to 51.07.
- The in-game navigation map (screenshot above, a plate carrée of 449 px per degree, both
  axes) draws the two-digit lines at 6.554, 8.057, 9.560° E and 54.647, 53.745, 52.843° N.
  Their spacing (1.503° × 0.902°) is a ninth of a 13.53° × 8.12° square, so AN is
  13.5° wide, as the printed map shows. The six labelled cells all read `AN9x`: the bottom row
  `AN97`, `AN98` (Wilhelmshaven's cell is `AN98`), above them `AN95`, `AN96`, then
  `AN93`, `AN94`. The right-hand column carries no label. These cells are AN's bottom three
  rows only if AN runs 60.97..52.87. The printed map's inner lines (AN 59.17..51.07) would
  make them AN6x and AN9x. With AN at 60.97, the bottom row's names match the reading
  order exactly. The upper two rows' labels do not (reading order would give
  91, 92 / 94, 95). Cause unknown: perhaps a label-placement quirk of the in-game map.
- OpenSH takes the in-game evidence: AK..AO run 60.97..52.87, meeting the arctic row. The
  west edge and width of AM..AO come from the in-game lines (the printed map has them 0.13°
  further east). This leaves the strip 52.87..51.07 east of 39.9° W in no square
  (`GridSquare::at` gives `None`).
- The pools cannot decide: shifting AM..AO north by 0.9, 1.8 or 2.7° changes the AN pool
  squares' use-weighted sea share only between 0.82 and 0.86. With 60.97 the observed first
  patrol square AN47 lies off the Northumberland coast, mostly at sea; with 59.17 it lies on
  the Yorkshire coast, entirely on land. The other way round, AN31 and AN34..AN36 fall on
  southern Norway with 60.97, and mostly in the Skagerrak with 59.17.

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

Squares less than half at sea: stock 24 → 24, OAE 69 → 28, GWX 67 → 29. The mods' squares
off West Africa (EU, EV, FO, FP, GH: about 40 on land before) all lie at sea now. The old
bands were fitted to the stock pools, so stock barely changes. What stays on land is
mostly coastal: North Sea and Scottish squares (AM6x, AM8x/9x, AN2x/3x/6x), BF61 (inland
Brittany), CH94 (Algiers coast), CJ22/CJ56 (Italian coast), AD19 (Greenland coast) and
AO98 (Poland). The test requires at most 5 % below half on each set.

## Open questions
- The in-game label order of the two-digit cells (93, 94 / 95, 96 / 97, 98 and, at a career
  start, 95, 96 / 97, 98 / 99, 09 in two columns; `notes/observed/stations.md`) does not
  follow the reading order; more in-game views of grid labels
  elsewhere would settle the numbering and the A row.
- Which square holds the strip 52.87..51.07 (English Channel, southern North Sea) in the game.
- Rows north of 69° (AP..AS of the mods' arctic pools) and the Black Sea squares (CL, CM)
  are not drawn on the printed map.
