# Rendering: path to the modern renderer

## Path to the modern renderer

The structure is meant to grow, not be replaced:

- **Passes**: the frame is shadow cascades → forward (with sky) → resolve → effects → exposure
  (histogram compute) → bloom → tonemap. Next passes slot in between: depth pre-pass before
  forward; aerial perspective on geometry; colour grading inside
  tonemapping; TAA/upscaling replacing MSAA resolve. A small frame-graph (named transient
  targets, per-pass bind-group layouts) should replace the hand-written `encode_frame` with
  the next pass (there are seven now: shadows, forward with ocean and sky, effects,
  exposure, bloom, tonemap).
- **Materials**: `MaterialDesc` gets normal/roughness/emissive maps and the legacy → PBR
  mapping lives in `opensh-assets`. Light maps stay a multiplier on diffuse.
- **Lighting**: `Lighting` becomes sun + moon from simulation state; the hemisphere colours
  already come from the atmosphere (`Lighting::daylight`), a directional sky irradiance
  (spherical harmonics or a small cubemap) replaces them next, plus clustered local lights
  for interiors.
- **GPU-driven**: instance data is already a flat array of matrices and draws are batched by
  (pipeline, material, mesh) and culled on the CPU per view and per shadow cascade
  (`culling.md`); moving it to a storage buffer with compute culling and indirect
  draws keeps the same scene API. Handles are dense indices for that reason.
- **Uploads**: mip generation is on the CPU (deterministic, simple). Block compression and
  streaming will move this to a background job or a compute pass.
