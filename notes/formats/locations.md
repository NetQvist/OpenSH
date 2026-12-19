# Terrain/Locations.cfg and Terrain/Locations/ — ports and settlements placed on the globe

| | |
|-|-|
| **Status** | Confirmed (cfg keys, georeferencing, file references, file structure); Likely (heading, `OnLand`, mask meaning); Unknown (mask scale) |
| **Provenance** | `Terrain/Locations.cfg` parsed in all three sets; every file of `Terrain/Locations/` walked with the container of `dat/README.md` (stock 97 files, OAE 112, GWX 109); ids resolved against all stock `.dat` nodes; positions plotted on `Map1`/`SeaInf.raw` (scratch `locs_world.jpg`); compared with mission positions (`bfd.md`). |
| **Files** | `Locations.cfg`; `Locations/<name>.dat` (placement + models), `.dsd` (ambient sound sources), `.tga` (1024 x 1024 map). |
| **OpenSH parser** | `opensh-world::Locations` (cfg, tolerant of glued and commented blocks); placement assembly in `opensh-viewer` (`harbour.rs`: instance targets resolved against every `data/Library/*.dat`, one model per library file). |

## Locations.cfg
INI (`cfg.md` dialect; `;` comments). `[Config]`: `MinBuildingTerrainHeight` (metres; stock 3, OAE/GWX 0) and
`MaxBuildingSlope` (0..1, 0.25): objects on land are only placed where the terrain height is at
least that and the slope at most that (our note; the keys' comments say so).
Then `[Location N]` blocks, N contiguous from 1 (stock 209, OAE 780, GWX 775 headers):

| Key | Stock count | Meaning |
|-----|-------------|---------|
| `Long`, `Lat` | 209 / 209 | **degrees** (east and north positive), e.g. Kiel 10.152, 54.345; equals mission position / 120,000 (`bfd.md`) |
| `Heading` | 209 | degrees 0..360 (0 and 360 both occur), rotation of the placement around the vertical axis (Likely; the same model file is used with many different headings) |
| `OnLand` | 209 (68 false / 141 true) | false = harbour (water) location, true = a settlement/industry block on land |
| `FileName` | 202 | base name of the model in `Locations/` (`.dat`, optionally `.dsd`, `.tga`); 43 distinct; every one resolves (stock/OAE/GWX 100 %). Commented-out `;FileName` lines occur (7 stock) |
| `LocationName` | 66 | display name; present only on harbour entries |
| `ShowOnMap` | 65 true | shown on the map (all named ports except Scapa Flow, which lacks the key) |

Structure: a harbour entry (`OnLand=false`, named) is followed by a few `OnLand=true` entries with
`Industry`, `City_Fr_Gr`, `Muslim_City` (or a dedicated `*_City` model) around it: the
city/industry blocks near that port (stock: 86 `City_Fr_Gr`, 22 `Industry`, 22 `Muslim_City`
placements). The comment text on the header line names the block ("Kiel Industry 01" ...).
Port models are reused: several ports share generic `Large_harbor_type_II/III` models, and a few
borrow another port's model (e.g. `Salamis` uses the Trondheim model, `Firth of Clyde` the
Djakarta one: placeholders). Unreferenced files in all sets: `AntiSubNet`, `AntiSubNet01`,
`Large_harbor_type_I`, `LaRochelle` (+ `Istanbul` in OAE/GWX).

Georeferencing check (data against data; real-world geography is not used): plotted on
`SeaInf.raw`, all points fall on or next to coastlines
(`OnLand=false` points: 43/68 fall on a "land" pixel of the 10 km map, the rest on sea; harbours are
coastal so expected). `Kiel` lies on TerrainTypes pixel (1140, 213) (`raw.md`).

## Locations/*.dat — placement files
Container variant `0x01000002` (`dat/README.md`). Typical file: header, one root node (named like
`<Port>_harbor_Dummy`, type 4, sub 100), a controller `StaticObject`, optional sub-nodes (type 4)
with animation-track controllers (types 10 sub 1/2/4 triplets: moving parts), many materials
(type 2), and **hundreds to thousands of type-11 instances** (stock: Brest 1,186, Alexandria 2,473,
`City_Fr_Gr` 549, `Industry` 263): each = parent root, **the node of a kit model in another file**,
translation f32[3] and rotation f32[3]. Targets resolve (50,402 instances in the Locations and
Forests folders; all but six in stock: four in Bordeaux and two in Brest, instances named
`WaterTower01_lod02…05`, name a target node id that no stock data file holds; the harbour
kit has `Water_tower` and `WaterTower02_lod00` but no `WaterTower01`; found 2026-12-19 by
a scan of every stock `.dat` for the id and `real_placed_figures`) to `Library/Harbor_kit.dat` (houses `House0n_A0m`, `Generic_Depot`,
`Generic_Production_Hale`, `Generic_Small_Hale`, `Tree_low_A0n`, smoke variants `House0n_A_smoke0m`), plus
dummies from `Library/` files such as `Vorbit_agitat`, `4_of_ap_N`, `5sol_rbun_N`, `Garda`,
`fanfara`, `motocycle`, `fetele`, `cuib_mitraliera` (people, vehicles, guard posts as animated
dummies; names are Romanian-looking words, kept generic here). The harbour is therefore a **kit-bash**:
the location file contains only placements; buildings and props live in `Library/`.
Extents (local model units, stock): Brest x -147..52, z -106..197; Alexandria x -720..450, z -279..529;
`Industry` about 200 x 200. Local frame: +Y up (instance y 0..2.7), x/z horizontal. One unit ~ 10 m
(Likely: kit house 1.3 x 1.2 x 0.8 units, depot 6.3 x 2.1, tree 2.7 high). Instance rotations
use the Euler convention discussed in `dat/README.md`: in 49,584 of 50,402 placements x and z are both 0 or
both pi and y lies in [-pi/2, pi/2] (a yaw of any size stored as middle angle y plus a flip), which
indicates **Y is the middle angle of the rotation sequence** (new evidence for the Euler-order
question in `dat/README.md`); 818 others have x = +-pi/2 (gimbal cases).
Brest also carries 24 `Dummy_mers*`/`DMY_fete*` named nodes and `aud_*` nodes (sound anchors).

## Locations/*.dsd — ambient sound
Only 15 stock ports have one (Bergen, Bordeaux, Brest, Constanta, Flensburg, Hamburg, Kiel, La
Rochelle, La Spezia, Lorient, Narvik, Penang, Soerabaja, St Nazaire, Toulon, Trondheim,
Wilhelmshaven). Container variant 2; controllers (class `SoundSource` 161, `AmbientVolume` 161,
`SoundPlaylist2` 18 in stock) whose targets are the `aud_*` nodes of the matching `.dat`;
`AmbientVolume` holds `ObjectWaterLevel`, a `Sounds` list with `Identifier` strings (names of
sound definitions, `sdl.md`) and `ObjectAboveWater/BelowWater`, `CameraAboveWater/BelowWater`
gains (0..1). So harbour sounds (cranes, construction, bands) are positioned on `aud_` dummies.

## Locations/*.tga — harbour map (Unknown purpose)
1024 x 1024, 32 bit RLE true colour (type 10), in all 33 stock `.tga`. Content: transparent (0,0,0,0)
everywhere except a harbour-shaped region of nearly uniform grey (~(77,79,78), alpha 255):
the shape follows quays and basins (e.g. Alexandria a long diagonal strip, 821 x 572 px
extent; Brest 215 x 141 px; Kiel 169 x 149). It is expressed in the model's own frame (not
rotated by `Heading`: the same image serves all headings). Interpretation (our note): a footprint
mask of the harbour area (water/quay region that overrides the global terrain) at an unknown
metres per pixel. Pixel extents are 0.6-1.0 of the model's instance extents in units, so ~1 pixel per unit is plausible.

## Stock vs OAE vs GWX
- Counts: stock 209 entries / 66 names; OAE 780 entries / 361 names (343 distinct); GWX 775 /
  387 (364 distinct); 279 / 300 names are new vs stock (many European, Norwegian and Atlantic
  ports and lighthouses, e.g. Kiel-area locks, North Cape, Arctic stations), stock `Constanta`
  and `Merthyr` are missing as names in both.
- Parse hazards: OAE/GWX have commented-out whole blocks (headers without `Long`: 40 / 28),
  case variants of `true/false` (`True`, `False`), a glued value `Lat=50.8739.66` (one block each),
  one latitude of 3.7e7 (a typo) and Latin-1 non-ASCII names. A tolerant loader must skip bad
  numbers.
- Folder: OAE 112 files (10 new `.dat`: bigbridge, lighthouse, woodpier(_a), kielcanaldock,
  kielcanalport, moltenort, 2 locks, 1 Loire variant, +5 `.tga`); GWX 109 files (7 new `.dat`, 3 `.tga`, 2 `.dsd`). Of the 97
  stock files, 56 (OAE) / 60 (GWX) are byte-identical; 40 / 37 `.dat` were re-made (all major ports).
- `MinBuildingTerrainHeight` 3 -> 0 in both mods.

## Open questions
- Meaning and scale of the `.tga` mask; what the engine does with it.
- Anchoring (Likely, 2026-12-12): the instances of a placement file hang under one top-level
  group node. In the settlement and industry blocks and in some harbours (Lorient) that node
  sits 650–900 units from the file origin (`City_Fr_Gr`: (650, 0, 61); `Industry`:
  (−141, 0, 492); Lorient: (721, 0, 566); Brest and Kiel: 0). Placing the file origin at the
  location put the blocks 5–9 km away, in the sea; dropping the group node's translation
  (keeping its rotation) puts every block on land at its location, and the share of pieces
  rejected by the building height/slope rule fell from 15–60% to 2–8%. OpenSH anchors the
  group node at the location.
- `Heading` read as clockwise from north (yaw = −heading about the vertical axis, model frame
  of `opensh_assets::frame`). With it, Brest's breakwater runs parallel to the mask coast and
  Lorient's and Kiel's quays lie in the mask's estuaries (viewer `--map`; Likely, not
  exhaustive; the reading rests on the mask, real geography is only consistent with it).
- OAE locations reference library pieces OpenSH does not resolve yet (Wilhelmshaven: 1,661 of
  4,154 instances), probably pieces in files outside `data/Library/*.dat`.
- Whether model-local units are exactly 10 m.
- Which Library model supplies which animated crane/ship dummy.
