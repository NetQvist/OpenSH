# .val: `ShipWake`

Part of [val.md](../val.md); the wake strips, layers, units and height bands.

## `ShipWake`

Wake strip: `WakeTextureName`, `LayerAnimation` (list of foam `.tga`), `StartParameters.LeftVertex/RightVertex.StartPosition`, `Speed[]` (`ShipSpeed` 0..1.5 with per-layer texture speeds), layer sizes/speeds, `Height` fade, `GlobalTransparency`, `DisplayLayer1..4`, `TotalWakeTime`, `MaxWakeQuads`. 681 of 682 bodies share this set; one has a different property set.

682 bodies.

Examples (stock, 2026-12-12): the Type VIIC's strip lasts `TotalWakeTime` 30 s (20 quads,
start half width 0.9, 9 m in 10 m units), a destroyer's 60 s (30 quads, 2.1), a battleship's 120 s (40 quads,
3.5); all three name `foam01..12.tga` as `LayerAnimation` and `GlobalTransparency` 0.01 → 0.5
or 0.6. Reading (Likely, our note): the strip's life grows with the ship, so its length is
speed × time; the transparency pair is a speed ramp (stock: merchants 0.01 or 0.1 → 0.27,
warships 0.01 → 0.6, the boats and corvettes 0.01 → 0.5), read in 10 m/s ("Units and
height bands" below; an earlier reading as shares of the class's flank speed gave the
Type VIIC nearly the same 4.4 m/s, but a torpedo's 5 would be five times its top speed). The start half width grows with
the beam, about `0.182 beam^0.877` in data units (0.9 at 6.2 m, 2.1 at 11.3 m, 2.5 at
19.5 m, 4.2 at 37 m; ×10 m, "Units and height bands"). The wake texture `siaj_nave.tga` (128×512, alpha only): pointed at one end, full width
(about 0.75–0.85 of the image) from about 0.2 of its length, its alpha about 0.5 on average
to about 0.55 of the length, then fading to nothing by about 0.9 (decoded, 2026-12-14).
OpenSH use: the game reads the strip of each ship and boat class (`opensh_fxdata::wake_strip`,
shared with the viewer) for its time, start width, opacity speeds and height band; the renderer's band
and trail widths, times and opacities follow them, and its strip time is fitted through
these times where a hull has no strip (`documentation/rendering/effects/wakes.md`, "Wakes"); the
viewer reads the controller (`opensh-viewer` `wake_data.rs`) and passes all the foam frames it names.
Each strip's `DisplayLayerN` and its `Speed[]` table (as the scroll's share against the
ship's speed) go with its wake to the renderer (`opensh_fxdata::wake_strip::WakeData::strip_foam`;
`documentation/rendering/effects/wakes.md`, "Cut foam").

The Type VIIC's strip in full (stock): `MaxWakeQuads` 20, `FollowShipDistance` −3,
`FollowShipVTextureCoordinate` 0.3, start vertices at ±0.9 across and 4.6 along (data units, ×10 m),
`WakeTextureName` `siaj_submarin.tga` (128×512: a white plume on black, pointed at one end
and widening and fading along its length, the same image in colour and alpha), four layers of
the foam frames with `Layer1..4TextureSize` 2.0, 2.5, 1.5, 3.0, `Layer1..4Speed` 12, 9, 10, 11
and per-layer texture scroll speeds rising with `ShipSpeed` (0, 0.05, 1.5) to about
(±0.07…0.1, −0.13…−0.18) (the four layers' speed magnitudes summed: 0, 0.67 and 1 of the
top row's; read from the bytes, 2026-12-15, `real_wake_rules`), `Height` −0.45 … 0.15 (fade in 0.7, out 0.1). The foam frames
(`foam01..12`, 128² stock, 512² in the mods) are white foam with dark holes, alpha the same
as the grey. Reading (Likely, our note): the strip is a textured ribbon whose shape is the
wake texture (its pointed end at the hull, the hull covering the first 0.3 of it), filled
with up to four scrolling layers of the animated foam (`LayerNSpeed` frames per second); the
layer sizes are tilings in an unknown unit. The frames are an animation: in stock, the
grey of `foam01` and `foam02` correlates at 0.95 pixel by pixel, `foam01` and `foam03` at
0.72, `foam01` and `foam07` at 0.03 (computed from the decoded images, 2026-12-13): each
frame moves the pattern on a little, so crossfading neighbours plays smoothly. Mean grey
of `foam01` 0.62, standard deviation 0.23.

| Property | Type | Values |
|---|---|---|
| `UseDummyForwardDirection` | bool | true 681 / 681 *(681/682)* |
| `TotalWakeTime` | f32 | 0..400 *(681/682)* |
| `MaxWakeQuads` | i32 | 0..800 *(681/682)* |
| `FollowShipDistance` | f32 | -13..0.125 *(681/682)* |
| `FollowShipVTextureCoordinate` | f32 | 0..0.33 *(681/682)* |
| `StartParameters` | struct |  *(681/682)* |
| `StartParameters.LeftVertex` | struct |  |
| `StartParameters.LeftVertex.StartPosition` | f32[2] | -4.2..0; -2..20.3 |
| `StartParameters.RightVertex` | struct |  |
| `StartParameters.RightVertex.StartPosition` | f32[2] | 0..4.2; -2..20.3 |
| `Speed` | array |  *(681/682)* |
| `Speed[].ShipSpeed` | f32 | 0..1.5 |
| `Speed[].Layer1TextureSpeed` | f32[2] | -0.07..0; -0.15..0 |
| `Speed[].Layer2TextureSpeed` | f32[2] | 0..0.1; -0.18..0 |
| `Speed[].Layer3TextureSpeed` | f32[2] | 0..0.07; -0.16..0 |
| `Speed[].Layer4TextureSpeed` | f32[2] | -0.1..0; -0.13..0 |
| `WakeTextureName` | string | e.g. `siaj_nave.tga`, `siaj.tga`, `siaj_submarin.tga` |
| `Layer1TextureSize` | f32 | 0..2.5 *(681/682)* |
| `Layer2TextureSize` | f32 | 0..3 *(681/682)* |
| `Layer3TextureSize` | f32 | 0..10 *(681/682)* |
| `Layer4TextureSize` | f32 | 0..10 *(681/682)* |
| `Height` | struct |  *(681/682)* |
| `Height.MinHeight` | f32 | -1..0.3 |
| `Height.MaxHeight` | f32 | 0..10 |
| `Height.FadeInSpeed` | f32 | 0..0.9 |
| `Height.FadeOutSpeed` | f32 | 0..0.8 |
| `GlobalTransparency` | struct |  *(681/682)* |
| `GlobalTransparency.MinOpacitySpeed` | f32 | 0..0.4 |
| `GlobalTransparency.FullOpacitySpeed` | f32 | 0..7 |
| `LayerAnimation` | list of strings | e.g. `foam01.tga`, `foam02.tga`, `foam03.tga` *(681/682)* |
| `Layer1Speed` | f32 | 0..12 *(681/682)* |
| `Layer2Speed` | f32 | 0..9 *(681/682)* |
| `Layer3Speed` | f32 | 0..25 *(681/682)* |
| `Layer4Speed` | f32 | 0..11 *(681/682)* |
| `DisplayLayer1` | bool | true 681 / 681 *(681/682)* |
| `DisplayLayer2` | bool | true 681 / 681 *(681/682)* |
| `DisplayLayer3` | bool | true 540 / 681 *(681/682)* |
| `DisplayLayer4` | bool | true 540 / 681 *(681/682)* |
| `StartOffset` | f32 | -0.9,0 *(1/682)* |
| `Length` | f32 | 0,10 *(1/682)* |
| `FixedLength` | f32 | 0,0.1 *(1/682)* |
| `FrontWidth` | f32 | 0,0.1 *(1/682)* |
| `ApertureAngle` | f32 | 0,1 *(1/682)* |
| `MaxAltitude` | f32 | 0,0.2 *(1/682)* |
| `MinAltitude` | f32 | -1.5,0 *(1/682)* |
| `UseRootAltitude` | bool | true 1 / 1 *(1/682)* |
| `MaxOpacitySpeed` | f32 | 0,15 *(1/682)* |
| `TextureName` | bool | true 0 / 11 *(11/682)* |

Strips per unit and their nodes (read from the bytes with the same-name `.dat` and, for a
boat, the conning tower its `.eqp` mounts from `data/Objects`, all three sets, 2026-12-14;
`opensh_fxdata::wake_strip::read_unit`, real-data group `real_wake_rules`): every strip's node
lies at the waterline of the assembled model (within 0.1 m). A ship has one strip on its
hull. A boat has its hull's (stock Type VIIC `NSS_Uboat7c_ShipWake`: 30 s, ±0.9, `Height`
−0.45 … 0.15, fade 0.7 / 0.1, `siaj_submarin.tga`, layers 12, 9, 10, 11 frames a second)
and three more in its tower's `.val` (`Turm7c_1_hd` … `_4_hd`; the XXI in its own file): the
tower's (`Turm7c_n_ShipWake`: 10 s, 20 quads, ±0.6 at 0.5, `Height` 0.19 … 0.56 or 0.6,
fade 0.9 / 0.1, `siaj.tga`, layers 10, 7, 8, 9 frames a second, sizes 2.0, 2.5, 1.5, 3.0) and
one on each periscope (`Turm7c_n_periscop F_ShipWake`, `… B_ShipWake`, children of the
periscope nodes: 5 s, ±0.1 at 0.38, `Height` 0.1 … 0.5, fade 0.9 / 0.8, layers 1 and 2 only,
10 and 7 frames a second, sizes 0.3, 0.5); the XXI also one on its snorkel (0 … 0.5). The
tower varies a little between variants (`Turm7c_2_hd`: periscopes 0.2 … 0.7 at ±0.1 / 0.4).
The stock medium merchant `NKC3`: one strip, 120 s, ±2.8 at 10, `siaj_nave.tga`, opacity
0.01 → 0.27, `Height` −0.45 … 0.2. The torpedo library's three steam models: ±0.15 at −2,
5 s (stock), opacity 0.2 → 5, `Height` 0 … 10 (`notes/content/units/weapon-models.md`).
Counts (`real_wake_rules_boats_have_their_roles`): stock 8 boat models with strips, 8 with a
tower strip, 17 mast strips; OAE 21 / 13 / 24; GWX 22 / 12 / 18.

### Units and height bands (our reading, Likely, 2026-12-14)

- **Lengths and speeds in 10 m and 10 m/s.** A merchant's start ±2.8 read as metres would
  be a strip narrower than its own beam; as ±28 m it is about the band of foam observed
  beside a medium merchant (0.7–0.8 beam each side of a 19.5 m beam); the Type VIIC's
  opacity 0.01 → 0.5 is then 0.1 → 5 m/s, full white from about 10 kn as observed at 5, 11
  and 15 kn (`notes/observed/presentation/wake.md`); a torpedo's 0.2 → 5 then makes a line
  a third to half as bright at its running speeds. `FastGenSpeedControl` windows are read
  in the same unit (the Type VIIC's bow pair 0.2 → 0.5: 2 → 5 m/s). The observer gave the
  same reading as an estimate (below). OpenSH: `opensh_core::units::WAKE_DATA_UNIT`.
- **`ShipWake.Height` is the depth of the strip's node below the sea** (positive down):
  the hull's band −0.45 … 0.15 holds its waterline node at the surface; a torpedo's 0 … 10
  holds any running depth; a periscope's 0.1 … 0.5 holds the raised scope at periscope
  depth and not the housed scope of a surfaced boat. Read so, the tower's 0.19 … 0.56 is the
  boat awash (the reference 1.9–5.6 m down: the casing under, the tower cutting the water),
  not the surfaced boat (its tower node then at the surface, outside the band); the hull's
  strip is the surfaced trail. A height read as the node's height above the sea fails the
  torpedo (never laid) and the periscopes (laid only above the water).
- **`FastGenHeightControl` is the generator node's height above the sea** (the opposite
  sign): the tower's generator (`Turm7c_1_siajC`, at the tower's front on the waterline,
  −0.58 … −0.18) is on with its node 1.8–5.8 m down, the same awash state as the tower's
  strip (0.19 … 0.56 deep); the bow generators' windows (VIIC −0.25 … 1.0) hold the stem
  at the surface. Read as depth, the tower's generator would need its node above the sea,
  never true for a node on the waterline.

OpenSH use: the hull's strip for the surfaced trail, the tower's for the wake of the tower
alone, a mast's for each feather, none with hull and tower under
(`documentation/rendering/effects/wakes.md`, "The wake strips from the data").
