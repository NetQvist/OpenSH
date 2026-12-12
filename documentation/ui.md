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
  screen edges, crew screen frame and texts; the front-end flow below.
- Behaviour per widget (format findings in `notes/formats/menu-ini.md`, "Widgets at
  runtime"): `Display` 1/3/4/5, check boxes, list boxes (rows, selection, arrows, wheel),
  horizontal selectors, sliders (drag, steps), knobs and needles (drag or set angle),
  edit boxes, word wrap and scrolling, the main-menu ticker, `|` line breaks, printf
  placeholders, modal groups hidden at start, the message box.
- Not yet: movies (blank), boat-type sheets on the crew/damage cutaway, tooltips, the
  logarithmic dial, credits text (`credits.crd` not decoded), career/academy/museum/
  multiplayer logic (pages shown as stubs).

## Runtime state (`state`)
`UiState` holds everything the data does not: `set_visible`, `set_enabled`,
`set_selected` (check boxes, radio groups via `IdGroup`), `set_value` (bitmap-array frame),
`set_text` (replaces an item's string; use `format::format` for templates), `set_rows` /
`select_row` (lists and selectors), `set_slider` (0..1), `set_angle` (degrees clockwise,
`Display=5` items), `set_scroll`, `tick(dt)` (ticker). Input:
`pointer_moved/pressed/released`, `wheel`, `text_input`, `key` with `DrawList::placed`;
they return `UiEvent`s (`Clicked`, `Toggled`, `Selected{item,row}`, `Scrolled`,
`DialTurned{item,degrees}`, `SliderChanged{item,fraction}`, `TextEdited`,
`TextSubmitted`). `state::modal_groups` lists a page's pop-up groups (hidden by
`hide_modal_groups`). Needles: `dials::load(vfs)` gives each dial's needle item and
`DialDef::angle(value)`; rotation is drawn by CPU-rotated cached sprites
(`TextureStore::rotated`, 0.25° steps) so both backends show it.

## Screens and the front end (`screens`)
A small retained state machine. A `Screen` names its pages (back to front), fills its
state on `enter`, reacts to `UiEvent`s and returns a `Nav` (`Stay`, `Push`, `Pop`,
`Replace`, `Ask(Dialog)`); actions for the game go out through `ScreenCtx::emit`.
`ScreenStack` keeps the screens and one message box (`Page message`, centred on the
viewport, Escape = last answer), routes `Input` (`PointerMoved/Down/Up`, `Wheel`, `Text`,
`Key`, `Tick`), handles back buttons (`BackB`) and Escape, and draws:
`stack.handle(&mut ui, input) -> Vec<Action>`, `stack.draw(&mut ui, viewport) -> DrawList`.
Scripted input: `item_by_text`, `item_named`, `item_rect`, `click_item`, `click_at`,
`dialog_button`.

`screens::frontend` builds the flow on the original pages, finding items by string id
(the mods renumber items but keep strings): `MainMenu` (GO TO GAME only while a mission
runs, EXIT asks "Quit game?"), `SingleMissionMenu` → `SingleMissions` (mission list from
`data/SingleMissions/<language>/*/*.mis` with title and briefing, boat list = the player
class from its configuration year to the mission year (ours), "Realism N%", Start) →
`Realism` (17 switches, presets after "Are you sure?", percentage, descriptions on
hover, Accept), `Options` (three language selectors) → `Video` (check boxes, particle
slider) / `Sound` (music, four knobs -135..+135° = 0..1, shown in dB), `Credits` (blank),
`Stub` pages for career, academy, museum, multiplayer. `Action`s: `StartMission(
MissionLaunch{mission, boat, realism})`, `ResumeGame`, `SettingsChanged(Settings)`,
`Quit`, `Entered(name)`, `NotAvailable(name)`.

The game creates `FrontEndData { settings, realism, missions, game_running }`
(`settings::RealismModel` from `opensh_sim::realism::RealismSettings` presets and
weights, `missions::list_single_missions(vfs, lang)`), then
`ScreenStack::new(&mut ui, data, Box::new(MainMenu))`, feeds window input and draws with
`GpuUi::set` each frame. Station and HUD pages use the same pieces without the stack:
`ui.draw(&pages, viewport, &state, &overrides)` with a `UiState` updated from game state
(`set_text`, `set_angle` from `dials`, `set_value`, `set_visible`) and the returned
`UiEvent`s mapped to orders.

Window demo: `cargo run --release -p opensh-ui --example frontend -- --data ../assets/stock`
(prints the actions). Real-data flow test, 15 screenshots per data set in
`tools/local/ui-flow/<set>-NN-<step>.png`:
`cargo test -p opensh-ui --release --test real_ui_flow -- --ignored --nocapture`
(stock 10, OAE 7, GWX 57 missions; Normal realism 29/32/36 %).

## GPU backend
`opensh_ui::gpu::GpuUi` (one per renderer) uploads each `TextureStore` texture once with its
mip chain (`Renderer::add_ui_texture`) and converts `DrawList::cmds` to
`opensh_render::UiCommand`s for `Renderer::set_ui`; the renderer draws them into a
screen-sized linear premultiplied layer and composites it after tonemapping
(`documentation/rendering.md`, "2D interface"). Call `set` whenever the list changes; the
layer is reused by frames in between. `set_over` adds an opaque background fill;
`gpu::render_image` renders a list alone headless. The shader reproduces the CPU
raster's rules (texel fetches premultiplied in linear light, crop clamp per mip level,
Catmull-Rom up, trilinear down, area-coverage edges, the same side extension).

Headless: `cargo run --release -p opensh-ui --example page -- --data ../assets/stock --page
background --page main --gpu --bench 100 --out ../tools/local/ui-gpu/main.png`.

Match with the CPU raster (`real_ui_gpu_matches_cpu`, main menu, attack periscope and TDC at
1920x1080 and 1440x1080 on all three data sets, 2026-12-12): mean absolute difference
0.000–0.062 of 255, largest single-channel difference 1–2, no pixel off by more than 2,
PSNR 60–84 dB; images in `tools/local/ui-gpu/` (`<set>-<screen>-<size>-{cpu,gpu}.png`).
The synthetic test (`gpu_ui_matches_cpu_raster`) gives mean 0.10, max 1.

Cost (RTX 4090, Vulkan, 1920x1080, `--bench 300`, differences of whole frames with readback,
so noisy on a shared GPU): redrawing the layer (convert, upload, draw) 0.3–1.6 ms for the
main menu (9 draw calls incl. the side extension's 3 passes) and 0.6–1.0 ms for the HUD
`layout` page (235 commands, 93 draw calls); reusing the layer costs about 0.1 ms
(composite only). The CPU raster takes 130–230 ms for the same frames. First use uploads
the textures (main menu: 5, under 1 s with the TGA decode and mips on the CPU).

## Next steps for the game
- Show the front end before the 3D game (`ScreenStack` + `GpuUi`) and start missions from
  `Action::StartMission`; persist `Settings`.
- Drive HUD and station pages from game state through `UiState` and `dials`.
- Renderer-side rotation for `UiCommand::Image` would replace the CPU-rotated sprites.
