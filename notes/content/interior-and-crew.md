# Interior rooms, crew figures and animation sets — content catalogue

| | |
|-|-|
| **Status** | Likely (file inventory, counts and node/camera/animation names are Confirmed from bytes; the mapping of station codes to roles is our inference) |
| **Provenance** | Byte inspection of `data/Interior`, `data/Crew`, `data/Animations` in `assets/{stock,oae,gwx}` (2026-12-11) with throw-away inline Python (record walker from [dat.md](../formats/dat.md), property strings of `.cam`), compared with `notes/observed/interior.md` and `stations.md`. No community documentation. Nothing was rendered; names come from the type-8 name records and the property trees. |
| **Files** | `data/Interior/<boat>/` stock 37 files / OAE 39 / GWX 38; `data/Crew/` stock 55 / OAE 69 / GWX 63; `data/Animations/` stock 18 / OAE 28 / GWX 30. |

Formats: [dat.md](../formats/dat.md) (container, nodes, controllers), [cam.md](../formats/cam.md),
[sim.md](../formats/sim.md), [dsd.md](../formats/dsd.md), [anm.md](../formats/anm.md), [tga.md](../formats/tga.md),
[ini.md](../formats/ini.md) (`Ranks.ini`).

## 1. Interior (`data/Interior`)

How the room files fit together, the dials, lights and cameras: [interior.md](../formats/interior.md).

### Layout
One folder per boat type: `<prefix><type>/` with the same name stem for every file. Four types
in every set (stock): types **2, 7, 9, 21** (the four small/medium/large/electric boat families
that the crew configs and menus also name `II, VII, IX, XXI`). Each folder holds up to three
**rooms**, each room being four sibling files with the same stem plus a two-letter room suffix:

| Suffix | Room (our reading) | Evidence |
|--------|--------------------|----------|
| `_CR` | command room (control room) | a node whose name is the room title `COMMAND ROOM`; gauges, telegraphs, chart table, periscope-well hatch |
| `_CT` | conning tower | node named `CONNING TOWER`; attack-periscope parts, upper/lower hatch, TDC dials |
| `_RR` | radio room (radio + sonar) | node named `RADIO_SONAR`; radio set, sonar/hydrophone set, radar screen, bunk |

Files per room: `.dat` (geometry and embedded textures, tens of MB), `.sim` (controllers:
dial pointers, lights, animations), `.cam` (cameras and clickable objects), and `.dsd` (damage /
effect data) **only for `_CR` in stock** (OAE/GWX also have `.dsd` for some `_RR`). No other file kinds occur.

| Boat | Rooms in stock | Notes |
|------|----------------|-------|
| 2 | CR, CT | no RR: the radio/sonar sockets (`RA`, `SN`) sit inside the CR model |
| 7 | CR, CT, RR | |
| 9 | CR, CT, RR | |
| 21 | CR, CT, RR | |

Counts: stock 11 `.dat` + 11 `.sim` + 11 `.cam` + 4 `.dsd` = 37 files (244 MB). OAE 39 files
(356 MB), GWX 38 (545 MB). The `.dat` files embed their textures (type-3 records) almost
entirely: only external texture names of the whole stock tree number 669 references / 136
distinct names, of which 183 references resolve into `data/Textures` and 10 into `data/Crew`.

### Model content (stock)
Nodes / materials / embedded textures / controllers per `.dat`:

| Room | Nodes | Materials | Embedded textures | Controllers |
|------|------:|----------:|------------------:|------------:|
| 21 CR | 316 | 20 | 20 | 202 |
| 21 CT | 167 | 26 | 17 | 39 |
| 21 RR | 141 | 25 | 12 | 41 |
| 2 CR | 382 | 38 | 20 | 225 |
| 2 CT | 141 | 30 | 23 | 41 |
| 7 CR | 322 | 41 | 21 | 225 |
| 7 CT | 153 | 30 | 23 | 45 |
| 7 RR | 141 | 25 | 12 | 41 |
| 9 CR | 332 | 23 | 19 | 233 |
| 9 CT | 166 | 26 | 17 | 39 |
| 9 RR | 141 | 25 | 12 | 41 |

(Types 21/9/7 RR files are near-identical in size: the radio room is shared art. Interior
meshes carry no normals in stock.) Notable node-name families (the names are partly in a
non-English language, partly English; group by prefix):

- `Pick*` / `Dmy_Pick_*`: invisible pick volumes for clickable objects (about 190 distinct
  names in a CR). `GL_*` (glass/dial faces), `ac_*` (needles/pointers, the animated parts),
  `Halo*`/`Bec_*` (light glows and bulbs), `NIVEL_*`, `FL_*`, `DRUCK_*`/`druck*` (pressure
  gauge art), `com_*` (TDC/attack-computer dials: bearing, range, speed, AOB, gyro angle, spread
  angle, torpedo depth/speed/pistol, tube and salvo selection) in CR and CT.
- `MAP_blueprint*`, `MAP_strategic*`, `MAP_tactic*`: the three chart sheets on the table.
- `OBS_PERISC*`, `PERISCOP`, `*_Periscope_Obs`: the observation periscope parts; `NSS_Uboat<n>cIC_*`
  (CT): the conning-tower models (attack periscope, upper/lower hatch, instrument column, deck).
- `TRAPA_CTOWER`, `TRAPA_ENGINE`, `TRAPA_SONAR`: three hatch/passage nodes in the CR (to the
  conning tower, the engine room and the radio/sonar room). The engine room itself has no
  interior in the data.
- `DMY_Soclu_<code>` (sockets, CR): `CH`, `HA`, `HF`, `N`, `PM`, `WP`; in the RR: `RA`, `SN`
  (also in the type-2 CR). These are the places where crew figures are attached.
- `AmbientLightCR/CT/RR`, `aud_Clock_CR`: ambient light and the clock tick sound anchor.

### Cameras and clickable objects (`.cam`)
Every room has a camera set (`CamUserData`, property `Camera`; the names below are the
property values) and a list of clickable objects (`Focusable3DObj` with `Tooltip`, `Command`,
`Param`, `Hide`, `AllowSelection`, `Link`, `CamerasList`).

| Room | Camera names (stock) |
|------|----------------------|
| CR | `Conning tower camera`, `Interior aft camera`, `Interior radio camera`, `Obs_periscope_camera` (types 2, 7, 21; not listed in the type-9 file) plus an unnamed `camera` |
| CT | `Interior fore camera`, `Periscope_camera`, `Conning deck camera`, `Conning tower periscope`, `Obs_periscope_camera` (not in 2) |
| RR | `Captains bed view`, `Interior fore camera` |

So camera names say which neighbouring room each view moves to (fore, aft, radio, conning
tower). Clickable objects per file (stock): CR 64-74, CT 53-63, RR 23. **`Tooltip` is an id into
`Menu/<lang>_menu.txt`: 147/147 tooltip values of the type-7 files resolve** (CR 64, CT 60, RR 23),
about 51 / 38 / 19 distinct strings. `Command` values are command names from
`Cfg/Commands_en.cfg` style names, for example `Toggle_TDC_autoupdate`,
`Toggle_open_close_torpedo_tube`, `Fire_torpedo`, `Navigation_map`, `Attack_map`,
`Crew_control`, `Captain log` / `Captains_log`, `Recognition_manual`, `Rise_whole_periscope`,
`Lower_whole_periscope`, `Get_depth_under_sub_keel`, `Periscope_camera`, `Obs_periscope_camera`,
`Radar_toggle_on_off`, `Radar_toggle_range`, `Radar_toggle_sweep_focus`, `Radar_rotate`,
`Sonar_rotate`, `Sonar_ping`, plus `Set_*`/`Get_*` setters for the TDC values (torpedo depth,
speed, pistol, spread angle, pattern angle, straight run, leg length, 2nd gyro angle, salvo mode,
single/salvo tube index, bearing, range, AOB, target speed, course, speed, rudder, throttle,
depth). A `RadarView` class in the RR gives the radar screen texture (`Data/Misc/Radar.tga`),
border, range steps and a log factor. Officers are also `Focusable3DObj`s (`Navigation officer`,
`Weapons officer`, `Maneuver officer`, `Radio operator`, `Sonar operator`).

### How stations map to rooms (our note, Likely)
- The `DMY_Soclu_*` sockets use the same two-letter codes as the **animation set files** in
  `Animations/` (`CH`, `HA`, `HF`, `NA`, `PM`, `WP`, `RA`, `SN`, `UO`) and as the speech roles:
  `CH` ~ chief engineer (`ChE`), `NA` (socket `N`) ~ navigation officer (`NaO`), `WP` (animation
  prefix `WO`) ~ weapons officer (`WeO`), `RA` ~ radio man (`RaM`), `SN` ~ sonar man (`SoM`),
  `UO`/`UOR` (the watch officer with binocular animations) ~ `WaO`. `HA`, `HF` (helm aft/fore?)
  and `PM` (planes man?) have no speech role of their own.
- Rooms: CR hosts `CH`, `HA`, `HF`, `N`, `PM`, `WP`; RR hosts `RA`, `SN` (type 2: all in CR); the
  `UO` observer works on the conning tower / deck (`Dmy_cam_*` in the CT).
- This matches the screens in `notes/observed/interior.md` (observed in the owner's screenshots of the original (2026-12-11) (helmsman at the wheel and the officer in
  the peaked cap in the command room, operator with headphones in the radio room).

### Stock vs OAE vs GWX
- Same four boat folders and room suffixes in all three sets. OAE and GWX enlarge the 7 and 9 CR
  models (nodes 322 -> 719 / 657 for type 7, 332 -> 741 / 734 for type 9; mesh normals and
  `0x00010002` signature variants appear, extra instance records); GWX 2 CR has 98 materials
  (stock 38). Type 2 gains a fuller GWX CR (`.dat` 51 MB -> 110 MB).
- In OAE and GWX the type-7 and type-9 `_RR` rooms are **gone or empty**: OAE `RR.cam` 0 bytes,
  `RR.dat` 0-234 bytes, GWX `RR.cam` 0 bytes (GWX 7 RR keeps a 117 MB `.dat` and a 2.7 KB `.sim`,
  type 9 RR is empty). Their CR cameras instead add `Captains bed view`, `Interior fore camera`
  and the `Pick_*_RR` objects, i.e. the radio/sonar equipment moved into the CR model (as in
  type 2 already in stock). Type 21 keeps its RR in all three sets.
- The mod CR `.cam` files name more focus targets: `Helmsman_view`, `Navigator_view`,
  `Weapons_officer_view`, `Hydrophone_view`, `Radar_view`, `DMY_FreeCam`, `CT_Camera`,
  `AmbientVolume_HydroPhone`, and explicit `Pick_*_CR` / `TDC_*` property names.
- OAE type-9 and type-7 CR `.sim` files grow from 21 KB to about 100 KB (more dials).

## 2. Crew (`data/Crew`)

### Layout (stock; 55 files, 28 MB)
Modular figures: a body, a head, optional headgear, plus extras. All geometry is `.dat` with a
node tree; textures are 24- or 32-bit `.tga` (see sizes below).

| Folder | Contents (stock) | Textures |
|--------|------------------|----------|
| `Body/Body01/` | `Body01.dat` (one body mesh; nodes: body, `Uniforma`, `Gat` neck, `Rank_Deco`, sockets `DMY_Poz*`, `<n>_DMY_Head`, `<n>_DMY_Helmet`, `DMY_Binocular`, `DMY_HBinocular`, `DMY_Uzo`), `Ranks.ini`, `Rank_Deco_ND.tga` (256x128 rank-badge atlas) | `OFF_TGA/` 5 uniform skins `0n_OFF_Body01_D` + a bump/_B map; `POS_TGA/` 3 skins; 512x512 24-bit |
| `Body/Body02/` | `body2.dat` (a second body mesh with the same socket nodes and a default-named material) | `OFF_TGA/` and `POS_TGA/` one `_D` (512x512, 32-bit) + `_B` each |
| `Head/OFF/Head01..03/` | `OFF_Head0n.dat` (eyes `<OFF_Eye01_L/R>`, face `OFF_Face01`), `_D` 512x512 32-bit, `_B` 512x512 | 3 officer heads |
| `Head/POS/Head01..05/` | `POS_Head0n.dat`, same layout | 5 non-officer heads |
| `Helmet/OFF`, `Helmet/POS` | `OFF_Helmet01.dat` (officer peaked cap), `POS_Helmet01.dat` (sidecap) + `_D`/`_B` 256x128 or 256x256 | |
| `HPhones/` | `POS_Hphones01.dat` (radio/sonar headset, node `CascaRadio`), 256x128 maps | |
| `Casket/Casket01`, `Casket02` | `Casket.dat`, `Casket02.dat` (head-covering variants `<n>_PO_Helmet`, `OFF_Helmet`), 256x256 | |

`OFF` = officer set, `POS` = petty-officer/sailor set (our note, from the prefixes of the
helmet/head names and the rank list below). `_D` = diffuse colour, `_B` = bump/normal-like map
(the head controllers include a `BumpMap` class with light direction, ambient, parallel and
specular colours, specular exponent, back-light factor). So 3 + 5 heads, 2 bodies, 2 skins sets,
2 helmets, 1 headset, 2 casket models.

**Crew-config indices:** `Cfg/crew_config_<II|VII|IX|XXI>_<1..3>.cfg` (12 files, ~620 named
members in each set) store per member `HeadIdx` (0..4, i.e. the 5 POS heads / 3 OFF heads by
`Type`), `HeadTgaIdx` (always 0), `BodyIdx` (always 0), `BodyTgaIdx` (stock 0/1/2; OAE 0..6;
GWX 0..6, i.e. the number of `0n_*_Body01_D` skins), `HelmetIdx`, `HelmetTgaIdx` (always 0),
`HasHelmet` and `VoiceIdx` (stock 1..6, folders 7-9 unused in stock configs). `Type` is 0/1/2
(390 / 177 / 56 members in stock).

**`Ranks.ini`** (one per `Body01`, 1.6 KB; same in all sets): `RanksNo=11` blocks `[RANK 0..10]`
that cut sprites out of the rank atlas into the body texture using `DDim` / `DCrop` (destination
size and offset), `SDim` / `SCrop0..n` (source cell size and offsets) and an optional `Rot`.
The 11 entries are: 7 decorations (Iron Cross 2nd/1st, German Cross, Knight Cross, front clasp,
U-boat badge, wounded badge), the rank insignia for officer / petty officer / seaman, and a
qualifications block with 9 cells (comments name: tower deck, deck gun, flak gun, radio and sonar,
command room, engine, torpedo, medic, damage control). The same ids are used for the 3D body
patches and the HUD crew screen.

### Stock vs OAE vs GWX
- OAE adds duplicate/extra files (a flat `Body/01_OFF_Body01_B.tga` and `Body01.dat` copy next to
  `Body/Body01/`, an `.mtl` text for the helmet, more body skins up to 7 per set); the heavy
  files (Casket, Helmet, Hphones `.dat` 275 KB-2.7 MB) are re-made. 69 files / 46 MB.
- GWX: same structure, 63 files / 70 MB; body skins are 3 MB (1024x1024 32-bit) instead of 0.8 MB
  and `OFF_Head*` diffuse textures changed size by a few bytes (re-saved). `Head04` POS head is
  re-made (smaller `.dat` in OAE).

## 3. Animations (`data/Animations`)

### Layout
Only `.anm` files, no subfolders. A file = a set of named clips; every clip is an
`AnimationObject` (name + list of driven nodes, see anm.md) with position/rotation/transform
tracks and optional vertex-morph tracks. Stock: 18 files (33 MB), OAE 28 (77 MB), GWX 30 (41 MB).
Clip counts per stock file and durations (seconds, max key time; sampled at about 0.04-0.08 s):

| File | Clips | What it holds (clip-name evidence) |
|------|------:|-------------------------------------|
| `CH` | 65 | chief engineer: `CH_<pose>_<action>` clips for several body poses (`h4`, `p4`, `pz4`, `s1`, ...), 0.4-6.4 s |
| `HA`, `HF` | 14 each | the two helm-station figures (port `_p` / starboard `_s` variants), 0.6-5.2 s |
| `NA` | 20 | navigation officer (`NA_*`, `NA_turn_c/d/r/v` and `_p` variants), up to 12 s |
| `PM` | 30 | planes man (`PM_*`, `P_r1..r5` left/right turns), 0.6-4.8 s |
| `WP` | 27 | weapons officer (`WO_*`, ports `WO_port_d/r/v`), 1-6.4 s |
| `RA` | 25 | radio man (`RA_*`) |
| `SN`, `SN2` | 24 / 21 | sonar man (`SN_*`, `SN2_*` = second figure), 0.8-4.6 s |
| `UO`, `UOR` | 39 each | watch officer with binoculars: port/starboard (`p`/`s`) at 30 and 180 degree bearings (`bin30`, `bin180`), transitions `p30p180`, shakes; `UOR` = the same for the right-handed/other figure variant |
| `PosW`, `POS_WR` | 24 / 25 | generic sailor animations (`PosW_ev1..4`, `idle1..6`, `p1p2` etc. transitions, `shk1/2`) |
| `POS_88` | 11 | deck-gun crew (`88_idle`, `88_fire`, `88_oriz`, `88_vert`, `88_died1..3`, `88_mers1..3`) |
| `POS_AA` | 2 | flak gun horizontal/vertical |
| `POS_20mmTwin_UFlak` | 1 | twin 20 mm (8 s) |
| `POS_in_out_port` | 14 | crew going in and out of port (`POS_out_port_001..007`, plus `POSR_` variants) |
| `OFF_Face01` | 8 | facial **morph clips**: `ExpressionNormal/Happy/Angry/Scared` and `SpeechNormal/Happy/Angry/Scared` (the names listed by the head's `FacialExpression` and `LipsSync` controllers) |

### Naming scheme (decoded from clip names, Likely)
`<station code>_<clip>[_<side>]` where the code is one of the station codes above. Clip
families repeated across stations: `idle<n>` (waiting), `ev<n>` (event/alert activities),
`hap<n>` / `sad<n>` (mood), `shake`/`shk<n>` (hit reaction), `confirm` (acknowledge), `turn_*`
(turning, with `c`/`d`/`r`/`v` suffixes, probably the four order verbs of the station),
`p4s1` / `s1p4` (switching between two body positions = standing/seat), `p1p2`, `p2p3`, ...
(position-to-position transitions), `died<n>` (death), `mers<n>` (walking), trailing `_p`/`_s`
= port or starboard and `_l`/`_r` = left/right. The number of transforms per clip is small (1-6
driven nodes), because each station figure is a handful of nodes (head, body, arms);
motion is stored as per-node tracks, and 5-39 clips per file also have a morph track.

### Lip-sync and faces
- The head `.dat` files carry the controller classes `FacialExpression` (`InterpTime`, `LowTime`,
  `HighTime`, `SpeedDown`, `SpeedUp`, `StayDown`, `ExpressionNames`: the four expression morph
  names), `LipsSync` (`Phrases`, `MorphSetNames`: four speech morph sets) and `Speech`
  (`BaseFolder=Data/Sound/Speech/`), `MeshAnimation`, `RayTracedHalo`, `BumpMap` and `EyeBall`
  (`UpLimit`, `DownLimit`, `RightLeftLimit`, `TargetToTarget`: eye aiming).
- The per-voice phrase timing tables are `Library/English/Phrases_Voice_<1..9>.dat` and
  `Library/German/Phrases_Voice_<1..9>.dat` (see [sound-and-voice.md](sound-and-voice.md)).
  The `OFF_Face01.anm` morph clips are the mouth/eye shapes that the timing tables select.

### Stock vs OAE vs GWX
- The 18 stock clips-sets are byte-identical in the mods (sampled `CH`, `HA`, `UO`, `WP`, `SN`,
  `RA` equal in both).
- OAE adds 10 files: crew (`Ani _Crew` 47 clips of re-keyed figures `SRG_*`, `CREW_<n>_*`,
  `Crew_new` 7 morph/clip names for newer workers), vehicle/props (`DD_Engine4` engine-order
  telegraph and sound-cue clips `Engine_EOT_1..5`, `Sound_L1..6`; `DD_Interior`: periscope
  up/down, hatch open/close, EOT levers, record turntable; `DFA_All` AA gun up/down/rotate;
  `FLG_GE` flag raise/play; `FuMO_30`, `RWR`, `UZO`, `ANIM_ROD_ANT` antenna up/down).
- GWX adds 12: `ANIM_CREW_TYPE2/2D/7/7C/9/9D` (crew up/down per boat variant, 0.01 s clips),
  `DD_Interior`, `DFA_All` (11 clips, gun spin-up variants `DFA_1m2_*`, `DFA_s1..s3`), `FLG_GE`,
  `FuMO_30`, `UZO`, `ANIM_ROD_ANT`.

## Open questions
- Which boat folders the station animation sets bind to (by `.sim`/config?), and how clips are
  selected for each order; the second figure variants `SN2`, `UOR`.
- Exact meaning of `K`/`P`/`S`-like pose codes (`h4`, `p4`, `pz4`, `s1`, `s2` ...) in clip names.
- Whether the `HA`/`HF`/`PM` stations are helm and planes crew (their sockets are in the CR).
- How the mod CR models choose between the radio/sonar sockets they now contain (no RR file for types 7/9).
- Which crew `Type` value selects the OFF versus POS head set (only the correlation `HeadIdx` 0..4
  with the 5 POS heads is noted).
