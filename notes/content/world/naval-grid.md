# Naval grid squares: where the large squares lie

| | |
|-|-|
| **Status** | Likely for the measured rows (map-measured, pools fit); Confirmed for the lines and labels of `AN` seen in game (an irregular square); Medium for the vertical place of `AK`..`AM`, `AO`; Low for rows and squares the map does not draw (`AP`..`AS`, `AA`..`AC`, `CL`, `CM`, `GR`) and for `AN`'s cells never seen labelled. Confidence per claim below. |
| **Provenance** | (1) The stock install's printed campaign map, a 2834 × 2400 px picture in its documentation folder (`notes/manual/campaign-map.md`), measured 2026-12-12 with a throw-away `cargo test` probe in `opensh-campaign` (crop, thin-line filter, line profiles; probe deleted). (2a) The navigation map observed by an agent playing the original stock game (2026-12-12; `notes/observed/ui/navigation-map.md`): labels and lines at the 500 km, 125 km and 25 km scales over the North Sea and a career start at Wilhelmshaven. (2b) The user's in-game screenshot of the navigation map at Wilhelmshaven, `tools/local/observations/2026-12-11/sub-screens/2026-12-11_19-24-53.jpg` (local only; `notes/observed/ui/stations.md`), re-measured. (3) The patrol pools of `data/Cfg/Flotilla.cfg` (stock, OAE, GWX; `../rules/flotillas.md`) against the world relief (`Map1`, sea below relief byte 46). (4) `notes/history/navigation-and-radio.md` (no new history source read). |
| **Used by** | `opensh_campaign::grid` (`BANDS`, `IRREGULAR`, `GridSquare::{parse, at, name_at, part, cells_in, squares_in}`); the navigation map's grid (`opensh::map::grid`); real-data checks `real_campaign_grid_pool_sea` in `opensh-campaign/tests/it/real_career.rs` and `real_map_observed_bight` in `opensh/tests/it/real_map.rs`. |

No data file names a square's position: the patrol pools give names only, and no mission or
campaign file found ties a grid name to coordinates. The positions come from the two maps.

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
| A | 60.9..52.8 | AM | −16.0 | 13.5 | Medium (east edge stepped by AN) |
| A | 60.9..51.0 | AN | see below | irregular | Confirmed where seen in game |
| A | 60.9..52.8 | AO | 9.5 | 14.5 | Medium (west edge stepped by AN) |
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
`AN1879`, near Scapa Flow, does not fit the irregular AN seen in game, where block 1 lies
over northern Scotland; the game's own labels and pools outrank it.) Gibraltar is in CG, the Azores in CE,
Freetown in ET, Halifax in BB, Reykjavik in AE. For the B, CG..CH, CJ and CN rows,
shifting a row north (0.9° steps up to 2.7°) or 0.6° east or west never puts their pool
squares more at sea than the measured place (survey with the pools of all three sets).

## The A row and the irregular square AN (Confirmed where seen)
- The printed map draws two things for the North Sea row. The inner 3 × 3 lines of AH..AO
  fit squares 59.17..51.07. The outlines of AK..AN, however, run from 61.06 (the arctic
  row's south edge) down to 51.07.
- The in-game navigation map (observed by an agent playing the original stock game (2026-12-12, provenance 2a) settles AN: it is **not**
  a regular square. Measured on the 125 km and 500 km views (240 and 60 px per degree) and
  at the career start (Wilhelmshaven's dot and the lines next to it): every line sits on a
  round value, 0.9° apart in latitude and 1.5° (lower part) or 1.8125° (upper part) apart in
  longitude. Our earlier lines (6.554, 8.057 E; 54.647, 53.745 N, from the user's screenshot)
  were 0.05° off; the exact ones are 6.5, 8.0, 9.5 E and 54.6, 53.7, 52.8 N.
- AN runs 60.9..51.0 N in eleven rows of 0.9°. Its blocks of nine (the first digit) are
  drawn with stronger lines at 59.1, 56.4 and 53.7 N. The blocks are not laid out in reading
  order, and some places carry a "tenth" label (`x0` style, written `0x`):

  | Rows (N) | West edge | Cell width | Labels, west to east |
  |---|---|---|---|
  | 60.9..60.0 | −5.0 | 1.8125 | 11 12 21 22 23 24 25 |
  | 60.0..59.1 | −5.0 | 1.8125 | 13 14 26 27 28 29 02 |
  | 59.1..58.2 | −5.0 | 1.8125 | 15 16 41 42 43 31 32 33 |
  | 58.2..57.3 | −5.0 | 1.8125 | 17 18 44 45 46 34 35 36 |
  | 57.3..56.4 | −5.0 | 1.8125 | 19 01 47 48 49 37 38 39 |
  | 56.4..55.5 | −4.0 | 1.5 | 05 51 52 53 61 62 63 91 92 |
  | 55.5..54.6 | −2.5 | 1.5 | 54 55 56 64 65 66 93 94 |
  | 54.6..53.7 | −2.5 | 1.5 | 57 58 59 67 68 69 95 96 |
  | 53.7..52.8 | −2.5 | 1.5 | 71 72 73 81 82 83 97 98 |
  | 52.8..51.9 | −2.5 | 1.5 | 74 75 76 84 85 86 99 09 |
  | 51.9..51.0 | −2.5 | 1.5 | 77 78 79 87 88 89 |

  Seen labelled in game: blocks 3, 4 (upper rows) and 5, 6, 8, 9 with `09`, and 52..89 at
  their places. **Ours (Low):** blocks 1 and 2 (in reading order in the north-west corner),
  the tenth places `01`, `02` and `05`, and the cells of block 7 the shots did not reach.
  The pools fit this layout: the pool squares never used (AN17, AN19, AN25, AN32, AN33,
  AN57, AN71, AN72, AN85) lie on land, and AN16 holds Scapa Flow.
- Consequences for the neighbours: AM keeps 60.9..52.8 with its east edge stepping with AN
  (AN starts at −5.0 in the upper rows, −4.0 in the 56.4..55.5 row, −2.5 below; *the AM
  side of the step is ours*). AO starts east of AN: at 7.6875 in AN's top two rows and at
  9.5 below; its lower edge 52.8 and its lines at 9.5 + 1.5k E were seen in game. Hamburg
  and Kiel lie in AO, Wilhelmshaven (AN98) and Flensburg in AN.
- The old reading (AN regular 60.97..52.87 with the upper labels a "placement quirk") is
  withdrawn: the labels follow the irregular layout exactly.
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

Squares less than half at sea: stock 24 → 24 → 16, OAE 69 → 28 → 23, GWX 67 → 29 → 22 (old
bands → measured → irregular AN). The mods' squares
off West Africa (EU, EV, FO, FP, GH: about 40 on land before) all lie at sea now. The old
bands were fitted to the stock pools, so stock barely changes. What stays on land is
mostly coastal: North Sea and Scottish squares (AM6x, AM8x/9x; of AN only AN76 on the
Essex coast, and on the mods AN54, AN73, AN79), BF61 (inland
Brittany), CH94 (Algiers coast), CJ22/CJ56 (Italian coast), AD19 (Greenland coast) and
AO98 (Poland). The test requires at most 5 % below half on each set.

## Open questions
- AN's unseen cells (blocks 1, 2 and 7, the tenth places `01`, `02`, `05`): more in-game
  views of the northern North Sea and the Channel would confirm them.
- Whether other large squares near land are irregular too (AM, AO and AF were seen only at
  their edges with AN).
- Which square holds the strip south of 52.8 N outside AN (English Channel west of 2.5° W,
  the Dutch and German coast east of 9.5° E) in the game.
- Rows north of 69° (AP..AS of the mods' arctic pools) and the Black Sea squares (CL, CM)
  are not drawn on the printed map.
