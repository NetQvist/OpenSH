# State-driven materials

Materials whose look follows a state of the game rather than a clock (the clocked ones:
`texture-animation.md`): indicator bulbs, cracked gauge glass and lit windows. Data side and
readings: `notes/formats/controllers/state-materials.md`. Code: `opensh_assets::statetex`
(decoding), `opensh_assets::interior` (`MaterialSwitch`), `ModelBuilder` (lit windows),
`opensh_render::interior` (switching), `forward.wgsl` (`city_lights_on`, the untinted glow),
`opensh::interior` (`lamp_states`, `glass_cracked`).

Status: **v1**. Bulbs and glass in every room of the three sets; lit windows on the stock and
GWX harbour kit, the packs' coastal town and naval memorial and GWX's AC-4.

## Indicator bulbs (`SelfColor`)

- `Interior::load` reads the room's `SelfColor` controllers (`.sim`) and gives each part of a
  bulb's node a `MaterialSwitch`: per colour of the `ColorsList` a variant of each of the
  part's materials with `emissive` = colour × `Strength` × `BULB_GLOW` (3, *our choice*,
  matched by eye: a lit bulb reads at the room's exposure) and `emissive_untinted` (the
  room's red night light does not tint it). Variants are shared between bulbs of the same
  material and colour; the walls that share the bulbs' materials keep theirs.
- State: `InteriorState::lamps` (by the data's `Variable`; unset: the first colour). The game
  fills it (`opensh::interior::lamp_states`, readings in the note): tubes 1–6 (variables 0–5)
  empty / reloading / loaded, the pattern-torpedo lamp (6) for a FaT or LuT in the selected
  tube, the telegraph lamps (7, 8) astern, the battery lamps (9, 10) while the motors draw on
  the battery, the torpedo computer's automatic update (11) off / on.
- Shader: `emissive.w` 1 leaves the glow untinted (`MaterialDesc::emissive_untinted`).

## Cracked gauge glass (`TextureChanger`)

- Each part of a glass node gets a `MaterialSwitch` with two states: its own materials, and
  variants whose base texture is moved by the controller's offset (`MaterialAsset::uv_offset`
  → `MaterialDesc::uv_offset` → the material's `uv0` offset): the shattered disc of the glass
  sheet.
- State: `InteriorState::glass_cracked`; the game sets it while the command room's damage is
  `Heavy` or worse (`opensh::interior::glass_cracked`, *guess*).

## Switching

`InteriorView::with_crew` lists the instances of the switched parts and, per state, the scene
material each draws with (the room's materials come first in the scene, so scene material
`i` is the model's `i`). `InteriorView::bind` (once after the upload, with the crew's meshes)
takes their handles; `prepare` sets each instance's material to its state's
(`switch_materials`): no uniform writes, no allocation, nothing before `bind`.

## Lit windows (`CityLights`, `CityLightsR`)

- `ModelBuilder` marks a light-mapped material with `MaterialAsset::city_lights` when a
  `CityLights` targets the material or its self-illumination map; a node with
  `CityLightsR` gets variants of its light-mapped materials (OAE's city blocks have none, so
  nothing shows there). A mesh without the map's UVs drops the picture (no darkening).
- Renderer: `MaterialDesc::city_lights` → the material's `city` uniform (night level, day
  level, flag). `forward.wgsl`: such a map is not multiplied onto the diffuse light; it is
  added as a glow × `city_lights_on()` × `CITY_GLOW`. `city_lights_on` is 1 at a daylight
  level (the sine of the sun's elevation, 0 below the horizon) of `NightIntensity` and below,
  0 from `DayIntensity` up, linear between (`CityLights::on_at`, the same on the CPU; *our
  reading*): on the harbour the windows light up as the sun sinks from 13° to 6°.
- `CITY_GLOW` 0.003 (*our choice*): with the auto-exposure of a harbour at night (sun 15°
  under) the lit windows come out at a mean 165, 164, 147 on screen against the original's
  163, 168, 138 (`notes/observed/presentation/environment.md`). The glow follows the
  exposure, so a darker view (a lone ship at sea) shows its windows brighter.
- The windows' picture is never multiplied as a light map: that would black the facades out
  by day (dark patches across the harbour kit's buildings, a nearly black AC-4).

## Tests

- `opensh-assets` unit tests: `statetex` (decoding of synthetic bodies, `on_at`),
  `interior::tests::switched_parts_get_a_variant_per_state`.
- `opensh-render` unit test `interior::tests::switched_parts_draw_their_state`.
- `opensh` unit test `interior::tests::lamps_follow_the_boat`.
- `gpu_state_materials`: lit windows leave the day alone, glow at night and half at dusk; a
  bulb's colour is not tinted by a red room; a tile offset moves the texture.
- `real_statetex` (`opensh-assets`): the survey per set (counts, decoding, targets, values),
  the models with lit windows, the switched bulbs and glass of every room.

Headless stills (viewer `--interior 7 --eye 13 --look-pitch 40 --night --lamp 0=2 …`,
`--cracked-glass`, `--terrain --place <harbour> --sun-elevation -15`, `--unit <ship>`): local
only, `tools/local/statetex/`.

## Not done

- The two middle discs of the glass sheet (lighter cracks) are not used: no controller's
  offset reaches them.
- `AldisLamp`, `ArcherGlass`: no fields, meaning unknown (the note).
