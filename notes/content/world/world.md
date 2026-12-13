# The world: extent, coordinates, regions and ports

| | |
|-|-|
| **Status** | Confirmed (coordinate system, extent, port lists); Likely (region/climate use) |
| **Provenance** | Synthesis of `notes/formats/bfd.md`, `notes/formats/raw.md`, `notes/formats/env.md`, `notes/formats/locations.md`, `notes/formats/forests.md`, `notes/formats/mis/README.md` (all verified against stock, OAE, GWX bytes, 2026-12-11) plus a rendered world map with the port positions (scratch only). |

## Extent and coordinate systems
- The world is the **whole globe**: longitude -180..180, latitude -90..90, stored as equirectangular
  grids at several resolutions (`Map1` 12 px/deg, `Map2` 60 px/deg, the tiled high-resolution
  terrain database 1-degree cells with 120 relief samples/deg and a 600 px/deg land mask).
- **World metres = degrees x 120,000 on both axes** (43,200 km around, 21,600 km pole to pole;
  no latitude correction; origin 0 E / 0 N). This is the unit of mission `Long`/`Lat`, of the
  `TerMaps.cfg` pixel sizes, and implies east-west distances are overstated away from the
  equator (our note: whether game distances use it directly or a local scale is not visible in
  the data; the data's coordinates are plain linear in degrees). `Locations.cfg` stores degrees.
  Mission coordinates seen: -158..+175 deg, -73..+85 deg.
- Heights: relief byte 46 = sea level, 0 = deep ocean (from the sea mask and the value
  statistics), up to 255 in the fine terrain grid (252 in `Map1`; the maxima fall on the
  Himalaya, a plausibility check only). The metre scale is not in the data; OpenSH's
  compressive stand-in is a fit (`notes/formats/bfd.md`, `documentation/open-values.md`).
- Land mask: 0 sea, 1 land. OAE also writes land as 255 in 15 cells, around western Lake Ontario
  and Lake Erie, where it made the lakes water (in stock they are land) (`notes/formats/bfd.md`).
- Model/local frame: +Y up, 1 unit ~ 10 m (Likely); location placement files hold local coordinates
  around the location origin.

## Regions (environment)
Three sea types (`notes/formats/env.md`): **Atlantic/default** (id 0, everywhere south of 66 N, including the Pacific and
Black Sea), **Mediterranean** (id 80, one blob 6 W..36 E, 30..46 N), **Arctic** (id 150, all
sea north of 66 N). Each has its own sky dome, colour table and reflection map in stock; OAE and GWX use
one table for all.
Land cover: `TerrainTypes.raw` (6 px/deg) classes mapped to 9 terrain types (temperate forest,
alpine, polar desert/glacier, tundra, grassland, desert, tropical forest, savanna, ice cap; OAE/GWX add a 10th,
Helgoland cliffs), each with seasonal ground textures and a vegetation patch (`notes/formats/bfd.md`, `notes/formats/forests.md`).
The Antarctic ice sheet is class 46; the poles beyond ~83.5 degrees are 48.

## Ports and locations (stock: 66 named, 209 entries)
Harbour models exist as dedicated files for about 40 ports and generic Large harbour types I/II/III for the rest.
Named stock locations (all `ShowOnMap` except Scapa Flow), by area:
- **Germany/Baltic**: Kiel, Wilhelmshaven, Hamburg, Flensburg, Danzig, Riga.
- **Norway/Arctic**: Narvik, Trondheim, Bergen, Kristiansand, Murmansk, Arkhangelsk.
- **France (Atlantic)**: Brest, Lorient, St Nazaire, La Pallice (La Rochelle model), Bordeaux; **Mediterranean France/Italy**: Toulon, La Spezia, Napoli, Pola.
- **British Isles**: Portsmouth, Portland, Dover, Southend on Sea, Hartlepool, Liverpool, Bristol, Merthyr, Loch Ewe, Firth of Clyde, Firth of Forth, Scapa Flow; Reykjavik.
- **Mediterranean/Black Sea/Near East**: Gibraltar, Valletta (Malta), Alexandria, Port Said, Tobruk, Tripoli, Tunis, Alger, Oran, Casablanca, Salamis, Constanta, Istanbul.
- **Americas/Caribbean**: New York, Norfolk, Halifax, Sydney (Nova Scotia), Galveston, Tampa, Key West, Curacao, Port of Spain, San Fernando, Buenos Aires, Rio de Janeiro.
- **Africa/Indian Ocean/Far East**: Freetown, Cape Town, Mahajanga, Colombo, Penang, Djakarta, Soerabaja.
Geographic spread of stock locations: lon -94.8..112.7, lat -34.6..68.9: the North Atlantic and
Europe dominate; Pacific and Australia are absent in stock.
- **OAE**: 361 names (279 new), **GWX**: 387 names (300 new): hundreds of additional ports,
  lighthouses, locks (Kiel canal), northern Norwegian/Arctic Russian stations, Mediterranean, US East Coast and Caribbean,
  South Atlantic (Cape Town region, Saint Helena), some Australia/New Zealand/Pacific edge (lon up to 175, lat down to -69 in GWX
  data, partly typos). Details and parse hazards: `notes/formats/locations.md`.

## Settlement blocks
`OnLand=true` entries around ports use generic blocks `City_Fr_Gr`, `Industry`, `Muslim_City` and a few
dedicated ones (NY, Valletta, Portland, Alexandria), built from a house kit (`Harbor_kit`), placed
only where terrain height/slope allow (`notes/formats/locations.md`).

## Open questions
- Whether the engine's distance computations (speeds, ranges, map scale bar) use 120 km/degree
  directly; black-box test: time a boat over a known degree span.
- Exact placement/orientation of port models relative to the terrain mask.
