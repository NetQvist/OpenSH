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
force one canvas. `UiTree::set_canvas` moves one page to another canvas (its items keep
their y-up positions) for pages the rule cannot tell: the event camera's page follows the
HUD page's canvas (`documentation/game.md`, "Event camera"; the mods rebuilt it next to
their 1920x1080 HUD with no wide item, and on 768 lines OAE's frame runs off the top).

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
- Screen pages are cut to their canvas rectangle (`draw::clip_to_page`; ours): the
  original's screen was the canvas, so whatever lies off it was never seen, but beside a
  centred page on a wider (or above it on a taller) screen it would show. The mods' chart
  sheets on the attack periscope lie almost wholly left of the canvas with only their tabs
  on it (OAE x −1244 to −67, tabs in the top-left 0–434 × 0–55); uncut they showed as a
  pale band left of the page at 21:9 and above it at 4:3. Hit tests still use the whole
  item rectangle (open).
- **HUD pages** (`HUD_PAGES`, OpenSH data: the in-game HUD `layout` and the camera,
  console and interior/exterior overlays) are split into their top-level pieces (direct
  children of the page). Each piece gets an anchor per axis: at least 60 % of the canvas
  size → centre; else a piece reaching a canvas edge (within 1 % of the canvas size, or
  beyond it) → that edge; every other piece moves with the centred canvas. A group nested
  in a piece that reaches an edge its piece does not (GWX's chart tabs `Charts` inside the
  log group) gets that edge on that axis. A piece keeps its scaled distance to its edge;
  descendants move with their nearest anchored group. `overrides` (item id → `Anchor`)
  replace the derived anchor. Fitted to the owner's side-by-side screenshot with GWX
  (2026-12-12, about 2576 px wide): the whole bottom strip (log, four dials, time box) and
  the station title sit at the centred 1920 canvas's offset, the stations column at the
  left edge, the chart tabs and the chronometer at the right edge (until then the thirds
  rule sent the GWX dials to the right edge and left the chart sheets open over them).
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
  typewriter face matches the main-menu text width observed in the owner's screenshots of the original (2026-12-11, `notes/observed/front-end-menus.md`) to about 1 canvas px.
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

## Ticker placement
The main menu's scrolling text lives on its own page (`fore`, a 1024x768 canvas in every
data set) stacked over `main`, which is 1920x1080 in the mod sets. Centring both would put
the line mid-screen, off the paper strip of the mods' backgrounds. `PagePlacement::
in_corner_of` therefore places a smaller screen page that holds a ticker text at the page
below's scale in that page's bottom-left corner (ours; the line's y and the strip's right
end at canvas x 1024 then agree with the backgrounds), and the text is clipped to the
page's width and the line's height. Same-size stacks (stock) are unchanged. Test:
`real_ui_ticker_in_strip`; before/after images in `tools/local/ui/ticker/` (untracked).
Not a bug: the headless `page` tool draws every item, so in the mods' `main` page the
GO TO GAME entry (y 530 in the 1920x1080 sets) overlaps NAVAL ACADEMY (545); the screens
hide GO TO GAME without a mission, and the game's menu has no overlap
(`real_ui_main_menu_entries_and_version`, images in `tools/local/ui/menu-main/`).

## Status (2026-12-12, checked by screenshot at 4:3, 16:9, 21:9 on all three data sets)
- Correct: main menu (positions, fonts, colours, hover, title alignment match the original as
  observed in the owner's screenshots of the original (2026-12-11)), periscope and TDC screens, HUD pieces (stations column, officers, dials) at the
  screen edges, crew screen frame and texts; the front-end flow below.
- Behaviour per widget (format findings in `notes/formats/menu-ini.md`, "Widgets at
  runtime"): `Display` 1/3/4/5, check boxes, list boxes (rows, selection, arrows, wheel),
  horizontal selectors, sliders (drag, steps), knobs and needles (drag or set angle),
  edit boxes, word wrap and scrolling, the main-menu ticker, `|` line breaks, printf
  placeholders, modal groups hidden at start, the message box.
- Not yet: movies (blank), boat-type sheets on the crew/damage cutaway, the
  logarithmic dial, credits text (`credits.crd` not decoded), multiplayer logic
  (page shown as a stub), the office's crew, boat and awards screens.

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
`DialDef::angle(value)`. A turned item becomes one `DrawCmd::Rotated` (the crop mapped
onto the item's rectangle, cut like the unturned image, turned clockwise about
`draw::rotation_pivot`, the rectangle's centre: the layout has no other pivot, the art is
centred on its hub); both backends turn it while drawing, from the item's own texture: the
GPU per pixel (`opensh_render::UiCommand::Rotated`, `rendering.md`, "2D interface"), the
CPU raster with the same math, so they agree at every angle (`gpu_ui_matches_cpu_raster`).
No rotated copies exist and the angle is continuous (no steps). A GPU-only interface (the
game's HUD) uploads only the textures a frame draws (`GpuUi::upload_ids` with
`gpu::textures_of`), each once with its mips, and then frees the CPU pixels of the uploaded
file images (`release_pixels(|id| gpu.is_uploaded(id))`); `GpuUi::bytes` is what its GPU
copies hold.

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
`Stub` page for multiplayer.

`screens::academy`: `AcademyMenu` (`Page NavalAcademy`: the player's name, the five
course buttons, strings 1350–1354, and the certificate's five result lines, items
`0x0B000016`..`0x0B00001A` in course order, each the profile's best grade, strings
1411–1414, or "No exam yet", 1410) → `AcademyCourse` (`Page Academy`: course title,
Training/Exam radio pair, the course manual `NavalAcademyManual_<en|ge|fr>.log` in pages
of a heading and up to two paragraphs with Prev/Next, "Results: %s" with the course's
grade, Start → `StartMission` with the course's `.mis` from
`data/NavalAcademy/<course>/<language>/<title>/` and `exam: Some(course)` when Exam is
checked; View Tutorial → `NotAvailable`). The rules (`AcademyRules`: levels, bonus, side
multipliers from `Basic.cfg`), grades, results and the per-profile certificates
(`AcademyRecords` in `Settings::academy`) live there too; the game scores the exam
(`game.md`, "Naval academy"); `academy::career_bonus` adds `AcademyBonus` to a new
career's renown when every course is passed.

`screens::museum` (`Page Museum`, `notes/observed/museum.md`): `MuseumCatalog::load` joins
the roster's class files of `Sea`, `Submarine` and `Air` per country with the unit folders
that have a model and the `<root>/<Language>Names.cfg` display names; five columns:
Nationality (`ListNat`, the roster's folder names in their listing order, case-insensitive:
"RedCross", "Romania", "RSI"; the owner, 2026-12-13), Category (`ListCategory`: Warships,
Merchants, U-Boats, Aircraft, strings 1437/1436/1435/1438, in that order), Class
(`ListClass`: warships from battleships down, the auxiliary cruiser after the light
cruisers, as observed; then by name; `museum::type_rank`), Versions (Year) (`ListVersions`, 1939–1945 inside
the class's dates) and Info (`InfoScroll`, the unit's museum log in the text language,
else English). Choosing a row resets the columns to its right. The screen publishes the
chosen model, equipment date and category (`museum::view()`); the game draws it under the
page in the `Capture mouse` area (`museum::view_item()`; `museum::cut_hole` opens the
page's opaque backdrop there and drops that item's translucent quad). Opens on the first
row of each column (observed: American, Warships, Bogue Escort Carrier; the mods: Albania).
Classes are grouped by roster folder and listed when their unit folder has a museum log
(the props without one are not: stock's icebergs; the mods' logged `Environmental` dock,
tug, barrier and buoys are); `Sea` types below 100 are warships, 100 and up merchants.
`screens::career` (flow observed by an agent playing the original stock game (2026-12-12), `notes/observed/career.md`): CAREER → `Profiles` (`Page
SetPlayerName`: the profiles list from `Settings.profile.names`, a row puts its name in the
box, Delete profile asks then removes it, Accept or Enter makes the typed name the current
profile, emits `SettingsChanged` and opens) `CareerMenu` (`Page career new`: NEW CAREER;
CONTINUE CAREER, shown only when a save has next orders → `CareerOffice` of the newest such
save; SAVED CAREER → `LoadCareerPage` (`LoadCareer`: the saves newest first in
`ListCareer`, their summary in `InfoCareers`, Load Save → office, Delete Save asks, then
removes the file)). NEW CAREER → `NewCareer` (`Page career main`: year and flotilla
selectors from `data/Cfg/Flotilla.cfg`, their history texts (strings 260+ and 270+); the
name box, difficulty and map markers hidden); Start draws the first grid
(`CareerStart::draw_grid`, from the first row of the month's pool) and replaces the page
with the office of the unsaved new career (`SavedCareer::new_career`, captain = the
profile's name). `CareerOffice` (`career menu`: calendar date and weekday, the captain's
panel with the data's labels (strings 200, 14, 49, 51, 15), rank (strings 170+), renown,
boat, flotilla; Mission → the next orders' `PatrolStartPage`, Logs → `LogsDesk` (`Page
logs`: Patrol → `PatrolHistory` (`Page_patrolHist`: patrols list and the report from
strings 140/141/143); Career, Transfer, PersonalFiles, UboatAcces, Awards → the career
pages below), Options → `SettingsMenu` (`Page settings menu`: Video, Sound), Return →
the main menu (`Nav::Root`), UBoat → `Dockyard`, Crew → `BarracksPage`; without a save
path or a desk the pages are shown as laid out).
`PatrolStartPage` (`Page Campaign`: the orders text from template string 46 — boat type,
departure point in degrees and minutes, heading, grid, base — realism and Change Realism;
Start → `StartCareer(CareerLaunch{start, realism, career, captain})`; a new career has no
save path yet). `career::load_starts(vfs)` lists every flotilla's dated entries as
`CareerStart` (year, month, boat class `SSType<version>` from `Basic.cfg`, base, departure
point in mission metres, heading, the pool's first row and its first grid, renown). The
saves are read by `SavedCareer::parse` from the folder `set_careers_dir` names.

**Career pages** (`screens::career_desk`). The interface does not depend on
`opensh-campaign` (the same layer): the game registers a `CareerDesk`
(`set_career_desk`) that reads the save, answers with plain view models
(`DockyardView`, `BarracksView`, `LogsView`; answers as `Said`: the data's menu string or
text) and carries out BUY, the barracks orders and TRANSFER, writing the save. Stills:
`tools/local/game/career/` (`--menu-script`, the save of the `real_refit` test).
- `Dockyard` (`Page Uboat`): the six tab radios (`Uboats`, `ConningT`, `Weapons`,
  `Torpedoes`, `Equip`, `Specials`, header strings 72..77 in `RdType`), the categories in
  `List`, the items in `ListWeapons`, the selected item's sheet in `RdScroll` (name,
  price, available from, days in the yard, the refusal), renown in `Renown` (string 1911),
  the boat picture `Uboat` by type; Confirm (`Validate`) buys, a refusal opens a message
  box with its text (48 Not enough renown!, 1780, 1967, ...).
- `BarracksPage` (`Page barracks`): the group radios (strings 82..84), the bottom list
  (three scroll texts: names, ranks, values; recruits marked `+`, men ashore `-`; a click
  moves to the next man, *ours*), the man's file in the six lines under it, renown, Enlist,
  Dismiss and Awards (a pending promotion, else a pending medal). The awards-mode items
  (strings 1750..1752, the medal and qualification choices) are hidden; the compartment
  pictures are the layout's.
- `LogPageScreen`: career history (`Page_CareerHist` `History`: the captain's log),
  awards (`Page_Awards` `M1..M6` shown for the decorations held), aces (`Page_UboatAces`
  `FirstScroll` names, `Values(Tones)` tonnage, the captain among them), personal files
  (`Page_PersFiles` `Files`, one man per page, Prev/Next) and transfer (`Page_Transfer`:
  the current and the active flotillas on `FT1..FT8`, the refusal in `Status<n>`,
  Transfer asks, the answer in `Scroll`).

`screens::debrief::Debrief` (`Page final`, the end-of-mission page; `game.md`,
"Debriefing"): filled from a `DebriefModel` (title, accomplished, ended, the shown
objectives with primary flag and state, the six summary numbers, crew at start and end; the
game builds it from `opensh_sim::mission::debrief::Debriefing`, this crate does not depend on
the simulation): the mission title
(item 0x20000008), the summary labels (string 582, item 0x20000001) and values (string 583
and the crew counts, item 0x20000002), the primary and secondary objectives as
`name - state` lines (strings 577..581, scroll texts 0x27D50001/2), "Mission completed"
(33, item 0x20000020) when accomplished; Continue mission (575; hidden once the mission
ended) → `ResumeGame` and `Pop`; the button written "Return to base" (576) relabelled "Exit
To Menu" (175) → `Action::EndMission`, `game_running = false`, `Nav::Root(MainMenu)`;
Escape does Continue while the mission runs, else Exit. The main menu over a running
mission with a script (`FrontEndData::mission_summary`, the game's current
`DebriefModel`) opens the page from EXIT GAME instead of the quit question (*ours*: the
page observed on leaving a mission); without a summary EXIT GAME asks to quit as before.

`Action`s: `StartMission(MissionLaunch{mission, boat, realism})`,
`StartCareer(CareerLaunch)`, `ResumeGame`, `SettingsChanged(Settings)`, `Quit`,
`Entered(name)`, `NotAvailable(name)`.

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

## Preloading the stations

The first switch to a station used to load what it shows on the spot: its pages' bitmaps
decoded one by one on the main thread (TGA, mip chain) and uploaded, its room read and
uploaded, the deck crew built; with the mod packs' large art that took up to a second per
station page set and 2–10 s for the command room. The game now loads all of it behind the
mission's loading screen (`opensh/src/preload.rs`, `Game::load_step`):

- **When.** `Preload::start` runs at the first loading step that has the first snapshot:
  the boat's stations are known (`preload::boat_stations`: every `Station` but the deck gun
  and flak pages on a boat without such guns), and two worker threads start while the main
  thread loads the unit models. `Preload::step`, after the models, puts each finished
  part on the GPU, one part per loading step, so the loading screen keeps redrawing.
- **HUD.** `GameHud::preload_paths` lists the textures not loaded yet that the boat's
  station pages, the HUD page, the recognition manual, the weapons page and the event
  camera's window can show: every material slot of every item under those pages (all
  button states, check marks, needles; videos are not decoded), the damage page's sprites
  for the boat type and every font atlas (`Hud::preload_paths`, `Ui::preload_paths`). The
  worker decodes them on all cores (`assets::decode_textures`, each thread takes the next
  file; ids in path order, independent of the thread count); `GameHud::finish_preload`
  adds them (`TextureStore::add_decoded`), loads the fonts, uploads every texture
  (`GpuUi::upload`), frees their CPU pixels and makes the optics' mask. A HUD kept from an
  earlier mission has them already. Run-time pictures outside the layout (the recognition
  manual's silhouettes) still load when shown.
- **Rooms.** `Interiors::prepare` hands the room cache and crew kit to the other worker,
  which reads and builds every room the boat's stations show (command room, its second
  spot, radio room; `game.md`, "Interiors"); `Interiors::add_prepared` uploads them. They
  stay loaded for the mission, so a switch between rooms loads nothing either (before, the
  command room was read again after every visit to the radio room).
- **Deck crew and pipelines.** The last step builds the bridge watch and gun crews
  (`world::crew::Crews::prepare`) and the tonemap variant of the event camera's picture
  format (`Renderer::prepare_secondary_view`). The other render pipelines are made when the
  renderer starts.
- **Tests.** `real_stations_preloaded` (`opensh/src/window/station_tests.rs`): after the
  load every HUD texture is on the GPU and the rooms are in, and a switch to each of the
  boat's stations adds no texture and no room (stock, OAE, GWX).
  `stress_stations_first_open` prints the first and second open of every station.

Measured (`stress_stations_first_open`, mission `slice`, 1920×1080, release, RTX 4090
Vulkan, 2026-12-13; the machine was shared with other builds, so single values vary by
±20 ms): the first frame at a station, before → after. A later visit costs 11–20 ms (the
navigation map 40–50 ms: its chart is drawn on the CPU).

| Station (first open) | stock | OAE | GWX |
|---|---|---|---|
| Command room | 632 → 14 ms | 9840 → 15 ms | 2100 → 16 ms |
| Radio room | 169 → 13 | 34 → 14 | 15 → 15 |
| Attack / observation periscope | 40 / 19 → 12 / 14 | 652 / 160 → 9 / 11 | 228 / 130 → 14 / 14 |
| UZO / binoculars | 57 / 17 → 15 / 13 | 144 / 178 → 12 / 12 | 579 / 253 → 20 / 15 |
| Navigation map | 138 → 63 | 1060 → 36 | 459 → 52 |
| Attack map (TDC) | 36 → 25 | 127 → 20 | 67 → 28 |
| Crew / orders / log / radio messages | 25–33 → 14–17 | 80–108 → 10–14 | 64–79 → 15–18 |
| First frame after loading | 533 → 78 | 3530 → 198 | 1230 → 210 |

The navigation map's first open still scales its paper to the screen (now on several
threads, about 10 ms; it was 70 ms) and draws its chart cells. Loading takes longer by
what the main thread does (uploads; the decoding overlaps the models): about 0.4–0.8 s on
stock, about 1 s on OAE and GWX (2–4 s while the machine was busy) (330 textures, 414 MB on the GPU; GWX 219 textures, 388 MB;
stock 150, 68 MB). The HUD's GPU textures were already kept for the whole session, so this
is what visiting every station used to leave loaded, now loaded at once.

## In-game HUD and stations (`hud`)
`hud::Hud` binds the HUD page (`Page layout`) and the station pages to a renderer-neutral
`HudModel` and turns clicks and drags into `HudCommand`s. It does not depend on the game
or the simulation; the game converts in both directions.

Per frame:
```rust
let mut hud = Hud::new(&ui);                    // once, after Ui::load
hud.update(&ui, &model);                        // fill from the game state (HudModel)
hud.tick(dt);                                   // slide-out panels (or Input::Tick)
let list = hud.draw(&mut ui, viewport);         // DrawList → GpuUi::set / raster
// or hud.draw_except(&mut ui, viewport, &["Page barracks"]) to leave pages out
for input in inputs { consumed |= hud.handle(&ui, &input); } // after draw (hit tests)
for cmd in hud.take_commands() { /* → sim Command, station switch, time */ }
for cmd in hud.take_page_commands() { /* PageCommand: manual, stadimeter, log, radio */ }
for cmd in hud.take_damage_commands() { /* DamageCommand::AssignTeam → CrewCommand::Repair */ }
for c in hud.damage_clocks(&ui, viewport) { /* draw c.text in c.rect (crew station) */ }
if let Some(v) = hud.view_area(&ui) { /* render the 3D optics view into v.rect */ }
if let Some(m) = hud.map_view(&ui) { /* draw the chart into m.chart; m.tools are the original's tool buttons */ }
```
- `HudModel` (all optional data `Option`/defaults): `station`, `unavailable` (stations that
  cannot be manned now: their stations-column buttons disabled, `UiState::set_enabled`),
  `clock` (s since midnight),
  `compression`, `compression_limited`, `paused`, `heading`, `ordered_course`, `speed` and
  `ordered_speed` (knots), `telegraph` (the order), `answered_telegraph` (the engine room's
  answer), `rudder` (degrees, + = starboard), `ordered_rudder` (`None` while steering a
  course), `depth`,
  `ordered_depth`, `periscope_depth` (the height scale's red marker: at a periscope station
  the keel depth at which its head would stand at the water, else the class's periscope
  depth), `crush_depth` (readout red at 90 %), `battery`,
  `fuel` (0..1), `co2` (the type-39 dial, 0..1: stock the CO₂ level, the packs the bottled
  oxygen used), `compressed_air` (share 0..1, drawn on the dial's own kg/cm² `RealVal` scale),
  `silent_running`, `noise` (0..1, stealth
  meter), `contacts`, `tubes` (`TubeModel{stern, lamp, torpedo}`), `selected_tube`,
  `torpedoes_running`, `tdc` (`TdcModel`: bearing, range, AOB, target speed, gyro,
  torpedo depth/speed, magnetic, salvo/spread, auto-update, lock, target name, run time),
  `periscope_raised`, `periscope_cover` (the periscope cover's share slid off the view,
  `None`: shown or hidden by `periscope_raised`), `zoom`, `night`, `chronometer`,
  `recognition_manual`, `log`
  (`LogLine{time, role, text}`, newest last; an empty `role` drops the role column),
  `orders` (mission orders text), `captains_log` (entries, `|` = line break),
  `radio_messages` (`LogLine`s, newest last), `recognition` (`RecognitionModel{entry,
  selected}`, the manual's open page), `stadimeter` (`StadimeterModel{mast, angle, range,
  measuring}`, the notepad's range sheet), `crew` (`CrewModel{date, boat, hull_integrity,
  boat_type, compartments: [CompartmentModel{name, efficiency, crew: [look], members,
  dead, capacity}]}`, looks by `crew_look(officer, wounded, dead)`; names are
  the layout's compartment strings, e.g. `bow torpedo`; `None` leaves the page as drawn),
  `attack` (`AttackModel{pattern_tubes, pattern: PatternModel{straight_run, auto_run,
  second_gyro, leg, angle}, solution_valid}`: TDC data beyond `TdcModel`, which the game
  fills field by field), `damage` (`DamageModel{boat_type, compartments:
  [DamageCompartmentModel{id, level, flooding, repair_time, flood_time, destroyed}],
  systems: [DamageSystemModel{slot, status, health, variant}], team, team_order,
  team_available, team_power}`; `id` = crew compartment id, `level` the colour 0–3,
  `status` 0 functional .. 3 destroyed; `None` hides the overlays).
- `AttackCommand` (from `take_attack_commands`, a third list so the game's matches over
  `HudCommand`/`TdcSetting` stay complete): `StraightRun(m)`, `SecondGyro(deg)`,
  `PatternLeg(m)`, `PatternAngle(deg)` from the TDC page's pattern dials (data types
  20–23). Game side: `TdcCommand::StraightRun(Some(m))`, `SecondGyro(rad)`,
  `PatternLeg(Some(m))`, `PatternAngle(|rad|)` (the dial runs −180..180°; the sign's
  meaning is Unknown).
- `PageCommand` (from `take_page_commands`, a separate list so `HudCommand` stays as the
  game matches it): `RecognitionPage(±1)`, `RecognitionSelect`, `Stadimeter` (the range
  sheet's measure button), `LogEntry(text)` (captain's log editor OK), `SendStatusReport`,
  `SendContactReport`, `TorpedoCard(Option<type>)` (weapons screen: a torpedo clicked;
  `None` when its open card was clicked again).
- `HudModel.card` (`TargetCard`: ship, range, AOB, speed, each optional): the optics'
  notepad rows, drawn as `2942m`, `46Port`, `8Kts` (strings 2027, 2704/2705, 2700), dashes
  when empty. The notepad's row labels are transparent `Display=0` buttons with their own
  `StatesColors`; `draw` gives such labels the state colour alone.
- `HudModel.weapons` (`WeaponsModel`: boat type, auto loading, bow and stern tubes as
  `WeaponsTube` {torpedo type, lamp}, bow/stern stores and external containers place by
  place as `Option<type>`, `fore_extra` (the bow room's last places, drawn on red plates in
  the "Extra Reserves" row; `WeaponGroup::place` maps screen slots to store places), the
  open card): shows `Page torpedo` (`hud::weapons`) over the station; slot pictures are
  cell = type of `tmstor00.tga`, the card is menu string 622 + type. Torpedoes are dragged
  (`PageCommand::MoveTorpedo`; the picture follows the pointer through `UiState::set_offset`)
  and the tick sends `PageCommand::ToggleAutoLoading` (`game.md`, "Weapons screen").
- `UiState::set_tint(id, Some(rgba))`: draws a bitmap item in that colour instead of its
  `Color` (the red extra-reserve plates).
- `recognition::load_book(&vfs, lang)`: the manual's pages, one per sea unit with a
  silhouette (`data/Sea/<unit>/<unit>.cfg` `[Unit]` ClassName, UnitType, Length, Width,
  Displacement, MaxSpeed, Draft, Mast; `<unit>_sil.tga`; display names from
  `data/Sea/<Language>Names.cfg`), sorted by type then name (stock 49, OAE 185, GWX 170).
  The game keeps the index and passes `book[i].entry` in `HudModel.recognition`.
- `map_view` (after `draw`, navigation and attack map): `chart`, the screen rectangle for
  the game's chart (the page's night-filter area above the table art), and `tools`, the
  original's tool buttons with their drawn rectangles (`None` = slid out); clicks on them
  come as `HudCommand::MapTool`. The game (`MapState::set_page`) drops its own toolbar,
  fits its chart paper, scale bar and zoom (`Maps.cfg` layout pixels) to `chart`, and maps
  the stock names (Zoom in/out, Waypoints, Ruler, Range, Marks, Angle, Eraser, Clear map,
  Help) to its tools (`documentation/game.md`, "Maps"). The chart itself is the game's CPU
  image (its layers cached, a drag moves the marks layer), set under the page with
  `GameHud::set_under_image` (handed over, not copied) at each redraw.
- Slide-out panels (`hud::slides`): groups with `HorizSlide`/`VertSlide` start pushed off
  by that amount and slide in while the pointer is over their visible sliver or open
  extent, at the layout's `SlidingSpeed` (px/s) when `tick` is called, at once otherwise.
  This collapses the stock stations column and map tool strip and the mods' extra panels
  (attack disc, big compass, rudder/depth, GWX TDC dials), so the stock buttons are free.
- 2D pages: captain's log (pages of the text by First/Previous/Next/Last, the entry
  editor with OK/Cancel, keyboard text input while open); radio messages (newest first in
  the upper list, a click opens the message, `BackB` returns); recognition manual
  (cover/unit pages, name, silhouette via `UiState::set_image`, data with the units of
  strings 2027–2029, the select check; Prev/Next unit); notepad sheets on the optics
  (range: ship, mast, angle, range, measure button; angle on bow needle; speed: ship,
  chronometer time, speed); crew page at sea (see below).
- Station title (`Title` group of `Page layout`: dark box and text): up for
  `hud::TITLE_SECONDS` (4 s) after each change of station (or of the shown title, e.g. the
  flak seat), then hidden (`Hud::tick` ages it; headless stills age it by the run's
  simulated time). Observed in the owner's screenshots of the original (2026-12-11,
  `notes/observed/hud.md`): there on the first shot after each switch, gone 3 to 5 s
  later. It shares the top-left corner with the launched-torpedo icons (stock `Torp1` at
  canvas 52,7) and the mods' chart tabs (OAE), which then show alone. Real-data test
  `real_ui_hud_top_strip` (all three sets at 1024×768, 1920×1080, 2576×1022): the title
  and the station page's top-left items keep the centred canvas's x offset (the title
  sticks to the top edge, in the bar above a 16:9 page on a 4:3 screen), the title is gone
  after 4 s, the strip's text cells then do not overlap, and nothing of the station page
  is drawn beside its canvas.
- Launched-torpedo icons on the optics pages (`Launched torp`, `Torp1`..`Torp6`): one per
  torpedo running (`HudModel.torpedoes_running`), top first (`Torp1`, at stock canvas
  52,7 where the original showed the icon; the file lists `Torp6` first), each with its
  `BmpState` material (slot 1: the sprite sheet's silvery first row; slot 0 crops a dark
  row). The event camera's own icons stay off while a page with this group shows.
- Crew page (`Page barracks`, one flat page for the barracks in base and the crew screen
  at sea): with `HudModel.crew` the compartments the model names show with their
  green bars (`ProgressBar` items are drawn from `UiState::slider`; the game fills them
  with the simulation's `CompartmentView::bar`, the men's effect against `Interval3`), the
  portrait seats (a box's leader seat, the command room's CE/NO/WP posts) take the
  officers first (still the silhouette: no portrait per man yet; lit under the pointer, red
  when dead), the layout's figure places the others in reading order (`crew` = figure look
  per man: officer or sailor, wounded with a red outline, dead all red; the figure sheet's
  cells, `notes/content/rules-crew.md`), the places up to the box's `capacity` (less the
  seats) show the empty silhouette, the rest stay hidden. The layout lays the boxes out for
  a boat without a stern torpedo room and parks the boxes the engine sizes at zero width
  (`Crew::boxes`, `place_box`): with a stern torpedo room it opens the lower row and the
  stern torpedo, electric, diesel and stern quarters boxes share the row up to the command
  room in equal widths (its leader seat is the one the layout parks off the page); the
  flak and deck casing boxes are 20 + 20 px per place wide with their bar over the box (as
  observed by an agent playing the original stock game, Type VIIC: flak 40 px, casing
  80 px, `notes/observed/crew-screen.md`); boxes moved so get their figures in rows (step
  20 px) from their own places, then the parked pool, then places other boxes leave
  unused. The page's dark `bb00` swatches (2x2 texels, `No stretch`) are stretched over
  their items (`UiState::set_image`): the boxes, the team's panel and the panels below the
  row show dark as observed. A man is dragged to another box
  (his figure follows the pointer with the sheet's light outline; a drop on the box's title,
  bar, frame or a figure in it sends `PageCommand::MoveCrewman{member, to}`, the game's
  `CrewCommand::MoveMember`, the simulation checking slots, depth and sea); a click on a
  dead man asks "Bury dead crew?" (string 400) with Yes / No (10, 11) in the layout's
  message box (`Page message`, centred over the HUD as in the front end; modal, Escape is
  No; the owner, 2026-12-13: the crew page asks it; the click is our trigger, the layout
  has no button), Yes sends `PageCommand::BuryDead` (the simulation refuses it submerged,
  405; the dead keep their places until buried or in port). `Hud::bury_question` gives the
  buttons (tests). The bar shows the effect also in the "None" state (an empty gun box
  shows the bridge officer's share; the owner, 2026-12-13). A compartment title under the
  pointer is drawn in its check box's highlighted colour (`StatesColors`, orange) and the
  panel below the row (the first scroll text, widened over the second) shows its title
  and description (strings 180-191) until another title is pointed at; a double click on
  a title (two presses within 0.5 s) sends `PageCommand::ManStation(name)`, the game's
  `CrewCommand::Station` (the owner, 2026-12-13, screenshots). `Hud::crew_titles` /
  `crew_description` (tests). `Hud::crew_figures` / `crew_drag`
  give the men's screen rectangles and the drag, `crew_boxes` the boxes' (tests,
  headless). Dropping a man on the flak, deck casing, bridge or damage-control team box
  (its frame, bar, title or a place) moves him there: the simulation mans the gun with the
  men in its compartment (`opensh_sim::guns`, crew efficiency above 0 with a man of its
  own: one man and the bridge officer work the casing, one man alone does not), refuses it
  dived (715) or in rough water (404), and a man dragged back below leaves the gun. The
  base-only items (buttons, radio rows, crewman details, the title, the crew counts
  `TOTAL CREW` and their header `Min Max Crt`), place
  markers, badges and compartment overlays are hidden. Matches the stock IIA
  screen observed in the owner's screenshots of the original (2026-12-11, `notes/observed/stations.md`) except the items listed under gaps.
- Damage page (`hud::damage`, over the crew page; `notes/content/damage-page.md`): with
  `HudModel.damage` the crew page's overlay templates take the picture, crop and place of
  `data/Menu/cfg/game/damage_<boat_type>.cfg` (`UiState::set_image` with
  `set_image_crop`): `[IDk]` compartment overlays in the damage colour (selected where the
  team works), `[ICONk]` the small repair silhouette's locations (hover and selected
  states; a click gives `DamageCommand::AssignTeam(Some(id))`, a click on the current
  order `AssignTeam(None)` = automatic), `[FLk]` flooding drawn from the bottom up to the
  water level, `[SUBS<slot>]` equipment marks for items not functional (variant `Nb` by
  `variant`), the silhouette `BitmapArray` by boat type, and the team's target text
  (location string 636 + id and its repair time, or string 504 without a team).
  `damage_clocks` gives the screen rectangles of `[CLK_DAMk]` / `[CLK_FLk]` with `mm:ss`
  texts (the layout has no text items for them; the game draws them). Repair estimates in
  the packs (`DamageModel::estimate_hours`, from `Tuning::repair_estimate_step`) read whole
  hours rounded up as `hh:mm` ("01:00" even for a short job; `hud::damage::estimate_text`);
  flooding clocks keep `mm:ss`.
- `handle` returns whether the HUD consumed the input (then the camera must not see it).
  Hover shows the `Highlight` frame and tooltips; the selected officer gets the
  `Selection` frame; officer → category → order rows open as in the original. An officer
  off his post (`HudModel.officers_away`, from the crew view's posts not held) has his
  portrait disabled, the button's disabled picture (`OfficerB`, a silhouette), and it opens
  nothing (the owner, 2026-12-13, screenshot; his orders are refused by the simulation,
  "No officer at helms station!" for the helm).
- `view_area` (after `draw`): the opening of the periscope / UZO / binocular page in
  screen pixels, `circular` for the periscope lens. Stock: between the surround pieces
  (`Black`, `Filter`, `Viewport`); mods: the see-through hole of the page's `Background`
  art (largest transparent region, found once at bind time), else the reticle. Render the
  3D view there (scissor or a circular mask); everything else of the page is opaque art.
- Engine-drawn parts over the layout (`StationView::engine_overlay`, called from
  `draw_except`): on the stock UZO page (`Background` = `uzo.tga`) the reticle (put under
  the frame's picture so the frame cuts it), the `Compass` strip scrolled to
  `HudModel.optic_look` (relative bearing) in black fading to its ends, and the lock
  triangle; on every other optic page (attack, observation and night periscope,
  binoculars, the mods' UZO) the page's `Compass` strip scrolled the same way in the
  layout's own colour (`scroll_bearing_strip`; the strips of all three sets span 0–360°
  from the texture's left edge and wrap; the stock attack periscope was observed with
  "… 340 350 0 10 20 30" across its strip, `notes/observed/stations.md`). Before (2026-12-12) these strips were static art
  showing the texture's first window, 0–60°, at every bearing; on the gun pages (`HudModel.gun`, `GunPanel`) the shells' states (0 dark, 1
  aboard, 2 chosen), the loading bar and the counts in the `ShellsNr` font, and the deck
  gun's red aim mark at 1×; the deck gun's `Range` box gets our range scale (0–5000 m,
  ticks every 500 m) with `GunPanel.range` (the distance to the gun's target) as an
  orange bar and the metres above it (the original's scale is not observed). Fitted to the views observed by an agent playing the original stock game (2026-12-12, `notes/observed/stations.md`, the 2026-12-12 sections).
- Tube lamps: the lamp sheet's cells are grey (slot 0), red (1) and green (2): loaded
  green, reloading red, nothing to load grey; the "sel" twin is the selected tube's ring.
- Periscope lever, height scale and cover (`hud::scope`; observed by an agent playing the
  original stock game, 2026-12-13, `notes/observed/periscope-raise.md`):
  - The lever (`Periscope move`, the tooltip area, and `Periscope btn`, the handle) is held,
    not clicked: a press on the upper half of the item sends `PeriscopeLever(1)` (raise
    while held), on the lower half `PeriscopeLever(-1)`; letting go anywhere sends
    `PeriscopeLever(0)` (stop where it is), and so does leaving the station while it is
    held. The handle shows its frame for the state (`BmpState` slot 0 level, 1 tipped up,
    2 tipped down; the same order in all three sets). A click raises nothing (before,
    2026-12-13, a click toggled the scope fully up or down).
  - The height scale (`Water level`): the yellow `Sub level` column rises to the keel depth,
    the red `Periscope level` marker stands at `periscope_depth`, both through the
    `Gradation (4,33)(10,228)(20,412)` points (piecewise linear: the scale's numbers 6–20 are
    wider apart below 10). The game gives the marker as the keel depth plus the head's height
    above the water (`eyepiece::scale_mark`), so the scope breaks the surface when the marker
    passes the column, as observed; it climbs with the mast (stock 0.65 m/s as observed,
    the data's `ext_time` sped up, `simulation.md` Periscopes).
  - The cover (`Cover`: `Top cover`, black fading out upwards, over `Bottom cover`, black over
    the view) slides down off the view by `periscope_cover` (its pieces cut to the view and
    their crops with them): the view opens from the top with the soft edge while the scope
    leaves its well and darkens from the bottom up when it goes down. The game opens it
    linearly between 0.3 m and 0.8 m of raised travel (`eyepiece::cover_open`, fitted to the
    observed times) and keeps it shut while the scope is out of action.
  - The stock reticle (pages on `Periscope.tga` with the `DegHL` labels and no `Reticule`
    picture): cross-hair through (362, 340), a ruler at y 122 with ticks down every 14.3 px
    (long 10 px at ±10, short 6 px, −11..11) and one at x 144 with ticks to the right
    (−10..10), 1 px dark ink at 70 %, cut at the lens circle (radius 290), in layout pixels
    fitted to the observation and drawn after the cover, so it shows over the glow and
    vanishes over black like the original's. Before (2026-12-13) the stock pages drew only
    the `10` labels.
- Instrument pairs: telegraph/speed, compass/rudder, fine/coarse depth switch with the
  original's toggle buttons inside the HUD (state kept by `Hud`).

`HudCommand` → simulation (`opensh-sim` `Command`), the game's job:

| `HudCommand` | `Command` |
|---|---|
| `Telegraph(t)` | `Telegraph(EngineOrder)` (same nine steps) |
| `Speed(kn)` | `Speed(kn × 1852/3600 m/s)` |
| `Course(deg)` | `Course(rad)` |
| `Rudder(deg, + stb)` | `Rudder(rad)` |
| `Depth(m)` | `Depth(m)` |
| `Surface` / `PeriscopeDepth` | `Depth(0)` / `Depth(depths.periscope)` |
| `CrashDive` | `CrashDive` |
| `EmergencySurface` | blow ballast (`Depth(0)` until the sim has it) |
| `SilentRunning(b)` | `SilentRunning(b)` |
| `Tdc(TdcSetting::…)` | `Tdc(TdcCommand::…)` (bearing, range, AOB, speed, depth, speed setting, pistol, spread, auto-update) |
| `Fire` / `ToggleLock` / `SelectTube(i)` | `Tdc(Fire)` / `Tdc(Lock)` / `Tdc(Tube(i))` |
| `PeriscopeLever(1 / -1 / 0)` | `Periscope{scope, extension: 1 / 0}` while held, `Periscope{scope, extension: current}` when let go (the station's scope) |
| `Station(s)`, `TimeCompression(±1)`, `TogglePause`, `TogglePeriscope`, `ToggleRecognitionManual`, `OpenPage`, `MapTool`, `Shortcut` | game / camera, not the simulation |
| `OfficerOrder{officer, order}` | the remaining officer orders by their layout name (`&Report ...` etc.) |
| `DamageCommand::AssignTeam(id)` (from `take_damage_commands`) | `Crew(CrewCommand::Repair(id.and_then(\|k\| Compartment::from_id(k.into()))))` |
| `PageCommand::MoveCrewman{member, to}` / `BuryDead` / `ManStation(name)` (from `take_page_commands`) | `Crew(CrewCommand::MoveMember{member, to})` (`to` by `game_hud::compartment_named`) / `Crew(CrewCommand::BuryDead)` / `Crew(CrewCommand::Station(c))` |

Dials (`cfg/Dials.cfg`, bound by `Type`, so the mods' extra dials bind too):
throttle (type 4) values 0..10 over 45°..345° clockwise, one 30° segment per telegraph
step (astern four red segments on the right; the simulation's three astern steps use the
three nearest stop), the current needle (`CrtVal`) at the answered step, the second needle
(`NewVal`) at the order; speed (1) in m/s (face in knots); rudder (5) positive = port, the
second needle at the ordered rudder;
compass (12) the card turns by −heading, the ordered-course pointer by ordered − heading;
depth (0) fine 0..25 m and coarse 0..260 m. `CmdOnDrag` dials order while dragging,
the others on release; clicks set the ordered value at the pointer. `Logarithmic` dials
(the TDC range, 300–10 000 m) map ln(value) linearly onto the sweep (Likely: the face's
labels 3–10 hm cover about a third of it; the parameter value 30 is Unknown). TDC page:
a tube whose torpedo runs a pattern (`AttackModel.pattern_tubes`) shows its `Fat/Lut <n>`
button above the lamp (`Fat and Lut` group); pressing it selects the tube and swaps
`Torp settings` for `FaT/LuT settings` (straight run 0–12 500 m, second gyro angle,
leg 0–1600 m, pattern angle: the data's dial ranges), pressing again swaps back.

Gun pages: a click on a shell sheet (`AP_shell` ..) sends `PageCommand::GunShell`
(`GunCommand::Ammo`); a press or drag in the deck gun page's `Range` box sets the laid range
(`PageCommand::GunRange`, 0 at the bottom to 5 000 m at the top, 50 m steps;
`GunCommand::Range`: the round falls where it is laid, whatever the target's range; the
page's orange bar and number show `StationView::range`). TDC dials also take the mouse
wheel over them (1 degree, 0.5 kn/m, 3 % of the range per line). The periscope views blur
the 3D scene (not the interface) while the scope travels or the boat is above the blur
speed (`Renderer::set_scene_blur`, a 17-tap blur in the tonemap pass).

Tests: `tests/it/real_ui_hud.rs` (ignored, real data): `real_ui_hud_tdc_pattern_dials`
(FaT/LuT button → pattern dials, straight-run click → `AttackCommand`, all sets); three
example states (surfaced cruise,
periscope attack, deep under attack) on every station, close-ups of the dials,
and scripted interactions (telegraph notch, depth drag, compass click, station button,
officer menu → crash dive, time compression, fire and tube on the periscope, all three
sets), the 2D pages (captain's log, radio, crew, the manual with a page from the data,
slid-out stations column and map tools, `map_view` print).
`tests/it/real_ui_damage.rs` (ignored): the four damage cfgs parse on all sets and their
pictures exist; a damaged Type VII draws its overlays, a click on the stern torpedo room
of the silhouette sends the team, the clocks are placed.
`tests/it/real_ui_crew.rs` (ignored, all three sets): a crew model of four compartments
places its 10 men, the empty places and the wounded and dead looks; a man dragged onto
another box sends `MoveCrewman`, dropped on his own box nothing, a click on a living man
nothing and on the dead one the question: the page takes no clicks while it is open, No
closes it, Yes sends `BuryDead`; `real_ui_crew_top_row`: a Type VII's whole page in
the sets' own compartment names: 12 boxes, flak half the casing's width below the bridge,
the stern torpedo room opening the lower row with the stern boxes in equal widths, all 44
men placed (seats included), a man dragged to the flak, casing, bridge, team and an empty
casing place, and the gunner back below (stills in `tools/local/game/crewlife/`, with
`stock-crew-page-vs-observed.jpg`). `opensh-sim` `tests/crew.rs`
`a_man_moved_to_the_casing_crews_the_deck_gun`: one man no crew, two man the deck gun,
back below unmanned, refused dived.
Screenshots in `tools/local/ui-hud/`.

Gaps (2026-12-12): the slide-out reading (collapsed by default, open on hover) is from
the stock stations column and map strip observed in the owner's screenshots of the original (2026-12-11, `hud.md`, `stations.md`); for the mods' panels it is Likely
(nothing else in the layout toggles them); the OAE navigation map's pull-out handles are
not bound. The compass tape on the optics and the attack-map target symbol
(`maptarget.tga`, a translucent 479 px plate, meaning Unknown) are not bound beyond
visibility; the salvo tube knob (type 32) selects a tube like the single knob (its salvo
meaning is Unknown). Crew page: the
qualification badges and wound/fatigue marks have no model data (hidden); the damage
overlays of the bridge, deck gun and flak (template items for crew ids 0, 9, 10) have no
cfg places for Types VII–XXI (hidden); the icons beside the clocks (`[ICON_DAMk]`,
`[ICON_FLk]`) and the compartment/subsystem description panel (strings 502/503) are not
bound; hover states of the big overlays follow the small icons only. The damage control
team panel's texts (`Min Max Crt`, `TOTAL CREW`)
show their layout defaults, the lower info panel and six-slot grid draw empty; per-type
leader seats are the layout's template. The radio page's lower list has no known use
(left empty). OAE and GWX replace the stealth meter by a visibility report (`Fog_*` levels; GWX
moves it into `Group messages`): one line by `HudModel.visibility` (none: no fog; bounds
halfway between GWX's ranges, ours), never by noise; the original's fourth astern step has no simulation order; tube lamp
slot meanings are Likely. Instrument pairs alternate only when their groups share a place (GWX shows the rudder dial
beside the compass; its strip defaults to the fine 25 m depth gauge while the owner's
screenshot showed the 200 m one: which the original picks is Unknown). GWX: its gauges are not in the chief engineer's menu (a separate
HUD button, not bound); its big compass overlays inside the strip group are hidden.

### Contact dialog (`hud::spotting`)
The HUD page's modal group `Group automatic target spotting` (stock id 0x3F330000; a
full-screen `Bkgr capture` layer and the `Message box` with the title text `Message`, the
buttons `Engage`, `Maintain orders`, `Dive` and the check box `Always`; bound by name like the
rest of the HUD). Strings 2670–2672 (the answers), 2673–2677 (WARSHIP / MERCHANT / SUBMARINE
/ AIRCRAFT / GROUND UNIT SPOTTED!), 2678 (Set as default action); the string file's comment
fixes their order. `Hud::show_spotting(ui, kind)` opens it (the tick box clear),
`Hud::spotting()` tells what it is open for, `Hud::take_spotting_answers()` returns
`SpottingAnswer { kind, choice, set_default }`, `close_spotting` closes it unanswered. While
it is open `Hud::handle` swallows every input (keys included) and only its lines and tick
box react. Its look (stock: Engage at the top, then Maintain, Dive, the tick box) matches the
observation by an agent playing the original stock game (2026-12-12). Drawn as the data
defines it (same in the three sets): `Msg bkgr` fills the 450×300 box with the 50 % black
swatch `bkgr.tga` (crop `0,0,4,4`: a repeat, `notes/formats/menu-ini.md`); the title is a
scroll text with a transparent `Color` and white state colours (centred, wrapped); the
answer lines are buttons with `Color` alpha 0x32 over the same swatch (a faint darker bar)
and text in their state colours (grey `0xAAAAAA`, white under the pointer); the tick box
`nc/ch_squarecheck`. No frame and no dimming: the full-screen `Bkgr capture` has `Color`
alpha 0 in all three sets (it only catches clicks). Position: stock centred on its 1024×768
canvas, OAE at x 455 and GWX at x 538 of 1920 (over the periscope lens). The game side is
`documentation/game.md`, "Contact dialog". Its "Reset default action" lives in the in-game
options dialog (`screens::frontend::GameOptions`, the layout's `Page Ingame Options`, what
OPTIONS opens mid-mission); OpenSH adds an "Options" button there with
`UiTree::push_item` (an item the layout lacks, under an existing parent, read like the
file's; node indices stay valid) that opens the full settings with the mid-mission
exceptions greyed (`UiState::set_enabled`; `documentation/game.md`, open points of the
front end). Tests: `screens::frontend::tests`. Dialog tests: `hud::spotting::tests` (synthetic layout),
`real_ui_hud_spotting_dialog` (all three sets: panel over the box, opaque title and lines,
hover white, a click answers).

## Next steps for the game
- Show the front end before the 3D game (`ScreenStack` + `GpuUi`) and start missions from
  `Action::StartMission`; persist `Settings`.
- Replace the overlay HUD with `hud::Hud` (above) and render the optics into `view_area`.
- Pass `role: ""` for role-less log lines (not `"--"`); fill `HudModel.crew` and stop
  redrawing without the crew pages (or call `draw_except(&["Page barracks"])` once instead
  of drawing twice); call `tick(dt)`; handle `take_page_commands`; fill `recognition` from
  `recognition::load_book`; use `map_view` instead of the game's own map toolbar.
