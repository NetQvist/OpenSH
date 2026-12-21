# Rendering rules

- Use `wgpu`; request the Vulkan backend by default, allow override (`--backend dx12|gl`) for
  debugging.
- Every feature has quality settings and a cheap/off path. Never depend on Vulkan-only
  features without a fallback, noted in `documentation/rendering/README.md`.
- WGSL shaders live next to the render crate in `shaders/`.
- GPU techniques: explicit resource handles, bind-group layouts shared per pass, GPU-driven
  where it pays off; CPU-side structs for buffers are `#[repr(C)]` + `bytemuck`.
- OpenSH has its own modern look: HDR/PBR rendering, ocean, sky, shadows,
  weather, all from the data's assets plus procedural/locally generated data. Our own art
  direction (mood, colours, proportions) guides it.
- Gameplay visibility (fog/night/weather detection) is decided by the simulation, not the
  renderer; visuals must match it.
- Keep render code separate from parsing (`code-conventions.md`, "Layering and boundaries").
- **Per-view renderer state:** a state one view sets on the renderer every frame (the
  periscope's scene blur, a hidden world, the event camera's inset, the interior) stays set
  for the next view drawn; every other view that draws the main frame (the museum) clears
  what it has none of, or it inherits the game's blur (`modes::clear_game_views`).
- Every visual tool has a headless mode: deterministic frame (fixed size/camera/time),
  offscreen render, PNG output. Use it to verify rendering by screenshot. Keep surface/window
  code separate from drawing so both targets share one code path.
- Check a rendering change with `python tools/frame_review.py --video default` over the
  scenes it touches, in all three sets, against a sweep from before it (`--against`); look for
  a wrong picture's cause in the buffers of its `--frame-dump` first
  (`documentation/rendering/frame-capture.md`).
- Screenshot output goes outside the repo and never into `assets/` or the game install; images kept are
  JPG (`documentation-workflow.md`, "Images").
- Aspect ratios and UI scaling follow these rules: 4:3 to 21:9 (16:9 and 21:9 required),
  Hor+ 3D views, optics sized by screen height, 2D UI uniformly scaled from a 4:3
  reference canvas and anchored to screen edges, never stretched. Geometric UI (dials,
  needles, reticles, map lines) is drawn procedurally at native resolution; text uses SDF
  fonts; bitmaps get high-quality filtering. Test every screen at 4:3, 16:9 and 21:9.
- Document every pipeline/pass in `documentation/rendering/README.md`.
- Judge sea and hull effects (wakes, foam, bow waves, spray) from the user's camera angles
  and in a sea with long waves, not only in a calm sea from the default view: effects laid
  on the undisplaced grid slide off the hull once the waves displace it.
- Check the submarine waterline at rest and under way, broadside near sea level.
  Keep narrow contact shading on the model's cut. A generic wake alone must
  leave a calm sea unchanged when stopped.
- During a waterline crossing, keep the same renderer alive and move the
  camera through a sloping wave in both directions. Inspect the clipped mesh,
  sky and tint together. Freeze the sea during a pan to isolate shimmer from
  wave motion, then advance the sea to check the casing wash.
- For retained deck water, inspect the receding crest and log both rails
  past the point where the wave can no longer feed them. Check a repeat
  draw at the same game time and keep data streams and fallback drops exclusive.
- **Shader edits:** Rust builds never parse the WGSL, so an invalid shader (a call to an entry
  point, a reserved word such as `cast` or `smooth`) fails only at pipeline creation. After any `.wgsl`
  edit run one headless `gpu_*` test of the pass before building the viewer or the game.
- A uniform struct that gains a field changes on both sides: update the WGSL struct, and the
  size check `sizes_match_wgsl` in `opensh-render/src/gpu.rs` (a recurring gate failure).
- Graphics settings are our own standard options (quality levels, anti-aliasing, shadows,
  and so on); the data's assets always load at maximum quality, whatever
  the settings.

## Light, exposure and the stills that check them
- **Bounded emitters:** an emitter of point size (a star, a lamp, the sun's disc) has its peak
  radiance bounded before it reaches the HDR post-processing; bloom has no threshold, so one
  pixel far over white spreads into a disc.
- **Values that fall with the camera's travel:** a radiance that falls exponentially with a
  distance the camera can travel (depth, height) is stored relative to the camera's own level,
  never as it is: a 16-bit float target is normal only from 2^-14, and the filtered passes and
  the meter lose what lies below.
- **Data ranges:** before a value read from the data scales anything, check its darkest and
  brightest entry in every set (GWX's under-water fog colour is near black).
- **Angular boundaries:** a fitted factor on one side of an angular boundary (Snell's window,
  a reflection ramp) is applied to the other side too, or the boundary shows as a circle; a
  falloff by view angle has no finite end.
- **Checking a water term:** take stills from 5, 15, 50 and 130 m, looking level, straight
  down and straight up, by day, at dusk and at night, in stock, OAE and GWX; and straight down
  on a calm sea (`--wind 1`) from 50 m above.
- Check optional underwater visibility in matched external, surfaced and submerged
  periscope stills with the option off and on. Only the submerged external view
  should change. Compare nearby twilight shadows against brighter water in all sets.
- **Dark gradients:** measure the lossless image outside the HUD. Check fractional
  levels and exact black on the GPU. JPEG compression can remove a one-step dither.
- **Checking the sky:** before calling a sky misplaced, fit the camera to the still's stars
  or take its field from the camera's own data, never the default. Judge a star curve by the
  peaks and light per magnitude class at the game's metered exposure, not at a test's fixed
  one. Check a changed star, light or sun source at the night exposure in a still.
