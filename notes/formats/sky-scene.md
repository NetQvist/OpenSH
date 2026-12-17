# The sky in the data: sky scene, sky dome pictures, sun, halo, clouds

| | |
|-|-|
| **Status** | Confirmed (values, meshes, textures and their mappings as stored); Likely (the tile grid, the far distance, the halo as the sun's glare); Our reading (how the engine combines them, marked below) |
| **Provenance** | Bytes of `data/scene.dat`, `data/Env/SkyColors_{Atl,Med,Arct}.dat` and `data/Misc/{sunhalo,Senin,Nori00,Nori01,CloudsTransition}.tga` in stock, OAE and GWX (2026-12-14): controller trees decoded with `opensh-inspect scene --values`, meshes dumped with `opensh-inspect mesh`, embedded and loose textures decoded and viewed; read by `opensh_world::sky` and checked by the real-data test `real_world_sky_data`. Compared with the observer's screenshots of the original (`../observed/presentation/environment.md`, `daylight.md`). |
| **Files** | `data/scene.dat` (one per set); the three sky domes per set (`env.md`); five textures in `data/Misc` per set. |
| **OpenSH parser** | `opensh_world::sky` (`SkyScene`, `SkyDome`, `CloudLayers`); renderer: `documentation/rendering/sky.md`, "Sky from the data". |

Container, nodes and controller classes: `dat/README.md`, `controllers/dat-environment.md`.
The colour tables keyed by sun height: `env.md`.

## The sky scene's nodes

`data/scene.dat` has, under the node `Sky`: three lights (`SunReflection`, `SunLight`,
`Ambient`), `Rain`, `Flash` (rain and lightning: `storm.md`), and four meshes (all three sets):

| Node | Mesh | Material, texture | What it is (Confirmed from the geometry) |
|---|---|---|---|
| `fog` | 184 vertices: a ring of radius 920 from the horizon up to 2.5–3° and an apron at height 0 from radius 233 to 921 (stock) | `fog`, embedded `fog.tga` 64×128, white, alpha a vertical ramp | the haze band over the horizon; controllers `FogDistance` (`ZMin` 0, `ZMax` 10), `RangeFog`, `DisableTransparentSorting` |
| `Clouds` | 1013 vertices: a dome, radius 900 at the zenith to 947 at its rim (stock), down to −6.9° | `Nori`, embedded `N00.tga` 16×16 (fully transparent: a placeholder) | the cloud layer; UVs planar near the top, 5.25·10⁻⁴ UV per unit (stock), steeply growing towards the rim ("Cloud dome mapping"); controllers `Clouds`, `WaterReflection`, `Environment` |
| `Moon` | a quad, half edge 23.39, UVs one quarter of the texture each way | `Moon`, embedded `Moon.tga` 256² | the moon (a 4 × 4 atlas of 16 phases: viewed, the tiles run in cycle order, new moon first (a dark disc), the first quarter at tile 4, full around 8, last quarter at 12, a thin waning crescent last; Confirmed by viewing, stock; our reading that the original picks the tile by phase; drawn from it, `documentation/rendering/sky.md`) |
| `Sun` | a quad, half edge 40.39 (stock, OAE), 121.16 (GWX) | `Sun`, embedded `sun_b.tga` 32² (stock, OAE) | the sun disc: white, alpha a round disc filling 0.84 of the texture with a soft 3-texel rim |

The haze band (`fog` mesh × `fog.tga`; UV `v` = 0 at the top): opaque from the horizon to
0.06° (v 0.752), 43 % at 0.6° (v 0.362), transparent at 2.6° (stock). OAE 0.03 / 0.35 /
1.4°, GWX 0 / 0.23 / 1.3° (same texture, other mesh heights). The apron below the horizon
fills what lies beyond the sea's own geometry (our reading).

## `EnvSim` sky keys

`Sky[]`: 13 keys of `SunAltitudeAngle` (degrees), `SunRelativeSize` (the sun quad's scale)
and `SkyTextureIndex` (the dome picture's tile, −1 = none at this key). Sorted by altitude:

| Set | Altitude: size / tile |
|---|---|
| stock | −90: 1/0, −75: 1/−, −60: 1/−, −15: 1/0, −9: 1/1, −2: 0.7/2, 4: 1/3, 15: 0.8/4, 30: 0.6/4, 45: 0.6/4, 60: 0.6/−, 75: 0.6/−, 90: 0.6/5 |
| OAE | −90: 0.333/0, −15: 0.333/0, −6: 0.333/2, −4: 0.333/−, −2: 1.6/3, 0: 0.9/4, 8: 0.45/5, 10: 0.333/6, 20…90: 0.333/7 (file order lists −6 before −4) |
| GWX | −90: 0.6/0, −75: 0.4/0, −60: 0.333/0, −12: 0.333/−, −6: 0.333/1, −1: 0.5/2, 1: 0.36/3, 6: 0.27/4, 30…75: 0.27/−, 90: 0.27/5 |

`SkyObjRadius` (`SunRadius`, `MoonRadius`, `StarsRadius`): stock 975 / 970 / 980, OAE 2275,
GWX 2250 (all three). `EnvData.Camera`: stock 0.08 / 1000 / 0.8, OAE 0.08 / 2700 / 0.8, GWX
0.08 / 3000 / 0.8; the second value is Likely the far distance in model units: the sky
objects and the dome stand just inside it in every set (stock dome 986–996, OAE and GWX
2363–2535).

So the sun's angular half-size is `atan(half edge × size / SunRadius)`: stock 1.42° by day
(0.6), 2.37° at 4° and from −9° down; OAE 0.34° by day (the real sun's 0.27°), 0.69° at 4°,
0.92° at 0°; GWX 0.83° by day, 1.11° at 1°. With the disc 0.84 of the quad, OAE's sun is a
third of its horizon size from 10° up and 1.6 / 0.9 × at −2° / 0°: as the observer saw the
original's sun grow near the horizon.

`Horizon`: `OverHorizon` 20, `UnderHorizon` 10, `LightOverHorizon` 25,
`SunAltitudeAngleScale` 1, `SunReflectAngle` 55, `MaxUnderwaterSunLightAngle` 15,
`SunHaloStartFade` 0, `SunHaloEndFade` −1, `SunHaloReflectionStartFade` 1,
`SunHaloReflectionFade` −1, the same in all sets. Our reading: the halo fades out as the
sun goes from 0° to 1° below the horizon (in its reflection from 1° above to 1° below).

## The sky dome picture (`SkyColors_*.dat`)

The dome mesh (`env.md`) maps the picture as a fisheye: the UV's distance from (0.5, 0.5)
by elevation, the same table in every set (14 distinct rings): 0.4838 at the rim (stock
−6.3°, OAE and GWX −9.4°), 0.4672 at the horizon (stock 0.4°, OAE −2.8°), 0.4173, 0.3517,
0.2876, 0.2268, 0.1709, 0.1226, 0.0849, 0.0561, 0.0349, 0.0304 and 0 at the zenith; the UV
angle is minus the azimuth `atan2(z, x)`.

The picture is a grid of square tiles (512 × 256: 4 × 2 of 128²), **tile i at column
i mod 4, row i div 4 from the top** (Confirmed by matching the tiles to the keys' sun
heights): stock Atlantic 0 night (near black, alpha 54), 1 dusk blue-grey (alpha a ramp
229…255), 2 twilight (dark middle, orange rim on the +u side), 3 sunrise (bright orange
+u side), 4 day with a bright lobe on the +u side, 5 day (pale, bright middle); 6 and 7
white and unused. OAE uses all 8 (7 the high day); GWX 6. The keys' highest tile sets the
grid (our inference: the smallest square-tile grid holding it). The sun-side lobes put the
sun at the tiles' +u side: Our reading: the engine turns the dome so +u faces the sun.
Pictures, stock Atlantic tile 4 at 10° up: 182, 199, 209 towards the sun, 120, 141, 156
away from it.
The picture's colours are display colours: premultiplied by its alpha over black they
equal the original's sky at almost every observed hour, and its horizon band is the
tables' `FogColor` (Likely; `../observed/presentation/daylight.md`, "Display colours").

## Cloud layers

`Clouds` controller: `CloudTextures` = `Senin.tga`, `Nori00.tga`, `Nori01.tga` in all sets
(one per weather type, in `data/Misc`); `Wind.CurrentWeather` 1, `ChangeToWeather` 1,
`CloudsTransitionTextureName` `CloudsTransition.tga`, `CloudsTilingFactor` stock 1.5, OAE
0.7, GWX 1.35, `SunLightScale` 0 / 0.2 / 0.5; `SceneParameters[3]` (`CloudsReflection`,
`GlobalFresnel`, `GlobalReflectionIntensity`): stock (0, 1, 1), (0.3, 1, 1), (0.95, 1.5,
0.85), OAE (0.9, 1.5, 0.7), (0.9, 1.5, 0.77), (1.0, 1.5, 0.77), GWX (0.9, 1.5, 0.9) twice and
(0.9, 1.5, 0.81).

One repeat of the cloud texture covers 1 / (UV per unit × tiling) units: stock 1313 (13 km
at 10 m a unit), OAE 6285, GWX 3245.

| Texture | Stock | OAE | GWX |
|---|---|---|---|
| `Senin.tga` (weather 0) | 2 × 2, alpha 0: no clouds | 1024², white, alpha ≤ 85 (mean 2): wisps | 1024², blue-white, alpha ≤ 109 (mean 21): light clouds |
| `Nori00.tga` (weather 1) | 1024², pale blue-white, alpha 1–199 (mean 49) | 1024², grey, alpha ≤ 70 | 1024², alpha ≤ 133 |
| `Nori01.tga` (weather 2) | 1024², grey-blue 75–183, opaque | 1024², light grey, opaque | 2048², grey, opaque |
| `CloudsTransition.tga` | 64², white, alpha a horizontal ramp 0…245 from left to right, every row the same (all sets; `storm.md`) | | |
| `sunhalo.tga` | 256², grey, a round glow, 192 in the middle to 0 at 0.81 of its half-size (OAE and GWX 223, a narrower core) | | |

Our reading: the cloud texture of the weather in force, wiped to the next one through the
transition mask's threshold.

Pictures (RGB and alpha viewed apart, 2026-12-16): GWX's `Senin` RGB is a photograph of a
blue sky with long streaky cirrus (mean 138, 168, 196, luminance spread 14.5), its alpha a
faint copy of the bright streaks (mean 21, at most 109); `Nori00` a blue sky with white
cumulus (158, 176, 202; alpha mean 52, at most 133); `Nori01` (2048²) an opaque dark grey
(98, 101, 102). Stock's `Nori00` is pale blue-white (195, 216, 223) with soft blotches,
alpha mean 49 (at most 199). OAE's `Senin` and `Nori00` RGB are flat (white, grey 200):
all the pattern is in the alpha. In every non-flat texture the alpha follows the
luminance (correlation 0.83–0.98): the bright parts are the opaque ones. Against g1/g3
(the GWX overcast stills): their long pale streaks near the horizon and the soft blotches
overhead have the character of `Senin` mapped by the dome (below), not of `Nori00`'s
cumulus; GWX at 19:35 in the clear tables is weather type 0, so `Senin` is the texture in
force there.

### Cloud dome mapping

The `Clouds` mesh's UVs (bytes, `opensh_world::sky::CloudDome`, test `real_sky_layers`):
grouped by elevation, the UV distance from the dome's middle (texture repeats before
`CloudsTilingFactor`):

| Elevation | Stock | GWX |
|---|---|---|
| zenith | 0.0055 | ≈ 0 |
| 47.5° (stock) / above 45° (GWX) | 0.087 | planar, 6.2·10⁻⁵ per unit of height |
| 6.9° / 6.2° | 0.486 | 0.413 |
| 1.1° | — | 0.57 |
| 0.3° | 0.877 | — |
| rim (−0.6° GWX, −6.9° stock) | 0.986 | 0.66 |

The UV direction is the horizontal direction mirrored (u ≈ +x, v ≈ −z), turned by about
5°; fitted by least squares over the vertices (`CloudDome::axes`). So overhead one repeat
spans a large part of the sky (soft blotches), and towards the horizon the texture is
squeezed about threefold along the radius: long flat streaks. *Confirmed* (bytes).

### Weather type of the cloud layer

The colour tables' weather type (`env.md`) chooses the texture: `Clouds` 0/1/2 of a
mission → type 0/1/2; OpenSH's continuous index (`opensh/src/sky.rs` `weather_index`)
gives type 1 from 0.4 cover and type 2 with the overcast deck, blending between them as
the tables do. The texture follows the same index so the colours and the texture agree
(*our reading*). Evidence: GWX at 19:35 with heavy fog matched the type-0 `FogColor`
(`../observed/presentation/clouds.md`); the stock sunset at half cover showed clouds,
although stock's type-0 texture is empty, so that run was type 1.

### Sun glitter by weather (`SunReflectColor`)

The colour tables' `SunReflectColor` (EnvColors, by weather type and sun height; read by
`opensh_world` with the other colours) is the data's strength of the sun's glitter on the
sea: GWX type 0: 65, 68, 69 at 90°, 28, 30, 30 at 6°, 0 at 1° and below; GWX type 2: 0 at
every height. Stock types 0 and 1: 100, 136, 155 at 90° and 45°, 89, 98, 97 at 15°, 11, 13,
13 at 2°; stock type 2: 50, 65, 78. OAE type 0: 69, 70, 71 at 20°, 68, 67, 56 at 6°; OAE
type 2: 0. *Likely* (the name, the zeros in overcast). OpenSH scales the glitter by its
linear luminance over the clear weather's at the same sun height, at most 1, keeping the
sun's colour (`SkyLook::sun_reflect`; against the clear midday's the into-sun glitter of
the daylight series grew weaker and bluer than the original's warm glitter, so the clear
weather keeps our fitted glint).
`SunLightScale` (`Clouds` controller) is one value per set (0 / 0.2 / 0.5), not per type.

The clear-weather texture (`CloudTextures[0]`, `Senin.tga`; bytes 2026-12-15, test
`real_sky_layers`): stock 2 × 2 with alpha 0 everywhere (*Confirmed*: no clouds in clear
weather); OAE 1024² white with thin wisps (alpha at most 85, mean about 2 of 255); GWX
1024² blue-white light clouds (alpha at most 109, mean about 21). *Likely*: drawn on the
cloud dome by its alpha as the clouds of weather type 0, as types 1 and 2 are. *Our
reading* (OpenSH): weather type 0 is clear sky (cover below a half, the colour tables'
type 0), the layer at the deck's height and tiling, faded out towards half cover.

`CloudsColor` (the colour tables, `env.md`; stock Atlantic weather 0): white from 15° of
sun up, 175, 124, 122 at 2°, 120, 99, 92 at −2°, 69, 79, 89 at −9°, 61, 69, 78 at −15°;
the observer's sunset cloud streaks are 190, 150, 150 at the 2° set
(`../observed/presentation/environment.md`). *Likely*: a multiplier on the cloud texture's
colour (the overcast texture is itself grey-blue). OpenSH gives the deck that colour's hue
at its own luminance (`documentation/rendering/weather.md`). `sunhalo.tga` is named by no data file (the sun's material
names only `sun_b.tga`); the observer saw the original's halo disappear when something
blocked the sun.

## Fog distances

`EnvSim.FogDistances[4]` (`env.md` lists the object and sea ends): `CloudsRelativeZMin/Max`
stock 0.86/0.872 (levels 0, 1), 0.79/0.87, 0.75/0.85; `SkyRelativeZ` 2.0/2.1 everywhere.
Relative to the far distance (Likely) the sky dome (0.99 of it) lies before the sky's fog
start: no fog on the sky. The cloud dome (0.90–0.95 of it) lies beyond the clouds' fog end,
so it would be all fog if the distance were the range; as view depth (`z`) the clouds would
fade into the fog colour below about 22–24° in the middle of a level view (our reading; the
observer's clouds-1 noon side views show a clear sky near the horizon). The objects' and
sea's ends × the far distance do not give the observed fog: in stock clear weather the sea
would be all fog from 2.3 km (0.23 × 1000 units × 10 m), but the original's clear sea is
darker than its sky up to the horizon (`../observed/presentation/daylight.md`). The scale of
the relative distances is Unknown.

All three sets (real-data test `real_world_sky_data`, 2026-12-16), `CloudsRelativeZMin/Max`
for levels 0–3: stock (0.86, 0.872), (0.86, 0.872), (0.79, 0.87), (0.75, 0.85); OAE (2.0,
2.1), (0.86, 0.885), (0.8, 0.88), (0.333, 0.85); GWX (0.86, 0.885), (0.86, 0.885), (0.8,
0.88), (0.8, 0.86). The cloud dome's mean distance by elevation over the far distance
(`EnvData.Camera[1]`: stock 1000, OAE 2700, GWX 3000): stock 0.947 at the rim to 0.90
straight up, OAE 0.78 to 0.745, GWX 0.71 to 0.63. *Our reading* (drawn so,
`documentation/rendering/weather.md`): a range fog over the dome, so stock's layer is all
fog (its overcast sky the tables' `FogColor`, as observed), GWX's never fogged (its streaks
keep their contrast in heavy fog, as observed), OAE's only at level 3 (from 0.333).

## Cloud banks (`data/scene.sim`)

Provenance: the bytes of `data/scene.sim` in stock, OAE and GWX (one file each, 2026-12-16),
decoded with `opensh-inspect scene --full --values` and the real-data test
`real_sky_banks`; pointer to the file from the observer, 2026-12-16. Confidence: Confirmed
(values as stored), Likely (meanings from the names), our reading where marked.

- **Stock**: 180 bytes, no nodes, one `_SimMan` controller: no banks.
- **OAE**: 4.2 MB, three nodes: a light, the moon's light and one `ParticleGenerator` node
  of another sky effect (one bitmap of flat-lying (`Alignement` 2) green-tinted sprites high
  in the north, 61° up; its own embedded texture). No cloud emitters.
- **GWX**: 5.2 MB, 19 nodes: the moon's light and 18 emitter nodes, each with a
  `GlobalWind`, a `FastParticleGenerator`, `WaterReflection` (`Reflection` 1) and
  `VisibleUnderWater` (`Under` 0); four embedded textures `Vol_cloud_1..4.tga` (1024², near
  white, alpha a soft cloud: mean 25–89 of 255), of which 1–3 are used. All 56 bitmaps are
  named `cloud_puff`.

GWX's emitters (sky-scene units, engine axes; the distance and elevation from the viewer at
the origin; per bitmap the life × `LifeScale`, size × `SizeScale` with the size curve's
range, opacity × `OpacityScale`):

| Group | Nodes | Place | Emitter | Bitmaps |
|---|---|---|---|---|
| overhead | `Central_clouds` | 30 up | disc 200, `GlobalScale` life 0.7, density 0.5, size 75, opacity 0.03 | 5 × max 75–100, life 85–100 s, size 0.8–1 × curve 7 → 30 |
| horizon, large | `*_clouds_ok` (7) and `NE_clouds` | 1100–1270 out, 33–70 up (1.5–3.6°), eight compass points | disc 360, size 55–65, density 0.2, opacity 0.05 | 3 × max 10, life 575–650 s, curve 7 → 15–30 |
| horizon, small | `*_clouds_L0` (8) | 1100–1380 out, 42–65 up (1.7–3.1°) | disc 250–345, cone 10°, size 15, density 2 (0.5 north and south), opacity 0.05 | 3 × max 65–75, life 575–650 s, curve 7 → 15 |
| high south | `BigS_clouds_L1` | 1200 south, 150 up (7.1°) | disc 200, cone 10°, size 25, density 2, opacity 0.05, life 0.6 | 3 × max 95, life 2000 s |

Every emitter: `SphereRadius` 3000, `WaterReflection` `Reflection` true (`ClipHeight` 0,
`Refraction` 0), `VisibleUnderWater` `Under` false, `IsDensityModifierActive` 0,
`UseShipWakeColor` 1,
`Transparent` 1, `DepthBias` 1024, `RunMode` 1, `LifeTime` 65–100 s, its own
`Wind.GlobalWind` (e.g. 0.1, 0.1, 1.25; up to 2 units/s, mostly along one axis),
`LocalWind` 0. Bitmaps: `Blending` 0 (alpha), direction up (two of the horizon banks' first
bitmaps have none), speed 0.5–1.4, weight −0.08–0.2, `WindCoef` 1, colour keys grey 128–255
whose opacity rises from 0 to 1 by 0.4 of the life and ends at 0.55–0.6 (the overhead bank
and the high bank at 1 and 0.9), no spin.

Likely: soft sprites drawn as sky objects around the viewer (the places are relative to the
viewer, as the sky scene's other objects), drifting with their own wind, not the weather's;
nothing in the file ties them to the weather. Our reading: `UseShipWakeColor` tints them as
the wake's colour (`env.md`, `ShipWakeAboveWaterColor`). OpenSH:
`documentation/rendering/sky-banks.md`.

## Stock vs OAE vs GWX
- The scene's sky keys, sun size and radius, far distance and cloud tiling differ per set
  (above); `Horizon` and the transition texture are the same.
- OAE and GWX: larger dome (radius 2500, normals) and sun/moon radius; OAE draws a near-real
  sun by day, GWX a smaller one than stock.

## Open questions
- Which way the dome is mirrored about the sun line (the tiles are nearly symmetric).
- Whether the halo scales with `SunRelativeSize`; its size (no data value).
- The far distance's unit scale for `FogDistances` (see above).
- The banks' `DepthBias` and `Weight` in sky-scene units; `WaterReflection`'s `ClipHeight`.
- `SphereRadius`: Likely the emitter's bounds. Across the stock and GWX `.val` and `.sim`
  files (`opensh-inspect scene --full --values`, 2026-12-17) every non-zero value is 2 (a
  few 1 and 10) on the ships', boats' and objects' spray generators, whose emission discs
  are 0.02–1.2 m, or 3000 on GWX's sky banks, which equals GWX's far distance
  (`EnvData.Camera` 3000) and holds the viewer from every bank. OpenSH keeps a bank out of a
  view its sphere misses (`documentation/rendering/sky-banks.md`).
- `SunLightScale`, `SceneParameters`, `OverHorizon` / `UnderHorizon` / `LightOverHorizon`.
- The banks' orientation: GWX's `FastParticleGenerator` bitmaps store no `Alignement`
  (no such property in the file; OAE's `ParticleGenerator` sky effect has `Alignement` 2,
  flat-lying) and no aspect. Our reading: flat-lying, as the sizes as read (generator
  `SizeScale` × bitmap size × size curve 7 → 15–30) then give a horizon bank's puff as a
  streak 20–57° long and 1–3° thick and the overhead bank's as wide patches, which is what
  an agent playing the original with GWX sees (`notes/observed/presentation/clouds.md`).
  Open: the overhead bank's puffs as read span most of the sky each, where the original's
  blotches straight up are some 10–30° across; OpenSH fits their opacity
  (`documentation/rendering/sky-banks.md`).
