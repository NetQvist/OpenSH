# .dsd — sound attachments for a model's nodes

| | |
|-|-|
| **Status** | Container Confirmed; every property tree parses with the schemas below (stock 100%); property meanings Likely or Unknown as stated |
| **Provenance** | Byte inspection of every `.dsd` in `assets/{stock,oae,gwx}/data` (2026-12-11), cross-checked against the paired `.dat` files. |
| **Files** | stock 98 / OAE 289 / GWX 304 |
| **OpenSH parser** | `opensh-formats::container` (framing) and `opensh-formats::scene` (records; controller bodies kept raw); `opensh_gamesound::unit_sounds::parse_dsd` reads `SoundSource` (name, identifier), `AmbientVolume` gains and `ShipSound.StdByMaxRpm` for the game's unit sounds (stock: all 57 unit `.dsd` under `data/Sea` and `data/Submarine` parse, 382 sources) |

Container, controller records and property-tree encoding: see [dat/README.md](dat/README.md).

## Layout

Signature, header, begin marker, controller pairs (10 + 6), end marker (+ type 31 in mods). Same-name `.dat` pairing and node targets: stock 98/98. All 1238 stock bodies (2697 GWX, 2923 OAE) parse with the schemas below. Sound links: `SoundSource.Name` and `SoundPlaylist2.Name` are `Name` values of records in the sound table `.sdl` (see sdl.md): 4527 of 4579 and 63 of 63 resolve in the matching data set. `Identifier` values are local channel names shared between `SoundSource`, `SoundPlaylist*`, `AmbientVolume.Sounds[]`, `SoundProxyStop` and `SonarTarget` within the same file (939 of 945 `AmbientVolume` identifiers resolve).

Classes (stock bodies): `SoundSource` 788, `AmbientVolume` 245, `Label` 70, `ShipSound` 49, `SonarTarget` 28, `SoundPlaylist2` 19, `AirplaneSound` 13, `SplashWave` 8, `SubmarineSound` 8, `SoundPlaylist` 5, `SoundProxyStop` 3, `AmbientSound` 1; `SonarSound` is mostly in `.dat`.

Property-tree grammar, leaf encodings and the cross-extension class catalogue: [controllers/overview.md](controllers/overview.md).

## Controller classes and schemas

Counts are type-6 bodies. Type column: `f32`, `i32`, `bool` (1 byte), `id (8)` (object id link), `string` (NUL-terminated), `char[N]` (fixed buffer), `rgba` (u32 `0xRRGGBBAA`), `list<..>` (array of fixed-size elements), `array`/`struct` (nested). `(a/b)` after a value = present in a of b parent instances. Ranges are over all three sets.

#### `AirplaneSound`

No properties (111 bodies).

111 bodies.

| Property | Type | Values |
|---|---|---|


#### `AmbientSound`

No properties (3 bodies).

3 bodies.

| Property | Type | Values |
|---|---|---|


#### `AmbientVolume`

`ObjectWaterLevel` (0 or -0.9) and `Sounds[]`: `Identifier` plus six gains `ObjectAboveWater`, `ObjectBelowWater` (0..1.5), `CameraAboveWater`, `CameraBelowWater`, `CameraInterior`, `CameraSonar` (0..1), i.e. volume multipliers by object/camera situation (Likely). `Identifier` equals a `SoundSource`/playlist `Identifier` of the same file in 939 of 945 cases.

865 bodies.

| Property | Type | Values |
|---|---|---|
| `ObjectWaterLevel` | f32 | -0.9,0 |
| `Sounds` | array |  |
| `Sounds[].Identifier` | string | e.g. `Effect`, `Multime01`, `Multime02` |
| `Sounds[].ObjectAboveWater` | f32 | 0,1,1.5 |
| `Sounds[].ObjectBelowWater` | f32 | 0..1.5 |
| `Sounds[].CameraAboveWater` | f32 | 0,0.1,1 |
| `Sounds[].CameraBelowWater` | f32 | 0..1 |
| `Sounds[].CameraInterior` | f32 | 0..1 |
| `Sounds[].CameraSonar` | f32 | 0,1 |

#### `Label`

`Label` string: `Ship` 404, `Airplane` 111, `Submarine` 55 (unit category).

570 bodies.

| Property | Type | Values |
|---|---|---|
| `Label` | string | e.g. `Ship`, `Airplane`, `Submarine` |

#### `ShipSound`

`StdByMaxRpm` (0.5..0.8), `LodDistance` (25..100; stock ship models 30). Ship engine-sound parameters (names, Likely). `LodDistance`: nearer than it the ship's separate engine, propeller and wake sources, farther its `_mix` source (Likely; agrees with the observer's account, `notes/observed/presentation/ambience-music-speech.md`).

406 bodies.

| Property | Type | Values |
|---|---|---|
| `StdByMaxRpm` | f32 | 0..0.8 |
| `LodDistance` | f32 | 0..100 |

#### `SonarTarget`

`SoundIdentifier`: 128 of 130 are `hyd` (hydrophone channel).

130 bodies.

| Property | Type | Values |
|---|---|---|
| `SoundIdentifier` | string | e.g. `hyd`, `Particles.P16_#oil_explosion_hyd`, `hyd_propeller` |

#### `SoundPlaylist`

Older playlist: `Name`, `Identifier`, `PlayMode` (0/2), `Preload`, `Delay`, `RandomDelay` (0/10), `Sounds` list. 12 of 16 bodies target room boxes. The four interiors' command-room files (`Interior/NSS_Uboat<n>/…_CR.dsd`) hold `Interior.Playlist.DepthCranks` with `Creaks_Level1..4`, `PlayMode` 0, `RandomDelay` 0 (OAE's VIIC 10): the creak files are referenced here, not in the sound table.

16 bodies.

| Property | Type | Values |
|---|---|---|
| `Name` | string | e.g. `Interior.Playlist.DepthCranks`, `Particles.P04_@Bulet_spark`, `Bullets_water` |
| `Identifier` | string | e.g. `DepthCranks`, `Effect` |
| `PlayMode` | i32 | 0,2 |
| `Preload` | bool | true 16 / 16 |
| `Delay` | i32 (always 0) | 0 |
| `RandomDelay` | f32 | 0,10 |
| `Sounds` | list of strings | e.g. `Creaks_Level1.wav`, `Creaks_Level2.wav`, `Creaks_Level3.wav` |

#### `SoundPlaylist2`

Random playlist: `Name` (63/63 are `.sdl` names), `Identifier`, `Sounds` (list of `.wav` names), `PlayMode` 2, `DelayMin`/`DelayMax` (5..60), `Preload`, `PreloadMode`, `WaitMode`, equalizer flags, `Directory`.

63 bodies.

| Property | Type | Values |
|---|---|---|
| `Name` | string | e.g. `Ambient.ShipSirens.ShipSiren`, `Animations.Seagulls.Seagull` |
| `Identifier` | string | e.g. `ShipSiren`, `Seagulls` |
| `Directory` | bool | true 0 / 63 |
| `PlayMode` | i32 | 0,2 |
| `Preload` | i32 | 0,1 |
| `PreloadMode` | i32 (always 0) | 0 |
| `WaitMode` | i32 (always 0) | 0 |
| `DelayMin` | f32 | 0,5,20 |
| `DelayMax` | f32 | 0,20,60 |
| `CanUseEqualizer` | i32 (always 0) | 0 |
| `UseEqualizer` | i32 (always 0) | 0 |
| `Sounds` | list of strings | e.g. `ShipSiren_05.wav`, `ShipSiren_04.wav`, `ShipSiren_03.wav` |

#### `SoundProxyStop`

`SoundIdentifier` (`Effect`), `Category` (10, 11, 1017).

9 bodies.

| Property | Type | Values |
|---|---|---|
| `SoundIdentifier` | string | e.g. `Effect` |
| `Category` | i32 | 0..1017 |

#### `SoundSource`

A sound on a node. `Name` is the `Name` of a record in the sound table (`.sdl`, see sdl.md): 4527 of 4579 values resolve. `Identifier` is a local channel name (`Effect`, `Engine`, `hyd`, ...) referenced by `AmbientVolume`, `SoundProxyStop` and `SonarTarget`.

4579 bodies.

| Property | Type | Values |
|---|---|---|
| `Name` | string | e.g. `Ship._hyd_propeller_4`, `Ship._hyd_propeller_5`, `Ship.Cargo.Shipwake` |
| `Identifier` | string | e.g. `Effect`, `hyd`, `Engine` |

#### `SplashWave`

No properties (48 bodies).

48 bodies.

| Property | Type | Values |
|---|---|---|


#### `SubmarineSound`

No properties (55 bodies).

55 bodies.

| Property | Type | Values |
|---|---|---|


## Stock vs OAE vs GWX

Same classes (13 incl. `SonarSound`). Mod files are more numerous; some targets are not in the same-name `.dat` (OAE 18, GWX 12 files). 1 GWX `.dsd` contains name records without a local target. 52 `SoundSource.Name` values (mostly mod units) have no `.sdl` record.

## Open questions

- Which `.sdl` field the `Identifier`/`Category` values of `SoundProxyStop` correspond to.
- Semantics of the marker classes `AirplaneSound`, `SplashWave`, `SubmarineSound`, `AmbientSound` (no properties).
