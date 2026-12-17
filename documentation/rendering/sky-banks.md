# Rendering: the data's cloud banks on the sky

The sky scene's particle emitters (`data/scene.sim`, `notes/formats/sky-scene.md`, "Cloud
banks") drawn as faint soft sprites ("puffs") around the viewer. Only a set whose file
carries cloud emitters has them (GWX today: 18 banks); stock's file is empty and OAE's holds
another sky effect only, so neither draws any. Nothing is keyed to a set: the reader takes
every emitter whose bitmaps are all named `cloud_puff`.

## Reading (`opensh_app::sky_banks`)

- `read` walks every node of the sky simulation file, takes each `ParticleGenerator` /
  `FastParticleGenerator` with the generator reader (`opensh_assets::particle_gen`) and its
  `SphereRadius`, `Wind.GlobalWind`, `UseShipWakeColor` and `IsDensityModifierActive`, and
  the node's `WaterReflection` controller's `Reflection` (GWX: every bank 1).
- `load` keeps the cloud emitters, resolves their textures (embedded in the file) and turns
  each bitmap into the renderer's `DataBitmap` with the weapons' effects' conversion
  (`data_effects::data_bitmap`: global scales, colour keys to linear, the colour keys'
  opacity as the opacity curve), then back from metres to the sky scene's units.
- Hooks: `sky_banks::apply(&vfs, &mut renderer)` in the game window, the headless stills
  and the viewer (`Renderer::set_sky_banks`).

## Placing the puffs (`opensh_render::sky_banks`)

Closed form from the effects' clock, no state: each of a layer's
`min(MaxParticles, rate × life)` puffs lives its data life over and over, its phase spread
evenly over the life (the banks are fully formed on the first frame), reborn at a new
random place on its bank's emission disc (radius `EmissionArea[0]`, across the bitmap's
direction). Over its age it rises along its direction at its speed and creeps with the
bank's own `GlobalWind` drift × the bitmap's `WindCoef`; size × the size curve, opacity ×
the opacity curve, colour from the keys, a random turn. Positions are the sky scene's own
(the viewer at the origin), so the banks stay put around the viewer as the sky does.
A bank is placed for a view only when its sphere (`SphereRadius` round its place) meets
that view (`sky_banks::bank_in_view`: inside the view's side planes, not wholly behind the
viewer).

*Our reading / choices*:
- The sky scene's units are drawn as they stand in a rotation-only view (the banks at
  1100–1400 units round the viewer against GWX's dome of about 2500 and its sky objects at
  2250); only the angles matter.
- `Weight` is not applied: as a share of gravity in these units it would drop every puff
  out of the sky within its 600 s life.
- The puffs lie flat (level quads). The generator (`FastParticleGenerator`) stores no
  alignment and no aspect; flat-lying puffs at the data's sizes give what an agent playing
  the original with GWX sees (`notes/observed/presentation/clouds.md`): a horizon bank's
  puff (385–1100 units at 1100 out, 33–70 up) is a streak 20–57° long and 1–3° thick low
  over the level view, the overhead bank's puffs are wide soft patches straight up.
  Sizes, the textures' own alpha (mean 0.1–0.35) and the size and opacity curves are
  applied as read; the blend mode is alpha (`Blending` 0).
- Opacity × `OPACITY_FIT` 0.03 (*our fit*): as read, the overhead bank's hundreds of flat
  puffs, each wider than its height, sum to an even pale veil straight up that hides the
  data's cloud layer (sRGB 156, 165, 172 ± 2 in GWX's heavy fog at 19:35 even at 0.15,
  where the original shows its sky picture and cloud layer with soft grey blotches, 106,
  129, 143 ± 14); without the banks 96, 118, 132 ± 7, at 0.03 116, 134, 145 ± 5 with the
  layer's streaks seen through.
- `SphereRadius` is the emitter's bounds, used to keep a bank out of a view its sphere
  misses. The data's values fit that reading: 2 m (a few 1 and 10) on the ships', boats'
  and objects' spray generators (their `.val` and `.sim` files in stock and GWX), whose
  emission discs are 0.02–1.2 m, and
  3000 on the sky's banks, the far distance of GWX's sky scene (`EnvData.Camera` 3000), so
  every bank's sphere holds the viewer and no bank is ever left out (GWX draws as before).
  It does not scale or move the puffs: placed on a sphere of 3000 they would shrink to 0.4
  of the angles that match the original (below).
- The puffs keep their data spin (0 in every bank: no random turn).
- The wake's colour (`UseShipWakeColor`; the colour tables' `ShipWakeAboveWaterColor`,
  linear, as the foam takes it) multiplies the puffs of the banks that ask for it.

## Drawing (`pass::sky_banks`, `shaders/sky_banks.wgsl`, `sky.wgsl` `sky_banked`, `weather.wgsl` `wx_banks_over`)

Main view only, with any clouds setting but Off, outdoors over the sky background. The
puffs are drawn as flat-lying sprites into a quarter-resolution `Rgba16Float` picture,
summed without sorting (rgb opacity × colour × texture, a opacity; the puffs are faint, so
the sum stands for an optical depth). The sky pass (group 2) reads it where nothing else is
drawn: coverage `1 − e^(−Σa)`. With the data's sky picture the mean colour is a display
colour as the picture's (keys × texture × wake colour, in the picture's radiance); in fog
(level 1 and up, `fog_share`) and in rain or snow it fades into the band's colour (the
tables' `FogColor` as stored) by the fog along the view, as the scene's objects do, while
the sky picture behind is not fogged (the data's sky fog ends lie beyond the far distance):
GWX's heavy fog then shows fog-coloured banks over its picture, as the original does. With
the model sky it is lit as the flat deck is (its light from above over π ×
`SKY_BANK_LIGHT` 1.6, *our fit*: the streaks a little paler than the cover, and the sun's
forward lobe through it), then faded by the air out to the deck's distance along the view
(`wx_over_sky`). The banks stand in front of the sky picture, sun, moon, stars, both cloud
layers and the fog on the sky (the original keeps them readable in heavy fog), behind all
world geometry. Not in the secondary view.

**In the sea** (`ocean.wgsl` `reflected_banks`): the banks the data reflects
(`WaterReflection` `Reflection`; every GWX bank) are drawn a second time, before the forward
pass, into a quarter-resolution picture of their own, with the sky's view after the mirror
`y → −y` at the horizon (each puff below the horizon where a flat sea shows it). The sea
(the ocean's group 3, the sky pass's group 2 layout) projects its reflected sky ray into
that picture and puts the banks in front of the reflected sky, lit as in the sky pass (the
shared `weather.wgsl` `wx_banks_over`), behind the reflected objects (`reflections.md`). The
ray is the flattened one the reflected sky picture and cloud layer are looked up along
(`REFLECTION_FLATTEN`), so the banks stay among the clouds they stand with; the read fades
out over the picture's outer 2 % as the objects' does. Always with the sky (whatever the
`Reflections` setting, which is the objects' pass): with any clouds but Off, the main view,
the sea drawn, the eye above it; the secondary view's sea has none. At GWX's opacities the
banks are faint in the sky and the sea's reflectance makes their mirror images fainter still
(under one 8-bit level in the viewer's partly cloudy daylight still from 3 m up).

## Cost

About 2 700 puffs in GWX (8 horizon banks of 30 large puffs, 8 of 195–225 small ones, the
overhead bank's 425 and the high southern bank's 285): CPU placement once per frame, the
puffs uploaded for the view and again for the sea's mirror (about 260 KB per frame over the
sea), each drawn at a quarter resolution. Measured with the clouds (`clouds.md`, Cost).

## Tests

- `sky_banks::tests` (unit): banks formed from the start, the same time placing the same
  puffs, `a_bank_is_in_a_view_by_its_sphere`.
- `gpu_data_sky_banks_in_the_sea` (`tests/it/gpu_data_sky.rs`, 160×90, a dense white bank
  3.3° up over the data sky picture): the reflected bank brightens the sea under the horizon
  beside the sun's glitter (+2 levels against 28 in the sky), the farther sea and the sky
  are unchanged, an unreflected bank shows in the sky only; a bank just off the edge whose
  puffs reach into the view shows with GWX's sphere and is left out with none; the clouds Off
  draw neither.
- `real_sky_banks_only_where_the_data_has_them` (opensh-app, real data): GWX's 18 banks,
  each `SphereRadius` 3000 and reflected.

## Not yet

The bank picture (and its mirror) in the secondary view; `IsDensityModifierActive` (0 on
every bank, so nothing thins them with the weather); `WaterReflection` `ClipHeight` (0 on
every bank, below every puff; not applied).
