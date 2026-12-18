# Rendering: ocean grids and geometry

Part of `rendering/ocean/README.md`.

- **Preparation** (`OceanSet`, `PreparedCascade`): each grid gets a full mip chain (2×2
  box, CPU) and a table of the slope variance each mip level no longer resolves (mean
  `h_x² + h_z²` of level 0 minus that of the level). Two `texture_2d_array`s (layer =
  cascade), `Repeat` sampling, trilinear + 16× anisotropic. Format `Rgba32Float` when the
  adapter offers `FLOAT32_FILTERABLE` (requested if available), else `Rgba16Float` (packed
  on the CPU; `Renderer::ocean_texels` says which).
- <a id="upload"></a>**Upload** (`ocean/set.rs`, `pass/ocean/grids.rs`,
  `shaders/ocean_blend.wgsl`): the window's sea worker (`opensh-app/src/sea/worker.rs`) prepares
  every grid set it evaluates into an `OceanSet` with the renderer's `OceanUploader` (its
  device and texel format): the mips, the texels packed in the GPU's format and written
  from the worker thread into a mapped upload buffer (below), the variance tables, the foam
  samples, a CPU copy of the heights, and the second moments of the slopes and heights,
  also mixed with the set before it (`E[a·b]`). A frame hands the renderer the two sets
  around the shown time and the weight (`set_ocean_blend`: only the statistics are worked
  out, in microseconds; the render thread copies no texels). When a frame draws the sea, a
  new set's upload buffer is first copied into the set's own storage buffer on the GPU
  (`OceanSet::record_upload`, once per set), then a
  compute pass blends the two sets' buffers into the sampled textures (storage-written,
  every mip level and cascade, one dispatch per level), unless the same blend is already
  there. A set's buffer lives as long as the set (the worker holds up to eight sets ahead,
  ≈ 8.4 MB each at 3 × 256² `Rgba32Float`); a dropped set's buffer goes back to the
  renderer's pool (`SetPool`, up to four) for the next set. The upload buffers
  (`MAP_WRITE | COPY_SRC`) are a ring of their own (`Staging`): the worker takes a mapped
  one of the set's size (or makes one mapped at creation), copies the packed texels in and
  unmaps it; after the submission that copied from it the renderer maps it again
  (`OceanPass::after_submit`, after each of its submissions), and it comes back to the
  free list (up to six) once the GPU is done with it; a set dropped before it was shown
  hands its upload buffer back the same way. So the sets made every frame or two
  allocate and free no GPU memory and the queue holds no writes of theirs
  (`rendering/frame-cost.md`; test: the end of `gpu_ocean_blend_matches_the_cpu_blend`). The box filter is linear, so the blend of
  the mips is the mip of the blend; the blend's variances follow exactly from the moments
  (`(1 − w)² E[a²] + 2w(1 − w) E[ab] + w² E[b²]`; sets not built one after the other: blended
  linearly), the foam threshold from the blended samples, the heights from the blended
  probes. Frames match the old CPU blend byte for byte (`gpu_ocean_blend_matches_the_cpu_blend`).
  While motion vectors are on, a new blend first copies the displacement shown so far
  (every level) into a texture of its own: the previous frame's sea, for the waves' motion
  vectors (`ocean.wgsl` `vs_motion`, `rendering/temporal.md`, "Motion vectors").
  Frames that draw no sea (a room, a map over the view) upload and blend nothing; the next
  frame that draws it shows the sets of its own time (the worker keeps evaluating for the
  heights the effects and the world use).
  A foam threshold is set on the CPU too: the Jacobian quantile (4096 fixed points, all but
  the smallest cascade, each cascade averaged over a box of its cells about
  `WHITECAP_TEXEL` = 4 m wide, as the shader reads it) at the whitecap coverage of the wind
  (`ocean::whitecap_coverage`, *our fit* to the original, `notes/observed/presentation/sea-state.md`:
  none up to 3.5 m/s (`WHITECAP_ONSET`), 0.4 % at 5 m/s, 2 % at 8, 4 % at 10, 6 % at 12,
  9 % at 15, 13 % from 20; linear between; several times the open ocean's
  `3.84·10⁻⁶ U^3.41` of Monahan & O'Muircheartaigh 1980, 1 % at 10 m/s and 4 % at 15, which drew
  a few small specks where the original shows patches everywhere). Each set has its own
  wind below which there are none: stock 9, OAE 7, GWX 5 m/s (`WhitecapFoam::onset` from
  `opensh_app::foam::whitecap_onset` by the data profile; twoteam/behaviour_spec_two_team.md
  5.10 (A), no data key holds them); above it the table's coverage ramps in over 1 m/s
  (`ocean::whitecap_coverage_above`, `WHITECAP_ONSET_RAMP`, *our choice*: stock still 4 % at
  10 m/s, as observed). The onset is applied where the pass takes a blend
  (`OceanPass::set_blend`, the threshold worked out again for the lower coverage). The foam ramps in over a
  Jacobian range around the threshold of at most 0.12, narrowed to the standard deviation of
  the sampled Jacobians (on a calm sea the Jacobian hardly varies, and a fixed 0.12 ramp put
  lacy foam on most of the surface at 1–2 m/s). The same samples give the axis the waves run
  along (`FoamRamp::axis`, sign unknown: `atan2(⟨2 Dxz (Dxx + Dzz)⟩, ⟨Dxx² − Dzz²⟩)/2`),
  along which the whitecaps are smeared and streaked.
- **Geometry**: a camera-centred polar grid (`ocean::polar_grid`): a centre vertex and rings
  of `segments` vertices, radius growing geometrically from 0.25 m to `max_distance`
  (100 km), radial step 3× the angular one (grazing views foreshorten it). One mesh, no
  seams or T-junctions; it does not rotate with the view. The vertex shader adds the summed
  cascade displacements, each sampled at the mip level of the local vertex spacing, so the
  mesh never aliases short waves; far away the mips reach the mean and the sea becomes a flat
  plane. Then `y −= d²/2R` on the map sphere (ADR 0014, `R` = 6,875 km, setting
  `curvature`), so the sea ends at the true horizon. Vertices beyond the camera's far plane
  are clamped just in front of it (reverse-Z), so a short `far` does not cut the sea.
  The camera changes only the level of detail, not the sea: every lookup (vertex
  displacement, per-pixel slopes, Jacobian, foam noise, the wakes' patterns) is at a world
  point (`cascade_offset`), and the vertices sliding over the waves with the camera move
  the height drawn at a world point by about a tenth of the waves drawn there, under a
  pixel (a CPU mirror of the mesh, 10 m/s, 512 segments, the camera walked round a point
  at a fixed distance: 7 mm at 10 m, 14 mm at 30 m, 48 mm at 100 m, 45 mm at 300 m, waves
  0.35–0.53 m s.d.; `drawn_sea_at_a_world_point_hardly_moves_with_the_camera`; a vertex
  mip bias of 1.5 instead of 0.5 halves that but flattens the mid-distance waves by 15 %,
  1024 segments too, at four times the triangles).
