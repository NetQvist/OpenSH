# Rendering: secondary view

Part of the renderer docs ([frame.md](frame.md) has the frame and its passes).

A second camera on the same world, drawn small before every main frame: the game's event
camera following a torpedo (`documentation/game/event-camera.md`, "Event camera"). Code:
`src/renderer/secondary.rs`.

- **API.** `Renderer::set_secondary_view(Some(SecondaryView { camera, width, height,
  world }))` each frame; `None` removes it. The targets (HDR, MSAA HDR, depth, an
  `Rgba8UnormSrgb` picture) are created when the size changes and kept otherwise. The
  picture is registered as a 2D interface texture (`UiTextureHandle`, returned and
  `secondary_view_texture()`, stable while the size stays): the caller draws it with a
  `UiCommand::Image` in its `UiFrame` wherever it likes (under a border, over the HUD). The
  interface layer is redrawn every frame while a view is set, so it shows the new picture
  without a new `set_ui`. No CPU readback (`read_secondary_view()` is for tests).
- **What it draws.** The main frame's instances and lighting (or, with `world:
  Some(SecondaryWorld { lighting, instances })`, an outdoor world given by the caller — for
  an interior main frame or a hidden own boat), with sky, sea and its wakes, terrain,
  weather, precipitation, ship effects, combat and particles, all derived for its own
  camera (the nearest wakes and particles around it), the volumetric clouds with pictures
  and a history of its own (its sea and its cloud shadows read the main camera's panorama
  and shadow map as the last main frame left them, `clouds.md`). Always outdoors (interior
  mode is ignored). Cheaper than the main frame: no sun shadows (0 cascades), no bloom, no
  exposure metering — it is tonemapped with the main view's auto-exposure state (manual
  exposure when the world is given, as the main view's is then the room's), lifted by
  `ocean::SECONDARY_UNDERWATER_EV` (4 EV) while its camera is under water (the main view
  is usually above it; fitted to the original's torpedo-camera inset), no overlay or
  interface. MSAA is the renderer's (the pipelines are shared); with TAA it keeps a history
  of its own (`temporal.md`). Its picture format
  needs a tonemap pipeline variant of its own; `prepare_secondary_view()` makes it ahead
  (the game calls it behind the loading screen), so the first view builds no pipeline.
- **Frame.** The passes share their per-frame buffers (frame uniforms, ocean and wake
  uniforms, particles, tonemap uniforms) with the main frame, so the secondary frame is
  recorded by `encode_frame` with its own targets into its own command buffer and
  submitted just before the main frame's, in the same `render_to_surface` /
  `render_image` call: the queue applies each buffer write before the next submission, so
  each frame reads its own values and the main frame is byte for byte as without the view.
  The main frame's stats stay `last_frame_stats()`.
- **Cost** (RTX 4090, Vulkan, 1920×1080 main frame with the sea and the demo scene, frame
  plus readback, GPU shared with other work so runs vary): a 321×211 view (the
  event camera at 1080 lines) +0.2 ms in the quietest run, without the sea ±0; CPU record
  30–90 µs for the view (`stress_secondary_cost`).
