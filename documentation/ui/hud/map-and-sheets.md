# HUD: map pages, sheets and slide-out panels

## Map pages, sheets and slide-out panels
- `map_view` (after `draw`, navigation and attack map): `chart`, the screen rectangle for
  the game's chart (the page's night-filter area above the table art), and `tools`, the
  page's tool buttons with their drawn rectangles (`None` = slid out); clicks on them
  come as `HudCommand::MapTool(MapTool)`, the tool resolved once from the button's layout
  name when the page binds (`MapTool::from_layout_name`: the stock names Zoom in/out,
  Waypoints, Ruler, Range, Marks, Angle, Eraser, Clear map, Help; a name without a tool
  comes as `HudCommand::UnknownMapButton(name)`). The game (`MapState::set_page`) drops its
  own toolbar, fits its chart paper, scale bar and zoom (`Maps.cfg` layout pixels) to
  `chart`, and maps each `MapTool` to its tools (`MapState::press_tool`) (`documentation/game/maps.md`, "Maps"). The chart itself is the game's CPU
  image (its layers cached, a drag moves the marks layer), set under the page with
  `GameHud::set_under` (borrowed, written into the same texture while the size stays) at
  each redraw: only the bands of 16 rows that differ from the last upload are written
  (a moved contact or cursor a few bands, not the 8 MB screen; `changed_rows`).
- The plotting tools' digits and the ruler's dots follow the data set, and so do the chart's
  inks (the tools and highlight, finished drawings, the course, the equator and meridian, the
  degree labels): `opensh_map::ToolStyle` (profile `[MAP]` `ToolDecimals`, `RulerMarks`,
  `ToolColour`, `DrawnColour`, `CourseColour`, `EquatorColour`, `MeridianColour`,
  `DegreeLabelColour`, `DegreeLabelInset`; `game/map-inks-and-tools.md`, "The tools' digits by data set"
  and "The chart's inks by data set"), handed to the map when a mission loads; the HUD's tool
  buttons are not affected.
- Night filter on the navigation map: `map_view`'s `night_filter` (`NightFilter`) is set at
  night when the page's `… night filter` picture has no alpha (stock and OAE: an opaque
  24-bit lamp glow over the whole chart; a 16-bit picture counts as opaque, its alpha bit
  ignored); the page then leaves the item undrawn and the
  game multiplies its chart image by it (`MapState::draw_night_filter`: the picture
  stretched bilinearly over the item's rectangle, times the item's colour, the factors
  cached per canvas size), over the chart and border and under the page's items. The
  picture is decoded when the page binds (mission load). A filter with alpha (GWX) is drawn
  by the page as any picture.
- Course editing on the navigation map: Del removes the selected waypoint, Shift+Del clears
  the route (the boat's start is not a waypoint and stays), a click on the boat selects her
  start, a click with a waypoint or the start selected drops the points after it,
  Ctrl+click inserts (`documentation/game/maps.md`, "Plotted
  course"). The window passes Ctrl to the map before each mouse button
  (`MapState::set_ctrl`); `MapState::key` takes Del.
- Chart sheets and map tools (`Hud::sheet_drag_*`, `hud::instruments`): a press on a
  `Drag=true` picture that nothing clickable lies over (the packs' chart sheets,
  protractor and nomograph on the map pages and the periscope pages; not the weapons and
  crew pages, which drag their own) picks it up, brings it to the front
  (`UiState::raise`: the node's subtree drawn last and hit first, `draw::front_order`) and
  it follows the pointer (`UiState::set_node_offset`, per node: OAE gives several sheets
  one item id) and stays where it was let go. A tool is an invisible `Drag=true` handle
  with `Drag=true` parts: the handle (and a part no bigger than twice its area, GWX's wood)
  is the grip; the tool's own picture lets a press through to the map, so the map tools
  draw over it, as OAE's layout comments say. Protractor discs (`Kompass*.tga` or a name
  with "protractor"): a press on the outer degree ring (from 0.8 of the radius) turns the
  disc with the pointer about its centre (`UiState::set_turn`, drawn as `DrawCmd::Rotated`
  for a `Display=2` picture); its reading at the top index (360 − turn) shows above it
  while turning and comes from `Hud::protractor_reading`; the transparent corners are
  not the disc. Nomograph (`*nomograph*.tga`): a red index line runs from the knots to the
  minutes scale; a press within 10 picture pixels of a scale's line slides the line's
  point there (on the km scale the line turns about its speed end, so the time follows),
  and speed, time and the distance crossed (kn × min × 1.852 / 60 km) show beside it
  (`Hud::nomograph`). The scales are those of the picture's marks; the line is drawn over the page, left out
  while another sheet lies on the nomograph.
- Slide-out panels (`hud::slides`): groups with `HorizSlide`/`VertSlide` start pushed off
  by that amount and slide in while the pointer is over their visible sliver or open
  extent, at the layout's `SlidingSpeed` (px/s) when `tick` is called, eased over that
  time (`widgets::ease`, smoothstep), at once otherwise.
  This collapses the stock stations column and map tool strip and the mods' extra panels
  (attack disc, big compass, rudder/depth, GWX TDC dials), so the stock buttons are free.
- Pull-out handles on the navigation map (`slides::pull_out`, `Slides::bind_pull_outs`,
  `SlideKind::Click`): a `Drag=true` item without a picture of its own whose `Drag=true`
  sheets each show less than half their area on the canvas, the whole group at most a
  quarter (*ours*: the thresholds), found from the layout's shape, never its names. OAE's
  eight (the grid templates, the sea-area templates, the nomograph and the protractor) lie
  almost wholly beyond the canvas's edges (all past the top, some also past a side) with a
  sliver showing; stock has none, and GWX's tools are not pull-outs (their wooden grips lie
  on the canvas). A click on the handle (*ours*; a
  press let go without a drag, the interface's drag rule) pulls the group onto the canvas
  (`Slide::pull`: the least move that brings it inside on each axis; on an axis where it is
  longer than the canvas, its far end, where the handle shows, to the canvas edge), and the
  next click pushes it back, at the layout's `SlidingSpeed` like the slide-out panels;
  hovering does nothing and a station change leaves them where they are. A drag still picks
  the group up and moves it freely (chart sheets, above), on top of its pull.

Gaps: the slide-out reading (collapsed by default, open on hover) is from the stock
stations column and map strip; for the mods' panels it is
Likely (nothing else in the layout toggles them). The pull-outs' click toggle is OpenSH's
own reading of the handles (*ours*); the layout gives only the drag.

The attack map's `Target` item (`maptarget.tga`: a translucent bearing rose, 0–345° marks
round a centre, 479 px in the layout; bound as the page's direct child, OAE also names a
compass item `Target;…`) marks the TDC's believed target: centred on the target's position
on the map (`MapState::attack_target_on_screen`, `HudModel.attack_target`, placed back on
the canvas through `PagePlacement::to_canvas`), its 0 mark turned to the target's course,
hidden without a TDC target (Likely, `open-values.md`; the data does not say what it
shows).
