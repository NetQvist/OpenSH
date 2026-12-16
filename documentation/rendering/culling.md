# Rendering: culling

Part of the renderer docs ([frame.md](frame.md) has the frame and its passes).

Every drawn instance is culled on the CPU before sorting and encoding (`src/cull.rs`,
`renderer/prepare.rs` `prepare_draws`, `prepare_shadow_draws`), so a culled instance costs
no sort slot, instance upload or draw. Culling is pure rendering: it decides what is drawn,
never what exists or what the simulation sees (`instructions/code-conventions.md`, "Camera
state never feeds world state"). Settings: `CullSettings` (`Renderer::set_cull_settings`).

- **Bounds.** Each instance's world box is its mesh's bounds (kept at upload, renewed by
  `write_mesh`, so the CPU-posed crew figures' boxes follow their pose) through its
  transform. No vertex shader moves vertices, so the boxes are exact, not padded.
- **View frustum** (`CullSettings::frustum`, default on): a box wholly outside one of the
  six planes of the view's clip volume (taken from its view-projection matrix, so reverse-Z,
  the far plane and Hor+ widths are those the GPU clips with) is not drawn. Conservative
  (a box near a corner of the volume may pass), and the GPU clips at the same planes, so the
  picture is pixel-identical to drawing everything (`gpu_cull_is_pixel_identical_…`).
- **Per view.** Each view culls for its own camera and keeps its own draw list: the main
  view (whatever the player looks through: external, free, bridge, periscope and UZO
  optics with their narrow field of view, the gun stations, the rooms) and the event
  camera's inset ("Secondary view"), so an object behind the main camera but in the
  inset's view is drawn there and nowhere else (`gpu_cull_secondary_view_culls_…`). The
  recognition manual and museum draw one model (culled the same way, nothing to gain); the
  maps draw no 3D world.
- **Shadow casters, per cascade.** Opaque and masked instances are tested against each
  cascade's orthographic volume (its sides round the cascade's sphere, its sun side at the
  highest caster, its far side behind the slice), not the camera's frustum: a caster out of
  view whose shadow falls into view (a tall structure behind the camera) is kept. Each
  cascade draws only the casters in its volume, from its own range of the instance buffer.
  Also pixel-identical (the cascade's depth range is fitted to all casters as before).
- **Small parts far away** (`CullSettings::detail_pixels`, default 1 px; 0 = off): an
  instance whose bounding sphere has a radius under `cull::SMALL_PART_RADIUS` (4 m) and
  spans fewer than that many pixels across at its distance (from the view's vertical field
  of view and image height, so the periscope's zoom keeps them) is dropped from the view
  and from the shadow maps: fittings, small guns, crew figures, debris. Hulls, buildings
  and anything larger never go, at any distance within the view range. Not
  pixel-identical (a sub-pixel speck may lose its MSAA sample).
- **Rooms.** An interior frame draws only the room's own instances (the game passes no
  outside units in a room; the scopes are main-view stations of their own), so no outside
  world is drawn there; the room's instances are frustum-culled like any others.
- **Counters.** `FrameStats::culled_instances` (left out of the view), `instances` (drawn),
  `shadow_instances` (all cascades).
- **Cost** (`stress_cull_cost`, synthetic scenes at 1920×1080, 4× MSAA, 4 cascades at 2048;
  RTX 4090): convoy 48 ships 1632 → 236 instances, shadow casters 6528 → 95 (all cascades),
  CPU record 331 → 211 µs, GPU shadow 0.46 → 0.03 ms, forward 0.22 → 0.10 ms; periscope
  at 6× zoom 1632 → 102 instances; harbour 848 → 180 instances, shadow 3392 → 368. In the
  game (a stock convoy mission and a harbour mission at 1920×1080, the realtest build,
  means over 600 frames, GPU shared with other work so times vary): convoy free camera 727
  → 310 draw calls, 2204 → 781 instances, 713k → 569k triangles, 2900 → 192 shadow draws,
  encode 5.2 → 4.6 ms, GPU shadow 0.15 → 0.02 ms, forward 2.5 → 1.6 ms; bridge 727 → 256
  draws, 2204 → 843 instances, shadow draws 2900 → 446, encode 11.7 → 3.8 ms (the before
  run had hitches), forward 1.3 → 1.0 ms; attack periscope 727 → 299 draws, 2204 → 904
  instances, shadow draws 2900 → 434, encode 7.4 → 4.0 ms; harbour free camera 131 → 56
  draws, 119 → 33 instances, shadow draws 476 → 56, encode 3.4 → 2.7 ms. The triangles
  left are mostly the own boat and the nearest ships (and terrain), so the forward pass's
  GPU time falls less than the draw counts.
