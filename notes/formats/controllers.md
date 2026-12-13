# Controller classes and property-tree schemas (type 10 / type 6 records)

| | |
|-|-|
| **Status** | Grammar and framing Confirmed. Per-class schemas Confirmed structurally (stock 100% of property-tree bodies parse); value meanings Likely or Unknown as marked per class. |
| **Provenance** | Byte inspection (2026-12-11) of every `.dat .sim .zon .dsd .val .cam .anm` in `assets/{stock,oae,gwx}/data` with throw-away Python (kept under `tools/local/analysis/controllers/`, gitignored). Schemas were inferred from the data of all three sets, then every body was re-parsed strictly with them. Cross-checks against `.cfg`, `.sdl`, `*_menu.txt` and the manual notes are cited per class. No outside documentation. |
| **Files** | 180126 type-6 bodies over all sets ; 74184 are property trees of 159 classes, the rest are `LipsSyncMng` (87438), animation tracks/`AnimationObject` and `StateMachineClass`. Home extensions: [sim.md](sim.md), [zon.md](zon.md), [dsd.md](dsd.md), [val.md](val.md), [cam.md](cam.md), [anm.md](anm.md); this note holds the `.dat` classes. |
| **OpenSH parser** | headers and raw bodies in `opensh-formats::scene`; typed bodies in `opensh-formats::controllers` (`decode`): property trees driven by the schemas below (transcribed in `controllers/schema_table.rs`), lip-sync, `AnimationObject` and track bodies; real-data test `tests/it/real_controllers.rs` (see "OpenSH reader check"). Consumers: `opensh-assets::anim` (`AnimationObject`, tracks, `ExtAnimCtl` binding; [anm.md](anm.md)) |

The record framing, ids and the type-10 header / type-6 data pairing are in [dat.md](dat.md). This note
documents what is *inside* type-6 bodies and which classes exist.

## Property-tree grammar (Confirmed)

A type-6 body is `id(8)` (the owning type-10 controller), 8 zero bytes, then **one item**:

```
item  := u32 len, content[len]
body  := item( item( classname\0, property* ) )      ; L0 = n-20, L1 = L0-4, classname equals the type-10 name
property := item( name\0, value )
value := raw leaf bytes | struct | array
struct := property*                                    ; named items back to back
array  := item*                                        ; unnamed elements, each element a struct, a leaf, or another array
```

- Names match `[A-Za-z_][A-Za-z0-9_ #-./()]{0,63}` + NUL. An empty value (length 0) is an empty array or empty string.
- **The encoding is not self-describing**: a value can be a leaf, a struct or an array, and a leaf can resemble either.
  A reader therefore needs the per-class schema (below). Decision aids used here: a value is a *struct* if it splits exactly
  into items that all start with a name; an *array* if it splits exactly into unnamed elements that are structs, arrays or
  fixed-size leaves; everything else is a leaf.
- **List of strings**: an array of zstring elements; it looks like a struct whose children have empty values. In the unit
  classes each name is followed by a one-byte element `00` (marker).
- **Property order** is fixed per class: in all 322 struct paths seen, no two property names occur in both orders; optional
  properties are simply absent. A name-keyed lookup is safe.
- Class **versions**: the type-10 subtype `0xFFFFFFFF` is the normal case. Subtypes 1000 and 1001 occur only in `.dat`
  (MeshAnimation, StaticObject, WaterInteraction, EffectsProximityCtrl, WaterSurfaceTransition, GenSpeedControl,
  GenHeightControl = 1000; BumpMap, ParticleGenerator, WaterReflection, VisibleUnderWater, Fog, Float = 1001). For
  `ParticleGenerator` the 112 subtype-1001 bodies are exactly the bodies having `DepthTestBias`, `UseInteriorStencilTest` and
  `TimeToStart` (none of the other 2384); `WaterReflection` 1001 lacks `MaxVisDistance` (0 of 26 vs 40% of the others). So the
  subtype is a class revision marker (our note, Likely). 17 `.dat` headers have an empty class name and subtype 0: they are
  scalar keyframe tracks (see "Non-tree bodies").
- Markers: eight classes (`VisualDamageManager`, `RangeFog`, `DisableTransparentSorting`, `Moon`, `Sun`, `InteriorSMProxy`,
  `InsertLight`, `GlobalWind`) have **no type-6 record at all** (stock 22 controllers; the OpenSH reader check found no data
  record for any of them); the type-10 record alone identifies them. Correction (OpenSH reader, 2026-12-11): `ArcherGlass` is
  not a marker: its one OAE body is a property tree whose class header reads `SpecularMask`, with no properties. Mods also
  have a few controllers of other classes without a data record (OAE 12: `WaterReflection` 6, the zones class 2,
  `DynamicShadowCast`, `ShipWake`, `obj_Turret` 1 each; GWX 18: `VisibleUnderWater` 8, `WaterReflection` 9, `obj_Turret` 1).

## Leaf encodings (Confirmed unless noted)

| Encoding | Size | Notes |
|----------|-----:|-------|
| `bool` | 1 | 0/1 |
| `u8` | 1 | small enum (`WaterReflection.Refraction` 0/1/2) |
| `u8[3]` | 3 | three flags (`Translation`/`Rotation` axis flags) |
| `i32` / `f32` | 4 | little endian; a 4-byte leaf that is all zero is ambiguous between the two |
| `rgba` | 4 | u32 `0xRRGGBBAA` as in the cfg dialect; alpha byte mostly 0 (Likely: byte order inferred from sun colours and cfg conventions) |
| `f32[2]`, `f32[3]` | 8, 12 | vectors / ranges; `f32 f32` pairs are (min, max) or (a, b) |
| `id (8)` | 8 | object id; all non-zero links resolve to nodes (materials for particle `Material`) in the same data set (see checks) |
| `string` | var | NUL-terminated, latin-1 |
| `char[N]` | N | fixed buffer, NUL padded; bytes after the NUL may be leftover garbage (`char[16]` particle names, `char[32]`/`char[64]` commands, `char[260]` texture paths) |
| `list<NB: ...>` | k*(4+N) | array of fixed-size elements (each prefixed by its own `u32 len`); `OverLife` curves are (f32 time, f32 value), CamerasList elements are i32, `Categories[].Objects` elements are ids; particle `Color` keys are (f32 time, rgba) 8 B in `ParticleGenerator` and (time, rgba, f32 opacity) 12 B in `FastParticleGenerator` |
| list of strings | var | see grammar |

## Verification (strict re-parse with the schemas)

Type-6 bodies whose class has a property-tree schema, parsed completely (every property known, every leaf the declared
size/shape):

| Set | .dat | .sim | .zon | .dsd | .val | .cam |
|-----|------|------|------|------|------|------|
| stock | 5499/5499 | 1733/1733 | 1661/1661 | 1238/1238 | 1149/1149 | 1048/1048 |
| OAE | 14529/14532 | 5306/5306 | 4726/4726 | 2923/2923 | 4159/4159 | 1082/1082 |
| GWX | 11830/11831 | 5047/5047 | 4716/4716 | 2697/2697 | 3802/3802 | 1035/1035 |

The 4 exceptions are mod `ParticleGenerator` bodies in two `Library` files (one colour curve whose elements are not uniform, one
`Opacity` struct with a stray length, one `ObjectParticles` value with an extra wrapper). Not property trees (not covered by the
table): `LipsSyncMng` (29155 stock bodies, all in `.dat`), `AnimationObject` and the animation tracks (anm.md),
`StateMachineClass` (stock 22, OAE 72, GWX 53), 1 GWX `.sim` body and 2 OAE bodies with a mismatching class header.
The schemas are derived from the same data they are checked against, so the claim is structural: no property or leaf of any
tree is ambiguous once the schema is known, and nothing was left over. Optional-property presence is shown as `(a/b)`.

## Non-tree bodies

- **`LipsSyncMng`** (type-10 target 0; 29155 / 29128 / 29155 bodies in stock/OAE/GWX, several per controller): after the 16
  common bytes: `name\0` (phrase or phoneme-track name, e.g. `sil`), `u32 0`, then k pairs (`i32 shape`, `f32 time`) and one
  final `i32 shape`. Shape is -1 or 1..8 (a mouth-shape index; 8 is the last/rest value in the samples, Likely), time is
  non-decreasing. Verified 29155/29155 stock (and all mod bodies).
- **`AnimationObject`** and the keyframe tracks: [anm.md](anm.md).
- **`StateMachineClass`** (record subtype 0xFFFFFFFF, target 0; Confirmed 2026-12-12: 0 inconsistencies over the
  stock 1856, OAE 2791, GWX 2305 branches). Referenced by name via `StateMachineCtl.GraphName` and
  `StateMachineWrapper.GraphName`. After the common bytes: the graph name `A;B<name>\0`, then tagged records in file order:
  - STATE `74 6E F4 6C`, i32 id, `name\0` (`Start`, `Stalker_Idle`, `Prey_Idle`, `ReadyForShake_Idle`, `…_WaitOrder`, …).
  - BRANCH `FB 44 63 59`, i32 from, i32 to, i32 kind, then the condition as strings (name and arguments). Kind 2 =
    event (checked every update), 1000 = polled (checked when the state's clips have played); a few mod bodies 0.
    Branches of a state are tried in file order.
  - ACTION `7B 76 03 7E`, i32 state, i32 branch index, then the command and its arguments as strings; the actions of a
    branch run in order when it is taken.
  Conditions seen: `true`, `random p`, `Order X` (also groups `AnyManeuver`, `AnyWeapons`, `AnyWatch`, `AnyNavigation`,
  `AnySonar`, `AnyRadio`), `OrderPositiveVal`/`OrderNegativeVal Set_rudder`, `UboatState` (`Stalker`, `Prey`, `Hunter`,
  `ReadyForShake`, `TakingDamage`, `InHarbor…`, …), `OnCollision`, `OnHitGreaterThan n`, `HitPointsLostGreaterThan`,
  `IsTalking`, `IsNotTalking`, `HasExtMsg`, `Camera`, `IsContactTarget`, `IsWatchActive`, `TimerElapsed`, `HasFlood…`,
  `HullIntegrity`. Actions seen: `PlayAnim`, `PlayAnimIntr` (interrupts the clip playing), `FacialChangeSet`,
  `LipsChangeSet`, `StartRotate "rate,0"`, `StopRotate`, `RotateToRest`, `RotateToTarget`, `PlayMsg`, `PlayExtMsg`,
  `PlayNumber`, `PlayPhrase`, `EndOrder`, `EyeballSetTarget`, `StartTimer`, `SetVisible`, `StopAnim`, `Start/StopEffect`.
  The meaning of conditions and actions is read from their names and where they occur (Likely).
- **Scalar tracks** (Confirmed sizes, OpenSH reader 2026-12-11): the 17 type-10 headers with an empty class name and subtype 0
  (stock 5, OAE 7, GWX 5; `Library` material/light files) target light nodes. Body after the 16 common bytes: `u16` kind word
  `0x0200` (kind 0, flag byte 0x02), `u16` key count `c`, then `c × (f32 time, f32 value)`; n = 20 + 8c in all 17. Times step by
  1/30 or 0.25 from 0; the animated quantity is Unknown (light intensity, Likely from the targets' names).
- **Named tracks** (OAE only): `PositionKeyFrames` (subtype 1, 2), `RotationKeyFrames` (subtype 2, 1) and
  `KeyFrameAnimStartParams` (subtype 4, 2) are not property trees: their bodies are kind 1/2/4 tracks exactly as in
  [anm.md](anm.md). These three classes are not in the catalogue below.
- **Empty-name trees** (OAE only): 7 controllers in two `Library` flag files have an empty type-10 class name and subtype
  0xFFFFFFFF; their bodies are `WaterReflection` property trees (class from the body header; all strict).
- **Lip-sync reading**: the bytes after the name equally read as `(f32 time, i32 shape)` pairs starting at time 0 (the `u32 0`
  being the first time); both readings fit all bodies. OpenSH uses the pair reading (Likely, 2026-12-12: it gives runs of
  equal shapes and closes on shape 8, e.g. `sil` = (0, 8), (0.2, 8)), re-pairing the reader's fields: times = [the `u32` as
  f32] + the key times, shapes = the key shapes + [the final shape]. Phrase names are `<voice>\<stem>` (`<stem>` = the speech
  file's stem); the tables are `data/Library/<language>/Phrases_Voice_<n>.dat`, the language folder from
  `Cfg/Localization.cfg` (`[LipsSync]` entry with the number of the `[Speech]` folder).

## OpenSH reader check (2026-12-11)

`tests/it/real_controllers.rs` decodes every controller of every container file with `opensh-formats::controllers::decode`
(release build: about 0.1 / 0.2 / 0.2 s for stock / OAE / GWX on top of the scene parse). Counts are controllers (a
controller with two data records counts once). Property trees, strict / total:

| Set | .dat | .sim | .zon | .dsd | .val | .cam | all |
|-----|------|------|------|------|------|------|-----|
| stock | 5499/5499 | 1733/1733 | 1661/1661 | 1238/1238 | 1149/1149 | 1048/1048 | 12328/12328 |
| OAE | 14536/14541 | 5306/5306 | 4726/4726 | 2923/2923 | 4159/4159 | 1082/1082 | 32732/32737 |
| GWX | 11830/11832 | 5047/5047 | 4716/4716 | 2697/2697 | 3802/3802 | 1033/1034 | 29125/29128 |

Reconciliation with the table above: stock is identical. OAE `.dat` adds the 7 empty-name `WaterReflection` trees (strict),
`ArcherGlass` (class header mismatch) and one `FastParticleGenerator`; GWX `.dat` adds the same `FastParticleGenerator`. That
`FastParticleGenerator` body (particle library, OAE and GWX) has a wrong inner length (`L1` = 2274 with 1426 bytes following);
the rest of it parses strictly. The GWX `.cam` difference is one `Focusable3DObj` controller in an interior file with **two**
data records (both complete trees, differing in `Tooltip` and `Hide`); the reader decodes the first and flags the second. The
4 `ParticleGenerator` exceptions are reproduced (OAE 3, GWX 1). The "1 GWX `.sim` body with a mismatching class header" above is
not reproduced: every GWX `.sim` body parses strictly; the earlier count likely meant the `.dat` `FastParticleGenerator`. One
OAE `.sim` `wpn_Cannon` body (an aircraft) has `L0` = length − 2 (two bytes missing) and is kept raw.

Other bodies (stock / OAE / GWX): `LipsSyncMng` phrases 29155 / 29128 / 29155, all within the layout and ranges above (shape -1
or 1..8, times non-decreasing, the `u32` after the name 0); `AnimationObject` 427 / 576 / 504; `StateMachineClass` 22 / 72 / 53;
tracks position 1407 / 1704 / 1609, rotation 1498 / 1769 / 1792, transform 1508 / 1876 / 1844, morph 486 / 814 / 512 (11 per set
do not follow the morph size rule and keep their frame bytes raw), scalar 5 / 7 / 5. No decode errors.

Lists of strings with empty elements: 115 / 264 / 443, and in all but one (OAE) the elements alternate name, one-byte empty
element, as stated in the grammar.

Type correction: `WaterInteraction.CreateObject` was listed as `u32[2]`; it is an `id (8)` link as its description says (same 8
bytes; the reader decodes it as an id).

## Cross-reference checks (counts, all sets unless noted)

| Check | Result |
|-------|--------|
| Zones `Boxes[].Type` in `[Zones List]` of `Zones.cfg` | 4104/4104 stock |
| `SoundSource.Name` equals an `.sdl` `Name` | 4527/4579; `SoundPlaylist2.Name` 63/63 |
| `AmbientVolume` `Identifier` equals a `SoundSource`/playlist `Identifier` of the same `.dsd` | 939/945 |
| `Focusable3DObj.Tooltip` is a string id in `Menu/en_menu.txt` | 1939/1977 non-zero |
| `Dial.Command` / `Focusable3DObj.Command` are `Name=` in `Cfg/Commands_en.cfg` | 577/616, 629/871 non-empty |
| `CamerasList` subset of the file's `CamUserData.Camera` set | 62 of 71 files |
| `unit_Ship` `Propulsion.max_speed` = cfg `MaxSpeed`; `Surfaced.draught` = `Draft`; `Surfaced.displacement` = `Displacement` | 355 / 168 / 46 of 457 |
| `wpn_Cannon` shell links resolve into the shell library `.dat`, nodes carrying `amun_Shell` | 2146 of 2280 non-zero |
| `wpn_Cannon.Fire.effect` / `amun_Shell.trace` resolve to nodes of the particle library | 1136 / 188 |
| Particle `Material` ids resolve to material records | `FastParticleGenerator` 2135/2135, `ParticleGenerator` 3856/3876 |
| All other `id (8)` links (effects, `DynamicShadow.Light`, `CreateObject`, `smoke`, ...) | resolve to nodes in every class checked; unresolved ones are few and are in mod files |
| `amun_Torpedo` speed/range pairs vs manual table | match the manual's torpedo rows (24.5 kt, 30 kt; `notes/manual/torpedoes.md`) |

## Class catalogue

Cells are headers per extension as stock/OAE/GWX; targets are the kinds of the node a controller attaches to
(`node`, `light`, `room box`, `material`, `controller`, `none` = id 0, `unresolved` = id not found in the same set).
`<abbrev>ZonesCtrl` is the zones class (its name starts with the game abbreviation). Ordered by home extension
(dat, sim, zon, dsd, val, cam). Property schemas of the `.dat`-home classes follow below; the others are in their
extension's note.

| Class | .dat | .sim | .zon | .dsd | .val | .cam | Targets (all sets) |
|---|---|---|---|---|---|---|---|
| `AimCannon` | 4/4/4 |  |  |  |  |  | node 12 |
| `AnimatedTexture` | 0/2/1 |  |  |  |  |  | node 3 |
| `ArcherGlass` | 0/1/0 |  |  |  |  |  | material 1 |
| `AxisRotation` | 20/8/8 |  |  |  |  |  | node 36 |
| `BezierWP` | 58/58/58 |  |  |  |  |  | node 174 |
| `BirdCtrl` | 1/1/1 |  |  |  |  |  | node 3 |
| `BumpMap` | 32/101/30 |  |  |  |  |  | node 163 |
| `CameraEffects` | 2/8/9 |  |  |  | 0/1/0 |  | node 20 |
| `CameraParams` | 28/28/28 |  |  |  | 0/1/0 |  | node 85 |
| `CameraPositioner` | 5/6/6 |  |  |  |  |  | node 17 |
| `Caustics` | 211/643/571 |  |  |  |  |  | node 1423, material 2 |
| `CharacterInstantiation` | 0/2/6 |  |  |  |  |  | node 8 |
| `CityLights` | 6/7/16 |  |  |  |  |  | material 28, map 1 |
| `CityLightsR` | 0/20/0 |  |  |  |  |  | node 20 |
| `Clouds` | 1/1/1 |  |  |  |  |  | node 3 |
| `ConfigureBumpMap` | 151/263/272 |  |  |  |  |  | node 686 |
| `Debris` | 12/33/33 |  |  |  |  |  | node 78 |
| `DisableTransparentSorting` | 1/1/1 |  |  |  |  |  | node 3 |
| `DynamicShadow` | 167/193/120 |  |  |  |  |  | node 480 |
| `DynamicShadowCast` | 1071/653/160 |  |  |  |  |  | node 1882, unresolved 2 |
| `EffectChoices` | 9/14/13 |  |  |  |  |  | node 36 |
| `EffectLauncher` | 0/12/9 |  |  |  |  |  | node 21 |
| `EffectsProximityCtrl` | 0/12/1 |  |  |  |  |  | node 13 |
| `EnvColors` | 3/3/3 |  |  |  |  |  | node 9 |
| `EnvData` | 1/1/1 |  |  |  |  |  | node 3 |
| `EnvSim` | 1/1/1 |  |  |  |  |  | node 3 |
| `Environment` | 4/4/4 |  |  |  |  |  | node 12 |
| `EventLaunchDepthCharge` | 2/8/3 |  |  |  |  |  | node 13 |
| `EventLaunchTorpedo` | 11/11/12 |  |  |  |  |  | node 34 |
| `EventProps` | 16/16/16 |  |  |  |  |  | node 48 |
| `ExtAnimCtl` | 67/362/264 |  |  |  |  |  | node 693 |
| `EyeBall` | 16/46/16 |  |  |  |  |  | node 78 |
| `FacialExpression` | 8/23/8 |  |  |  |  |  | node 39 |
| `Flash` | 1/1/1 |  |  |  |  |  | node 3 |
| `FloatingObject` | 4/31/22 |  |  |  |  |  | node 57 |
| `Fog` | 391/536/426 |  |  |  |  |  | node 1348, light 5 |
| `FogDistance` | 1/1/1 |  |  |  |  |  | node 3 |
| `FogParameters` | 11/11/12 |  |  |  |  |  | room box 34 |
| `FollowParent` | 22/39/38 | 0/0/1 |  |  | 0/1/0 |  | node 101 |
| `FreeMove` | 4/13/13 |  |  |  | 0/1/0 |  | node 31 |
| `GenHeightControl` | 0/7/2 |  |  |  |  |  | node 9 |
| `GenSpeedControl` | 0/8/3 |  |  |  |  |  | node 11 |
| `GenericAxisRotation` | 0/2/2 |  |  |  |  |  | node 4 |
| `GlobalWind` | 8/14/13 | 0/0/18 |  |  |  |  | node 53 |
| `InsertLight` | 5/22/5 |  |  |  |  |  | light 32 |
| `InteriorLight` | 11/11/12 |  |  |  |  |  | light 34 |
| `LightEffect` | 11/11/12 |  |  |  |  |  | light 34 |
| `LipsSync` | 8/23/8 |  |  |  |  |  | node 39 |
| `LipsSyncMng` | 29/29/29 |  |  |  |  |  | none 87 |
| `LookAt` | 159/203/167 |  |  |  |  |  | node 529 |
| `MechShocksPendulum` | 5/6/6 |  |  |  |  |  | node 17 |
| `MeshAnimation` | 83/378/278 |  |  |  | 1/1/1 |  | node 742 |
| `MinRenderDim` | 126/418/181 |  |  |  |  |  | node 725 |
| `MipMapBias` | 46/52/52 |  |  |  |  |  | material 150 |
| `MngExtAnim` | 18/112/72 |  |  |  |  |  | node 202 |
| `Moon` | 1/1/1 |  |  |  |  |  | node 3 |
| `MoveCannon` | 1/1/1 |  |  |  |  |  | node 3 |
| `ObjectRemains` | 31/31/66 |  |  |  |  |  | node 128 |
| `Optical` | 9/10/10 |  |  |  | 0/2/0 |  | node 31 |
| `ParticleGenerator` | 599/1005/892 | 0/2/1 |  |  | 0/2/0 |  | node 2499, unresolved 2 |
| `Rain` | 1/1/1 |  |  |  |  |  | node 3 |
| `RandomGenericAxisRotation` | 0/1/0 |  |  |  |  |  | node 1 |
| `RangeFog` | 1/1/1 |  |  |  |  |  | node 3 |
| `RayTracedHalo` | 228/381/375 |  |  |  |  |  | node 984 |
| `RestrictedRotation` | 11/9/9 |  |  |  | 0/1/0 |  | node 30 |
| `RotSpring` | 3/4/4 |  |  |  |  |  | node 11 |
| `ScalableParticleEffect` | 6/7/13 |  |  |  |  |  | node 26 |
| `SearchLightEffect` | 4/26/43 |  |  |  |  |  | node 73 |
| `SensorData` | 22/32/24 |  |  |  |  |  | node 78 |
| `ShellCounter` | 55/104/93 |  |  |  |  |  | node 252 |
| `ShocksCollision` | 5/5/5 |  |  |  |  |  | node 15 |
| `Sky` | 3/3/3 |  |  |  |  |  | node 9 |
| `SonarSound` | 7/10/10 |  |  | 1/1/1 |  |  | node 30 |
| `SpecularMask` | 99/157/90 |  |  |  |  |  | material 346 |
| `Speech` | 8/23/8 |  |  |  |  |  | node 39 |
| `SphericalMove` | 2/2/2 |  |  |  | 0/1/0 |  | node 7 |
| `StateMachineClass` | 22/45/53 | 0/27/0 |  |  |  |  | none 147 |
| `StateMachineCtl` | 163/364/322 |  |  |  |  |  | node 849 |
| `StaticObject` | 46/60/59 |  |  |  |  |  | node 165 |
| `SubFolow` | 1/1/1 |  |  |  |  |  | node 3 |
| `Sun` | 1/1/1 |  |  |  |  |  | node 3 |
| `SynchroMesh` | 39/41/59 |  |  |  |  |  | node 139 |
| `TerrainCollider` | 1/3/3 |  |  |  |  |  | node 7 |
| `TrailParticleGenerator` | 0/2/2 |  |  |  |  |  | node 4 |
| `UnderWaterFloatingObject` | 1/1/1 |  |  |  |  |  | node 3 |
| `UnifiedRenderControler` | 0/21/2 |  |  |  |  |  | node 23 |
| `UrbanismData` | 0/20/0 |  |  |  |  |  | node 20 |
| `VisibleUnderWater` | 244/926/1229 | 0/0/18 |  |  | 197/714/644 |  | node 3949, unresolved 23 |
| `VisualDamageManager` | 1/1/1 |  |  |  |  |  | node 3 |
| `WatchMan` | 125/250/243 |  |  |  |  |  | node 618 |
| `WaterInteraction` | 71/1744/2200 | 0/8/1 |  |  | 0/46/91 |  | node 4161 |
| `WaterReflection` | 803/4641/2569 | 0/0/18 |  |  |  |  | node 8020, controller 6, light 5 |
| `WaterSurfaceTransition` | 0/32/30 |  |  |  |  |  | node 62 |
| `obj_Sensor` | 39/47/52 |  |  |  |  |  | node 138 |
| `AldisLamp` |  | 0/1/1 |  |  |  |  | unresolved 2 |
| `Dial` | 0/16/0 | 455/993/961 |  |  |  | 35/35/35 | node 2476, unresolved 28, none 26 |
| `InteriorEffectsManager` |  | 4/4/4 |  |  |  |  | room box 12 |
| `InteriorSMProxy` |  | 4/4/4 |  |  |  |  | room box 12 |
| `SelfColor` |  | 86/96/76 |  |  |  |  | node 257, unresolved 1 |
| `SensorStation` |  | 6/6/6 |  |  |  |  | node 18 |
| `StateMachineWrapper` |  | 31/31/31 |  |  |  |  | room box 93 |
| `TextureChanger` |  | 50/50/47 |  |  |  |  | node 147 |
| `_SimLabel` | 0/0/2 | 18/71/47 |  |  |  |  | node 133, unresolved 5 |
| `_SimMan` |  | 1/1/1 |  |  |  |  | node 3 |
| `amun_AcousticTorpedo` | 0/0/4 | 3/3/3 |  |  |  |  | node 13 |
| `amun_Bold` |  | 5/5/5 |  |  |  |  | node 15 |
| `amun_Bomb` | 0/0/2 | 4/13/15 |  |  |  |  | node 34 |
| `amun_DepthCharge` | 0/2/2 | 2/8/1 |  |  |  |  | node 15 |
| `amun_FaTorpedo` |  | 2/2/2 |  |  |  |  | node 6 |
| `amun_LuTorpedo` |  | 2/2/2 |  |  |  |  | node 6 |
| `amun_Shell` | 0/0/5 | 49/80/72 |  |  |  |  | node 206 |
| `amun_Torpedo` |  | 4/4/4 |  |  |  |  | node 12 |
| `cmdr_AIAirplane` |  | 13/30/67 |  |  |  |  | node 110 |
| `cmdr_AICostalDefense` |  | 5/12/9 |  |  |  |  | node 25, unresolved 1 |
| `cmdr_AIHumanSub` |  | 8/8/8 |  |  |  |  | node 24 |
| `cmdr_AIShip` |  | 49/213/197 |  |  |  |  | node 458, unresolved 1 |
| `cmdr_AIUnit` |  | 7/0/0 |  |  |  |  | node 7 |
| `obj_ConningTower` |  | 12/24/23 |  |  |  |  | node 59 |
| `obj_Extensible` |  | 42/85/81 |  |  |  |  | node 166, none 23, unresolved 19 |
| `obj_Funnel` |  | 63/244/214 |  |  |  |  | node 519, unresolved 2 |
| `obj_Hydro` |  | 7/0/0 |  |  |  |  | node 7 |
| `obj_Pendulum` | 0/0/1 | 26/160/162 |  |  |  |  | node 344, none 4, unresolved 1 |
| `obj_Snorkel` |  | 4/13/9 |  |  |  |  | node 23, unresolved 3 |
| `obj_Turret` | 0/0/100 | 590/2214/2019 |  |  |  |  | node 4767, unresolved 150, none 6 |
| `unit_Airplane` |  | 13/31/68 |  |  |  |  | node 111, unresolved 1 |
| `unit_CostalDefense` |  | 5/12/9 |  |  |  |  | node 25, unresolved 1 |
| `unit_Ship` |  | 49/212/196 |  |  |  |  | node 456, unresolved 1 |
| `unit_Submarine` |  | 8/9/9 |  |  |  |  | node 26 |
| `wpn_BoldsLauncher` |  | 5/5/5 |  |  |  |  | node 15 |
| `wpn_Cannon` | 0/0/33 | 88/577/528 |  |  |  |  | node 1210, unresolved 12, none 4 |
| `wpn_DCRack` | 0/0/7 | 1/20/10 |  |  |  |  | node 29, unresolved 9 |
| `wpn_Hedgehog` |  | 1/1/1 |  |  |  |  | node 3 |
| `wpn_KGun` | 0/0/14 | 3/16/1 |  |  |  |  | node 34 |
| `wpn_Searchlight` | 0/0/1 | 4/29/79 |  |  |  |  | node 113 |
| `wpn_SubTorpedoSys` |  | 8/12/12 |  |  |  |  | node 32 |
| `AmmoDamageInfo` | 0/2/8 | 0/0/6 | 67/106/101 |  |  |  | node 288, unresolved 2 |
| `ColisionableObject` | 0/34/16 |  | 77/253/276 |  |  |  | node 653, unresolved 3 |
| `Explossive` |  |  | 1/3/3 |  |  |  | node 7 |
| `<abbrev>ZonesCtrl` |  |  | 1467/4152/4085 |  |  |  | node 9167, unresolved 534, instance 3 |
| `SinkingEffects` |  |  | 49/214/251 |  |  |  | node 511, unresolved 3 |
| `AirplaneSound` |  |  |  | 13/31/67 |  |  | node 111 |
| `AmbientSound` |  |  |  | 1/1/1 |  |  | node 3 |
| `AmbientVolume` |  |  |  | 245/344/276 |  |  | node 861, unresolved 4 |
| `Label` |  |  |  | 70/240/260 |  |  | node 561, unresolved 9 |
| `ShipSound` |  |  |  | 49/186/171 |  |  | node 403, unresolved 3 |
| `SonarTarget` |  |  |  | 28/67/35 |  |  | node 129, unresolved 1 |
| `SoundPlaylist` |  |  |  | 5/6/5 |  |  | room box 12, node 4 |
| `SoundPlaylist2` |  |  |  | 19/23/21 |  |  | node 63 |
| `SoundProxyStop` |  |  |  | 3/3/3 |  |  | node 9 |
| `SoundSource` |  |  |  | 788/1977/1814 |  |  | node 4498, unresolved 81 |
| `SplashWave` |  |  |  | 8/20/20 |  |  | node 43, unresolved 5 |
| `SubmarineSound` |  |  |  | 8/24/23 |  |  | node 52, unresolved 3 |
| `FastGenHeightControl` | 0/3/1 |  |  |  | 196/713/645 |  | node 1535, unresolved 23 |
| `FastGenSpeedControl` | 0/4/2 |  |  |  | 196/711/644 |  | node 1535, unresolved 22 |
| `FastParticleGenerator` | 26/57/203 | 0/0/18 |  |  | 196/716/646 |  | node 1838, unresolved 24 |
| `Float` | 0/14/5 |  |  |  | 196/711/644 |  | node 1544, unresolved 26 |
| `ShipWake` | 3/3/4 | 0/1/0 |  |  | 97/305/270 |  | node 645, unresolved 38 |
| `VisualDamage` |  |  |  |  | 70/232/217 |  | node 513, unresolved 6 |
| `AxisRotationCfg` |  |  |  |  |  | 4/4/4 | node 12 |
| `CamUserData` | 32/32/33 |  |  |  | 0/1/0 | 143/147/143 | node 527, unresolved 4 |
| `CamUserDataCfg` |  |  |  |  |  | 23/25/23 | node 71 |
| `CameraParamsCfg` |  |  |  |  |  | 1/1/1 | node 3 |
| `EditObjPos` |  |  |  |  |  | 83/83/79 | node 245 |
| `Focusable3DObj` | 3/1/2 |  |  |  |  | 659/677/647 | node 1979, unresolved 8, none 2 |
| `HideObj` |  |  |  |  |  | 31/31/33 | node 93, unresolved 2 |
| `HideObjCfg` |  |  |  |  |  | 18/18/18 | node 54 |
| `RadarView` |  |  |  |  |  | 3/3/3 | node 9 |
| `ShellUserData` |  |  |  |  |  | 11/11/11 | node 33 |
| `ShellUserDataCfg` |  |  |  |  |  | 29/34/29 | node 91, unresolved 1 |
| `UnitMark` |  |  |  |  |  | 8/13/8 | node 28, unresolved 1 |
| `AnimationObject` | 24/39/49 |  |  |  |  |  | none 1507 |

## `.dat` class schemas

#### `AimCannon`

No properties.

12 bodies.

| Property | Type | Values |
|---|---|---|


#### `AnimatedTexture`

Texture-sheet animation (3 mod bodies): `XTiles`, `YTiles`, `Tiles_number`, `Speed`, `PlayMode`, `StartDelay`, `ReverseDelay`, `TexUnit`.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `XTiles` | i32 | 0,2 |
| `YTiles` | i32 | 0,2 |
| `Tiles_number` | i32 | 0,4 |
| `Speed` | f32 | 0,0.0003,0.0009 |
| `PlayMode` | i32 | 0,1 |
| `StartDelay` | i32 (always 0) | 0 |
| `ReverseDelay` | f32 | 0,5e+06 |
| `TexUnit` | i32 | 0,1 |

#### `AxisRotation`

Rotation about an axis: `RotationSpeed` (120), `RotationInertia` (0.1), `Radius`, `Angles.Min/Max` (degrees), `Axe` (0/1). `GenericAxisRotation` and `RandomGenericAxisRotation` are variants.

36 bodies.

| Property | Type | Values |
|---|---|---|
| `RotationSpeed` | f32 | 0,120 |
| `RotationInertia` | f32 | 0,0.1 |
| `Radius` | f32 | 0..0.5 |
| `Angles` | struct |  |
| `Angles.Min` | f32 | -120..0 |
| `Angles.Max` | f32 | 0..90 |
| `Axe` | i32 | 0,1 |

#### `BezierWP`

Bezier path waypoint: `Link` (next waypoint node; 96 of 174 non-zero, all resolve to nodes), `Tangent`, `Speed` (0..300), `WaitTime`, `Flags` (1), `Events` (empty). 58 per data set.

174 bodies.

| Property | Type | Values |
|---|---|---|
| `Link` | id (8) | link; zero in 78 of 174 |
| `Tangent` | f32[3] | -26.9897..19.9656; -10.5562..11.8553; -151.226..68.7679 |
| `Speed` | f32 | 0..300 |
| `WaitTime` | i32 (always 0) | 0 |
| `Flags` | i32 | 0,1 |
| `Events` | (empty value) |  |

#### `BirdCtrl`

No properties.

3 bodies.

| Property | Type | Values |
|---|---|---|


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

#### `CameraEffects`

`DropsDuration`, `BlurDuration`, `Radius`.

20 bodies.

| Property | Type | Values |
|---|---|---|
| `DropsDuration` | f32 | 0..15 |
| `BlurDuration` | f32 | 0..15 |
| `Radius` | f32 | 0,0.03,0.1 |

#### `CameraParams`

Camera definition: `AngularAngle` (50.75..95), `ClipDistance`, `FarDistance` (20..22000), `FreeMode`, `Environment` (1..3), `Viewport` Left/Right/Top/Bottom (0..1 screen fractions).

85 bodies.

| Property | Type | Values |
|---|---|---|
| `AngularAngle` | f32 | 0..95 |
| `ClipDistance` | f32 | 0..5 |
| `FarDistance` | f32 | 0..22000 |
| `FreeMode` | bool | true 19 / 85 |
| `Environment` | i32 | 0..3 |
| `Viewport` | struct |  |
| `Viewport.Left` | f32 | 0..0.119792 |
| `Viewport.Right` | f32 | 0..1 |
| `Viewport.Top` | f32 | 0..1 |
| `Viewport.Bottom` | f32 | 0..0.390625 |

#### `CameraPositioner`

`VirtualCameras[]`: `Object` node link (56/56 resolve), `Translation`/`Rotation` three 0/1 flags, `Always`.

17 bodies.

| Property | Type | Values |
|---|---|---|
| `VirtualCameras` | array |  |
| `VirtualCameras[].Object` | id (8) | link; zero in 0 of 56 |
| `VirtualCameras[].Translation` | u8[3] | 000000, 000001, 010001, 010101 |
| `VirtualCameras[].Rotation` | u8[3] | 000000, 000100, 010101 |
| `VirtualCameras[].Always` | bool | true 46 / 56 |

#### `Caustics`

`ScaleX`, `ScaleY`, `OffsetY`, `ScaleZ`, `FPS` (5..16): underwater light pattern.

1425 bodies.

| Property | Type | Values |
|---|---|---|
| `ScaleX` | f32 | 0,0.5,1 |
| `ScaleY` | f32 | -7..1 |
| `OffsetY` | f32 | -0.4..1.5 |
| `ScaleZ` | f32 | 0..3 |
| `FPS` | f32 | 0..16 |

#### `CharacterInstantiation`

`CharacterName` (template name; mods only).

8 bodies.

| Property | Type | Values |
|---|---|---|
| `CharacterName` | string | e.g. `#AM_SOL_MRN_01` |

#### `CityLights`

`NightIntensity`, `DayIntensity`; 28 of 29 targets are materials. `CityLightsR` same fields.

29 bodies.

| Property | Type | Values |
|---|---|---|
| `NightIntensity` | f32 | 0,0.08,0.1 |
| `DayIntensity` | f32 | 0,0.22,0.33 |

#### `CityLightsR`

Same fields as `CityLights` (OAE).

20 bodies.

| Property | Type | Values |
|---|---|---|
| `NightIntensity` | f32 | 0,0.2 |
| `DayIntensity` | f32 | 0,0.5 |

#### `Clouds`

`Wind` (weather indices, transition texture, tiling, sun-light scale), `CloudTextures` (list of `.tga`), `SceneParameters[3]`.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `Wind` | struct |  |
| `Wind.CurrentWeather` | i32 | 0,1 |
| `Wind.ChangeToWeather` | i32 | 0,1 |
| `Wind.CloudsTransitionTextureName` | string | e.g. `CloudsTransition.tga` |
| `Wind.CloudsTilingFactor` | f32 | 0..1.5 |
| `Wind.SunLightScale` | f32 | 0,0.2,0.5 |
| `CloudTextures` | list of strings | e.g. `Senin.tga`, `Nori00.tga`, `Nori01.tga` |
| `SceneParameters` | array |  |
| `SceneParameters[].CloudsReflection` | f32 | 0..1 |
| `SceneParameters[].GlobalFresnel` | f32 | 0,1,1.5 |
| `SceneParameters[].GlobalReflectionIntensity` | f32 | 0..1 |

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

#### `Debris`

No properties.

78 bodies.

| Property | Type | Values |
|---|---|---|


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

#### `EffectChoices`

`Water.Under`, `Water.Height`, `Water.Alternative` (effect-node link).

36 bodies.

| Property | Type | Values |
|---|---|---|
| `Water` | struct |  |
| `Water.Under` | bool | true 23 / 36 |
| `Water.Height` | f32 | 0,5 |
| `Water.Alternative` | id (8) | link; zero in 13 of 36 |

#### `EffectLauncher`

`Delay`, `Direction.Position` (zero), `Object` (21/21 resolve to nodes).

21 bodies.

| Property | Type | Values |
|---|---|---|
| `Delay` | f32 | 0..600 |
| `Direction` | struct |  |
| `Direction.Position` | zero[3] | 0; 0; 0 |
| `Object` | id (8) | link; zero in 0 of 21 |

#### `EffectsProximityCtrl`

`DropletsMinimumDistance`, `DropletsSizeScale`, `DropletsMaxDuration`, `DropletsPerSec`; header revision 1000.

13 bodies.

| Property | Type | Values |
|---|---|---|
| `DropletsMinimumDistance` | f32 | 0..20 |
| `DropletsSizeScale` | f32 | 0,1 |
| `DropletsMaxDuration` | f32 | 0,1 |
| `DropletsPerSec` | i32 | 0..15 |

#### `EnvColors`

`WeatherTypes[3].Colors[6 or 7]`: per `SunAltitudeAngle` (-15..90) 15 colours (clouds, fog, underwater fog, sun, halo, sun light, reflection, ambient, water light/dark, underwater up/down (rgba + f32), ship wake above/below water) and `SunLightMultiplication`. One body per data set kind.

9 bodies.

| Property | Type | Values |
|---|---|---|
| `WeatherTypes` | array |  |
| `WeatherTypes[].Colors` | array |  |
| `WeatherTypes[].Colors[].SunAltitudeAngle` | f32 | -15..90 |
| `WeatherTypes[].Colors[].CloudsColor` | rgba | 8c616000,8f8f8f00,98929400 |
| `WeatherTypes[].Colors[].FogColor` | rgba | 805e4c00,91a2a900,96abaf00 |
| `WeatherTypes[].Colors[].UnderwaterFogColor` | rgba | 00000000,01020300,02030400 |
| `WeatherTypes[].Colors[].SunColor` | rgba | 89929200,cebbb400,cfd1d600 |
| `WeatherTypes[].Colors[].SunHaloColor` | rgba | 84848400,cb925f00,d2805700 |
| `WeatherTypes[].Colors[].SunLightColor` | rgba | 81675400,8d612800,a68e7900 |
| `WeatherTypes[].Colors[].SunReflectColor` | rgba | 00000000,05060700,07070600 |
| `WeatherTypes[].Colors[].AmbientLightColor` | rgba | 808a8c00,84817100,89938b00 |
| `WeatherTypes[].Colors[].WaterLightColor` | rgba | 01040600,01050800,02040600 |
| `WeatherTypes[].Colors[].WaterDarkColor` | rgba | 00020600,01020500,01040600 |
| `WeatherTypes[].Colors[].UnderwaterUpColor` | u32 f32 | -2122080256..2125575168; 0..0.9 |
| `WeatherTypes[].Colors[].UnderwaterDownColor` | u32 f32 | 0..488777984; 0..1 |
| `WeatherTypes[].Colors[].ShipWakeAboveWaterColor` | rgba | 89663f00,939fac00,98929400 |
| `WeatherTypes[].Colors[].ShipWakeUnderWaterColor` | rgba | 9db6c400,a28e8800,af998f00 |
| `WeatherTypes[].Colors[].SunLightMultiplication` | f32 | 0..5 |

#### `EnvData`

Sea/render constants (`Scale`, `BumpScale`, `EarthRadius`, `LightColor`, `DarkColor`, `WaterOpacity`, `FresnelCoef`, reflection values, `MaxWaveHeight`, `SupressWaves`, `SeaSpeed`, `ChoppyWave`, `WindDirection` (8 bytes = 2 f32), `Fog`, `Camera`, `LodFactor`, `Underwater`). 3 bodies.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `Scale` | f32 f32 f32 f32 i32 | 0,5,10; 0,0.33,5; 0,5,10; 0,1,2.6; 0,15,90 |
| `BumpScale` | f32[3] | 0,16,18; 0,10,20; 0,0.73,1 |
| `EarthRadius` | f32 | 0,337813,1e+07 |
| `LightColor` | rgba | 39505e00 |
| `DarkColor` | rgba | 030b0c00 |
| `WaterOpacity` | i32 | 0,255 |
| `FresnelCoef` | f32 | 0,10 |
| `ReflIntensity` | f32 | 0,0.9,1 |
| `ReflBias` | f32 | 0,0.027,0.5 |
| `ReflDeformation` | f32 | 0,0.6,0.7 |
| `MaxWaveHeight` | f32 | 0,250,256 |
| `param_WindSpeed` | f32 | 0,10 |
| `SupressWaves` | struct |  |
| `SupressWaves.SmallWaves` | f32 | 0,2e-05,5e-05 |
| `SupressWaves.LargeWavesArmonics` | i32 | 0,1 |
| `SupressWaves.LargeWavesCoef` | f32 | 0,0.18,0.3 |
| `SeaSpeed` | f32 | 0,0.06 |
| `ChoppyWave` | f32 | 0,0.03,0.0375 |
| `WindDirection` | char[8] | NUL-padded text; e.g. `333?333?` |
| `Fog` | f32[3] | 0,300; 0,1000; 0,878016 |
| `Camera` | f32[3] | 0,0.08; 0..3000; 0,0.8 |
| `LodFactor` | f32 | 0,1,90 |
| `Underwater` | struct |  |
| `Underwater.FresnelCoef` | f32 | 0,3,3.6 |
| `Underwater.Fog` | f32[3] | -4,0; 0,15,18; 0,0.012104 |
| `Underwater.UpLight` | u32 f32 | 1962725120..1962725120; 0,0.4 |
| `Underwater.DownLight` | u32 f32 | 34545152..34545152; 0,0.7 |

#### `EnvSim`

Environment simulation: `Horizon`, `SkyObjRadius`, `Wind` (+`WavesProperties[4]` per wind band), `Fog`, `FogDistances[4]`, `SeaFoam`, `Sky[13]` (sun altitude to sun size and sky texture index). 3 bodies, one per set.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `Debug` | struct |  |
| `Debug.ShowInfo` | bool | true 0 / 3 |
| `UseCotrollersWeatherData` | bool | true 0 / 3 |
| `UpdateTime` | f32 | 0,0.01,1 |
| `Horizon` | struct |  |
| `Horizon.OverHorizon` | f32 | 0,20 |
| `Horizon.UnderHorizon` | f32 | 0,10 |
| `Horizon.LightOverHorizon` | f32 | 0,25 |
| `Horizon.SunAltitudeAngleScale` | f32 | 0,1 |
| `Horizon.SunReflectAngle` | f32 | 0,55 |
| `Horizon.MaxUnderwaterSunLightAngle` | f32 | 0,15 |
| `Horizon.SunHaloStartFade` | i32 (always 0) | 0 |
| `Horizon.SunHaloEndFade` | f32 | -1,0 |
| `Horizon.SunHaloReflectionStartFade` | f32 | 0,1 |
| `Horizon.SunHaloReflectionFade` | f32 | -1,0 |
| `SkyObjRadius` | struct |  |
| `SkyObjRadius.SunRadius` | f32 | 0..2275 |
| `SkyObjRadius.MoonRadius` | f32 | 0..2275 |
| `SkyObjRadius.StarsRadius` | f32 | 0..2275 |
| `Wind` | struct |  |
| `Wind.StartWindSpeed` | f32 | 0,4 |
| `Wind.StartWindHeading` | i32 (always 0) | 0 |
| `Wind.EndWindSpeed` | f32 | 0,4 |
| `Wind.EndWindHeading` | f32 | 0,180 |
| `Wind.WindHeadingChangeSpeed` | f32 | 0,0.01 |
| `Wind.WindSpeedChangeSpeed` | f32 | 0,0.01 |
| `Wind.WavesProperties` | array |  |
| `Wind.WavesProperties[].WindSpeed` | f32 | 0..15 |
| `Wind.WavesProperties[].Scale` | struct |  |
| `Wind.WavesProperties[].Scale.X` | f32 | 0,5,6 |
| `Wind.WavesProperties[].Scale.Y` | f32 | 0..0.33 |
| `Wind.WavesProperties[].Scale.Z` | f32 | 0,5,6 |
| `Wind.WavesProperties[].Scale.Normal` | f32 | 0..2 |
| `Wind.WavesProperties[].BumpScale` | struct |  |
| `Wind.WavesProperties[].BumpScale.U` | f32 | 0..12 |
| `Wind.WavesProperties[].BumpScale.V` | f32 | 0..10 |
| `Wind.WavesProperties[].BumpScale.Amplitude` | f32 | 0..0.8 |
| `Wind.WavesProperties[].FresnelCoef` | f32 | 0..12 |
| `Wind.WavesProperties[].LargeWavesArmonics` | i32 | 0,1,3 |
| `Wind.WavesProperties[].LargeWavesCoef` | f32 | 0..1 |
| `Wind.WavesProperties[].SeaSpeed` | f32 | 0..1.6 |
| `Wind.WavesProperties[].ReflIntensity` | f32 | 0..1 |
| `Wind.WavesProperties[].ReflBias` | i32 (always 0) | 0 |
| `Wind.WavesProperties[].WindCoef` | f32 | 0..1 |
| `Fog` | struct |  |
| `Fog.StartFog` | i32 (always 0) | 0 |
| `Fog.EndFog` | i32 (always 0) | 0 |
| `Fog.FogChangeSpeed` | f32 | 0,0.001,1 |
| `FogDistances` | array |  |
| `FogDistances[].ObjectsRelativeZMin` | f32 | -0.03,-0.01,0 |
| `FogDistances[].ObjectsRelativeZMax` | f32 | 0..0.9 |
| `FogDistances[].UnderwaterObjectsRelativeZMin` | f32 | -0.004,0 |
| `FogDistances[].UnderwaterObjectsRelativeZMax` | f32 | 0..0.018 |
| `FogDistances[].CloudsRelativeZMin` | f32 | 0..2 |
| `FogDistances[].CloudsRelativeZMax` | f32 | 0..2.1 |
| `FogDistances[].SkyRelativeZMin` | f32 | 0,2 |
| `FogDistances[].SkyRelativeZMax` | f32 | 0,2.1 |
| `FogDistances[].SeaRelativeZMin` | f32 | 0,0.005 |
| `FogDistances[].SeaRelativeZMax` | f32 | 0..0.7 |
| `FogDistances[].YScaleForFog` | i32 (always 0) | 0 |
| `SeaFoam` | struct |  |
| `SeaFoam.UseSlope` | bool | true 3 / 3 |
| `SeaFoam.IncreaseSpeed` | f32 | 0..2 |
| `SeaFoam.DecreaseSpeed` | f32 | 0,0.4,0.6 |
| `SeaFoam.IncreaseAngleMin` | f32 | 0..0.4 |
| `SeaFoam.IncreaseAngleMax` | f32 | 0,0.2,0.6 |
| `SeaFoam.TextureScale` | f32 | 0,30 |
| `SeaFoam.MaskTextureScale` | f32 | 0,1.2,1.5 |
| `SeaFoam.WindSpeed` | f32 | 0,0.01,0.03 |
| `SeaFoam.AnimationSpeed` | f32 | 0,16 |
| `Sky` | array |  |
| `Sky[].SunAltitudeAngle` | f32 | -90..90 |
| `Sky[].SunRelativeSize` | f32 | 0..1.6 |
| `Sky[].SkyTextureIndex` | i32 | -1..7 |

#### `Environment`

No properties.

12 bodies.

| Property | Type | Values |
|---|---|---|


#### `EventLaunchDepthCharge`

No properties.

13 bodies.

| Property | Type | Values |
|---|---|---|


#### `EventLaunchTorpedo`

No properties.

34 bodies.

| Property | Type | Values |
|---|---|---|


#### `EventProps`

`Event` (2..17), `Priority`, `IntrSamePrio`, `LifeTime`, `WpCameraStart`, `WpTargetStart` (waypoint node names).

48 bodies.

| Property | Type | Values |
|---|---|---|
| `Event` | i32 | 0..17 |
| `Priority` | i32 | 0..255 |
| `IntrSamePrio` | i32 | 0,1 |
| `LifeTime` | f32 | 0..3600 |
| `WpCameraStart` | string | e.g. `Wp_DCL_C01`, `Wp_EMS_C01`, `Wp_EMU_C01` |
| `WpTargetStart` | string | e.g. `Wp_DCL_T01`, `Wp_EMS_T01`, `Wp_EMU_T01` |

#### `ExtAnimCtl`

`MinValue`, `MaxValue`, `AnimName` (animation name). Plays the clip (`AnimationObject` of the same file, else of an
`.anm`) named by `AnimName` on the subtree of its target node; `MinValue..MaxValue` is the controlling quantity's range
(elevation degrees for `…_vert` clips, 0..360 bearing for `…_oriz`) mapped onto the clip's time, Likely linearly (details
and counts in [anm.md](anm.md), "What drives which clip"; OpenSH reader 2026-12-11).

693 bodies.

| Property | Type | Values |
|---|---|---|
| `MinValue` | f32 | -10,-5,0 |
| `MaxValue` | f32 | 0..360 |
| `AnimName` | string | e.g. `P_3iS_01`, `P_3iS_00`, `P_40mm_02` |

#### `EyeBall`

`UpLimit`, `DownLimit`, `RightLeftLimit`, `TargetToTarget`.

78 bodies.

| Property | Type | Values |
|---|---|---|
| `UpLimit` | f32 | 0,7 |
| `DownLimit` | f32 | 0,7 |
| `RightLeftLimit` | f32 | 0,18 |
| `TargetToTarget` | f32 | 0,0.4 |

#### `FacialExpression`

Timing values and `ExpressionNames` (four fixed names). `LipsSync` (`Phrases`, `MorphSetNames`) and `Speech` (`BaseFolder`) belong to the crew-speech group.

39 bodies.

| Property | Type | Values |
|---|---|---|
| `InterpTime` | f32 | 0,0.1 |
| `LowTime` | f32 | 0,0.5 |
| `HighTime` | f32 | 0,6 |
| `SpeedDown` | f32 | 0,0.08 |
| `SpeedUp` | f32 | 0,0.08 |
| `StayDown` | f32 | 0,0.04 |
| `ExpressionNames` | list of strings | e.g. `ExpressionNormal`, `ExpressionHappy`, `ExpressionAngry` |

#### `Flash`

`Debug`, `EffectNames` (list), `Height`, `MinDistance`, `MaxDistance`, `MinTime`, `MaxTime` (lightning).

3 bodies.

| Property | Type | Values |
|---|---|---|
| `Debug` | bool | true 0 / 3 |
| `EffectNames` | list of strings | e.g. `@Lightning01`, `@Lightning02`, `@Lightning03` |
| `Height` | f32 | 0,20 |
| `MinDistance` | f32 | 0,120 |
| `MaxDistance` | f32 | 0,180 |
| `MinTime` | f32 | 0,10 |
| `MaxTime` | f32 | 0,20 |

#### `FloatingObject`

No properties.

57 bodies.

| Property | Type | Values |
|---|---|---|


#### `Fog`

No properties; marker (1353 bodies, revision 1001 in 48).

1353 bodies.

| Property | Type | Values |
|---|---|---|


#### `FogDistance`

`ZMin`, `ZMax`.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `ZMin` | i32 (always 0) | 0 |
| `ZMax` | f32 | 0,10 |

#### `FogParameters`

`NearDistance`, `FarDistance`, `Color`; targets are room boxes (34/34).

34 bodies.

| Property | Type | Values |
|---|---|---|
| `NearDistance` | f32 | -5..0 |
| `FarDistance` | f32 | 0..50 |
| `Color` | rgba | 11111100,22222200,33383c00 |

#### `FollowParent`

`Translation`/`Rotation` three 0/1 flags, `Default` (6 values).

101 bodies.

| Property | Type | Values |
|---|---|---|
| `Translation` | u8[3] | 000000, 010001, 010101 |
| `Rotation` | u8[3] | 000000, 000100, 010101 |
| `Default` | 0 f32 0 0 f32 f32 | 0; 0,0.1,4; 0; 0; -90,0; -90,0 |

#### `FreeMove`

Free-camera movement constants (speeds, inertias, angles, `MaxHeight`). `SphericalMove` embeds the same struct.

31 bodies.

| Property | Type | Values |
|---|---|---|
| `MoveSpeed` | f32 | 0..4.5 |
| `MoveInertia` | f32 | 0..0.2 |
| `MoveRun` | f32 | 0..9 |
| `RotationSpeed` | f32 | 0..120 |
| `RotationInertia` | f32 | 0..0.21 |
| `RotationRun` | f32 | 0,2 |
| `InclAngle` | f32 | 0,0.1,7 |
| `InclInertia` | f32 | 0,0.1,0.5 |
| `MaxAngle` | f32 | 0..105 |
| `MaxHeight` | f32 | 0..10000 |

#### `GenHeightControl`

`Min`, `Max`; `GenSpeedControl` likewise (non-Fast variants of the `.val` classes).

9 bodies.

| Property | Type | Values |
|---|---|---|
| `Min` | f32 | -0.3,-0.17,0 |
| `Max` | f32 | 0,0.2,0.4 |

#### `GenSpeedControl`

`Min`, `Max`.

11 bodies.

| Property | Type | Values |
|---|---|---|
| `Min` | f32 | 0,0.1 |
| `Max` | f32 | 0..0.5 |

#### `GenericAxisRotation`

As `AxisRotation`.

4 bodies.

| Property | Type | Values |
|---|---|---|
| `RotationSpeed` | f32 | 0,5 |
| `RotationInertia` | f32 | 0,0.1 |
| `Angles` | struct |  |
| `Angles.Min` | f32 | -40,0,270 |
| `Angles.Max` | f32 | 0,40,90 |
| `Axe` | i32 | 0,1 |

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

#### `LipsSync`

See `FacialExpression`.

39 bodies.

| Property | Type | Values |
|---|---|---|
| `Phrases` | (empty value) |  |
| `MorphSetNames` | list of strings | e.g. `SpeechNormal`, `SpeechHappy`, `SpeechAngry` |

#### `LookAt`

No properties.

529 bodies.

| Property | Type | Values |
|---|---|---|


#### `MechShocksPendulum`

`CMechPendulum.CElasticPendulum` (`Elasticity`, `Dumper`, `MaxAngle`), `Coef`. `ShocksCollision` and `RotSpring` are sibling spring/pendulum parameter sets.

17 bodies.

| Property | Type | Values |
|---|---|---|
| `CMechPendulum` | struct |  |
| `CMechPendulum.CElasticPendulum` | struct |  |
| `CMechPendulum.CElasticPendulum.Elasticity` | f32 | 0,1 |
| `CMechPendulum.CElasticPendulum.Dumper` | f32 | 0,0.7,0.8 |
| `CMechPendulum.CElasticPendulum.MaxAngle` | f32 | 0..90 |
| `Coef` | f32 | 0,0.5 |

#### `MeshAnimation`

No properties; marks meshes with vertex-morph tracks (see anm.md).

742 bodies.

| Property | Type | Values |
|---|---|---|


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

#### `MngExtAnim`

`MinValue`, `MaxValue`, `AnimGroup`, `AnimList` (list of animation names), optional `AnimName`. On ship-gun roots;
`AnimList` names the gun-crew clips that the gun's `ExtAnimCtl` controllers play (one per crew dummy); the manager's own
role is Unknown (not used by OpenSH yet).

202 bodies.

| Property | Type | Values |
|---|---|---|
| `MinValue` | f32 | -5,0 |
| `MaxValue` | f32 | 0..75 |
| `AnimName` | string | e.g. `4iD16`, `4iS16`, `4iD` *(31/202)* |
| `AnimGroup` | string | e.g. `3iS`, `4iS`, `47iST` *(200/202)* |
| `AnimList` | list of strings | e.g. `P_3iS_01`, `P_3iS_00`, `P_40mm_02` *(200/202)* |

#### `MoveCannon`

`LookAtHorizon`, `MinRange`, `MaxRange`, `RangeStep`, `TravInert`.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `LookAtHorizon` | bool | true 3 / 3 |
| `MinRange` | f32 | 0,500 |
| `MaxRange` | f32 | 0,20000 |
| `RangeStep` | f32 | 0,10 |
| `TravInert` | f32 | 0,0.1 |

#### `ObjectRemains`

`Object` node name.

128 bodies.

| Property | Type | Values |
|---|---|---|
| `Object` | string | e.g. `<20mmTwin_UFlak_High_Fork> 01`, `<20mmTwin_UFlak_High_Body> 01`, `Damage_37mmSA_UFlak_High_Body` |

#### `Optical`

`MinZoom`, `MaxZoom`, `ZoomLevels` (list of f32).

31 bodies.

| Property | Type | Values |
|---|---|---|
| `MinZoom` | f32 | 0,1 |
| `MaxZoom` | f32 | 0..12 |
| `ZoomLevels` | list<4B: f32> | 0..8 |

Values on the optic camera nodes of `data/Library/Cameras.dat` (decoded 2026-12-12 with
`controllers::decode`; `MinZoom` 1 and `MaxZoom` 10 everywhere except OAE UZO `MaxZoom` 12),
with the same node's `CameraParams.AngularAngle` (degrees):

| Node | Stock zoom / angle | OAE zoom / angle | GWX zoom / angle |
|---|---|---|---|
| `_Dummy_Cam_Periscope` (attack) | 1.5, 6 / 57.265 | 1.5, 6 / 60 | 1.5, 6 / 50.75 |
| `_Dummy_Cam_Obs_Periscope` | 1, 4 / 57.265 | 1.5, 6 / 60 | 1.5, 6 / 50.75 |
| `_Dummy_Cam_UZO` | 7 / 57.265 | 1, 6.6 / 60 | 7.1 / 50.75 |
| `_Dummy_Cam_Binocular` | 7 / 91.8 | 8 / 90 | 8 / 50.75 |
| deck gun, 37 mm, 20 mm sights | 1, 2, 4 (20 mm: 1, 2) / – | same | deck gun 1, 5 |

The stock periscope `CameraParams.Viewport` (Left 0.065, Right 0.642, Top 0.941, Bottom
0.173 of the screen) is square at 4:3, so `AngularAngle` most likely spans the optic's
viewport (Likely); the stock UZO viewport is wider than tall (the binocular frame). The
stock magnifications match the manual's reticle table (1×/1.5× and 4×/6× periscope, 7× UZO;
`notes/manual/torpedo-attacks.md`).

The surfaced station camera nodes (decoded 2026-12-12; the station's `.cam` `Camera` index
and the boat model's camera dummies pick them; values along the node's single-child chain
`CameraParams`, `Optical`, `RestrictedRotation` `Elevation`, `AxisRotation` axis 0):

| Node | Stock | OAE | GWX |
|---|---|---|---|
| `_Dummy_Cam_ConningDeck` (5) | look −30..90 | look ±90, `FreeMove` | look ±90 |
| `_Dummy_Cam_DeckGun` (7) | zoom 1, 2, 4; elevation −10..70 | zoom 1, 2, 4; ±90 | zoom 1, 5; ±90 |
| `_Dummy_Cam_DeckGunZoom` (17) | zoom 1, 2, 4; `MoveCannon` range 500..20000 step 10 | zoom 1, 2, 4 | zoom 1, 5; angle 95 with a viewport (left 0.12, right 0.57, top 0.94) |
| `_Dummy_Cam_AA20mmPortGun`/`StarbGun` (10, 11) | zoom 1, 2; elevation −10..60 | zoom 1, 2; ±90 | zoom 1, 2; ±90 |
| `_Dummy_Cam_AA37mmGun` (9) | zoom 1, 2, 4; elevation −10..70 | zoom 1, 2, 4; ±90 | zoom 1, 2, 4; ±90 |

`CameraParams.AngularAngle` on all of them: stock 75, OAE 69, GWX 72 (GWX's sight camera
95); `ClipDistance` 0.1.

On the type VIIC model the dummies are `Dummy_Turm7c_…_conning_deck…` (the bridge, looking
forward), `DMY_88mm_UDeck_Gun_High_Camera` and `…_ZoomCamera` (forward), and
`DMY_20mmShield_Single_UFlak_High_Camera` (axis aft) under the tower's `cfg#A01…` node.

#### `ParticleGenerator`

Full particle emitter (schema below). Revision 1001 headers (112 bodies) are exactly the bodies with `DepthTestBias`, `UseInteriorStencilTest`, `TimeToStart`. `OverLife` = curve of (time, value) f32 keys.

`BitmapParticles[].Blending` (here and in `FastParticleGenerator`): 1 goes with the additive-looking sprites, 0 with the alpha-blended ones. In the particle library's fire, smoke, oil, foam and bubble generators of all three sets (16 generators surveyed by the viewer's `real_sink` test), every bitmap with `Blending` 1 is a fire, flash or spray bitmap whose material's texture is named `*_add` or is a fire texture, and every one with 0 is smoke, oil, foam or bubbles (textures with a real alpha channel). Reading: 1 = additive (colour added, no alpha), 0 = blended by the texture's alpha. *Likely* (pairing with texture names and contents; the original's draw not observed for each). OpenSH draws its data sprites that way (`opensh_app::sinking::sprite_alpha_of_blending`).

2501 bodies.

| Property | Type | Values |
|---|---|---|
| `IsDensityModifierActive` | bool | true 1622 / 1915 *(1915/2501)* |
| `EmissionArea` | f32[2] | 0..50; -90..360 |
| `LifeTime` | f32 | 0..275 |
| `NoDeleteChildren` | bool | true 42 / 2501 |
| `RunMode` | i32 | 0,1,2 |
| `Transparent` | bool | true 1991 / 2501 |
| `DepthBias` | f32 | -2000..1024 |
| `Wind` | struct |  |
| `Wind.LocalWind` | f32[3] | 0,0.1; 0,0.1,0.25; -0.1,0,0.1 |
| `Wind.GlobalWind` | f32 0 f32 | -0.35,-0.3,0; 0; 0,0.25,1 |
| `GlobalScale` | struct |  |
| `GlobalScale.LifeScale` | f32 | 0..12 |
| `GlobalScale.DensityScale` | f32 | 0..4 |
| `GlobalScale.VelocityScale` | f32 | 0..4 |
| `GlobalScale.WeightScale` | f32 | -0.06..4 |
| `GlobalScale.SizeScale` | f32 | 0..14 |
| `GlobalScale.SpinScale` | f32 | 0..2 |
| `GlobalScale.Distance` | f32 | 0..100 *(469/2501)* |
| `GlobalScale.OpacityScale` | f32 | 0..3 *(469/2501)* |
| `BitmapParticles` | array |  |
| `BitmapParticles[].Name` | char[16] / string | NUL-padded text; e.g. `01`, `02`, `cloud_blob_add` / e.g. `Fog`, `Smoke`, `Flare` |
| `BitmapParticles[].Report` | bool | true 2 / 3876 |
| `BitmapParticles[].Blending` | i32 | 0,1 |
| `BitmapParticles[].DepthWrite` | bool | true 13 / 3876 |
| `BitmapParticles[].DepthTest` | bool | true 2677 / 3876 |
| `BitmapParticles[].Alignement` | i32 | 0..6 |
| `BitmapParticles[].Direction` | f32[3] | 0,0.2,1; 0,0.01,1; 0,1,3.55 |
| `BitmapParticles[].RefPoint` | f32[2] | 0..0.98; 0..0.9 |
| `BitmapParticles[].LocalMovement` | bool | true 1502 / 3876 |
| `BitmapParticles[].SequenceParameters` | struct |  |
| `BitmapParticles[].SequenceParameters.Run` | i32 | 0,1,2 |
| `BitmapParticles[].SequenceParameters.StartFrame` | i32 | 0..15 |
| `BitmapParticles[].SequenceParameters.Forward` | bool | true 3860 / 3876 |
| `BitmapParticles[].SequenceParameters.Frames` | i32 | 0..128 |
| `BitmapParticles[].SequenceParameters.XTiles` | i32 | 0..11 |
| `BitmapParticles[].SequenceParameters.YTiles` | i32 | 0..11 |
| `BitmapParticles[].SequenceParameters.FPS` | f32 | 0..100 |
| `BitmapParticles[].Material` | id (8) | link; zero in 1 of 3876 |
| `BitmapParticles[].MaxParticles` | i32 | 0..5000 |
| `BitmapParticles[].Life` | f32[2] | 0..600; 0..15 |
| `BitmapParticles[].Creation` | struct |  |
| `BitmapParticles[].Creation.Rate` | f32 | 0..20000 |
| `BitmapParticles[].Creation.Variation` | f32 | 0..100 |
| `BitmapParticles[].Creation.OverLife` | list<8B: f32 f32> | 0..1; 0..20 |
| `BitmapParticles[].Size` | struct |  |
| `BitmapParticles[].Size.AspectRatio` | f32 | 0..40 |
| `BitmapParticles[].Size.Size` | f32 | 0..360 |
| `BitmapParticles[].Size.Variation` | f32 | 0..10 |
| `BitmapParticles[].Size.OverLife` | list<8B: f32 f32> | 0..12; 0..400 |
| `BitmapParticles[].Velocity` | struct |  |
| `BitmapParticles[].Velocity.SpeedDirection` | f32[3] | -1..1; -1..1; -1..1 |
| `BitmapParticles[].Velocity.Velocity` | f32 | 0..25 |
| `BitmapParticles[].Velocity.Variation` | f32 | 0..10 |
| `BitmapParticles[].Velocity.OverLife` | list<8B: f32 f32> | 0..1; 0..60 |
| `BitmapParticles[].Velocity.Drag` | f32 | 0..2 *(262/3876)* |
| `BitmapParticles[].Weight` | struct |  |
| `BitmapParticles[].Weight.Weight` | f32 | -1000..22 |
| `BitmapParticles[].Weight.Variation` | f32 | 0..5 |
| `BitmapParticles[].Weight.OverLife` | list<8B: f32 f32> | 0..1; -1.7..13 |
| `BitmapParticles[].Opacity` | struct |  |
| `BitmapParticles[].Opacity.Opacity` | f32 | -0.2..20 *(3875/3876)* |
| `BitmapParticles[].Opacity.Variation` | f32 | 0..7 *(3875/3876)* |
| `BitmapParticles[].Opacity.OverLife` | list<8B: f32 f32> | 0..1; 0..2 *(3875/3876)* |
| `BitmapParticles[].Opacity.OverGeneratorLife` | list<8B: f32 f32> | 0..2; 0,0.5,1 *(262/3876)* |
| `BitmapParticles[].Spin` | struct |  |
| `BitmapParticles[].Spin.InitialRot` | f32[3] | -90,0,90; 0,90; -90..180 |
| `BitmapParticles[].Spin.SpinAxis` | f32[3] | 0,1; 0,1; 0,1,2 |
| `BitmapParticles[].Spin.SpinAngle` | f32 | -200..180 |
| `BitmapParticles[].Spin.Variation` | f32 | 0..1440 |
| `BitmapParticles[].Spin.OverLife` | list<8B: f32 f32> | 0..1; -2.8..20 |
| `BitmapParticles[].Color` | list<8B: f32 rgba> | 0..1; 80808000,81818100,82828200 |
| `BitmapParticles[].RandomMotion` | struct |  |
| `BitmapParticles[].RandomMotion.RandomInterval` | f32[2] | 0..0.1; 0..3 |
| `BitmapParticles[].RandomMotion.Dispersion` | f32[2] | 0..10; 0..3 |
| `BitmapParticles[].RandomMotion.Renormalize` | bool | true 0 / 3876 |
| `BitmapParticles[].WindCoef` | f32 | 0..2.5 |
| `BitmapParticles[].InertiaCoef` | f32 | -0.8..1 |
| `BitmapParticles[].GlobalColorScale` | rgba | be99999a,00000000,3d4ccccd |
| `BitmapParticles[].GlobalColorFactor` | rgba | bf800000,c0400000,00000000 *(3846/3876)* |
| `BitmapParticles[].TimeToStart` | f32[2] | 0..1; 0,1 *(262/3876)* |
| `BitmapParticles[].GlobalWindCoef` | f32 | 0..2.5 *(262/3876)* |
| `ObjectParticles` | array |  |
| `ObjectParticles[].Name` | char[16] / string | NUL-padded text; e.g. `$Oil_smoke`, `$Object03`, `$Oil_flame` / e.g. `Ambient_Light` |
| `ObjectParticles[].Report` | bool | true 0 / 396 |
| `ObjectParticles[].Object` | id (8) | link; zero in 0 of 396 |
| `ObjectParticles[].Alignement` | i32 | 0..3 |
| `ObjectParticles[].Direction` | 0 f32 0 | 0; 0,1; 0 |
| `ObjectParticles[].MaxParticles` | i32 | 0..200 |
| `ObjectParticles[].Life` | f32[2] | 0..900; 0,1 |
| `ObjectParticles[].Creation` | struct |  |
| `ObjectParticles[].Creation.Rate` | f32 | 0..250 |
| `ObjectParticles[].Creation.Variation` | f32 | 0..3 |
| `ObjectParticles[].Creation.OverLife` | list<8B: f32 f32> | -0.3..1; 0..5 |
| `ObjectParticles[].Velocity` | struct |  |
| `ObjectParticles[].Velocity.SpeedDirection` | 0 f32 f32 | 0; 0,0.25,1; 0,1 |
| `ObjectParticles[].Velocity.Velocity` | f32 | 0..50 |
| `ObjectParticles[].Velocity.Variation` | f32 | 0..10 |
| `ObjectParticles[].Velocity.OverLife` | list<8B: f32 f32> | 0..1; 0..3 |
| `ObjectParticles[].Velocity.Drag` | i32 (always 0) | 0 *(1/396)* |
| `ObjectParticles[].Weight` | struct |  |
| `ObjectParticles[].Weight.Weight` | f32 | -20..80 |
| `ObjectParticles[].Weight.Variation` | f32 | 0..0.2 |
| `ObjectParticles[].Weight.OverLife` | list<8B: f32 f32> | 0..1; 0..3 |
| `ObjectParticles[].Spin` | struct |  |
| `ObjectParticles[].Spin.InitialRot` | 0 f32 0 | 0; 0,195; 0 |
| `ObjectParticles[].Spin.SpinAxis` | f32 0 f32 | 0,1; 0; 0,1 |
| `ObjectParticles[].Spin.SpinAngle` | f32 | 0,360 |
| `ObjectParticles[].Spin.Variation` | f32 | 0..7000 |
| `ObjectParticles[].Spin.OverLife` | list<8B: f32 f32> | 0,0.5,1; 0,1,20 |
| `ObjectParticles[].WindCoef` | f32 | 0,1 |
| `ObjectParticles[].InertiaCoef` | f32 | 0..1.2 |
| `SphereRadius` | f32 | 0,2,10 *(21/2501)* |
| `NoActionMatureOutOfFrustum` | bool | true 22 / 469 *(469/2501)* |
| `GlobalScaleFar` | struct |  *(469/2501)* |
| `GlobalScaleFar.Distance` | f32 | 0..1000 |
| `GlobalScaleFar.DensityScale` | f32 | 0..1 |
| `GlobalScaleFar.OpacityScale` | f32 | 0,0.3,1 |
| `DepthTestBias` | i32 (always 0) | 0 *(112/2501)* |
| `UseInteriorStencilTest` | bool | true 32 / 112 *(112/2501)* |
| `TimeToStart` | f32[2] | 0..2.5; 0..1 *(112/2501)* |

#### `Rain`

`RandomWind`, `DropsNumber`, `FallSpeed`, `RainIntensityChangeSpeed`, sizes, `HeadColor`, `HeadAlpha`, `TailColor`, `TailAlpha`.

3 bodies.

| Property | Type | Values |
|---|---|---|
| `RandomWind` | struct |  |
| `RandomWind.ChangeTimeMin` | f32 | 0,2,3 |
| `RandomWind.ChangeTimeMax` | f32 | 0,5 |
| `RandomWind.RandomWindSpeedMax` | f32 | 0,0.005,0.01 |
| `RandomWind.RandomWindSpeedVariationSpeed` | f32 | 0,0.005,0.007 |
| `RandomWind.RandomWindHeadingVariationSpeed` | f32 | 0,0.005,0.007 |
| `DropsNumber` | i32 | 0,2000 |
| `FallSpeed` | f32 | 0,0.6,0.7 |
| `RainIntensityChangeSpeed` | f32 | 0,0.01,0.017 |
| `MinSize` | f32 | 0,0.02,0.03 |
| `MaxSize` | f32 | 0,0.04,0.08 |
| `HeadColor` | rgba | a9c9e200,51515100 |
| `HeadAlpha` | f32 | 0..0.25 |
| `TailColor` | rgba | d2dde100,49494900 |
| `TailAlpha` | f32 | 0,0.12 |

#### `RandomGenericAxisRotation`

Min/Max rotation speed and delay, `RotationInertia`, `Angles`, `Axe` (OAE, 1 body).

1 bodies.

| Property | Type | Values |
|---|---|---|
| `MinimumRotationSpeed` | f32 | 0,130 |
| `MaximumRotationSpeed` | f32 | 0,160 |
| `MinimumRotationDelay` | f32 | 0,5 |
| `MaximumRotationDelay` | f32 | 0,15 |
| `RotationInertia` | f32 | 0,0.1 |
| `Angles` | struct |  |
| `Angles.Min` | i32 (always 0) | 0 |
| `Angles.Max` | f32 | 0,359 |
| `Axe` | i32 | 0,1 |

#### `RayTracedHalo`

`Halo` bool.

984 bodies.

| Property | Type | Values |
|---|---|---|
| `Halo` | bool | true 238 / 984 |

#### `RestrictedRotation`

`Azimunth` and `Elevation` Min/Max, `Tight`, `Targetable`.

30 bodies.

| Property | Type | Values |
|---|---|---|
| `Azimunth` | struct |  |
| `Azimunth.Min` | f32 | -180,-30,0 |
| `Azimunth.Max` | f32 | 0,30,180 |
| `Elevation` | struct |  |
| `Elevation.Min` | f32 | -90..0 |
| `Elevation.Max` | f32 | 0..90 |
| `Tight` | bool | true 20 / 30 |
| `Targetable` | bool | true 9 / 30 |

#### `RotSpring`

`Spring.Elasticity`, `Spring.Friction`, `Target_point`.

11 bodies.

| Property | Type | Values |
|---|---|---|
| `Spring` | struct |  |
| `Spring.Elasticity` | f32 | 0,20 |
| `Spring.Friction` | f32 | 0,10 |
| `Target_point` | f32[3] | -0.025,0; -0.05,0; 0..0.17 |

#### `ScalableParticleEffect`

`EmissionArea`, `GlobalScale`, `MoveTo`, `Scale`.

26 bodies.

| Property | Type | Values |
|---|---|---|
| `EmissionArea` | f32[2] | 0..1; 0..45 |
| `GlobalScale` | struct |  |
| `GlobalScale.LifeScale` | f32 | 0..4 |
| `GlobalScale.DensityScale` | f32 | 0..2 |
| `GlobalScale.VelocityScale` | f32 | 0..8 |
| `GlobalScale.WeightScale` | f32 | 0..1 |
| `GlobalScale.SizeScale` | f32 | 0..4 |
| `GlobalScale.SpinScale` | f32 | 0..1.2 |
| `MoveTo` | id (8) | link; zero in 24 of 26 |
| `Scale` | f32 | 0,1 |

#### `SearchLightEffect`

`Angle`, `Color`, `Range`, `Atenuation.A/B`, `HaloSize`.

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

#### `SensorData`

`SensorType` (0..4), ranges, heights, `SweepPeriod`, `SweepArc`, `ProbInsideArc`, `Revolving`, `SkipSweep`, `Bearing[]`, `Elevation[]`; ranges up to 35000.

78 bodies.

| Property | Type | Values |
|---|---|---|
| `SensorType` | i32 | 0..4 |
| `PreciseRange` | f32 | 0..35000 |
| `MaxRange` | f32 | 0..35000 |
| `MinHeight` | f32 | -300,0 |
| `MaxHeight` | f32 | 0,15000 |
| `MinSensorHeight` | f32 | -500,0,1 |
| `MaxSensorHeight` | f32 | -9..25000 |
| `Surface` | f32 | 0..150 |
| `RPMDetLevel` | f32 | 0,0.25 |
| `SweepPeriod` | f32 | 0..40 |
| `SweepArc` | f32 | 0..16 |
| `ProbInsideArc` | f32 | 0,0.95,10 |
| `Revolving` | bool | true 10 / 78 |
| `SkipSweep` | bool | true 76 / 78 |
| `Bearing` | array |  |
| `Bearing[].BearingMin` | f32 | 0..340 |
| `Bearing[].BearingMax` | f32 | 0..360 |
| `Elevation` | array |  |
| `Elevation[].ElevationMin` | i32 (always 0) | 0 |
| `Elevation[].ElevationMax` | f32 | 0,180,360 |

#### `ShellCounter`

No properties.

252 bodies.

| Property | Type | Values |
|---|---|---|


#### `ShocksCollision`

`CElasticPendulum`, `Coef`.

15 bodies.

| Property | Type | Values |
|---|---|---|
| `CElasticPendulum` | struct |  |
| `CElasticPendulum.Elasticity` | f32 | 0..50 |
| `CElasticPendulum.Dumper` | f32 | 0..1 |
| `CElasticPendulum.MaxAngle` | f32 | 0,15,45 |
| `Coef` | f32 | 0,0.03,0.2 |

#### `Sky`

No properties.

9 bodies.

| Property | Type | Values |
|---|---|---|


#### `SonarSound`

No properties (30 bodies incl. `.dat`).

30 bodies.

| Property | Type | Values |
|---|---|---|


#### `SpecularMask`

No properties; targets materials.

346 bodies.

| Property | Type | Values |
|---|---|---|


#### `Speech`

`BaseFolder` (speech folder path).

39 bodies.

| Property | Type | Values |
|---|---|---|
| `BaseFolder` | string | e.g. `Data/Sound/Speech/` |

#### `SphericalMove`

Embedded `FreeMove` struct.

7 bodies.

| Property | Type | Values |
|---|---|---|
| `FreeMove` | struct |  |
| `FreeMove.MoveSpeed` | f32 | 0,3 |
| `FreeMove.MoveInertia` | f32 | 0,0.05 |
| `FreeMove.MoveRun` | f32 | 0,7 |
| `FreeMove.RotationSpeed` | f32 | 0,120 |
| `FreeMove.RotationInertia` | f32 | 0,0.2 |
| `FreeMove.RotationRun` | f32 | 0,2 |
| `FreeMove.InclAngle` | i32 (always 0) | 0 |
| `FreeMove.InclInertia` | i32 (always 0) | 0 |
| `FreeMove.MaxAngle` | f32 | 0,90 |
| `FreeMove.MaxHeight` | f32 | 0,10000 |

#### `StateMachineCtl`

`GraphName` (state-machine graph name), `ShowDebug`, `DebugDefault`.

849 bodies.

| Property | Type | Values |
|---|---|---|
| `GraphName` | string | e.g. `POSWatchR`, `POSWatch`, `UzoOfficerR` |
| `ShowDebug` | i32 (always 0) | 0 |
| `DebugDefault` | bool | true 0 / 849 |

#### `StaticObject`

`SquareLength` (optional); revision 1000 in 149 of 165.

165 bodies.

| Property | Type | Values |
|---|---|---|
| `SquareLength` | f32 | 0,20,200 *(159/165)* |

#### `SubFolow`

`Y` (0.7).

3 bodies.

| Property | Type | Values |
|---|---|---|
| `Y` | f32 | 0,0.7 |

#### `SynchroMesh`

No properties.

139 bodies.

| Property | Type | Values |
|---|---|---|


#### `TerrainCollider`

`Radius`.

7 bodies.

| Property | Type | Values |
|---|---|---|
| `Radius` | f32 | -0.09,0,0.1 |

#### `TrailParticleGenerator`

Variant of `ParticleGenerator` with `LinkToEmitor`, `UTiles`, `VTiles`, `RenderOnlyInReflection` (4 mod bodies).

4 bodies.

| Property | Type | Values |
|---|---|---|
| `EmissionArea` | zero[2] | 0; 0 |
| `LifeTime` | i32 (always 0) | 0 |
| `NoDeleteChildren` | bool | true 0 / 4 |
| `RunMode` | i32 | 0,2 |
| `Transparent` | bool | true 4 / 4 |
| `DepthBias` | i32 (always 0) | 0 |
| `Wind` | struct |  |
| `Wind.LocalWind` | zero[3] | 0; 0; 0 |
| `Wind.GlobalWind` | zero[3] | 0; 0; 0 |
| `GlobalScale` | struct |  |
| `GlobalScale.Distance` | f32 | 0,10 |
| `GlobalScale.LifeScale` | f32 | 0,1 |
| `GlobalScale.DensityScale` | f32 | 0,1 |
| `GlobalScale.VelocityScale` | f32 | 0,1 |
| `GlobalScale.WeightScale` | f32 | 0,1 |
| `GlobalScale.SizeScale` | f32 | 0,1 |
| `GlobalScale.OpacityScale` | f32 | 0,1 |
| `GlobalScaleFar` | struct |  |
| `GlobalScaleFar.Distance` | f32 | 0,700 |
| `GlobalScaleFar.DensityScale` | f32 | 0,0.33 |
| `GlobalScaleFar.OpacityScale` | f32 | 0,1 |
| `BitmapParticles` | array |  |
| `BitmapParticles[].Name` | char[16] | NUL-padded text; e.g.  |
| `BitmapParticles[].Report` | bool | true 0 / 4 |
| `BitmapParticles[].Blending` | i32 | 0,1 |
| `BitmapParticles[].DepthWrite` | bool | true 0 / 4 |
| `BitmapParticles[].DepthTest` | bool | true 4 / 4 |
| `BitmapParticles[].Alignement` | i32 (always 0) | 0 |
| `BitmapParticles[].Direction` | 0 f32 0 | 0; 0,1; 0 |
| `BitmapParticles[].RefPoint` | f32[2] | 0,0.5; 0,0.5 |
| `BitmapParticles[].LocalMovement` | bool | true 0 / 4 |
| `BitmapParticles[].SequenceParameters` | struct |  |
| `BitmapParticles[].SequenceParameters.Run` | i32 (always 0) | 0 |
| `BitmapParticles[].SequenceParameters.StartFrame` | i32 (always 0) | 0 |
| `BitmapParticles[].SequenceParameters.Forward` | bool | true 4 / 4 |
| `BitmapParticles[].SequenceParameters.Frames` | i32 | 0,1 |
| `BitmapParticles[].SequenceParameters.XTiles` | i32 | 0,1 |
| `BitmapParticles[].SequenceParameters.YTiles` | i32 | 0,1 |
| `BitmapParticles[].SequenceParameters.FPS` | f32 | 0,10 |
| `BitmapParticles[].Material` | id (8) | link; zero in 0 of 4 |
| `BitmapParticles[].MaxParticles` | i32 | 0,20 |
| `BitmapParticles[].TimeToStart` | i32 (always 0) | 0 |
| `BitmapParticles[].Life` | f32 0 | 0,0.02,0.1; 0 |
| `BitmapParticles[].Creation` | struct |  |
| `BitmapParticles[].Creation.Rate` | f32 | 0,10 |
| `BitmapParticles[].Creation.Variation` | i32 (always 0) | 0 |
| `BitmapParticles[].Creation.OverLife` | list<8B: f32 f32> | 0,1; 0,1 |
| `BitmapParticles[].Size` | struct |  |
| `BitmapParticles[].Size.AspectRatio` | f32 | 0,1 |
| `BitmapParticles[].Size.Size` | f32 | 0..0.06 |
| `BitmapParticles[].Size.Variation` | i32 (always 0) | 0 |
| `BitmapParticles[].Size.OverLife` | list<8B: f32 f32> | 0,0.2,1; 0,1 |
| `BitmapParticles[].Velocity` | struct |  |
| `BitmapParticles[].Velocity.SpeedDirection` | 0 f32 0 | 0; 0,1; 0 |
| `BitmapParticles[].Velocity.Velocity` | i32 (always 0) | 0 |
| `BitmapParticles[].Velocity.Variation` | i32 (always 0) | 0 |
| `BitmapParticles[].Velocity.OverLife` | list<8B: f32 f32> | 0,1; 0,1 |
| `BitmapParticles[].Weight` | struct |  |
| `BitmapParticles[].Weight.Weight` | i32 (always 0) | 0 |
| `BitmapParticles[].Weight.Variation` | i32 (always 0) | 0 |
| `BitmapParticles[].Weight.OverLife` | list<8B: f32 f32> | 0,1; 0,1 |
| `BitmapParticles[].Opacity` | struct |  |
| `BitmapParticles[].Opacity.Opacity` | f32 | 0,0.1,0.2 |
| `BitmapParticles[].Opacity.Variation` | i32 (always 0) | 0 |
| `BitmapParticles[].Opacity.OverLife` | list<8B: f32 f32> | 0..1; 0,1 |
| `BitmapParticles[].Color` | list<8B: f32 rgba> | 0..1; c6e2ff00,ff804000,ffff8000 |
| `BitmapParticles[].RandomMotion` | struct |  |
| `BitmapParticles[].RandomMotion.RandomInterval` | zero[2] | 0; 0 |
| `BitmapParticles[].RandomMotion.Dispersion` | zero[2] | 0; 0 |
| `BitmapParticles[].RandomMotion.Renormalize` | bool | true 0 / 4 |
| `BitmapParticles[].WindCoef` | f32 | 0,1 |
| `BitmapParticles[].InertiaCoef` | i32 (always 0) | 0 |
| `BitmapParticles[].GlobalColorScale` | rgba | 3e4ccccd,3e99999a |
| `BitmapParticles[].GlobalColorFactor` | i32 (always 0) | 0 |
| `BitmapParticles[].LinkToEmitor` | bool | true 4 / 4 |
| `BitmapParticles[].UTiles` | f32 | 0,1 |
| `BitmapParticles[].VTiles` | f32 | 0,1 |
| `NoActionMatureOutOfFrustum` | bool | true 0 / 4 |
| `RenderOnlyInReflection` | bool | true 0 / 4 |

#### `UnderWaterFloatingObject`

No properties.

3 bodies.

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

#### `UrbanismData`

`UrbanismPercentageIntervalMin/Max`, `SinkValueMin/Max` (OAE).

20 bodies.

| Property | Type | Values |
|---|---|---|
| `UrbanismPercentageIntervalMin` | f32 | 0,2,5 |
| `UrbanismPercentageIntervalMax` | f32 | 0,100 |
| `SinkValueMin` | i32 (always 0) | 0 |
| `SinkValueMax` | i32 (always 0) | 0 |

#### `VisibleUnderWater`

`Under` bool (897 of 3964 true).

3964 bodies.

| Property | Type | Values |
|---|---|---|
| `Under` | bool | true 897 / 3964 |

#### `WatchMan`

`LeftLimit`, `RightLimit`, `IniAngle`, `RotSpeed`, `Active` (always true).

618 bodies.

| Property | Type | Values |
|---|---|---|
| `LeftLimit` | f32 | -55..270 |
| `RightLimit` | f32 | 0..360 |
| `IniAngle` | f32 | 0..300 |
| `RotSpeed` | f32 | -2..15 |
| `Active` | bool | true 618 / 618 |

#### `WaterInteraction`

`StopAllParticles`, `CreateObject` (effect node link; 3572 of 4161 resolve), `WorldLink`, `Depth`, `DeleteMe`.

4161 bodies.

| Property | Type | Values |
|---|---|---|
| `StopAllParticles` | bool | true 3587 / 4161 |
| `CreateObject` | id (8) | link (effect node; 3572 of 4161 resolve) |
| `WorldLink` | bool | true 557 / 4161 |
| `Depth` | f32 | -10.09..0.15 |
| `DeleteMe` | bool | true 576 / 4161 |

#### `WaterReflection`

`ClipHeight`, `Reflection`, `Refraction` (u8 0/1/2: 7891/124/1), `FrustumTest`, `MinVisDim`, `MaxVisDim`, optional `MaxVisDistance`. Most frequent class (8016 bodies).

8016 bodies.

| Property | Type | Values |
|---|---|---|
| `ClipHeight` | f32 | -1046478848..16777216 |
| `Reflection` | bool | true 3839 / 8016 |
| `Refraction` | u8 | values 0,1,2 |
| `FrustumTest` | bool | true 7011 / 8016 |
| `MinVisDim` | f32 | 0..3 *(7950/8016)* |
| `MaxVisDim` | f32 | 0..14 *(7950/8016)* |
| `MaxVisDistance` | f32 | 0..1500 *(3170/8016)* |

#### `WaterSurfaceTransition`

`Diving`, `UsePreciseWaterHeight`, `Depth` (mods).

62 bodies.

| Property | Type | Values |
|---|---|---|
| `Diving` | bool | true 14 / 62 |
| `UsePreciseWaterHeight` | bool | true 51 / 62 |
| `Depth` | i32 (always 0) | 0 |

#### `obj_Sensor`

Older flat form of `SensorData`.

138 bodies.

| Property | Type | Values |
|---|---|---|
| `Type` | i32 | 0..3 |
| `MinRange` | f32 | 0..200 |
| `MaxRange` | f32 | 0..35000 |
| `MinHeight` | f32 | -300..1 |
| `MaxHeight` | f32 | -10..25000 |
| `MinBearing` | f32 | 0,0.06,15 |
| `MaxBearing` | f32 | 0..180 |
| `MinElevation` | f32 | 0..90 |
| `MaxElevation` | f32 | 0..180 |
| `MinSurface` | f32 | 0..1.5 |
| `Sensitivity` | f32 | 0..0.1 |


## Stock vs OAE vs GWX

Stock has 93 classes in `.dat`; OAE 127 and GWX 124 (mods add `WaterSurfaceTransition`, `UnifiedRenderControler`,
`UrbanismData`, `CityLightsR`, weapon/ammo classes in GWX `.dat`, `TrailParticleGenerator`, ...). Counts of the busiest classes
grow strongly in mods (`WaterReflection` 803 -> 4641 / 2569, `WaterInteraction` 71 -> 1744 / 2200). The grammar is identical.

## Open questions

(Answered, OpenSH reader 2026-12-12: the particle library's `BitmapParticles[].Material` ids
resolve to material records in the library's material file `data/Library/Materials.dat`,
whose texture names are the particle sprites; `opensh-viewer/tests/it/real_sink.rs` lists them.)

- `StateMachineClass` layout; the exact meaning of the `LipsSyncMng` shape indices.
- Meaning of most numeric parameters (marked Likely or Unknown per class); units are only confirmed where a cfg or manual value matched.
- Colour byte order (`0xRRGGBBAA` is inferred).
- Whether the class-revision subtypes 1000/1001 add anything beyond `ParticleGenerator`'s three properties.
- Four malformed mod `ParticleGenerator` bodies: whether the original reader tolerates them.
- Lip-sync key order: (shape, time) after a `u32 0`, or (time, shape) pairs from time 0 (both fit the bytes).
- What the scalar tracks (kind 0, on light nodes) animate; the flag byte 0x02.
- Whether the original tolerates the mod bodies with broken framing (`FastParticleGenerator` `L1`, the truncated `wpn_Cannon`)
  and which of the two `Focusable3DObj` data records it uses.
