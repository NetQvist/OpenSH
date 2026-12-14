# 0009 — Modern renderer: improve on the original, don't replicate it

**Status:** Accepted (2026-12-11). Amends 0001 ("the look is recreated from data and
observation").

**Context:** OpenSH must run the original data, but it does not have to be a 1:1 replica.
The original renders with 2005-era techniques (flat overcast lighting, no shadows, sky-only
water reflections, static sky dome, texture-based foam; the observer's screenshots of the original, 2026-12-11, `notes/observed/`). Modern GPUs and
wgpu/Vulkan allow far more, from the same assets.

**Decision:**

## Fidelity boundary
- **Faithful:** gameplay, simulation rules, content and data (units, missions, campaign,
  stats, UI functions). Anything that changes what the player can know or do stays consistent
  with the simulation: e.g. how far you can see in fog or at night follows the sensor/visibility
  rules (computed by the simulation, never by the renderer).
- **Improved freely:** how things look. Observations of the original are a reference for art
  direction (colour mood per time of day and weather, proportions), not a ceiling. A pixel-exact
  "classic look" is not a goal.
- Only original assets (from the user's data) plus procedural or locally generated content;
  OpenSH ships no art. Generated data (e.g. derived normal maps, upscaled textures) is made
  locally from the user's own files and never distributed.

## Target feature set (built incrementally, each behind quality settings)
- **Pipeline:** HDR linear rendering, physically based camera exposure (auto-exposure),
  tonemapping (filmic), bloom, colour grading; temporal anti-aliasing + optional MSAA;
  temporal upscaling; GPU-driven rendering (compute culling, indirect draws), LOD.
- **Materials:** physically based shading. Legacy materials (diffuse, specular colour/level,
  glossiness, alpha flags; `notes/formats/dat/README.md`) are mapped to roughness/metalness/
  specular; optional normal/roughness maps derived locally from the textures. Anisotropic
  filtering, block-compressed textures with full mip chains.
- **Sky and atmosphere:** physically based atmospheric scattering driven by real sun and moon
  positions (date, time, latitude/longitude), stars and moon; volumetric/procedural clouds
  matching the weather; the original environment colour tables (`env.md`) used as tint
  targets so the mood stays recognisable.
- **Ocean:** spectral (FFT) waves driven by wind speed/direction and sea state, foam from wave
  breaking and wakes (not just textures), Kelvin wakes, spray and bow-wave particles,
  reflections (screen-space + planar/probe), refraction, subsurface scattering, shoreline
  depth fade; underwater: volumetric fog, light shafts, caustics, surface seen from below.
- **Lighting and shadows:** cascaded shadow maps, contact shadows, ambient occlusion,
  clustered lighting for interiors (many small lamps), volumetric light/fog inside the boat,
  emissive gauges at night.
- **Weather:** GPU rain/snow particles, wet surfaces, lightning, wind-driven smoke and spray;
  storms as strong as the simulation's sea states.
- **Optional later:** ray-traced reflections/shadows/AO where wgpu exposes hardware ray
  queries, always with a raster fallback.
- **2D UI:** see 0008 (procedural/SDF redraw, high-quality filtering).

## Scalability
Quality presets from "low" (integrated GPUs) to "ultra"; every feature has an off or cheap
path. Vulkan first (0001); features needing extensions must have a fallback.

## Verification
Headless deterministic renders (0006) per feature; compared with observation screenshots
for orientation, scale and colour direction, not for pixel identity.

**Consequences:** The renderer is a large, ongoing project; `documentation/rendering/README.md`
documents each pass as it lands. The simulation must expose the state the renderer needs
(sun position, weather, sea state, wind) as data, and visibility for gameplay stays in the
simulation.
