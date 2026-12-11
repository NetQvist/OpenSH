# Rendering rules

- Use `wgpu`; request the Vulkan backend by default, allow override (`--backend dx12|gl`) for
  debugging. Never depend on Vulkan-only features without a fallback note in documentation.
- WGSL shaders live next to the render crate in `shaders/`.
- The original targeted Direct3D 9 fixed-function/SM2-era hardware: reproduce the *look* from
  data (materials, textures, configs) and observation, not from shader code in binaries.
- Keep render code separate from parsing: parsers output plain CPU-side structs, the renderer
  uploads them.
- Every visual tool has a headless mode: deterministic frame (fixed size/camera/time),
  offscreen render, PNG output. Use it to verify rendering by screenshot. Keep surface/window
  code separate from drawing so both targets share one code path (ADR 0006).
- Screenshot output goes outside the repo and never into protected folders.
- Aspect ratios and UI scaling follow ADR 0008: 4:3 to 21:9 (16:9 and 21:9 required),
  Hor+ 3D views, optics sized by screen height, 2D UI uniformly scaled from a 4:3
  reference canvas and anchored to screen edges, never stretched. Geometric UI (dials,
  needles, reticles, map lines) is drawn procedurally at native resolution; text uses SDF
  fonts; bitmaps get high-quality filtering. Test every screen at 4:3, 16:9 and 21:9.
- Document every pipeline/pass in `documentation/rendering.md` (create it with the first
  pipeline).
