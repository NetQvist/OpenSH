# Controller classes and property-tree schemas (type 10 / type 6 records)

| | |
|-|-|
| **Status** | Grammar and framing Confirmed. Per-class schemas Confirmed structurally (stock 100% of property-tree bodies parse); value meanings Likely or Unknown as marked per class. |
| **Provenance** | Byte inspection (2026-12-11) of every `.dat .sim .zon .dsd .val .cam .anm` in `assets/{stock,oae,gwx}/data` with throw-away Python (kept under `tools/local/analysis/controllers/`, gitignored). Schemas were inferred from the data of all three sets, then every body was re-parsed strictly with them. Cross-checks against `.cfg`, `.sdl` and `*_menu.txt` are cited per class. |
| **Files** | 180126 type-6 bodies over all sets ; 74184 are property trees of 159 classes, the rest are `LipsSyncMng` (87438), animation tracks/`AnimationObject` and `StateMachineClass`. Home extensions: [../sim/README.md](../sim/README.md), [../zon.md](../zon.md), [../dsd.md](../dsd.md), [../val.md](../val.md), [../cam.md](../cam.md), [../anm.md](../anm.md); this note holds the `.dat` classes. |
| **OpenSH parser** | headers and raw bodies in `opensh-formats::scene`; typed bodies in `opensh-formats::controllers` (`decode`): property trees driven by the schemas below (transcribed in `controllers/schema_table.rs`), lip-sync, `AnimationObject` and track bodies; real-data test `tests/it/real_controllers.rs` (see "OpenSH reader check"). Consumers: `opensh-assets::anim` (`AnimationObject`, tracks, `ExtAnimCtl` binding; [../anm.md](../anm.md)) |

The record framing, ids and the type-10 header / type-6 data pairing are in [../dat/README.md](../dat/README.md). This note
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
  A reader therefore needs the per-class schema (the `dat-*.md` files here and each extension's note). Decision aids used here: a value is a *struct* if it splits exactly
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
table): `LipsSyncMng` (29155 stock bodies, all in `.dat`), `AnimationObject` and the animation tracks (../anm.md),
`StateMachineClass` (stock 22, OAE 72, GWX 53), 1 GWX `.sim` body and 2 OAE bodies with a mismatching class header.
The schemas are derived from the same data they are checked against, so the claim is structural: no property or leaf of any
tree is ambiguous once the schema is known, and nothing was left over. Optional-property presence is shown as `(a/b)`.

## Non-tree bodies

- **`LipsSyncMng`** (type-10 target 0; 29155 / 29128 / 29155 bodies in stock/OAE/GWX, several per controller): after the 16
  common bytes: `name\0` (phrase or phoneme-track name, e.g. `sil`), `u32 0`, then k pairs (`i32 shape`, `f32 time`) and one
  final `i32 shape`. Shape is -1 or 1..8 (a mouth-shape index; 8 is the last/rest value in the samples, Likely), time is
  non-decreasing. Verified 29155/29155 stock (and all mod bodies).
- **`AnimationObject`** and the keyframe tracks: [../anm.md](../anm.md).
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
  [../anm.md](../anm.md). These three classes are not in the catalogue ([catalogue.md](catalogue.md)).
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
OAE `.sim` `wpn_Cannon` body (an aircraft's ventral turret) has `L0` = length − 2 and `L1` = `L0` − 4: both declare two bytes
more than the chunk holds, while its property records fill the chunk exactly (a byte scan of every type-6 body of the three
sets finds no other total past its chunk). The reader bounds a total up to two bytes over by the chunk when the records fit it,
with one `BadFraming` diagnostic at offset 0 (declared and present length); a larger overrun or records that do not fit are
still not decoded (test `real_controllers_aircraft_gun_blocks_decode`).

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

## Stock vs OAE vs GWX

Stock has 93 classes in `.dat`; OAE 127 and GWX 124 (mods add `WaterSurfaceTransition`, `UnifiedRenderControler`,
`UrbanismData`, `CityLightsR`, weapon/ammo classes in GWX `.dat`, `TrailParticleGenerator`, ...). Counts of the busiest classes
grow strongly in mods (`WaterReflection` 803 -> 4641 / 2569, `WaterInteraction` 71 -> 1744 / 2200). The grammar is identical.

## Open questions

(Answered, OpenSH reader 2026-12-12: the particle library's `BitmapParticles[].Material` ids
resolve to material records in the library's material file `data/Library/Materials.dat`,
whose texture names are the particle sprites; `opensh-viewer/tests/it/real_sink.rs` lists them.)

- `StateMachineClass` layout; the exact meaning of the `LipsSyncMng` shape indices.
- Meaning of most numeric parameters (marked Likely or Unknown per class); units are only confirmed where a cfg value matched.
- Colour byte order (`0xRRGGBBAA` is inferred).
- Whether the class-revision subtypes 1000/1001 add anything beyond `ParticleGenerator`'s three properties.
- Four malformed mod `ParticleGenerator` bodies: whether a reader can tolerate them.
- Lip-sync key order: (shape, time) after a `u32 0`, or (time, shape) pairs from time 0 (both fit the bytes).
- What the scalar tracks (kind 0, on light nodes) animate; the flag byte 0x02.
- Whether a reader can tolerate the mod bodies with broken framing (`FastParticleGenerator` `L1`; the overlong `wpn_Cannon` is
  read bounded by its chunk) and which of the two `Focusable3DObj` data records is used.
