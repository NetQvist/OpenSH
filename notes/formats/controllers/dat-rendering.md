# `.dat` controller schemas: materials, shadows and lights

Split by topic from the controller-classes note; status, provenance, file counts and open questions: [overview.md](overview.md).

#### `AnimatedTexture`

Texture-sheet animation: `XTiles`, `YTiles`, `Tiles_number`, `Speed`, `PlayMode`, `StartDelay`, `ReverseDelay`, `TexUnit`.

3 bodies, all in the packs' flag library `data/Library/SubsFlag.dat` (OAE 2, GWX 1; stock has
no such file and no body anywhere). Each targets a `<subs_flag>` mesh node (the flag cloth,
which also carries `MeshAnimation`).

| Property | Type | Values |
|---|---|---|
| `XTiles` | i32 | 2 |
| `YTiles` | i32 | 2 |
| `Tiles_number` | i32 | 4 |
| `Speed` | f32 | 0.0009 (war flag, both packs), 0.0003 (OAE civil flag) |
| `PlayMode` | i32 | 1 |
| `StartDelay` | i32 (always 0) | 0 |
| `ReverseDelay` | f32 | 0 (war flag), 5e+06 (civil flag) |
| `TexUnit` | i32 | 0 (war flag), 1 (civil flag) |

Readings (Guess, from the names and values only; nothing in stock plays one): a sheet of
`XTiles` × `YTiles` tiles of which `Tiles_number` play, row by row from the top left;
`Speed` in tiles per millisecond (0.0009 = a tile every 1.1 s; per second it would be one
every 18 min); the delays in milliseconds; `PlayMode` 1 ping-pong with `ReverseDelay` at
the ends (the name), 0 a plain loop; `TexUnit` the texture stage (0 the base texture, 1 the
second stage).

**The flag textures are not sheets** (OpenSH reader, 2026-12-15): the war flag's texture
(OAE 256 × 128 embedded, GWX 800 × 480 RLE embedded) and the civil flag's (128 × 64) are each
one picture of the whole flag, and the flag meshes' UVs span 0..1 (OAE 882 positions, GWX
3362). A 2 × 2 tile step over them would show the flag's quarters in turn. Over 8 × 8
box-filtered copies the quarters differ by 0.13–0.26 per channel on average, where the
four frames of a real sheet (the caustics texture, below) differ by 0.003–0.004. The civil
flag's material has no second texture, so `TexUnit` 1 has nothing to act on. OpenSH plays
the controller only over a sheet (`documentation/rendering/texture-animation.md`).

#### Texture animation in the data (survey)

Byte search and controller decoding of every `.dat` of each set (OpenSH real-data test
`real_texanim`, 2026-12-15; 293 / 622 / 630 `.dat` files in stock / OAE / GWX), with the
class catalogue ([catalogue.md](catalogue.md)) for the other extensions. Controllers that change a
texture or its look **with time**:

| Class | Where | Stock / OAE / GWX | Drives |
|---|---|---|---|
| `AnimatedTexture` | flag library | 0 / 2 / 1 | a tile sheet by a clock (above) |
| `Caustics` | `.dat` nodes (units, objects) | 211 / 643 / 571 | the underwater light pattern; `FPS` 16 on almost all (stock 209, OAE 633, GWX 565), else 5, 10 or 12. `data/Misc/caustics.tga` (512 × 256, 8 bit) holds four 512 × 64 bands that differ by 0.003–0.004 per channel from band to band: a 1 × 4 flip-book (Likely) |
| `UnifiedRenderControler` | mod scene files | 0 / 21 / 2 | `Caustics.Speed` 0..0.03 among its settings |
| `ParticleGenerator` | effect nodes | 599 / 1005 / 892 | particle effects with their own timing (not material animation) |

No material record carries an animation field (all material offsets are accounted for,
[../dat/records.md](../dat/records.md), "2 — material"), no track kind animates UVs or a material
([../anm.md](../anm.md): position, rotation, transform, scalar on lights, vertex morph), and
there are no video textures. Moving dials are node rotations (`.sim` `Dial`), the radar screen is the
`.cam` `RadarView`, flags and pennants wave by vertex morphs, smoke and heat are particles.
**State-driven** texture changes (not clocked): `TextureChanger` (`.sim`, 50 / 50 / 47,
cracked-glass offset 0.5), `SelfColor` (`.sim`, indicator colours by a simulation
variable), `CityLights` / `CityLightsR` (night and day intensity on lit-window materials);
survey and readings in [state-materials.md](state-materials.md).
Light flicker (`LightEffect`, the kind-0 scalar tracks) acts on light nodes, not on
materials.

#### `BumpMap`

Bump-map parameters: `LightDirection` (2 angles), `AmbientColor`, `AmbientScale`, `ParallelColor`, `ParallelScale`, `SpecularColor` (a float 0..3 despite the name), `SpecularExponent`, `BackLightFactor`, `Inverse`, `UTangent`. Colours are u32 `0xRRGGBBAA`.

163 bodies.

| Property | Type | Values |
|---|---|---|
| `LightDirection` | f32[2] | -60..280; 0..90 |
| `AmbientColor` | rgba | 20202000,20202080,30282500 |
| `AmbientScale` | f32 | 0..1.4 |
| `ParallelColor` | rgba | ffffff00,ffffffff,64646400 |
| `ParallelScale` | f32 | 0..1 |
| `SpecularColor` | f32 | 0..3 |
| `SpecularExponent` | f32 | 0..50 |
| `BackLightFactor` | f32 | 0..0.6 |
| `Inverse` | bool | true 157 / 163 |
| `UTangent` | bool | true 138 / 163 |

#### `ConfigureBumpMap`

Four BumpMap structs `Body`, `Head`, `Eyes`, `Helm` (crew characters).

686 bodies.

| Property | Type | Values |
|---|---|---|
| `Body` | struct |  |
| `Body.LightDirection` | f32[2] | -90..185; 0..90 |
| `Body.AmbientColor` | rgba | 20202000,2a2a2a00,30282500 |
| `Body.AmbientScale` | f32 | 0..1 |
| `Body.ParallelColor` | rgba | c0c0c000,ffffff00,6a6a6a00 |
| `Body.ParallelScale` | f32 | 0..1 |
| `Body.SpecularColor` | f32 | 0..3 |
| `Body.SpecularExponent` | f32 | 0..20 |
| `Body.BackLightFactor` | f32 | 0..1 |
| `Body.Inverse` | bool | true 650 / 686 |
| `Body.UTangent` | bool | true 36 / 686 |
| `Head` | struct |  |
| `Head.LightDirection` | f32[2] | -60..190; 0..90 |
| `Head.AmbientColor` | rgba | 20202000,2a2a2a00,30282500 |
| `Head.AmbientScale` | f32 | 0..1 |
| `Head.ParallelColor` | rgba | c0c0c000,ffffff00,5f5f5f00 |
| `Head.ParallelScale` | f32 | 0..1 |
| `Head.SpecularColor` | f32 | 0..6 |
| `Head.SpecularExponent` | f32 | 0..12 |
| `Head.BackLightFactor` | f32 | 0..1 |
| `Head.Inverse` | bool | true 584 / 686 |
| `Head.UTangent` | bool | true 607 / 686 |
| `Eyes` | struct |  |
| `Eyes.LightDirection` | f32[2] | -60..180; 0..90 |
| `Eyes.AmbientColor` | rgba | 20202000,2a2a2a00,30282500 |
| `Eyes.AmbientScale` | f32 | 0..1 |
| `Eyes.ParallelColor` | rgba | c0c0c000,ffffff00,7f7f7f00 |
| `Eyes.ParallelScale` | f32 | 0..1 |
| `Eyes.SpecularColor` | f32 | 0..6 |
| `Eyes.SpecularExponent` | f32 | 0..20 |
| `Eyes.BackLightFactor` | f32 | 0..1 |
| `Eyes.Inverse` | bool | true 650 / 686 |
| `Eyes.UTangent` | bool | true 686 / 686 |
| `Helm` | struct |  |
| `Helm.LightDirection` | f32[2] | -90..185; 0..90 |
| `Helm.AmbientColor` | rgba | 20202000,2a2a2a00,30282500 |
| `Helm.AmbientScale` | f32 | 0..1 |
| `Helm.ParallelColor` | rgba | c0c0c000,ffffff00,7f7f7f00 |
| `Helm.ParallelScale` | f32 | 0..1 |
| `Helm.SpecularColor` | f32 | 0..16 |
| `Helm.SpecularExponent` | f32 | 0..50 |
| `Helm.BackLightFactor` | f32 | 0..1 |
| `Helm.Inverse` | bool | true 546 / 686 |
| `Helm.UTangent` | bool | true 679 / 686 |

#### `DynamicShadow`

`Light` link to the light node (476 of 480 non-zero, all nodes).

480 bodies.

| Property | Type | Values |
|---|---|---|
| `Light` | id (8) | link; zero in 4 of 480 |

#### `DynamicShadowCast`

`UseObjectVisibility` (true in 2 of 1883).

1883 bodies.

| Property | Type | Values |
|---|---|---|
| `UseObjectVisibility` | bool | true 2 / 1883 |

#### `Flash`

`Debug`, `EffectNames` (list), `Height`, `MinDistance`, `MaxDistance`, `MinTime`, `MaxTime` (lightning; the effects, their light and sprites: `../storm.md`).

3 bodies.

| Property | Type | Values |
|---|---|---|
| `Debug` | bool | true 0 / 3 |
| `EffectNames` | list of strings | `@Lightning01` … `@Lightning04` |
| `Height` | f32 | 0,20 |
| `MinDistance` | f32 | 0,120 |
| `MaxDistance` | f32 | 0,180 |
| `MinTime` | f32 | 0,10 |
| `MaxTime` | f32 | 0,20 |

#### `InteriorLight`

`DayLightColor`, `NightLightColor`; targets are light nodes (34/34).

34 bodies.

| Property | Type | Values |
|---|---|---|
| `DayLightColor` | rgba | 82828200,847e6300,8c8c8c00 |
| `NightLightColor` | rgba | be291e00,ffffff00,0b0b0900 |

#### `LightEffect`

`Categories` = array of arrays of keys (`Value` f32, `Time` f32), `SetToPlay`; light flicker patterns. Targets lights.

34 bodies.

| Property | Type | Values |
|---|---|---|
| `Categories` | array |  |
| `Categories[]` | array |  |
| `Categories[][].Value` | f32 | 0..6 |
| `Categories[][].Time` | f32 | 0..3 |
| `SetToPlay` | i32 (always 0) | 0 |

#### `MinRenderDim`

`MinRenderDim` (1..500).

725 bodies.

| Property | Type | Values |
|---|---|---|
| `MinRenderDim` | f32 | 0..500 |

#### `MipMapBias`

`Bias` (-1/-0.5); targets materials.

150 bodies.

| Property | Type | Values |
|---|---|---|
| `Bias` | f32 | -1,-0.5,0 |

#### `RayTracedHalo`

`Halo` bool.

984 bodies.

| Property | Type | Values |
|---|---|---|
| `Halo` | bool | true 238 / 984 |

#### `SearchLightEffect`

`Angle`, `Color`, `Range`, `Atenuation.A/B`, `HaloSize`. The controller sits in the library `.dat` on an effect node below the lamp's root (`REF_small`, `GE_SL_75cm`, ...), the root an `.eqp` `L` mount links.

OpenSH parser: `opensh-sim` `searchlight::data` reads it per root (a root with several effect nodes: the longest `Range`).

Units (reading, from the data): `Range` x 10 m is the reach. Evidence: the stock lamps (`REF_big`, `REF_small`, `REF_small01`) are all 200 = 2 km, the observer's "about 2 km" for ships and shore in all sets; the packs' other values then read as plausible lamp sizes (OAE 125 to 400 = 1.25 to 4 km; GWX 100 to 350, rising with the lamp diameter in the root names: 75 cm 2 km, 140 cm 2.8 km, 150 cm 3.3 km, 160 cm 3.5 km). Confidence Likely (one anchor: the stock 2 km). `Angle` is 10 on every lamp read; taken as the half-angle, degrees off the axis (twoteam/behaviour_spec_two_team.md 11.1 (A): "about 10 degrees off the axis"; a specification item, not observed). The packs' longer `Range` values (OAE up to 4 km, GWX up to 3.5 km) stay as the data has them (data ranks above the specification); the specification marks them (A?), so the packs' reach awaits observation. `Color` is white (`ffffff00`) on every lamp read. Roots read: stock 3, OAE 15, GWX 40.

73 bodies.

| Property | Type | Values |
|---|---|---|
| `Angle` | f32 | 0,4,10 |
| `Color` | rgba | ffffff00 |
| `Range` | f32 | 0..500 |
| `Atenuation` | struct |  |
| `Atenuation.A` | f32 | 0,4,5 |
| `Atenuation.B` | f32 | 0,1,1.2 |
| `HaloSize` | f32 | 0..0.085 |

#### `SpecularMask`

No properties; targets materials.

346 bodies.

| Property | Type | Values |
|---|---|---|


#### `UnifiedRenderControler`

`MediumLODDistance`, `LowLODDistance`, feature switches, `Caustics` block (mods, 23).

23 bodies.

| Property | Type | Values |
|---|---|---|
| `MediumLODDistance` | f32 | 0,15 |
| `LowLODDistance` | f32 | 0,80 |
| `BumpEnable` | bool | true 16 / 23 |
| `SpecularMaskEnable` | bool | true 23 / 23 |
| `SelfOccEnable` | bool | true 19 / 23 |
| `UseSpecularFromDiffuse` | bool | true 8 / 23 |
| `Caustics` | struct |  |
| `Caustics.Enabled` | bool | true 12 / 23 |
| `Caustics.MaxAltitude` | f32 | 0..0.4 |
| `Caustics.MinAltitude` | f32 | -2.5,-1.6,0 |
| `Caustics.Strength` | f32 | 0..0.8 |
| `Caustics.Scale` | f32 | 0..0.2 |
| `Caustics.Speed` | f32 | 0..0.03 |
