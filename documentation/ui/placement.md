# 2D interface: placement on modern screens

## Placement on modern screens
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
  stock screen was the canvas, so whatever lies off it was never seen, but beside a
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
  replace the derived anchor. Fitted to side-by-side screenshot with GWX
  (about 2576 px wide): the whole bottom strip (log, four dials, time box) and
  the station title sit at the centred 1920 canvas's offset, the stations column at the
  left edge, the chart tabs and the chronometer at the right edge (until then the thirds
  rule sent the GWX dials to the right edge and left the chart sheets open over them).
  The user UI scale (`Viewport::ui_scale`) multiplies `s` on HUD pages only.
- A preview starts with modal pop-ups hidden (`UiState::hide_modal_groups`: groups that
  cover 90 % of the canvas, i.e. dialogs with their click-capture layer).

## Message box
The message box (`Page message`: a 296 × 142 paper picture, `CBS03.tga`, with a title,
the text and up to four answers) stands at one fixed point, (320, 300) counted from the
bottom-left of a 1024 × 768 area (*reference*; stock and OAE give the group that `Pos`,
GWX gives 0, 0 and is moved there too, *data*), every part keeping its layout offset from
it and the shown answers placed afresh by their number (`screens::place_dialog`,
`DIALOG_POINT`). On stock's 1024 × 768 page that puts the box about 64 px left of the
centre and a little below it. On a larger canvas (the packs' 1920 × 1080 pages) the
1024 × 768 area is the canvas's middle (*ours*), so the box stays near the screen's centre:
counted from the canvas's own corner, the same point would put it low on the left of the
page. The front end and the HUD's burial question place it so; the game keeps running and
drawing behind a HUD dialog.

## Ticker placement
The main menu's scrolling text lives on its own page (`fore`, laid out at stock
coordinates in every data set and put on the stock 1024x768 canvas in the mod sets by their
stock-page list, `ui/pipeline.md`, "Canvas per layout") stacked over `main`, which is
1920x1080 in the mod sets. Centring both would put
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

## Status (checked by screenshot at 4:3, 16:9, 21:9 on all three data sets)
- Correct: main menu (positions, fonts, colours, hover, title alignment match
  the screenshots), periscope and TDC screens, HUD pieces (stations column, officers, dials) at the
  screen edges, crew screen frame and texts; the front-end flow below.
- Behaviour per widget: `Display` 1/3/4/5, check boxes, list boxes (rows, selection, arrows, wheel),
  horizontal selectors, sliders (drag, steps), knobs and needles (drag or set angle),
  edit boxes, word wrap and scrolling, the main-menu ticker, `|` line breaks, printf
  placeholders, modal groups hidden at start, the message box.
- Not yet: movies (blank), the data's credits text (`credits.crd` not readable; the scroll
  rolls OpenSH's own). Multiplayer is built (`game/multiplayer.md`). The crew/damage cutaway by class, the logarithmic dial and the
  office's crew, boat and awards pages exist (`game/hud.md`, `ui/hud/dials-and-tdc.md`,
  `ui/screens/README.md`).
