# Rendering: 2D interface

## 2D interface

The game's menus, HUD and station screens (`documentation/ui/README.md`) are drawn by the GPU at
screen resolution into their own layer and composited by the tonemap pass after the tone
curve: the interface is neither lit nor exposed, and sits under the debug overlay.

- **Input** (`ui2d.rs`, renderer-neutral): `Renderer::add_ui_texture(&[MipLevel])` uploads
  an RGBA8 sRGB texture with the caller's mip chain (`mipmap::generate` rules) and returns a
  `UiTextureHandle`; `Renderer::write_ui_texture(handle, size, pixels)` writes new pixels
  into a one-level texture of the same size (no new texture or bind group) and redraws the
  layer on the next frame even when the frame set is unchanged (the game's map and crew
  screen under the HUD); `Renderer::set_ui(Some(&UiFrame { width, height, commands }))` takes
  `UiCommand::{Image, Rotated, Fill, ExtendEdges}` in screen pixels (sRGB straight-alpha colours);
  `None` stops compositing. `Renderer::set_ui_top(width, height, &commands)` sets
  commands drawn after every following frame's own (and alone, on a layer of that size,
  while no interface is set; empty removes them): the pass keeps the last `UiFrame`'s
  commands so either can change alone (the game's performance overlay).
  `opensh_ui::gpu::GpuUi` converts a `DrawList` and uploads the
  `TextureStore` on demand. `ui2d::blank_frame()` is a black, empty 3D frame for 2D-only
  screens and headless UI renders.
- **Layer** (`pass/ui2d.rs`, `shaders/ui2d.wgsl`): `Rgba16Float`, premultiplied
  sRGB-encoded values (see "Blending"), sized by the `UiFrame`, top-left aligned. It is redrawn only by the first frame after
  a `set_ui` (or `set_ui_top`) whose packed frame (quads, edge parameters, draw steps, size)
  differs from the one last drawn, or after the secondary view redrew a texture it shows;
  otherwise it is reused, so calling `set_ui` every frame with an unchanged interface
  records nothing (`FrameStats::ui_draw_calls` is 0 for reused frames). The three edge
  bind groups (layer, band, blur) are built once per layer and edge buffer, not per call.
- **Quads**: one instanced triangle-strip pipeline (96-byte instances: clipped area,
  destination, signed source rectangle, encoded tint or premultiplied encoded fill colour, turn
  (cos, sin, pivot), mode 0 image / 1 fill / 2 turned image);
  consecutive commands with the same texture are one draw, fills join any draw; one bind
  group per texture (no atlas: crops of sprite sheets are clamped in the shader, so sheets
  are used as they are). Blend `One, OneMinusSrcAlpha` on colour and alpha.
- **Blending** in gamma space, as the original's 2D interface blended: the filtered sample
  (linear light, below) is encoded to sRGB, multiplied by the tint's sRGB values and blended
  over the layer's encoded values; the tonemap pass (or the compose pass) blends the layer
  over the encoded frame and decodes the result, only where the layer covers anything (the
  3D elsewhere is untouched). The data's 50 % swatches (`bb00.tga`, `bkgr.tga`) so halve the
  encoded value beneath, as on the original's screens (the crew page's `TexFmt=0x5` boxes
  keep 8/15 of it: their alpha is loaded in 4 bits, `documentation/ui/pipeline.md`); the soft rim of the periscope's lens
  fades as `1 - alpha` of its picture (`notes/observed/ui/ui-blending.md`).
- **Sampling** mirrors the CPU reference `opensh_ui::raster` exactly: texels are read with
  `textureLoad` (never hardware-filtered, which would filter straight alpha), premultiplied
  in linear light and clamped to the source window at every mip level, so neighbouring
  sprite cells never bleed. Footprint ≤ 1 texel per pixel: Catmull-Rom bicubic on level 0
  (16 fetches, clamped to the premultiplied range); larger: trilinear between the two
  levels around `log2(footprint)` (8 fetches). Edges get the pixel's exact area coverage of
  the clipped destination, so fractional positions are anti-aliased. The magnifying
  filter is a graphics option (`GraphicsSettings::ui_filter`: Catmull-Rom, edge-directed,
  sharp bilinear; the `Screen` uniform's z) and unturned quads of a font atlas marked with
  `Renderer::set_ui_texture_text` are mode 3, re-cut for crisp text when that option is on
  (w): `ui-scaling.md`.
- **Turned quads** (`UiCommand::Rotated`: HUD needles, bearing rings, knobs): drawn from
  the item's own texture, no rotated copy. The strip covers the turned destination's
  bounds (`ui2d::rotated_bounds`) cut by the screen and the clip; each pixel centre is
  turned back about the pivot (`ui2d::rotate_point`) into the quad's own frame and sampled
  there with the rules above (the footprint is the unturned `src`/`dst` scale). Edge
  coverage is that of a pixel-sized box in the quad's frame (exact at 0° and 90°), times
  the clip's area coverage. The CPU raster does the same per pixel.
- **Side areas** (`ExtendEdges`, ADR 0008): ends the layer pass; a band pass averages the
  6-px edge bands of the content into a `max(w, h)`×4 `Rgba32Float` texture (one row per
  side), a blur pass box-blurs each row (radius `max(w, h) / 12`), a sides pass writes the
  opaque, darkened (45 % → 10 %) continuation outside the content (full-screen triangle,
  content discarded, no blending); then quads continue in a new pass. Same rule as
  `raster::extend_edges`. Difference: the CPU raster averages over its opaque background,
  the GPU layer over transparency (only visible if a backdrop's edge is translucent).
- **Cost** (RTX 4090, Vulkan, 1920×1080): see `documentation/ui/gpu-backend.md`, "GPU backend".

**Overlay:** `opensh_render::overlay::OverlayCanvas` draws panels and 8×8 ASCII text
(`font8x8`, ADR 0011) on the CPU; `Renderer::set_overlay` uploads it once and the tonemap
pass composites it (straight alpha, top-left aligned) until replaced. Tools/debug only; the
game UI will use the original fonts.

- **Redrawn panels** (the game's manual, F1 list and debug panels over the HUD, redrawn every
  HUD interval): one window-sized canvas is kept across redraws. The canvas tracks the
  bounds of the pixels it blends (`OverlayCanvas::drawn`); `restart` clears only those, and
  `take_changed` reports what was cleared and drawn since its last call (a new canvas
  reports itself whole once). `Renderer::update_overlay` writes that rectangle alone, from
  the image's own rows (buffer offset and row pitch, no copy), into the window-sized
  overlay texture; it writes the whole image when the texture is new or resized or a
  `set_overlay` image was written since. `set_overlay(None)` hides the overlay and keeps
  the texture's pixels, so a reopened panel clears the old rectangle in the same write.
  Same picture as drawing a new canvas each time (`overlay` unit tests).

Data scenes go through `opensh_render::import::SceneImporter` (the only module that knows
`opensh-assets` types): each part's submesh becomes one compacted `MeshData` (one material
per draw), meshes and textures shared between parts are converted once (`Arc` identity),
textures are sRGB, mask materials are double-sided.

The extension selects PNG (comparison) or JPG (keeping). The headless run prints adapter,
MSAA, timings (scene build, GPU init, upload, first and second frame including readback,
CPU record time) and frame counters, and warns if two renders of the same frame differ.

Demo scene (`demo::demo_scene`): checker ground, 2×5 spheres (back row dielectric red, front
row gold metal, roughness rising left to right), a box with an orientation texture (red
top-left and green top-right marker: detects flipped/mirrored UVs), an alpha-masked quad with
round holes, a light-mapped quad (checker on uv0 ×4, spot light map on uv1), a blended blue
pane.

Reference numbers (RTX 4090, Vulkan, 1280×720, MSAA 4x, demo scene: 15 draws, 22 k
triangles): upload ≈ 3–20 ms, second frame + readback ≈ 2–15 ms, CPU recording ≈ 0.2 ms.
