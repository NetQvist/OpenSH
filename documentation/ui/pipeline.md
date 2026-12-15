# 2D interface: pipeline, layout, canvas, drawing quality, headless tool

## Pipeline

| Step | Module | What |
|------|--------|------|
| Parse | `opensh_formats::menu` | `MenuLayout`: fonts, settings, page list, items (ids, y-up `Pos`, materials with `Crop`, text ids, colours, raw keys); `StringTable` |
| Tree | `tree` | `UiTree`: parents from `ParentID` (fallback: the id's group, then page), canvas per page, absolute top-down canvas rectangles |
| Place | `placement` | `PagePlacement`: uniform scale, centred screen pages, anchored HUD pieces |
| Assets | `assets` | `TextureStore` (TGA → RGBA8 + sRGB-correct mip chain), `FontStore`/`BitmapFont`, `load_strings` |
| Draw | `draw` | `Ui::draw(pages, viewport, state, overrides) -> DrawList` (quads, fills, placed rects) |
| Raster | `raster` | CPU backend: `rasterize(list, textures, w, h, background) -> RgbaImage` |
| GPU | `gpu` | GPU backend glue: `GpuUi::set(renderer, list, textures, w, h)` → `Renderer::set_ui`; `gpu::render_image` (headless) |
| State | `state` | `UiState`: hover, pressed, selected, disabled, hidden, values, texts, list rows, sliders, angles, scroll; hit-testing, `UiEvent`s |
| Widgets | `widgets` | `Display` modes (centred, three-/nine-slice, rotation), check box, list and slider geometry |
| Text | `format` | printf subset for the strings' `%d`/`%s`/`%.0f` placeholders (`format(template, &[Arg])`) |
| Dials | `dials` | `cfg/Dials.cfg`: needle items, value ↔ angle |
| Front end | `screens`, `missions`, `settings` | screen stack, the menu flow, single-mission list, settings model |

Typical use: `Ui::load(vfs, "en", CanvasPolicy::Auto)`, `ui.tree.find_page("main")`,
`ui.draw(&[background, main], Viewport::new(w, h), &state, &overrides)`, then either
`raster::rasterize` (CPU reference, headless) or `GpuUi::set` (GPU, drawn over the
frame by the renderer; see "GPU backend") over `DrawList::cmds`; feed
pointer events to `UiState::pointer_moved/pressed/released` with `DrawList::placed`.

## Reading the layout (summary of the format note)
- `Pos` is y-up and parent-relative: absolute top (y-up) = parent's + `y`, the item hangs
  `h` down from it; pages are `0,0,0,0`, so top-down y = canvas height − absolute y.
- Siblings are listed front to back: draw in reverse file order (backgrounds come last).
- `Crop` is (u, v, w, h) in texture fractions, origin top-left; negative w/h mirror.
  `Display=0` draws 1:1 from (u, v) for the item's size (the crop size is a placeholder);
  other modes stretch the crop over the item. Crops running off the texture are cut, not
  stretched, unless by less than a texel: that is the crop's rounding (the stock
  binoculars' quarter pieces `0.00195313, 0, 1, 1` of 256 texels), read as the edge, and
  the piece keeps its whole item (cut, it fell 1.7 px short of its mirrored twin at
  2492 × 1319 and left a seam).
- Textures: a 32-bit TGA whose header declares no alpha bits still uses its fourth byte
  as alpha (`assets::decode_tga`; GWX `BarBkgrTransp.tga` and OAE `BkgrDepthRudder.tga`, all
  texels alpha 0, are the transparent backings of the dial bar; read as opaque they drew
  black boxes behind the GWX dials and log).
- Check boxes whose `CheckBoxWidth` is the item's width are pictures over the whole item
  (GWX `Dials switch` 910x198: the four dial faces incl. the rudder's `Hauptruder` and the
  compass ring; `Icons switch` 942x130: the log's icon plate; slot 2, the normal unchecked
  state, is the lit `_1` picture). Squeezed into a square box they showed as thin ellipses.
- Colours are plain `0xRRGGBBAA` numbers (`0xFF` = opaque black). Bitmaps are multiplied
  by `Color`; text by `Color` × the state colour (`StatesColors`, or `CmdStatesColors`
  for interactive items). Buttons pick the material slot of their look
  (`state::ButtonLook`): disabled 0, normal 1, selected 2, hovered 2 (else 3, the only
  highlight of slot-3-only message-box bars), down 3 — down only while the pointer that
  pressed the button is still on it, or while the game lights it (`set_lit`); dragged off
  it springs up and the release clicks nothing; fallback slot 1, then 0. The push buttons
  (periscope, UZO and TDC fire buttons, card tick/cross, cover and gramophone buttons)
  repeat the normal cell in slot 2 and keep the pressed cell in slot 3; GWX's firing lever
  has a hover cell of its own (safety tag lifted). Text keeps the state colours (hovered
  text in the highlighted colour). Bitmap arrays show slot `UiState::value`; check boxes/radios slot 0/1.
- Text: `Text` id → string; `|` breaks lines (markup after `|` not decoded); trailing
  blanks count; of `;`-separated alternatives (`Kts;knots`) the first is shown (our
  choice, open). `TextFlags`: bit 0 centre, bit 1 right, bit 2 vertical centre (Likely).
- Movies (`.bik`) are not decoded; their area shows what lies beneath.

## Canvas per page
`CanvasPolicy::Auto`: a page is on the 1920x1080 canvas when any item reaches right of
x 1180 or is wider than 1100, else on 1024x768. Stock: all 4:3. OAE: 63 page-list entries
wide; GWX: 59 (the rest are the pages the mods left at stock positions). `Stock`/`Wide`
force one canvas. `UiTree::set_canvas` moves one page to another canvas (its items keep
their y-up positions) for pages the rule cannot tell: the event camera's page follows the
HUD page's canvas (`documentation/game/event-camera.md`, "Event camera"; the mods rebuilt it next to
their 1920x1080 HUD with no wide item, and on 768 lines OAE's frame runs off the top).

## Drawing quality
- Texels filtered in linear light with premultiplied alpha; layers blended in gamma space
  (sRGB-encoded values, premultiplied), as the original's 2D (`documentation/rendering/ui-backend.md`,
  "Blending"); output sRGB RGBA8. Items whose `MatFlags` lack bit 0 draw their pictures
  opaque; the pictures of `TexFmt=0x5` items are loaded with 4 bits per channel, rounded
  (`assets::to_rgba4`; the crew page's half-black boxes so let 8/15 of the background
  through, as observed); both by texture key prefixes (`assets::mark_material_blends`).
- Downscaling: trilinear over the mip chain (`opensh_render::mipmap`, alpha-weighted).
- Upscaling: Catmull-Rom bicubic on level 0, clamped to the premultiplied range (the GPU
  can use an edge-directed or a sharp-bilinear filter instead, and crisp text:
  `documentation/rendering/ui-scaling.md`; the CPU raster always draws Catmull-Rom).
- Sampling never reads outside the quad's crop (no bleeding between sprite cells); quad
  edges are anti-aliased by pixel coverage. Unturned pictures of the layout are placed on
  whole screen pixels (`draw::snap_to_pixels`), as the original's lay at its native
  resolution: pieces that meet on the canvas meet on screen at any scale (with fractional
  edges both covered part of the shared pixel and the clear colour showed through a 1-px
  seam: the stock binoculars at 1920 × 1080 and 2492 × 1319, CPU and GPU alike). Turned
  quads and fills keep fractional edges.
- An item tinted fully transparent at run time (`UiState::set_tint` with alpha 0) draws
  nothing but stays placed (its rectangle still counts, e.g. for an optic's opening).
- Bitmap fonts: the atlas glyph rectangles (clamped to the atlas) drawn like any other
  sprite. Metrics not in the files: line height = tallest glyph; advance = the glyph
  rectangle's width, no letter spacing (fitted to the original's station titles:
  `notes/observed/ui/hud.md`, "Station title label"); space = the common width of
  a fixed-pitch face, else the width of the digit `0` (fitted), else 40 % of the line
  height. The fixed-pitch
  typewriter face matches the main-menu text width observed in screenshots of the original (`notes/observed/ui/front-end-menus.md`) to about 1 canvas px.
  Typographic quotes no face has (cp1252 „ ‘ ’ “ ”, used by some German and French
  strings) borrow the plain `"` / `'` glyphs (ours); a code without a glyph (the no-break
  space) advances by a space (`game/languages.md`, "Fonts").
- Not yet: MSDF fonts, procedural redraw of dials/needles (ADR 0008 preference 1 and 2).

## Headless tool
```
cd src
cargo run --release -p opensh-ui --example page -- --data ../assets/stock \
    --page background --page main --aspect 16:9 --out ../tools/local/ui/main.png
```
Options: `--page` (repeat to stack; name, unique part of a name, or hex id), `--aspect W:H`,
`--height`, `--lang`, `--canvas auto|stock|wide`, `--ui-scale`, `--background RRGGBB`,
`--hover x,y`, `--tick SECONDS` (menu time, the ticker's position), `--show-modals`, `--list` (pages with canvas and mode), `--dump` (item tree),
`--keys` (with `--dump`: each item's less common keys, e.g. `HorizSlide`, `IdGroup`).
A 1920x1080 page renders in 0.2–1 s (release, first use loads and mips the textures).
