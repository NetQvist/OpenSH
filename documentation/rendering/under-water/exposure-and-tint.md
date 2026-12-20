# Rendering: under water, exposure and tint

- **External camera option**. The window and headless stills apply the same
  `[Video] UnderwaterVisibility` setting in `Scene3d::compose` (off by default).
  Only the main external orbit view receives it. `lift_dark_water` in
  `renderer/prepare/uniforms.rs` adds up to 1.5 EV to the displayed frame
  according to the far water's linear luminance. Independently, it limits a
  dark tint's opacity to 0.55 at each screen edge according to that tint's
  linear luminance. Both adjustments are full at 0.01 and fade out by 0.06.
  They ease in over the first metre after the last corner of the near plane
  goes under. The exposure meter, water extinction, interface, secondary views
  and simulation keep their usual inputs.

- <a id="tint"></a>**Tint** (`tonemap.wgsl`, `Params::water_tint`;
  `UnderwaterLook::tint_along`, `Renderer` `water_tint`, `water_cut`): a see-through layer
  of the tables' `UnderwaterUpColor` / `UnderwaterDownColor` lies over the under-water part
  of the 3D picture (the 2D interface not included), with their factors as its opacity
  (display values, the 3D view only). At the picture's top and bottom edges the mix follows the depth of
  the point `UNDERWATER_TINT_REACH` 100 m out along that edge's line of sight (through the
  middle of the edge): at or above the surface the up colour, 100 m deep or more the down
  colour, a straight blend between; down the screen a straight blend from the top edge's to
  the bottom edge's. It follows the camera's depth and pitch, not the boat's: looking up near
  the surface the up colour (stock by day 125,152,181 at 0.2), from 100 m down or looking
  steeply down the down colour (stock 2,15,30 at 0.7, 0.9 at night; GWX 1,3,5 at 0.6 by day
  and black at 1.0 from a sun 6° high down). The tint follows the tone curve so the
  meter cannot undo it. For bright upward rays the blend shifts from display values
  to linear light with the same tint and opacity. This keeps the sun visible behind
  a dark tint. Two smooth ramps weight this change, one over ray heights 0.35–0.8
  and one over luminance above the tint of 0–0.16. The near-plane projection and
  forward direction give the elevation per pixel even on a rolled camera.
  With the camera crossing the surface only the part below
  the waterline takes it, the part above shows the above-water picture untinted: the tonemap gets the
  waterline as a line in the picture (`prepare::uniforms::waterline_cut`, where the
  near-plane point lies below the surface above the camera, the same test as
  `eye_underwater`), so the tint also lies on the under-water strip of a camera just above
  the water. Before, the whole picture took it while the camera was below the surface and
  none of it while above (stills, game headless, the external camera at the surface: `tools/
  local/game/look/r7misc/`, local). There is no lower limit on the tint:
  GWX's black down colour at 1.0 makes its picture black from dusk to dawn looking steeply
  down or from about 100 m; the floor below lifts the fog colour only.
- **Dark gradients** (`tonemap.wgsl`, *our choice*). For SDR, the tinted scene rounds
  to the two neighbouring 8-bit sRGB levels in proportion to the fractional part.
  A fixed threshold per pixel shared by the three channels keeps greys neutral and
  stills steady. This happens before the interface and before the first 8-bit target,
  including the compose pass's input. HDR retains its floating-point result.
  `gpu_under_water_dark_tint_preserves_fractional_steps_and_black` checks a half
  step, a repeat frame and an opaque black tint.
- **Exposure near the waterline.** With a data sky the main automatic meter
  eases from the sky's target at the local surface to full underwater metering
  at 85 cm depth. `surface_meter` blends in stops after correcting for the
  water's storage gain. A short dip leaves less excess exposure on emerging.
  The eye keeps adapting throughout. Manual exposure and insets are unchanged.
- **Exposure at depth.** The auto exposure meters the frame in full (adaptation
  strength 1 instead of 0.75) and shows its average at the far water's own display
  brightness instead of mid-grey (`UnderwaterLook::key_ev`: the fog colour's luminance
  through the tonemap's curve, against the meter's key; −0.25 EV for the stock day's
  50,84,103, −2.5 for a night's 12,21,24) plus `UNDERWATER_EXPOSURE_EV` 0.25, its upper
  limit raised by `UNDERWATER_MAX_EV_RAISE` 2.5 EV: the water shows its fog colour at
  every time of day and in every weather in the
  brightness its table gives it. Shown at mid-grey, every water looked alike and a hull in
  a dark water (a night's, GWX's) came out white. With the above-water metering the water
  was half as bright as intended by day, dark grey at dusk and black at night.
- <a id="pre-exposure"></a>**Pre-exposure** (`frame.wgsl` `water_eye_gain`, `water_stored`;
  `Renderer::water_eye_gain`): everything an eye under water sees is stored
  `exp(K̄ · the eye's depth)` times brighter (`UnderwaterLook::eye_gain`: the inverse of the
  glow's fade with depth; 1 from the data, whose light does not fall with depth), times what lifts a dim water's level glow to
  `UNDERWATER_STORE_LEVEL` 1/32 (`store_gain`: 1 for the stock day's water, about 8 for
  GWX's, some thousands at night; from the frame's sun, sky and moon,
  `FrameUniforms::water_downwelling`), at most 30 000 a channel (`WATER_STORE_MAX`: a blast's
  flash far down), a pixel that is not a number stored black. The factor is in the frame
  block (`water_optics[0].w`; 1 above the water) and applied where the water's fog is
  (`water_fog`, `water_veil`, the sky pass's water, the sun shafts). It comes out again:
  the tonemap's exposure is divided by it for a manual exposure and for a secondary view
  (which borrows the main view's metered exposure, times the main frame's factor); the
  main view's meter adapts on the frame as stored. With the camera's depth the scene
  darkens as the frame is stored brighter, so the state as it is keeps the picture: the
  exposure follows the depth at once, without adapting. When the dim water's lift changes
  (the camera passes the surface, the light fades) the state is carried over to the new
  frame (`ExposureUniforms::anchor[2]`, `ExposureReading::rebased`), so the picture does
  not jump. Its limits stay those of the
  scene: the upper one counts from the eye's depth. `Renderer::read_exposure` reports the
  scene's own values (+19 EV looking down from 86 m at noon). Why: the frame targets are
  16-bit floats, normal from 2⁻¹⁴ and 0 below 2⁻²⁴, and the filtered passes do not keep the
  subnormals between. The water's glow 45 m down is about 2⁻¹⁵: where a channel fell under
  2⁻¹⁴ the picture changed hue, an oval round the view's centre looking down; from some
  60 m down (and in GWX's water from a few metres) the frame was 0, black at any exposure.
- **Reflected highlights** (`forward.wgsl`, `submerged_reflection`). Full metering
  can leave pale paint almost white at depth in dark water. For exterior models the
  renderer compares reflected light with the horizontal water glow across the sun,
  both before spectral attenuation. The reference is independent of camera direction.
  A fitted soft roll-off grows with optical depth, retaining differences between
  bright panels. Local lights and emission bypass it. The usual spectral attenuation
  and view path through the water still apply to the result.
