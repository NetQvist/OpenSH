# 2D interface (`opensh-ui`)

The game's menus, HUD and station screens come from the original data: one layout file
(`data/Menu/menu_1024_768.ini`, format in `notes/formats/menu-ini.md`), its bitmaps (TGA),
bitmap fonts (`.off` + `.tga`, `notes/formats/off.md`) and the menu string tables. The crate
`opensh-ui` (ADR 0006 layer 4) turns them into a draw list for any screen size, following
ADR 0008. It has no game logic: screens set item state and read clicks.

## Pipeline

| Step | Module | What |
|------|--------|------|
| Parse | `opensh_formats::menu` | `MenuLayout`: fonts, settings, page list, items (ids, y-up `Pos`, materials with `Crop`, text ids, colours, raw keys); `StringTable` |
| Tree | `tree` | `UiTree`: parents from `ParentID` (fallback: the id's group, then page), canvas per page, absolute top-down canvas rectangles |
| Place | `placement` | `PagePlacement`: uniform scale, centred screen pages, anchored HUD pieces |
| Assets | `assets` | `TextureStore` (TGA → RGBA8 + sRGB-correct mip chain), `FontStore`/`BitmapFont`, `load_strings` |
| Draw | `draw` | `Ui::draw(pages, viewport, state, overrides) -> DrawList` (quads, fills, placed rects) |
| Raster | `raster` | CPU backend: `rasterize(list, textures, w, h, background) -> RgbaImage` |
| State | `state` | `UiState`: hover, pressed, selected, disabled, hidden, bitmap index; hit-testing and clicks |

Typical use: `Ui::load(vfs, "en", CanvasPolicy::Auto)`, `ui.tree.find_page("main")`,
`ui.draw(&[background, main], Viewport::new(w, h), &state, &overrides)`, then either
`raster::rasterize` (headless, today) or a GPU pass (later) over `DrawList::cmds`; feed
pointer events to `UiState::pointer_moved/pressed/released` with `DrawList::placed`.

## Reading the layout (summary of the format note)
- `Pos` is y-up and parent-relative: absolute top (y-up) = parent's + `y`, the item hangs
  `h` down from it; pages are `0,0,0,0`, so top-down y = canvas height − absolute y.
- Siblings are listed front to back: draw in reverse file order (backgrounds come last).
- `Crop` is (u, v, w, h) in texture fractions, origin top-left; negative w/h mirror.
  `Display=0` draws 1:1 from (u, v) for the item's size (the crop size is a placeholder);
  other modes stretch the crop over the item. Crops running off the texture are cut, not
  stretched.
- Colours are plain `0xRRGGBBAA` numbers (`0xFF` = opaque black). Bitmaps are multiplied
  by `Color`; text by `Color` × the state colour (`StatesColors`, or `CmdStatesColors`
  for interactive items). Buttons pick the material slot of their state (fallback slot 1,
  then 0); bitmap arrays show slot `UiState::value`; check boxes/radios slot 0/1.
- Text: `Text` id → string; `|` breaks lines (markup after `|` not decoded); trailing
  blanks count; of `;`-separated alternatives (`Kts;knots`) the first is shown (our
  choice, open). `TextFlags`: bit 0 centre, bit 1 right, bit 2 vertical centre (Likely).
- Movies (`.bik`) are not decoded; their area shows what lies beneath.

## Canvas per page
`CanvasPolicy::Auto`: a page is on the 1920x1080 canvas when any item reaches right of
x 1180 or is wider than 1100, else on 1024x768. Stock: all 4:3. OAE: 63 page-list entries
wide; GWX: 59 (the rest are the pages the mods left at stock positions). `Stock`/`Wide`
force one canvas.

## Placement on modern screens (ADR 0008)
- Scale `s = min(screen_h / canvas_h, screen_w / canvas_w)`, uniform. On screens at least
  as wide as the canvas that is the height ratio; a 16:9 page on a 4:3 screen fits the
  width (bars above and below).
- **Screen pages** (every page not in `placement::HUD_PAGES`) are centred whole. When the
  page has its own full-canvas backdrop (`has_backdrop`: a bitmap directly under the page
  covering 90 % of the canvas) the areas beside it are filled by `raster::extend_edges`
  (`DrawCmd::ExtendEdges`, emitted right after the backdrop so later markers and pop-ups
  do not leak into the sides):
  the outermost 6 px band of the page, averaged per row (or column), box-blurred
  (radius = screen size / 12), opaque and darkened from 45 % next to the page to 10 % at
  the screen edge. No black bars.
- **HUD pages** (`HUD_PAGES`, OpenSH data: the in-game HUD `layout` and the camera,
  console and interior/exterior overlays) are split into their top-level pieces (direct
  children of the page). Each piece gets an anchor per axis: at least 60 % of the canvas
  size → centre; else its centre in the first third → left/top edge, last third →
  right/bottom edge, otherwise centre. A piece keeps its scaled distance to its edge;
  descendants move with it. `overrides` (item id → `Anchor`) replace the derived anchor.
  The user UI scale (`Viewport::ui_scale`) multiplies `s` on HUD pages only.
- A preview starts with modal pop-ups hidden (`UiState::hide_modal_groups`: groups that
  cover 90 % of the canvas, i.e. dialogs with their click-capture layer).

## Drawing quality
- All blending in linear light with premultiplied alpha; output sRGB RGBA8.
- Downscaling: trilinear over the mip chain (`opensh_render::mipmap`, alpha-weighted).
- Upscaling: Catmull-Rom bicubic on level 0, clamped to the premultiplied range.
- Sampling never reads outside the quad's crop (no bleeding between sprite cells); quad
  edges are anti-aliased by pixel coverage.
- Bitmap fonts: the atlas glyph rectangles (clamped to the atlas) drawn like any other
  sprite. Metrics not in the files are ours: line height = tallest glyph; advance = glyph
  width (+1 px for proportional faces, whose atlas packs glyphs 1 px apart); space = the
  common width of a fixed-pitch face, else 40 % of the line height. The fixed-pitch
  typewriter face matches the observed main-menu text width to about 1 canvas px.
- Not yet: MSDF fonts, procedural redraw of dials/needles (ADR 0008 preference 1 and 2).

## Headless tool
```
cd src
cargo run --release -p opensh-ui --example page -- --data ../assets/stock \
    --page background --page main --aspect 16:9 --out ../tools/local/ui/main.png
```
Options: `--page` (repeat to stack; name, unique part of a name, or hex id), `--aspect W:H`,
`--height`, `--lang`, `--canvas auto|stock|wide`, `--ui-scale`, `--background RRGGBB`,
`--hover x,y`, `--show-modals`, `--list` (pages with canvas and mode), `--dump` (item tree).
A 1920x1080 page renders in 0.2–1 s (release, first use loads and mips the textures).

## Status (2026-12-12, checked by screenshot at 4:3, 16:9, 21:9 on all three data sets)
- Correct: main menu (positions, fonts, colours, hover, title alignment match the observed
  original), periscope and TDC screens, HUD pieces (stations column, officers, dials) at the
  screen edges, crew screen frame and texts.
- Not yet: runtime content (movies, live values, `%s`/`%d` placeholders, which pop-ups and
  tabs are visible, dial needle rotation, boat-type sheets on the crew/damage cutaway whose
  crops refer to another sheet layout), `Display` 1/3/4 specifics, list boxes and scroll
  texts, text markup after `|`, a GPU backend.

## Next steps for the game
- A GPU backend: one textured-quad pipeline (premultiplied alpha, linear blending into the
  sRGB target, trilinear sampler with clamp; bicubic in the shader for magnification), one
  texture per `TextureId` uploaded with its mips, draw `DrawList::cmds` in order after the
  3D frame. Until then the CPU image can go through `Renderer::set_overlay`.
- Screens set visibility/values (`UiState::set_visible`, `set_value`, `set_selected`) from
  game state and act on clicks returned by `pointer_released`.
