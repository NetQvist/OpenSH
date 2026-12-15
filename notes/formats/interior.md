# Interior rooms — how the `.dat`/`.sim`/`.cam` of a room and the camera library fit together

| | |
|-|-|
| **Status** | Container and records Confirmed (parsed); meanings Likely or Unknown as marked; the main views and the needle motion Confirmed against observation |
| **Provenance** | Byte inspection of `data/Interior/*/` and `data/Library/Cameras.dat` in `assets/{stock,oae,gwx}` through the OpenSH parsers (survey tests `real_interior_survey`, `real_interior_light_map_uvs`, 2026-12-12); renders of every room compared with screenshots of the command room (forward view, second spot) and the radio room observed by an agent playing the original stock game (2026-12-12), and with `notes/observed/presentation/interior.md`. No community documentation. |
| **Files** | `data/Interior/<folder><type>/<folder><type>_{CR,CT,RR}.{dat,sim,cam}` (+ `.dsd` for CR) for types 2, 7, 9, 21; `data/Library/Cameras.dat`. Catalogue: [notes/content/presentation/interior-and-crew.md](../content/presentation/interior-and-crew.md). |
| **OpenSH parser** | `opensh-assets::interior` (loading), `opensh-render::interior` (drawing) |

Containers, nodes and controller trees: [dat/README.md](dat/README.md), [controllers/README.md](controllers/README.md),
[sim/README.md](sim/README.md), [cam.md](cam.md).

## Rooms
| Room | Suffix | Stock | OAE | GWX |
|------|--------|-------|-----|-----|
| Command room | `CR` | 2, 7, 9, 21 | 2, 7, 9, 21 | 2, 7, 9, 21 |
| Conning tower | `CT` | 2, 7, 9, 21 | 2, 7, 9, 21 | 2, 7, 9, 21 |
| Radio room | `RR` | 7, 9, 21 (type 2 has it inside the CR) | 21 (types 7 and 9: files empty, the radio room is part of the CR) | 21 (type 7: a model with an empty `.cam`; types 7 and 9 carry it in the CR) |

Sizes (stock type 7): CR 322 nodes, 189 drawn parts, 262k triangles, 41 materials; CT 99
parts, 110k triangles; RR 109 parts, 180k triangles. The mods' merged CR of types 7 and 9
reach 500+ parts and 550k–620k triangles; GWX type 2 CR 780k.

The rooms are modelled far from the original's origin (the type-7 CR about 50 m along the
boat axis): each room is a piece of the whole boat placed where it sits in the hull
(Likely). OpenSH moves the room's main eye to the origin.

## Room node
The root (`COMMAND ROOM`, ...) is a room box. Its `FogParameters` tree (Confirmed fields,
units Likely metres): CR near −2, far 10, colour `#333a3c`; CT 0/3; RR 0/8; OAE far 33–50.

## Light
One light node per room (`AmbientLightCR/CT/RR`, kind 0 = ambient; intensity 1.0 stock,
0.4 OAE CR) with `InteriorLight`: `DayLightColor` and `NightLightColor` (stock `#b4b4b4`
and `#be291e`, red; OAE night `#5a5a5a`, OAE RR day `#828282`, night `#2d2d2d`). Merged
mod rooms have one per merged room; the first belongs to the CR. `LightEffect` holds flicker
patterns: `Categories`, arrays of (`Value`, `Time`) steps (7 patterns in every room; levels
around 0.1–2, durations in seconds, Likely). Everything else is baked: the materials carry a
`selfillu` light map (`LM01`–`LM04`) on texture channel 2.

How the original shows them (fitted to screenshots, Likely): texture × light map at a fixed
brightness, then the room fog from near to far in its stored colour
([../observed/presentation/interior-look.md](../observed/presentation/interior-look.md)).

Lamps: `Halo_01..` (with `RayTracedHalo`, `ParticleGenerator`, `LookAt`, `Fog`; a glow
effect, not drawn as a mesh) mark where lamps are; `Halo_m_01..` are small quads with
`LookAt` (glows that turn to the eye); `sticlelampi`/`Sticle_lampi_*` are the untextured
white lamp glass. `Bec_*` indicator bulbs have `SelfColor` ([controllers/state-materials.md](controllers/state-materials.md)).

The glow (bytes of the stock command room's `Halo_*` generators, 2026-12-15; the packs'
alike with other opacities): `RayTracedHalo` `Halo` true; a `ParticleGenerator` of three
additive bitmaps with `LocalMovement` and `DepthTest` false, all `$mat_int_halo` (a material
of `data/Library/Materials.dat`; its `int_halo.tga` 256² 24-bit grey, a radial glow with
centre 192 falling off roughly exponentially), sizes 4, 1 and 0.3 with `SizeScale` 0.038
(1.52, 0.38 and 0.11 m in the 10 m model unit, *Likely*), opacities like 0.65, 1.3 and 2.5,
colours `ffc291`, `ffffdd`, `ffffff`. *Our reading*: three nested glows on the lamp, the
warm wide one outside, a white core; OpenSH draws one sprite each, the grey as coverage
(`documentation/rendering/interiors.md`). The rooms' own geometry is in the same 10 m unit
(the command room's height ±0.26 units).

## Materials
Texture flags (dat/README.md): bit 0 = the texture has alpha; bits 8–11 a blend field. Interior glass
(`Geamuri_M`, `BRk_GLASS`) has `0x8539` (alpha, field 5), halos `0x891D` (field 9); light-mapped
opaque walls `0x821C` (field 2). OpenSH blends fields 5 and 9 when the texture has alpha
(Likely).

Light maps are atlases: `LM04` (shared by the walls, fittings and the hanging food) is a
mosaic of small baked patches on black, and each mesh's channel-2 UVs pick one patch (the
stock type-7 sausages use about 3×2 texels of the 256×256 map). Some meshes have a light-mapped
material but no UV channel matching the map's (survey test `real_interior_light_map_uvs`,
2026-12-12; Confirmed from the bytes):

| Set | Rooms and parts without the map's channel |
|-----|-------------------------------------------|
| Stock | every CT (8 submeshes, the `druck_DECK` gauges), the RR of types 7, 9, 21 (3, the cipher machine's rotors `dr7_lm1`), type-9 CR (13: clock, telegraph and depth-gauge parts, `m1`/`m2`; three of them carry only channel 4), type-21 CR (2, the telegraph handles) |
| OAE | as stock, plus the type-7 CR's 31 added hanging food parts `salam_intreg_V01..` (material `food_lm4`) and a few added fittings (38 submeshes in that room) |
| GWX | as stock, plus added fittings in the type-7 CR (a hatch handle, a gauge bezel, needles; 13 submeshes) and a crate in the type-2 CR |

Texture sizes (stock type-7 CR, Confirmed from the bytes): the `.dat` embeds its textures
and light maps (`int_7`, `druck_7`, `uzat_7command`, `detalii_7`, `cadrane2`, `LM01`–`LM04`, ...)
once each at 512×512 (payload 786 476 bytes), and other materials name the same files
without embedding them; `data/Textures/TLowRes/tex/` holds 256×256 copies under the same
names (196 652 bytes). By the lookup order of [dat/records.md](dat/records.md) those other
materials would get the 256×256 copies; OpenSH takes the file's own 512×512 copy before
the low-res folder (which copy the original uses is Unknown).

Sampling the atlas with the base UVs instead spreads dozens of unrelated patches over the
part: dark noise with bright specks (the OAE food in OpenSH before the fix, 2026-12-12).
OpenSH lights such parts with the material's mean light-map level where the file's other
meshes place it (the stock-placed `food_lm4` food: about 0.14 linear), else the map's mean over
its lit texels; most of them are moving needles and handles anyway. What the original does
with them is Unknown.

The mods' rooms add helper meshes that are not drawn: `Dummy_Pick_*`, `Proxy_*` (untextured
pure green, material `normal`).

## Dials (`.sim`, controller `Dial`)
Target = the moving node: its origin is the pivot, the needle lies in the node's local YZ
plane and turns about local X. `Display` 0 turns by `DispVal` degrees, 1 slides along
original local Z by `DispVal` units (level columns `NIVEL_01/02`, the fuel indicator).
`RealVal` (min, max) maps linearly onto `DispVal` (min, max); either may run backwards
(rudder 35..−35, revolutions 600..−600). `LogFactor` 30 on the range dial: a logarithmic
scale (law Unknown). Positive display angles turn clockwise seen from the face
(Confirmed: the clock hands read 10:15 for 10.25 h).

The needle meshes are not modelled pointing at display 0: the type-7 depth gauges' needles
point down at rest, so at 12 m the 0–260 m gauge's needle stands up and to the right and the
0–25 m gauge's points down, as in the original's forward command room view (observed by an
agent playing the original stock game, 2026-12-12). OpenSH applies the rotation to the
modelled needle and matches it.

| `Type` | Shows (Likely, from node names, ranges and commands) | Range (type-7 CR) |
|--------|---------------------------------------------|---------------|
| 0 | depth, m | 0–260, 0–25 |
| 1 | speed | 0–10.1 |
| 2, 3 | port, starboard revolutions | 600..−600 |
| 5 | rudder, degrees | 35..−35 |
| 6, 7 | bow, stern planes, degrees | −30..30 |
| 8, 9 | clock hours (720° per 24 h), minutes | 0–24, 0–60 |
| 10, 11 | level columns (Unknown quantity) | 0–20, −30..30 |
| 12 | course / compass | −180..180 |
| 15–33 | torpedo computer dials and switches (commands `Set_TDC_*`, `Set_torpedo_*`) | various |
| 34 | fuel | 1..0 |
| 35 | compressed air | 0–200 |
| 36, 37, 38 | battery charge, battery 1, 2 | 0–1 |
| 39 | CO2 | 0–1 |
| 43, 44 | engine telegraphs port, starboard (11 steps, 45°–345°) | 0–10 |
| 45, 46 | echo sounder coarse, fine | 0–1000, 0–100 |
| 48–52 | torpedo tube switches 1–5 | 0–1 |
| 47 | hydrophone bearing (the radio rooms; type 2's command room, and in GWX also types 7 and 9's): one with `Command` `Rotate hydrophone`, `CmdOnDrag`, 0..360 → 0..360 (the hand wheel); one without command, `DispVal` 0..3600, `RealVal` 0..360 (a fine scale, ten turns a circle) | 0–360 |
| 54–61 | radar dials (radio rooms) | various |
| 62 | radio-room dials by command: `Sonar_rotate` −180..180, `Change_hydrophone_volume` `DispVal` −150..150 over `RealVal` −1..1, `Radar_rotate` | various |

`TextureChanger` on `GL_*` glass shifts the texture by 0.5 (a cracked-glass atlas; damage,
Likely; [controllers/state-materials.md](controllers/state-materials.md)).

## Hanging items (`.sim`, `obj_Pendulum`)
Food hanging from the ceiling (`banana_*`, `salam_*`, ...): origin at the top, the mesh hangs
along local −Y, 0.2–0.6 m long. Stock type 7 has 15, type 9 has 11; the mods 43–80. They swing
with the hull (OpenSH: a damped pendulum towards gravity; the data's parameters are not
used).

## Cameras
`.cam` `CamUserData` on an eye dummy of the `.dat` gives a camera index; one dummy can carry
two (a fixed and a free camera). The index selects a dummy chain `_Dummy_Cam_<name>` in
`data/Library/Cameras.dat` (Confirmed by matching indices): the chain's transforms are applied
on top of the room dummy (e.g. index 3: ry −60°, then +60°, then rx −11°; net: look forward and
11° down). The chain's controllers:

| Controller | Fields | Meaning |
|------------|--------|---------|
| `CameraParams` | `AngularAngle` 75, `ClipDistance` 0.1, `FarDistance` 20, `Environment` 1 | vertical field of view in degrees at every aspect (Likely: at 4:3 it gives the original's unzoomed framing of three command room views, 91° across, observed by an agent playing the original stock game (2026-12-13), [interior-look.md](../observed/presentation/interior-look.md); read as horizontal the views came out 1.28× too narrow); no zoom levels (`Optical`) on the room cameras, near and far plane (m, Likely); indoors |
| `AxisRotation` | `Axe` 0/1, `Angles` (Min, Max), `Radius` | pitch (0) and yaw (1) limits in degrees; 0/0 = free; `Radius` Unknown |
| `RestrictedRotation` | `Azimunth`, `Elevation` (Min, Max) | the same limits for other cameras |
| `CameraPositioner` | `VirtualCameras` → `Object` ids | neighbouring cameras (fore → aft and radio room; aft → fore) |
| `FreeMove`, `FreeMode` | `MoveSpeed` 0.1, `MoveInertia` 0.01, `MoveRun` 2, `RotationSpeed` 120, `RotationInertia` 0.05, `RotationRun` 2, `MaxAngle` 90, `MaxHeight` 10000 | free cameras (0 command room, 19 radio room, 20 conning tower); OAE: `MoveRun` 3, `RotationSpeed` 40, `MaxAngle` 105, a `TerrainCollider` `Radius` −0.09 on camera 0 and `FreeMove` also on the station cameras 4, 12, 13, 21, 22, 23; GWX: camera 0 `MoveSpeed` 0.05, `RotationSpeed` 40, `MaxAngle` 105. Run factors, rotation in degrees per second and `MaxAngle` as the look limit: Likely; `MoveSpeed`'s unit Unknown |
| `MechShocksPendulum`, `RotSpring` | | camera sway (not used) |

| Index | Name | Room dummy (type 7) | Limits (pitch; yaw) |
|-------|------|---------------------|---------------------|
| 3 | InteriorFore | `Dmy_INTCAM1` | −89..89; free |
| 4 | InteriorAft | `Dmy_INTCAM2` | −90..90; free |
| 8 | RadioRoom | `Dmy_CAM_RR_01` | |
| 12 | InteriorNavigatorView | `Dmy_INTCAM03` | −60..30; −30..30 |
| 13 | InteriorWeaponsOffView | `Dmy_INTCAM04` | −30..30; −45..20 |
| 15, 16 | ConningTower, ConningPeriscope | `Dmy_cam_int_IC7`, `Dmy_cam_periscop_IC7` | |
| 21 | HelmsmanView | `Dmy_INTCAM05` | −30..30; −120..0 |
| 22, 23, 24 | RadioRoom_Hydrophone, _Radar, _CptBed | `Dmy_CAM_RR_02..04` | −20..30; −35..20 and −90..90; −20..20 |

Main views (observed by an agent playing the original stock game, 2026-12-12): the command
room key shows camera 3 (looking forward past the periscope column to the helmsmen at the
planes, depth and pressure gauges); OpenSH's render from camera 3 frames the same wall, the
same gauges and the same column. The radio room key shows camera 8 (wooden cabinets, a bunk,
the watertight door at the right): the render matches it. The second command room spot shows
the periscope column close in front.

Free cameras (decoded 2026-12-13, all three sets): the library chains of cameras 0, 19 and
20 carry no rotation (they look along their dummy's −Z). The radio room's and conning
tower's `.cam` put 19 and 20 on the dummy of the room's main camera (8, 15). **No command
room of any set places camera 0** (the `.cam` lists only 3, 4, 12, 13, 21; the mods'
merged rooms add the radio room's cameras), although the keyboard file binds
`Command_room_free_camera` to Shift+F2 (`notes/content/rules/commands.md`). The original's
first Shift+F2 frame (the periscope column at the left, the ladder in the middle, the
battery ammeters at the right edge; observed by an agent playing the original stock game,
2026-12-12, [interior-look.md](../observed/presentation/interior-look.md), "Free camera")
is close to camera 0 put on camera 4's dummy (`Dmy_INTCAM2`), looking along it, moved
about 0.7 m to the right and 0.35 m forward and turned about 14° to the left (Likely; the
start is fitted, not read).

`AngularAngle` indoors and on deck (Likely): the room cameras (`Environment` 1) read it as
the vertical field; the deck stations' cameras (bridge 5, deck gun 7, flak 9 to 11,
`Environment` 3, also 75) match the original's unzoomed bridge and deck gun frames only read
as the horizontal field of a 4:3 screen (about 60° high): the UZO column and the tower rim
of the bridge, the sight ring and the deck edge of the deck gun fall within about 7 % of the
original's pixels, where the vertical reading would draw them a quarter smaller ([stations.md](../observed/ui/stations.md),
"Surfaced bridge, deck gun and flak"). `Environment` may be what tells them apart (Unknown).

`HideObj` hides crew sockets in the matching station camera (`CamerasList`: the helmsman's
socket in 21, the navigator's in 12, the weapons officer's in 13).

Crew sockets `DMY_Soclu_{CH,HA,HF,N,PM,WP,RA,SN}` are where the crew figures stand (crew not
drawn yet).

## Open questions
- The `LogFactor` law; `Radius` of `AxisRotation`; the level columns' quantity.
- Lamp glow brightness (`RayTracedHalo` has only `Halo`) and whether the glow's size unit is
  the sprite's full width: drawn so, the 1.52 m outer sprite's tail is wider than the
  observed glow in the command room.
- What the flicker categories are triggered by (depth charges, damage: Likely).
- The night colour: whether it replaces the day colour or tints the baked light maps.
- The unit of `FreeMove.MoveSpeed`; where the original really starts the command room's
  free camera, and whether it collides with the room (the stock data has no collider for it).
