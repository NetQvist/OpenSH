# State-driven materials: `SelfColor`, `TextureChanger`, `CityLights`, `CityLightsR`

The controllers that change a material's look by a state rather than by a clock (the clocked
ones: `dat-rendering.md`, "Texture animation in the data"). Field layouts: `SelfColor` and
`TextureChanger` in `../sim/generic.md`, `CityLights` and `CityLightsR` in
`dat-environment.md`. How OpenSH applies them: `documentation/rendering/state-materials.md`.

Source: the bytes of the three sets, surveyed by the test group `real_statetex`
(`opensh-assets`, 2026-12-15): every `.dat` and `.sim` below `data/`, each body decoded with
the schemas, each target looked up in the file (for a `.sim` in its same-name `.dat`). Values
are Confirmed from the bytes; what drives each state is our reading, with the confidence
given.

## Survey

| Class | Stock | OAE | GWX | Where |
|---|---|---|---|---|
| `SelfColor` (`.sim`) | 86 | 96 (95 resolved) | 76 (74 resolved) | the rooms' command-room and conning-tower files, on mesh nodes named `Bec_*` (bulbs) |
| `TextureChanger` (`.sim`) | 50 | 50 | 47 | the rooms' command-room files, on the gauge glass `GL_*` |
| `CityLights` (`.dat`) | 6 | 7 | 16 | materials or a self-illumination map (below) |
| `CityLightsR` (`.dat`) | 0 | 20 | 0 | OAE's city-block library, on mesh nodes `Block*` |

Every body decodes; none carries fields beyond the schema. Two classes of the catalogue that
sound alike are not material switches: `AldisLamp` (OAE and GWX, one each in an Italian gun
library `.sim`, no fields, target not in the set) and `ArcherGlass` (OAE, one, on the
`complete` material of an escort carrier, no fields); OpenSH leaves both (meaning Unknown).

## `SelfColor`

`Variable` and `ColorsList[]` of `Red`, `Green`, `Blue`, `Alpha` (i32, 0 or 255) and `Strength`
(f32, 1.0 throughout). The lists hold two or three colours. Reading (Likely): the bulb glows
in the colour at the index the state of `Variable` gives, state 0 first.

| `Variable` | Nodes (names in the data) | Colours (state 0, 1, 2) | What drives the state (our reading) |
|---|---|---|---|
| 0–5 | `Bec_torp1`…`6`, `Bec_torp#_CT`, `bec_torp_p#_CT` | white, red, green | tube 1–6 (the number in the name, Confirmed); 0 empty, 1 reloading, 2 loaded (Likely: the attack panels' tube lamps show red while reloading and green when loaded, `../../observed/ui/stations.md`) |
| 6 | `Bec_Fat_Lut`, `Bec_Fat_Lut_CT` | red, green | the pattern-running torpedo lamp (name); 1 when the selected tube holds a pattern torpedo (Guess) |
| 7, 8 | `bec_tel_bab`, `bec_tel_tri` (port, starboard), `_CT` | command room green, red; conning tower red, green | the engine telegraphs (name); 1 when that engine runs astern (Guess; the two rooms list the colours the other way round) |
| 9, 10 | `Bec_baterii1`, `2` (stock and OAE, one each) | green, red | the batteries (name); 1 while the motors draw on the battery (Guess) |
| 11 | `Bec_Auto_update`, `_ct`; in the packs also `Hatch_Lock` | white, red, green (one GWX conning tower: white, black, blue) | the torpedo computer's automatic update (name); 0 without a computer, 1 off, 2 on (Guess) |

The bulbs' meshes use the rooms' shared wall materials (`int_7`, `tbd_1_DECK`, …), so a bulb's
colour belongs to the node, not to its material.

## `TextureChanger`

`Channel` 0, `OffsetX` 0.5, `OffsetY` 0.5 in every body. The glass texture (`BRk_GLASS`,
`BRk_GLASS_9`; 128 × 128 RGBA in the low-resolution folder, Confirmed) is a 2 × 2 sheet of four
glass discs: top left clear, top right finely cracked, bottom left cracked, bottom right
shattered with holes. The glass meshes map the first disc; the offset moves them to the
shattered one. Reading: channel 0 is the base texture (Likely), the offset is applied when
the glass breaks (Likely: the sheet's pictures), and a heavily damaged command room breaks it
(Guess; the two middle discs are not reached by any controller's offset).

## `CityLights`, `CityLightsR`

`NightIntensity` and `DayIntensity`: 0.1 / 0.22 on the harbour kit, the packs' town and the
naval memorial; 0.08 / 0.33 on GWX's AC-4 ship; `CityLightsR` 0.2 / 0.5. `NightIntensity` is
always the smaller.

| Set | Targets |
|---|---|
| Stock | six materials of the harbour library (`Kit_00`…`Kit_05`), each with a self-illumination map `Kit_0n_N` |
| OAE | two materials of a coastal town, four of the naval-memorial library, the self-illumination map `red_01_N` of a liner's material (that texture is not in the set); 20 city-block nodes whose materials have no self-illumination map |
| GWX | as stock and the OAE town and memorial, plus four materials of AC-4 (map `LM76`) |

The `_N` maps are pictures of the facades at night: black, with warm-lit windows and door
lamps with a glow round them (stock 64 × 512; the facade pictures 32 × 512, the packs'
128 × 2048), where the same building's day facade has its windows. OAE's harbour kit has no
`_N` maps and no `CityLights`. Reading (Likely, from the pictures): such a map is not a light
map multiplied onto the facade (multiplied, it blacks the building out by day) but the lit
windows, added at night. The two levels (Guess): the windows are fully lit at a daylight level
of `NightIntensity` and below and dark from `DayIntensity` up, the daylight level being the
sine of the sun's elevation (lit from about 13° down to 6° on the harbour). An agent playing
the original stock game saw lit windows of about 163, 168, 138 on the screen in a harbour at
night (`../../observed/presentation/environment.md`, "Lighting on models").
