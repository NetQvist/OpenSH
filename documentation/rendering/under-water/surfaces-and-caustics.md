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
- **The surface from below** (`ocean.wgsl`, `underside`): the wave normal (from the same
  filtered grids, blended towards vertical by 18% at 3 m to 50% at 32 m to retain
  nearby wave detail) turned to the water side. Inside Snell's window (refraction from
  IOR 1.34) the sky along the refracted ray (with the data's sky its sky picture,
  `sky_from_below`, not the sea's reflection picture, whose painted sun-glint streak every
  wave facet showed again as a flat white blob) and the sun as a lobe of the pixel's slope
  variance. Cloud shadow at the surface attenuates the bounded sun spot and the sun
  lighting the foam. Outside the window the surface reflects the water below
  (`water_glow`). Inside it the unpolarised Fresnel equations blend the reflection
  and transmission using both ray angles. The window's light is `UNDERSIDE_WINDOW_GAIN`
  0.4 of the sky and sun (not the radiance gain n² = 1.8), fades in over `UNDERSIDE_RIM_SOFT`
  0.35 of the refracted ray's height above the horizon (a soft, wave-broken rim). What the
  surface sends down to the eye has come down through the water like all daylight: the
  window's light by `exp(−K_d·d)` over the view ray, the mirror's glow by `exp(−K̄·reach)`
  (its hue kept), `reach` the view ray's length but no more than the window's longest slant
  to the eye's depth (`depth / 0.666`, `UNDERSIDE_WINDOW_COS`: the ray's length grows
  without end towards the horizon, the eye's depth does not), so window and mirror keep
  the ratio they have at the surface. Further than `WATER_RISE_DEPTH` away over that slant
  the surface's picture (window, sun, mirror, foam) fades into the glow in front of it,
  by `UNDERSIDE_IMAGE_FADE` 0.6 of `K̄ − c` a metre (*fitted*: the window against that glow
  as it was before the glow's growth got its end, "Light from above"; without it the
  sun's bounded spot stood as a disc with a ragged rim overhead at any depth). The surface
  is blue-grey close under, a bright
  window in a dim mirror at 10–15 m, a soft lighter window some 25 m down, and by 50 m
  only the water's own glow and the shafts, brighter towards the sun, with no rim
  ("Circles round the camera"); the
  sun's spot is widened (`UNDERSIDE_SUN_SPREAD` 0.01 slope variance) and bounded
  (`UNDERSIDE_SUN_MAX` 4, the hue kept). Wake foam overhead is a pale sheet in the data's
  `ShipWakeUnderWaterColor` (`rendering/effects/wake-foam-trail.md`, "Foam from below"); the
  whitecaps are the same patches as seen from above (`whitecaps`, `rendering/ocean/shading.md` "whitecaps",
  at their opacity there, `WHITECAP_OPACITY` 0.5) in the same colour and light, one foam
  layer with the wake's (the larger cover). Foam only lightens the water behind it, in that
  water's hue: its brightness against the water's at the surface (the mirror undimmed)
  from 1 to at most `UNDERSIDE_FOAM_OVER_WATER` 1.6 (the lit foam's own colour, through tens of metres of
  water, lost its red and drew saturated blue blotches over a 14 m/s sea). The foam's rows of the wake uniforms are written whenever they change,
  with or without wakes (`pass/ocean/foam.rs`, `write_wakes`). Then the water between
  camera and surface (`water_fog`), the foam with the rest: the wake fades into the
  water's colour with the distance like the hulls and the surface beside it. Waves
  break the window's edge into soft patches. Before, looking straight up from the boat's
  depth showed the window as a blown-out white disc with a hard ragged rim over a black
  surround, the same size at any depth; along the water the
  surface's streaks are as before (`tools/local/uwhull/`). Particles above the sea's mean
  level (spray off the crests) are not drawn with the eye under water (`effects.wgsl`):
  their part under a crest stood in front of the surface in full daylight, a sharp white
  half-disc cut by the wave.
- Particles below the surface are dimmed by the water above them and, seen from below,
  fogged by the water between them and the eye (no weather fog there).
- **Sun under water** (`forward.wgsl`, `water_sun`): below the surface the direct sun
  shines along its refracted direction. The hull, water glow and shafts use the
  same Fresnel transmission at the mean surface. The hull beam also scales by
  `cos θ_air / cos θ_water` to preserve flux through a horizontal patch, loses light
  over its extra slant distance and takes `WATER_SUN_DIRECT` 0.3, the share left as a beam (the
  waves spread the rest; at full strength the dived boat's deck and upper hull close up
  showed white, where the intended look is a soft grey).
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
