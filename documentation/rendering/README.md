# Rendering

Design of `opensh-render` (library) and `opensh-viewer` (thin executable). Rules:
`instructions/rendering.md`.

Status: **v2** — forward HDR renderer with one sun, cascaded sun shadow maps, a physically
based sky (atmosphere) as background with matching daylight, a spectral ocean surface with
wakes, effect particles (explosions, water columns, smoke, fire), hemispheric ambient, MSAA,
bloom, histogram auto-exposure (sky-weighted, flash-clipped, per scene kind), a mild local tone step, ACES tonemap (a neutral curve indoors; the under-water tint laid after it), a compose pass for FXAA, render scale and gamma, motion vectors with TAA, temporal upscaling and motion blur, HDR output, offscreen readback and window output sharing one drawing path.

## Files

| File | Covers | Read when |
|------|--------|-----------|
| `frame.md` | Conventions, scene API, frame and passes. | Read first when touching the renderer, the scene API or pass order. |
| `culling.md` | Culling: frustum, small parts, shadow casters. | changing what is drawn or skipped. |
| `secondary-view.md` | The secondary view (picture in picture): own target, own camera. | the event camera, reflections or any second picture. |
| `ocean/README.md` | Ocean surface geometry, shading, wave reflections, sun glitter and water colour. The wave model is in `documentation/ocean.md`. | changing how the sea is drawn. |
| `reflections.md` | Reflections of hulls, buildings and the coast in the sea: the planar reflection pass, its lookup, settings, cost. | changing what the sea mirrors. |
| `terrain.md` | Terrain rendering. | changing land drawing. |
| `forests.md` | Forests: the data's vegetation patches stamped onto the land by terrain type and season, trees drawn as instances with distance thinning. | changing trees on the land. |
| `under-water/` | Under water (`README.md`): the water volume and its optics, tint and exposure, surfaces and caustics, the sun shafts (`pass/sun_shafts.rs`). | touching the submerged view. |
| `effects/` | Effects: input and determinism (`README.md`), `wakes.md`, `wake-foam-trail.md`, `wake-wash-and-cost.md` (wakes, Kelvin waves, foam, trails, the hull wash), `particles.md` (explosions, columns, smoke, fire, storm spray), `follow-on-effects.md` (effects started by other effects), `surface-mark.md` (the mark over a dived boat), `quality-cost.md` (quality, cost, game mapping). | changing wakes or explosions, smoke, water columns, fire. |
| `hulls-in-water.md` | Hulls in the water: the sea deforms round the hulls; surfacing and diving looks from each station's motion. | changing how hulls meet the sea. |
| `propeller-wash.md` | Propeller wash. | changing screw wash. |
| `interiors.md` | Interiors: rooms, dials, interior camera and frame; the flood water in the rooms (ours, `pass/room_water.rs`); the props that move by their own state graphs. | changing interior rendering. |
| `animation.md` | Keyframe clips from controller tracks, poses, binding to model nodes, viewer playback, vertex morphs. | touching model animation. |
| `animation-crew.md` | Crew figures: rosters, sockets, idle clips, reactions, faces, movement. | touching the crew in the 3D rooms. |
| `crew-life.md` | Crew life (walking, tired pace, the faces' mood) and the viewer attention (eyes and turns following the view). | touching the crew extra or the crew's gaze. |
| `state-materials.md` | State-driven materials: indicator bulbs (`SelfColor`), cracked gauge glass (`TextureChanger`), lit windows at night (`CityLights`); switched instances and the shader's window glow. | touching interior bulbs or glass, lit windows, or the material uniforms. |
| `texture-animation.md` | Animated textures: the data's `AnimatedTexture` flip-book, the sheet check, the material clock and UV transforms. | animating a material's texture or touching the material uniforms. |
| `sinking.md` | Sinking ships. | changing how ships go down visually. |
| `hull-marks.md` | Hull damage marks: scorch and dirt splotches where shells, torpedoes and bombs struck (the data's `VisualDamage`), deck blast marks (no holes, no soot stains, nothing below the data's `MinDamage`). | changing how hits mark a hull. |
| `land-sites.md` | Land sites (batteries, flak, searchlights, structures) drawn with their models, turned to their heading. | changing how land sites are drawn. |
| `moving-parts.md` | Gun mounts, the fitted conning tower, radar aerials, control surfaces, torpedo-tube doors, torpedo launches, the fittings (aerial, flag, deck crew, hatches), OAE's victory pennants. | animating a model part or a torpedo launch; the career tower on the boat; turning radars; fittings and pennants. |
| `periscope.md` | Periscope and snorkel masts and the eyepiece. | changing periscope or snorkel raise/lower, the snorkel's hinge pose, or the optic overlay. |
| `gunfire.md` | Gunfire and air combat visuals. | changing muzzle flashes, tracers, shells, aircraft fire. |
| `lighting.md` | Sun cascades, contact shadows, ambient occlusion, bloom, exposure, local tone, light units, outdoor fill and point lights. | changing lighting or tonemapping. |
| `graphics.md` | Display quality: MSAA, FXAA and TAA, render scale, gamma, anisotropy, vertical sync, HDR output; the compose pass; their cost. | changing anti-aliasing, the render scale, HDR output or the frame's last pass. |
| `temporal.md` | Motion vectors, temporal anti-aliasing, the temporal upscaler, motion blur; quality, cost, credits. | changing anything that uses the previous frame. |
| `sky.md` | Sky: physically based clear-sky atmosphere; the data's sky picture, haze band, sun and occludable halo. | changing the sky. |
| `weather.md` | Weather and night: API, mission keys, shading, values, cost, viewer. | changing rain, fog, clouds or night. |
| `clouds.md` | Volumetric clouds: the clouds setting, density, overcast and storm, the data's colour and fog, lighting, blue-noise jitter, the block march and temporal resolve, the panorama for the sea's reflection, the Beer shadow map and light shafts, cost, references. | changing the cloud layer's look or cost. |
| `sky-banks.md` | The data's cloud banks (GWX's sky-scene emitters): reading, closed-form puffs, the quarter-resolution banks pass, the sky's compositing and the sea's mirrored banks. | changing the sky's data-driven cloud sprites. |
| `storm.md` | Storm colours and rain shafts, distant rain, lightning (schedule, sprites, light, thunder), rain splashes, lens droplets, the cloud transition wipe. | changing lightning, splashes, lens drops or weather changes in the sky. |
| `gpu.md` | Backends and adapters, GPU memory, errors and device loss, GPU timing. | choosing backends, handling GPU errors or measuring GPU cost. |
| `frame-cost.md` | The game's frame cost in heavy scenes: how to measure it, CPU by stage and GPU by pass before and after, what was wasteful, what is left. | profiling the game or making a frame cheaper. |
| `frame-survey.md` | The rendered frame over representative scenes of every set: the benchmark (`tools/frame_bench.py`), the baseline table, the bottlenecks ranked by cost × frequency, what was fixed, the proposals. | finding what to make cheaper next, or re-measuring after a change. |
| `frame-capture.md` | The buffers behind a still (`--frame-dump`), a still's graphics settings, comparing stills, sweeping scenes (`tools/frame_review.py`). | debugging a wrong picture or checking a rendering change. |
| `screenshots.md` | Headless screenshots and their command lines. | making a render image from the command line. |
| `ui-backend.md` | The 2D interface drawn by the renderer. | changing how UI draw lists reach the GPU. |
| `ui-scaling.md` | Low-resolution art on large screens: the interface's filters, crisp text, sharpening, surface detail, texture filtering; measurements; the upscaled-cache and ML proposal; credits. | changing how 2D art or textures are magnified. |
| `tests.md` | Rendering tests. | adding or running renderer tests. |
| `renderer-path.md` | Path to the modern renderer. | planning renderer milestones. |
