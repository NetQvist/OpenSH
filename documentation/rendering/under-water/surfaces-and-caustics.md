# Rendering: under water, surfaces and caustics

- **Surfaces under water** (`forward.wgsl`, `underwater_weight`, `water_environment`,
  `water_hemisphere`): below the mean sea level (blended in over the first 0.6 m) a
  surface's surroundings are the water, not the above-water sky and sea. Ambient light by
  the normal (`water_hemisphere`). Snell's window transmits 93% of the sky ambient
  on an upward-facing surface just below the water. Its directional share is
  the irradiance of a uniform cone (half-angle 48.2°) on a tilted surface
  (`window_share`, the horizon-clipped sphere-light form, Snyder 1996, history): about a
  fifth of the upward value facing sideways, none facing more than 138° from the zenith.
  At depth, a fitted fraction `0.45 (1 − exp(−K̄·depth))` spreads over all orientations
  with the same average projected share `(1 − cos α)/2`. This softens the transition
  from deck to keel. Only the directional sky component carries caustics.
  The rest of the sphere is the water's glow (`water_glow`: the glow looking down mixed
  with up to `WATER_GLOW_FLOOR` 0.6 of the glow looking level, from 20° below level, in full from 49°, so the reflection seen along the water keeps its fitted brightness; the single-scattering glow
  straight down is a tenth of the level one, and a hull's underside seen from below and
  the surface outside Snell's window came out black). Before a linear blend by the normal gave a vertical side half the sky's light,
  and the GWX boats' hulls (one light-grey paint texture, sRGB mean about 130, over the
  whole hull and saddle tanks) came out pale blue-white from below, brighter than
  the water around them, while the stock boats' dark-green bottoms hid it; the side now
  takes the water's dim blue and only the deck facing the window stays light
  (`tools/local/game/gwxhull/`). The reflection is the sky inside
  the window (`cos θ > 0.666`, IOR 1.34, edge smoothed ±0.06) and the water's glow outside
  it (total internal reflection of the water below). Paint meets water, not air: its
  normal-incidence reflectance drops from 4 % to 0.3 % (`(1.5 − 1.34)² / (1.5 + 1.34)²`,
  history). Before, a wet, glossy hull bottom seen from below at a grazing
  angle reflected the above-water sky at full Fresnel and showed as a smooth, pale
  blue-white shape (in the stock academy navigation course, the
  destroyer's hull near the surface beside the darker, deeper boat); the hull now shows
  its red bottom paint, dark (`tools/local/game/hullmat/`).
- **The surface from below** (`ocean.wgsl`, `underside`). The sky and the
  reflection of the water below use the wave grids with 55 % of the short slopes
  recovered from the filtered bands. The solar beam gets all the resolved detail.
  Inside Snell's window the view refracts into the sky (`sky_from_below` reads
  the sky picture). Outside, total internal reflection shows `water_glow`.
  Unpolarised Fresnel transmission uses the air and water angles at the facet.
  Where a pixel straddles the critical angle (IOR 1.34), the unresolved slope
  variance and the normal's turn across the pixel set the width of the transition.
  The transmitting part uses its centre angle to avoid a singular derivative.
  At the zenith the panorama's last row converges to one mean of eight bearings
  (`weather.wgsl`, `wx_volume_over`), so tiny changes in the normal cannot spin
  the overhead clouds around a point.
  - **Sunlight** (`underside_sun`). Refract the incident sunlight into the water
    at each wave facet. The tilt sensitivity of the refracted beam converts the
    remaining slope variance to angular variance. A narrow core and a diffuse
    shoulder spread out with distance, each losing peak brightness as its area
    increases. Cloud shadow at the surface affects the sun and foam. Cloud deck,
    fog and solar elevation further limit the direct beam.
  - **Depth**. With the game's zero diffuse falloff, let `p` be the view length
    times the luminance of the water extinction. The share of the surface image
    surviving the data's fog fade is multiplied by `exp(−(6.5, 2.7, 2.1)p − 3p²)`
    (RGB, a visual fit). Red fades first. The lost contrast gives way to the
    same directional water glow as the background. With nonzero diffuse
    falloff, the sky and sun use `water_light`. The mirror keeps its hue and
    dims by `exp(−K̄·reach)`, with reach limited to the longest slant through the
    window (depth / 0.6657). Beyond `WATER_RISE_DEPTH` both fade by a further
    0.6 of the positive difference between mean falloff and extinction per metre.
  - **Foam**. Wake foam overhead uses the data's `ShipWakeUnderWaterColor`
    (`rendering/effects/wake-foam-trail.md`, "Foam from below"). The same
    whitecaps show on both faces (`whitecaps`, `rendering/ocean/shading.md`).
    The larger of wake and whitecap coverage sets the opacity. Foam can
    brighten the water behind it up to 1.6 times, keeping the water's hue
    to avoid saturated blue blotches on rough seas. The foam fades with
    the rest of the surface. The renderer writes the foam uniforms whenever
    they change, even without wakes (`pass/ocean/foam.rs`, `write_wakes`).
    Spray above mean sea level is hidden from submerged cameras so it cannot
    show in full daylight through the underside of a wave (`effects.wgsl`).
- Particles below the surface are dimmed by the water above them and, seen from below,
  fogged by the water between them and the eye (no weather fog there).
- **Sun under water** (`forward.wgsl`, `water_sun`): below the surface the direct sun
  shines along its refracted direction. The hull, water glow and shafts use the
  same Fresnel transmission at the mean surface. The hull beam also scales by
  `cos θ_air / cos θ_water` to preserve flux through a horizontal patch, loses light
  over its extra slant distance and takes `WATER_SUN_DIRECT` 0.3 of the transmitted sun
  as a beam (*our fit*). For the diffuse light on models, `water_hemisphere` weights
  the rest of the horizontal solar flux by the water's scattering albedo per channel
  and divides by π (*our choice*). The water column and the paint share the same
  cloud transmission and Fresnel terms (`water_solar_flux`). This light follows the
  projected window share without caustics, so the upper casing picks up more of it
  than the keel. Dark water scatters less. With the sun down this term is zero.
  `gpu_under_water_diffuse_sun_reaches_shaded_paint` isolates the fill on a vertical
  plate under an overhead sun with no diffuse sky or fog along the view.
- **Caustics** (`forward.wgsl`, `caustics`): the data's caustics on the nodes that carry
  the `Caustics` controller (`opensh_assets::caustics`; 211 / 643 / 571 in stock / OAE /
  GWX, on hull, tower, weapon and sensor meshes).
  The picture is `data/Misc/caustics.tga` (512 × 256 grey: four alike 512 × 64 frames
  stacked, each a light network at its top fading to an even grey at its bottom), set with
  `Renderer::set_caustics_texture` (frame binding 15; the game's `MissionSky` and the
  viewer hand it over from the data, `opensh_app::caustics`). Each material of such a node
  is a variant with `MaterialAsset::caustics` (`ModelBuilder::caustic_material`), carried by
  `MaterialDesc::caustics` into the material uniforms (`caustics`: `ScaleX`, `ScaleY`,
  `ScaleZ`, `OffsetY`; `caustic_tile`: the frame's band). The frames loop at the
  controller's `FPS` (16 on almost all) as a 1 × 4 flip-book of the texture animation code
  (`Caustics::flip_book`; `texanim::AnimatedMaterials` rewrites `caustic_tile` when the
  frame changes, on the simulation clock). Placement, *our reading* of the names (no
  description in our sources): along the node's own axes, across the band
  `u = (ScaleX·x + ScaleZ·z) / 8` (the band is 8 times as wide as tall; ours), down it
  `v = OffsetY + ScaleY·y`, clamped to the band (half a texel in, so the next frame never
  bleeds in). With the data's values (`ScaleY` −0.3 … −1, `OffsetY` 0.4 … 0.6 on hulls;
  torpedoes −7 and 0.8, `ScaleZ` 3) the network sits round the node's waterline and fades to
  the even grey a metre or two below it. The grey modulates the light at twice its value
  (mid-grey leaves it as it is; *our reading*, the usual "modulate 2x"): the direct sun in
  full and the window's diffuse light at half (`CAUSTIC_AMBIENT`), times the cloud deck's
  sun transmittance and the sun's height (none at night or under overcast) and fading over
  14 m of depth (`CAUSTIC_FADE`, ours). Materials without the controller get none.
  OpenSH keeps this reading (graphics: our choice; whether the picture is laid out as 32
  tiles of 64 × 64 is to be checked from the bytes before any change).
  Before, OpenSH drew its own procedural network (two layers of drifting ridged noise,
  anchored to the world) on every surface under water. Comparison (game headless, the dived
  VIIC: side, astern and looking up at 08:00 and noon; local, not tracked):
  `tools/local/caustics/sheet_before_after.png`. Tests: `gpu_render_caustics_follow_the_data`
  (no pattern without the controller, the picture's columns across a plate with it, the
  next frame a sixteenth of a second later), `real_texanim_caustics_from_the_data` (the
  picture is a 1 × 4 sheet; the sensors library builds materials with caustics in every
  set).
