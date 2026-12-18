# Env/ — sea-region map, colour tables, sky dome

| | |
|-|-|
| **Status** | Confirmed (`SeaInf.raw`, `SeaInf.bmp`, `Env.cfg`, `EnvColors_*.dat` structure, `SkyColors_*.dat` structure); Likely (colour byte order, which sky tile / weather index is used when); Unknown (selection logic) |
| **Provenance** | Bytes of every file in `data/Env/` of all three sets (9 files each); `Env.cfg` and `Cfg/Sim.cfg` text; container walk per `dat/README.md`; property trees parsed (171/171 colour sets); embedded textures decoded and viewed; `SeaInf.raw` rendered; compared with `Maps/Map1`, mission `SeaType` keys (`mis/README.md`) and `notes/observed/presentation/exterior-rendering.md`. |
| **Files** | `data/Env/`: `Env.cfg`, `SeaInf.raw`, `SeaInf.bmp`, `EnvColors_{Atl,Med,Arct}.dat`, `SkyColors_{Atl,Med,Arct}.dat`: 9 files in each of stock, OAE, GWX. |
| **OpenSH parser** | `opensh_world::environment` (`EnvColors` for `EnvColors_*.dat`, `SeaConstants` for `EnvData`/`EnvSim` of `scene.dat`); `regions` for `SeaInf.raw`. All 9 colour tables of the three sets load (3 weather types; 7 or 6 sets each). Used for the sea's colours (`documentation/rendering/README.md`, "Water look"). |

## Env.cfg (text)
INI. `[Environment]`: `SeaTypeImageDimX=4320`, `SeaTypeImageDimY=2160`, `LandIDX=255`,
`DefaultSeaType=0`, `SeaTypesNo=1`. `[SeaInfo01]`: `StartDate=0101`, `EndDate=1231` (MMDD; a
season-dependent set of sea maps is evidently possible, only one exists), `SeaInfName=SeaInf.raw`,
`Compressed=NO`. `[EnvColors]` and `[SkyColors]`: `SeaType00=..._Atl.dat`, `SeaType80=..._Med.dat`,
`SeaType150=..._Arct.dat`: one table per **sea type id** (the pixel value in `SeaInf.raw`).
Byte-identical in the three sets.

Mission files carry a `SeaType` key with the same ids (0/80/150, `mis/README.md`). Checked: the sea-map
value under the player unit's start position (world coordinates = degrees x 120 000, see
`bfd.md`) equals the mission's `SeaType` in stock 38/40 missions with a sea pixel (the 2 misses
are the same Mediterranean mission with `SeaType=0`), GWX `SeaType=80` 17/17, GWX `SeaType=150`
24/36 (others start in the Atlantic or Mediterranean). So the mission value normally agrees with
the map but is stored explicitly; which one the engine uses is open.

## SeaInf.raw
9,331,200 bytes = 4320 x 2160 x 1 byte; raster convention of `raw.md` (12 px/degree, north
first, -180..180 deg). Identical in all three sets.

| Value | Meaning | Samples | Extent |
|-------|---------|---------|--------|
| 0 | `Atl` table (default sea) | 5,297,271 | everywhere between lat 66 N and ~85 S |
| 80 | `Med` table | 36,816 | one blob lon -5.9..36.1 E, lat 30.3..45.8 N: Mediterranean (Black Sea stays 0) |
| 150 | `Arct` table | 911,760 | all sea north of lat 66.08 N (rows 0..287, hard latitude cut) |
| 255 | land (`LandIDX`) | 3,085,353 | continents; 99.91 % are >= 46 in `Map1` |

The value-to-table mapping comes from `Env.cfg`; the region names in the table are a
plausibility check after the fact (where the blobs fall on the map), not the identification.

Note: the Caspian Sea and the Antarctic ice shelves are *not* 255 here (they are sea type 0) and
carry relief value 49 in `Map1` (`bfd.md`, "46/49 spikes"); large lakes (Great Lakes, Baikal,
Victoria...) are 255 (land).

## SeaInf.bmp
9,332,280 bytes: uncompressed 8-bit palettised BMP, 4320 x 2160, grey palette, bottom-up; pixel data
= `SeaInf.raw` flipped vertically (100 % equal). A viewing copy; `Env.cfg` references only the raw.

## EnvColors_{Atl,Med,Arct}.dat — lighting/fog/water colours by sun altitude
Container per `dat/README.md`: signature (variant 2), header 1000, begin marker, **one type-10
controller header** (sub 0xFFFFFFFF, class `EnvColors`, target 0), **one type-6 body** (8,643
bytes stock), end marker. The type-6 body is a property tree (`dat/README.md` kind 1): class name
`EnvColors`, then properties `u32 len, name\0, value` (len counts name and value):

```
EnvColors
  WeatherTypes            array of 3 elements (u32 len + content, no name)
    element -> property "Colors"  = array of N elements   (N = 7 stock, 6 OAE/GWX)
      element -> 16 properties (below), always in this order
```

The 16 properties (all 171 sets in all nine files have exactly these, 171/171):

| # | Name | Value | Notes |
|---|------|-------|-------|
| 1 | `SunAltitudeAngle` | f32 degrees | the key of the set (see lists below) |
| 2-8 | `CloudsColor`, `FogColor`, `UnderwaterFogColor`, `SunColor`, `SunHaloColor`, `SunLightColor`, `SunReflectColor` | 4 bytes colour | |
| 9-11 | `AmbientLightColor`, `WaterLightColor`, `WaterDarkColor` | 4 bytes colour | |
| 12 | `UnderwaterUpColor` | 4 bytes colour + f32 | f32 in {0.2, 0.7, 0.8, 0.9} (a factor, meaning Unknown) |
| 13 | `UnderwaterDownColor` | 4 bytes colour + f32 | f32 in {0.2, 0.5, 0.6, 0.7, 0.9, 1.0} |
| 14-15 | `ShipWakeAboveWaterColor`, `ShipWakeUnderWaterColor` | 4 bytes colour | our reading (Likely, from the names): the wake foam's colour with the eye above and below the water; OpenSH draws the foam in them from above and from below (`documentation/rendering/effects/wakes.md`, "Foam colour", "Foam from below") |
| 16 | `SunLightMultiplication` | f32 | stock 5.0 / 3 (4 Med) / 1.0 ... (see below) |

**Colour encoding (Likely)**: 4 bytes, the first is 0 in 2,394/2,394 values, the next three are
**B, G, R**. Evidence: read as B,G,R the `SunColor` at +2 deg is a pale orange (`ab c5 fa` ->
RGB 250,197,171) and at -2 deg a saturated red-orange (`1c 4f ff` -> 255,79,28), daylight fog
is pale blue (208,226,239), water colours are dark teal (38,57,68 for `WaterLightColor`),
underwater fog teal; read as R,G,B the sun would be blue at sunset. Rendered swatches (scratch
`envcolors.jpg`) look like a day-to-night progression. Alpha is not stored.

Sun altitude keys (degrees, in file order = descending):

| Set | Weather types x sets | Altitudes | `SunLightMultiplication` (Atl) |
|-----|---------------------|-----------|--------------------------------|
| stock (Atl, Med, Arct) | 3 x 7 | 90, 45, 15, 2, -2, -9, -15 | 5, 3, 1, 1, 1, 1, 1 (Med: 5, 4, 2, 1...) |
| OAE (all three files) | 3 x 6 | 20, 6, 1, -4, -8, -15 | 1.3, 0.9, 0.9, 0.8, 0.8, 0.8 (weather 0; 0.8-1.0 elsewhere) |
| GWX (all three files) | 3 x 6 | 90, 6, 1, -1, -6, -12 | 1.1, 1.0, 1.0, 1.0, 1.0, 1.0 |

Use (our note): the renderer picks the set bracket by the current sun altitude and blends
colours between neighbours (the keys are denser around the horizon: dusk/dawn); the engine's
sun altitude comes from date/time/position. Within one file the three weather types share the
altitude list. Weather 0 and 1 are **identical** in all three stock files, weather 2 differs
(stock Atl: grey/dim fog `6b6154`, `SunLightColor` dull, `SunHaloColor` dim at all altitudes);
in OAE/GWX all three differ and weather 2 has `SunLightColor` = 0 (no direct sun, overcast).
Which mission value selects the weather index (`Clouds` 0..2, `Precip` 0..2 and `Fog` 0..3 in
`mis/README.md`) is Unknown; three levels fit `Clouds`.

Region differences (stock): Atl vs Med differ in 74/336 property values (clouds, fog, sun, water
colours, `UnderwaterUpColor`, multiplier); Atl vs Arct in 114/336, Med vs Arct in 126/336 (Arct
also changes ambient, wake and underwater colours: a colder/greyer palette).

## SkyColors_{Atl,Med,Arct}.dat — the sky dome model (not a float table)
(Correction of the earlier note: the large payload is two embedded textures, not a float table.)
A normal **model** in the `.dat` container (`dat/README.md`): one mesh (type 1), one node `SkyColor`
(type 4), two materials, two embedded TGAs (type 3), four controllers, and the usual 102/1001/1002
tail. Stock Atl 1,074,453 bytes:

| Part | Content |
|------|---------|
| Mesh | **441 vertices, 840 triangles**, 441 UVs, one `TMAP` channel 2. A hemisphere dome of radius ~990 (stock; apex y = 990, rim ring going to y = -109, i.e. slightly below the horizon); structure 21 x 21 vertices (a ring of 20 segments with the seam duplicated, 21 rings; 840 = 20 x 21 x 2). The UVs are a **polar (fisheye) mapping**: u,v lie in 0.016..0.984 around (0.5, 0.5). Stock files have no normals. |
| Material 1 | colour texture: name `Sky_atl1.tga` (Atl), `cer_medit.tga` (Med), `cer_arctic.tga` (Arct) |
| Material extra map (type 13, kind `specular`) | name `reflex_atlantic.tga` / `reflex_medit.tga` / `reflex_arctic.tga`: the sea-reflection map (sun glint streaks visible in the picture) |
| Textures | two embedded TGAs, each **512 x 256, 32 bit uncompressed** (524,332 bytes) |
| Controllers (type 10 + 6) | `Environment` (empty body), `WaterReflection` {`ClipHeight` -20.0, `Reflection` true, `Refraction` true, `FrustumTest` false, `MinVisDim` 0.1, `MaxVisDim` 0.5}, `Sky` (empty), `Fog` (empty). The empty ones are flags (our inference): this model is the environment/sky/fog object. `ClipHeight` -20.0 = clip plane below the water for the reflection pass (units model units, Likely) |

**Texture atlas layout (Confirmed visually, semantics Unknown)**: each 512 x 256 texture is a
**4 x 2 grid of 128 x 128 tiles**, each tile a circular fisheye sky image (zenith in the centre,
horizon at the rim); the dome's polar UVs therefore (our inference) address *one tile* at a time after a
runtime scale/offset (the raw UVs span the whole texture, which would stretch a tile 4 x 2).
Stock Atl/Med/Arct: 6 tiles used (top row tiles 0-1, bottom row tiles 0-3); top row tiles 2-3 are
solid white (255,255,255,255). Tile contents: top row two daylight skies (one with a bright
sun-side lobe), bottom row: night (near black), dusk blue-grey, and two twilight skies with
orange/pink horizon glow and a bright sun streak. Alpha varies per tile (night tile alpha ~54 =
transparent so stars/other layers show, a second tile a horizontal gradient 229..0).
The `reflex_*` texture has the same 6-tile layout with darker, bluer glint patterns.

### The `reflex_*` picture (bytes, 2026-12-15)
Decoded from the embedded TGA of the dome material's type-13 `specular` map in all three
sets and regions (`opensh_world::SkyDome::reflection`, test `real_world_sky_data`, which
writes both pictures to `tools/local/skydata/`). *Confirmed*: the same size as the sky
picture in every set (512 × 256; OAE with its TGA extension block), the same tile grid
(tile i at column i mod 4, row i div 4), the tiles in the same order as the picture's (night,
dusk, twilight, sunrise, day…; OAE all 8, stock and GWX 6). Mean colours (stock Atlantic,
picture → reflection): night 17, 22, 29 (alpha 54) → 13, 23, 34 (alpha 255); dusk 73, 95,
112 → 62, 72, 82; day tile 4 142, 159, 177 → 117, 135, 143; tile 5 158, 183, 203 → 111, 135,
150. Within a day tile (stock tile 4): the zenith 15, 35, 46 (picture 75, 103, 133), the
rim away from the sun 95, 116, 126 (picture 145, 159, 174), and a painted near-white
streak (250, 251, 242) from the middle out to the rim on the +u side, where the picture
has its sun lobe; the sunrise tile (3) carries a shorter streak. OAE's tiles keep more of
the sky's blue (day tile 6: zenith 68, 99, 134, the streak 225, 230, 241 half way out); its
night tile is 182 opaque. GWX's day tile: zenith 17, 44, 55, streak 138, 159, 168 at the
rim.

*Likely*: the sky as the sea reflects it, for the reflection pass (the dome model carries
`WaterReflection` with `Reflection` true): a picture of a sunlit sea's reflection, dark
where it looks straight down (the reflected ray up to the zenith) and bright towards the
horizon, with the sun's glitter painted in its sun-side lobe. *Our reading* (how OpenSH
uses it, `documentation/rendering/sky.md`, "Sky from the data"): mapped over the dome as
the picture is (same tiles by sun height, same turn to the sun) and looked up along each
reflected ray, under the water's own reflectance.
Which tile is chosen: the sky scene's `EnvSim.Sky[]` keys name a tile per sun altitude (tile
i at column i mod 4, row i div 4), the same picture in every weather type
(`sky-scene.md`). OAE's textures are fully populated (8 tiles).

## Stock vs OAE vs GWX
- `Env.cfg`, `SeaInf.raw`, `SeaInf.bmp`: identical in all three (md5).
- `EnvColors_*`: stock 8,792 bytes, three different files; OAE and GWX 7,654 bytes, the three files
  within each set byte-identical, but OAE != GWX (different altitude keys and colours: 18 sets
  per file, 6 per weather). So the mods dropped regional colour tables.
- `SkyColors_*`: stock three different files (1,074,453 / 1,074,451 / 1,074,453). OAE 1,079,034
  bytes: three identical files, **dome radius ~2500 (x2.5) with per-vertex normals** (28,303-byte
  mesh), textures 512 x 256 x 4 (+ 495 extra bytes each, a TGA extension block), all 8 tiles used, all
  use the Atl texture names; GWX 1,078,044 bytes: three identical files, same larger dome mesh
  as OAE, textures stock-sized, 6 tiles used (darker palette). `ClipHeight` is -21.0 in OAE/GWX.
- `Cfg/Sim.cfg` `[Visual]` has `Fog factor`, `Light factor`, `Waves factor` (and `Waves factor`
  for radar/hydrophone/sonar, `Waves amplitude`/`attenuation` in `[Mech]`): stock 1.0/1.0/1.0
  and amplitude 0.5, attenuation 0.03; OAE fog 0.8, light 1.3, waves 0.8, amplitude 0.7,
  attenuation 0.06; GWX fog 1.25, light 2.0, waves 1.0, amplitude 0.5 (details `cfg.md`). These scale
  how fog/light/waves affect detection, not the colours.

## Relation to the observed rendering (`notes/observed/presentation/exterior-rendering.md`)
Observations here are the observer's screenshots of the original (2026-12-11).
- Water "dark blue-green/teal, desaturated" matches `WaterLightColor` 26,39,44 / `WaterDarkColor`
  10,23,23 (stock Atl, high sun) and lighter fog toward the horizon (`FogColor` 208,226,239 at 90
  deg, 166,176,187 at 45/15 deg): consistent with the observed pale grey-blue haze (our note).
- Underwater "grey-teal fog" matches `UnderwaterFogColor` 50,84,103 and Up/Down colours with the
  extra factors; "silvery surface from below" has no obvious counterpart.
- The sky sheen visible in the water comes from the `reflex_*` map (Likely; type-13 `specular`
  channel), the "no sharp planar reflection" observation fits a texture lookup instead of mirror
  rendering, but `WaterReflection` with `Reflection=true` suggests a reflection pass exists
  (our note; Open).
- Ship wake colours (`ShipWake*Color`: near white above water, greyer below) match the white foam
  observed.

## Sea constants in `scene.dat` (as loaded)
`EnvData` (one body per set): `LightColor` 57,80,94 and `DarkColor` 3,11,12 in all three
sets; `FresnelCoef` 10 in all; `ReflIntensity` 0.9 stock, 1.0 OAE/GWX; `ReflBias` 0 stock,
0.5 OAE, 0.027 GWX; `Fog` 300, 1000, 878016 in all. `EnvSim.Wind.WavesProperties`: four bands
at wind 0, 4, 8, 15 m/s; stock `FresnelCoef` 5, 5, 5, 6 and `ReflIntensity` 0.9, 0.9, 0.9,
0.8; OAE/GWX `FresnelCoef` 8, 8, 8, 10 (GWX 12) and `ReflIntensity` 1.0 (GWX 0.95 at
15 m/s). The bands' `Scale` (X / Y / Z) and the `SeaFoam` keys per set, with the sea
seen at those winds: `../observed/presentation/sea-state.md`.

Our reading (Likely, fitted to the observer's screenshots of the original, 2026-12-11,
`notes/observed/presentation/environment.md`, and to the wake and station views observed by an agent
playing the original stock game, 2026-12-12, `notes/observed/presentation/wake.md`, `notes/observed/ui/stations.md`; not confirmed): the sea's reflectance rises from a tenth of `ReflBias` straight down (read at full value OAE's 0.5 turns the sea into a pale sky mirror, so the factor is our fit; the true use is Unknown) to
the band's `ReflIntensity` at grazing angles with `EnvData.FresnelCoef` as the exponent of
`(1 − cos θ)`. With the band's `FresnelCoef` (5) as the exponent the sea at a few hundred
metres came out much brighter than observed; its meaning is Unknown. Steep views of the
sea in the observer's screenshots (36,55,61 at noon) match `WaterLightColor` (38,57,68 at 45–90°), so the water
colours are display colours of the water body.

Stock Atlantic, weather 0, `WaterLightColor`/`WaterDarkColor`/`FogColor`: 90° and 45°
38,57,68 / 16,35,35 / 208,226,239 and 166,176,187; 2° 33,46,52 / 16,27,27 / 98,81,90;
−15° 11,20,21 / 0,2,6 / 0,2,9.

### `SeaFoam` (`EnvSim.SeaFoam`, one block per set)
Values as loaded (`SeaFoam::load`, `real_world_environment_colours`, 2026-12-17), stock / OAE
/ GWX: `UseSlope` true in all; `IncreaseSpeed` 1.2 / 2.0 / 0.9; `DecreaseSpeed` 0.4 / 0.6 /
0.6; `IncreaseAngleMin` 0.1 / 0.4 / 0.3; `IncreaseAngleMax` 0.2 / 0.6 / 0.6; `TextureScale`
30 in all; `MaskTextureScale` 1.2 / 1.5 / 1.5; `WindSpeed` 0.03 / 0.01 / 0.01;
`AnimationSpeed` 16 / 0 / 0.

Reading (Likely from the key names, units not confirmable from the data): the speeds are a
foam level's rise and fall per second (fade 1 / `DecreaseSpeed`: 2.5 s stock, 1.7 s OAE and
GWX; rise 0.8 s stock, 0.5 s OAE, 1.1 s GWX); the angles bound the slope angle (radians,
or the slope itself, near-equal here) over which foam builds when `UseSlope` is on;
`TextureScale` the metres of a foam tile (30 in all sets); `AnimationSpeed` the foam
frames a second (0: no animation in the mod sets). `MaskTextureScale` and `WindSpeed`: names
only (Unknown, not used). The two-team specification 5.10 (A) says the foam fades about
4 s after the crest passes and animates at about 9 frames a second; the data's numbers
(2.5 s / 1.7 s, 16 / 0 frames a second) differ and win. Used by `opensh-render` (slope
gate, texture scale, frame rate, and the speeds as the whitecap foam history's rise and fall,
`documentation/rendering/ocean/shading.md` "Foam rise and fade"). The spec's corrected 5.10 (A) now
also reads the rates from this block. No key of the block holds the wind from which
whitecaps appear (spec 5.10 (A): about 9 / 7 / 5 m/s); those are constants of ours.

### Under water (`EnvData.Underwater`, `EnvSim.FogDistances`)
Values as loaded (`real_world_environment_colours`, 2026-12-12): `Underwater.FresnelCoef`
3 (GWX 3.6); `Underwater.Fog` = −4, 18, 0.012104 (GWX −4, 15, 0.012104);
`Underwater.UpLight` 116,252,207 × 0.4 and `DownLight` 2,15,30 × 0.7 in all three sets;
`FogDistances[]` `UnderwaterObjectsRelativeZMin/Max` −0.004 / 0.018 in all four entries
(GWX 0.0017 in the first, 0.017 in the others).
`UnderwaterFogColor` (stock Atlantic, weather 0 and 1): 50,84,103 from 90° to 15°, 40,52,57
at ±2°, 21,33,43 at −9°, 12,21,24 at −15°; weather 2 greyer (60,70,80 at noon, 67,62,50 at
dusk). OAE: 59,93,116 at 20°; GWX nearly black at noon (1,2,3).

`FogDistances[]` above water (`SeaConstants::fog_distances`, read 2026-12-14, entries in file
order, one per fog level 0..3 Likely), objects / sea / sky, (min, max): stock (0, 0.9) /
(0, 0.23) / (2, 2.1); (0, 0.5) / (0, 0.2) / (2, 2.1); (−0.03, 0.25) / (0, 0.15) / (2, 2.1);
(−0.01, 0.04) / (0.005, 0.035) / (2, 2.1). OAE: objects 0.8 / 0.45 / 0.25 / 0.05, sea 0.7 /
0.4 / 0.25 / 0.05. GWX: objects and sea 0.838 (sea 0.6) / 0.475 / 0.267 / 0.076. Our reading
(Low): relative fog ends for objects, the sea and the sky (the sky's beyond 1: no fog drawn
on the sky, as the original's fog pictures show), relative to a far distance not known;
OpenSH draws its fog levels 2 and 3 with the stock sea ratios to level 1
(`documentation/rendering/weather.md`).

Our reading (Low): the three `Underwater.Fog` floats are a fog start, end and density. Read
as model units of about 10 m (`notes/content/world/world.md`) the start/end give fog from behind
the camera to about 180 m, and `UnderwaterObjectsRelativeZMax` 0.018 of a 10 km far
distance is also 180 m; read as 1/m the density 0.0121 gives the same order (half the
contrast gone at 57 m, 1 % left at 380 m). The two-team specification
(twoteam/behaviour_spec_two_team.md 5.14 (A), answers_round6_water, 2026-12-18) reads the
start and end in tens of metres (a straight-line fade from 40 m behind the eye to 180 m, GWX
150 m) and the third value as a packed colour (60,70,80), a start value the tables replace
like `UpLight` / `DownLight` (A?); `UnderwaterObjectsRelativeZMin/Max` have no use found (A?).
OpenSH follows that reading since then (it used the third value as an extinction in 1/m
before). The observer's side-by-side screenshot of the original stock game (2026-12-12, academy
navigation course, 16:50 in June, camera under water beside the surfaced boat) shows the far
water at 15,24,29: the hue of `UnderwaterFogColor` 50,84,103 at about 0.3 of its
brightness, the whole hull and the floor 10–20 m below the keel clearly visible.
In the open Atlantic beside a surfaced boat (observed by an agent playing the original stock
game, 2026-12-13, `notes/observed/presentation/underwater.md`) the deep water is the fog
colour at about its own display values by day (58,87,107 against 50,84,103), in clear and
overcast weather alike: so the academy's darker water is Likely another region's table or a
deeper camera (Unknown).

## Open questions
- Selection logic: which of the 3 weather sets and the altitude bracket (the sky tile:
  `sky-scene.md`).
- Meaning of `Underwater.Fog` (start, end, density?) and of `Underwater.Up/DownLight`.
- Meaning of the f32 factors in `UnderwaterUp/DownColor` and of `SunLightMultiplication`
  (values > 1 at high sun in stock).
- Whether the sea map (position) or the mission's `SeaType` selects the table; whether dates
  (`StartDate/EndDate`) ever select a different sea map.
- Why the Black Sea is type 0 and why the Arctic starts at a straight latitude line.
- Day/night units of `SunAltitudeAngle` keys relative to real solar position (assumed degrees).
