# Rendering: reflections in the sea

The sea mirrors hulls, buildings and the coast, not only the sky: a planar reflection pass
draws the view mirrored at sea level into a picture the ocean shader reads, distorted by the
waves, with the sky probe (`ocean/shading.md`, "Shading": the atmosphere along the reflected ray)
wherever the picture shows nothing. Code: `src/reflection.rs` (the mirrored view, CPU),
`src/pass/reflection.rs` (the pass, the picture, the ocean's bind group 2),
`shaders/forward.wgsl` and `shaders/terrain.wgsl` (`REFLECTION` override), `shaders/ocean.wgsl`
(`reflected_objects`).

## Technique

Planar reflection with a projective lookup, the classic water reflection of real-time
renderers (the Source engine's water, 2004; the planar reflections of Unreal Engine and
Crysis), distorted by the surface normal as in those engines' "bumped" water. Chosen over
screen-space reflections against the forward pass's colour and depth (as in Frostbite and
Unreal's SSR): the sea is drawn inside the forward pass, so SSR would need the pass split
and its MSAA colour resolved before the sea; and from a low eye most of a hull's reflection
shows faces the camera cannot see (the hull's flare and the underside of overhangs seen
from below the waterline in the mirror), which SSR has no data for, while the mirrored
draw has. The culling gives the mirrored view a short draw list, so the extra pass is
cheap ("Cost").

- **Mirrored view** (`ReflectionView`): the camera's view-projection times the reflection
  `y → 2L − y` at the mean sea level `L`, so an object above the sea lands in the picture
  exactly where the camera sees its reflection in a flat sea (`a_point_above_the_sea_maps_…`).
  The mirror flips every triangle's winding: the pass's pipelines take clockwise front
  faces. No pass when reflections are off, there is no sea, the room is drawn, or the
  camera is at or under the wave surface above it (the under-water view is unchanged).
- **Draws** (`Batches::build_reflection`): opaque and masked instances whose world box
  reaches above the sea and meets the mirrored view's frustum (`cull::Frustum` of its
  matrix; all of them with frustum culling off), after the view's and the cascades' draws
  in the one instance buffer; small parts dropped from the view stay out. Then the terrain
  tiles prepared for the view (`TerrainPass::draw_reflection`). Blended geometry, the sky,
  the sea, particles and precipitation are not drawn.
- **Pass**: one sample, HDR colour (cleared transparent: alpha marks what is covered) and
  depth, both kept and read by the sea. The forward and terrain shaders' `REFLECTION`
  variants discard everything below the mean sea level (`frame.water.z`) and leave out the
  fog and aerial perspective (the sea adds them along the reflected path). Its frame
  uniforms are the view's with the mirrored eye and forward direction, no sun shadows (the
  cascades are fitted to the camera's view and would be read from the wrong slice; a
  reflection is too broken by the waves to show them), and the water's surface put far
  below the eye (never "under water"; the wet hulls and the cut keep the mean sea level).
- **Lookup** (`ocean.wgsl` `reflected_objects`): at a surface point `p` the reflected ray
  `r` from the shading normal (the waves the pixel resolves; unresolved slopes widen the
  sky's cone instead). The picture's depth at the pixel's own position (where the flat
  sea's reflection is) gives the distance `d` from the surface to the reflected object
  (at most 200 m, `MAX_DISTORT_DISTANCE`, *our choice*; 200 m where nothing is reflected);
  the point `p + r·d` projected into the mirrored view is where the picture is read
  (bilinear), once more at the distance of the object found there. An object more than 1 m
  nearer than the water point (`REFLECTION_BEHIND`, *our choice*) stands in front of it and is
  not mirrored: the water behind a boat shows only the sky. So the distortion is the waves' true parallax: strong close to a hull, a
  broken, vertically stretched column under a far one. The read fades out over the
  picture's outer 2 % (the ray leaves the screen: the sky probe takes over).
- **Shading**: the object's colour gets the aerial perspective and the weather's fog over
  its distance from the surface (from the depth where it is read), then replaces the sky
  probe by its cover: `sky·(1 − a) + object`, times the water look's Fresnel term like the
  sky; the sea's own fog and aerial perspective over the camera's side follow as before.
  The sky probe itself carries the data's cloud banks where the data reflects them (their
  mirrored picture, the ocean's group 3: `sky-banks.md`, "In the sea"), so reflected objects
  stand in front of them; that part belongs to the sky and is drawn with any `Reflections`
  setting.
  Glint, body colour, foam and wakes are unchanged (the wake foam keeps the bare sky as
  its floor).
- **Each view its own**: the main view and the secondary view (the event camera's inset,
  `secondary-view.md`) each have a picture of their own size, drawn from their
  own camera in their own frame; removing the inset frees its picture.

## Settings

`GraphicsSettings::reflections` (`Reflections`): `Off` (no pass; the frame is pixel for
pixel as before reflections existed), `Low` (the picture at half the 3D image's width and
height), `High` (full size). The renderer's default is `Off`, so headless and test images
stay as they were (`graphics.md`); the game's Graphics page ("Sea reflections", file key
`Reflections`, `documentation/game/settings.md`) defaults to `High`.

## Cost

`stress_reflection_cost` (the 48-ship convoy of `stress_cull` on a sea at 6 m/s, seen from
a bridge in its middle; RTX 4090, Vulkan, MSAA 4×, the least time over alternating rounds,
GPU shared with other work so absolute times vary):

| Size | Mode | Reflection pass | Frame (GPU) | Draws / instances | CPU record |
|------|------|-----------------|-------------|-------------------|------------|
| 1920×1080 | Off | — | 0.57 ms | — | 221 µs |
| 1920×1080 | Low | 0.01 ms | 0.59 ms (+0.02) | 42 / 236 | 242 µs |
| 1920×1080 | High | 0.01 ms | 0.59 ms (+0.02) | 42 / 236 | 245 µs |
| 2560×1440 | Off | — | 0.82 ms | — | 214 µs |
| 2560×1440 | Low | 0.01 ms | 0.84 ms (+0.02) | 42 / 236 | 274 µs |
| 2560×1440 | High | 0.01 ms | 0.85 ms (+0.03) | 42 / 236 | 266 µs |

The pass draws few pixels (the hulls' mirror images) without MSAA, shadows or fog; the sea's
extra work is one depth read, one colour read and, where something is reflected, a second
depth read and the aerial perspective along the short path. The CPU adds the mirrored
view's culling and draw list (20–60 µs). In the GPU timing the pass is `reflect`
(`gpu.md`, "GPU timing").

## Tests and images

- `gpu_reflection_mirrors_a_hull_below_the_horizon` (`tests/it/gpu_reflection.rs`, 320×180,
  a red box hull 150 m ahead, sea at 3 m/s): the red hull's mirror image is centred on the
  row of its middle mirrored at sea level (100.7 against 100), nothing changes above the
  waterline or beside the hull, Low mirrors it too, the event camera's inset draws its own,
  the pass does not run from under the sea, and Off after High is pixel for pixel the frame
  before. Off was also compared with the build without the reflection shaders: the
  `ocean_shot` and `reflect_shot` Off frames are byte for byte the same.
- `examples/reflect_shot.rs`: three ship-like hulls at 120 m to 1.5 km, 3 and 8 m/s, noon
  and a low sun, eye at 3 m and 12 m, Off/Low/High (`tools/local/reflect/`).

## Not yet

Blended geometry, particles (smoke, spray, fire) and the sea's own crests are not
reflected; the reflection has no sun shadows; refraction of what is under the surface.
