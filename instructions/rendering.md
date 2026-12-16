# Rendering rules

- Use `wgpu`; request the Vulkan backend by default, allow override (`--backend dx12|gl`) for
  debugging.
- Every feature has quality settings and a cheap/off path. Never depend on Vulkan-only
  features without a fallback, noted in `documentation/rendering/README.md`.
- WGSL shaders live next to the render crate in `shaders/`.
- GPU techniques: explicit resource handles, bind-group layouts shared per pass, GPU-driven
  where it pays off (ADR 0009); CPU-side structs for buffers are `#[repr(C)]` + `bytemuck`.
- OpenSH improves on the original's look (ADR 0009): modern HDR/PBR rendering, ocean, sky,
  shadows, weather, all from the original assets plus procedural/locally generated data.
  Observations of the original guide art direction (mood, colours, proportions), not pixel
  identity. Never use shader code or anything else from the original binaries.
- Gameplay visibility (fog/night/weather detection) is decided by the simulation, not the
  renderer; visuals must match it.
- Keep render code separate from parsing (`code-conventions.md`, "Layering and boundaries").
- Every visual tool has a headless mode: deterministic frame (fixed size/camera/time),
  offscreen render, PNG output. Use it to verify rendering by screenshot. Keep surface/window
  code separate from drawing so both targets share one code path (ADR 0006).
- Screenshot output goes outside the repo and never into `assets/` or the original install; images kept are
  JPG (`documentation-workflow.md`, "Images").
- Aspect ratios and UI scaling follow ADR 0008: 4:3 to 21:9 (16:9 and 21:9 required),
  Hor+ 3D views, optics sized by screen height, 2D UI uniformly scaled from a 4:3
  reference canvas and anchored to screen edges, never stretched. Geometric UI (dials,
  needles, reticles, map lines) is drawn procedurally at native resolution; text uses SDF
  fonts; bitmaps get high-quality filtering. Test every screen at 4:3, 16:9 and 21:9.
- Document every pipeline/pass in `documentation/rendering/README.md`.
- Judge sea and hull effects (wakes, foam, bow waves, spray) from the observer's camera angles
  and in a sea with long waves, not only in a calm sea from the default view: effects laid
  on the undisplaced grid slide off the hull once the waves displace it.
- **Shader edits:** Rust builds never parse the WGSL, so an invalid shader (a call to an entry
  point, a reserved word such as `cast`) fails only at pipeline creation. After any `.wgsl`
  edit run one headless `gpu_*` test of the pass before building the viewer or the game.
- A uniform struct that gains a field changes on both sides: update the WGSL struct, and the
  size check `sizes_match_wgsl` in `opensh-render/src/gpu.rs` (a recurring gate failure).
- Graphics settings are our own standard options (quality levels, anti-aliasing, shadows,
  and so on), not the original's; the data's assets always load at maximum quality, whatever
  the settings.
