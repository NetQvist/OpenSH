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
- Document every pipeline/pass in `documentation/rendering.md` (create it with the first
  pipeline).
