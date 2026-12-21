# Game: maps

## Maps

Two full-screen 2D plots in the window (`src/crates/opensh/src/map*.rs`), drawn on the CPU
into the overlay image with the HUD over them (the HUD at its small text size, so the chart
shows); the 3D view keeps running underneath.

| Module | Content |
|--------|---------|
| `opensh-map/src/lib.rs` | `MapState` (both maps: cameras, course, drawings, tracks, chart), `MapScreen`, `MapOutput`; `compose`, `hud_size` |
| `opensh-map/src/state.rs` | Opening and closing, the snapshot update (tracks, torpedo tracks, contacts, the navigator), cameras and zoom levels |
| `opensh-map/src/input.rs` | Keys, mouse (press, drag, click, wheel), OpenSH's tool strip, the stock page's tool buttons (`press_tool`), send to TDC |
| `opensh-map/src/render.rs` | `render`/`draw`: the layers in order; title, tool cursor, scale bar, tool helper, info panel, compass rose |
| `opensh-map/src/chart.rs` | The navigation map's chart: tinted paper, sea and land, the cached marks layer (grid, places) |
| `opensh-map/src/overlays.rs` | Sound bearings, radar, contacts (both maps), range rings, tracks, plotted course, the TDC's solution, the own boat |
| `opensh-map/src/drawings.rs` | The tools' drawings, finished and in progress: marks, ruler (`ruler_dots`), dividers, protractor, timed speed |
| `opensh-map/src/symbols.rs`, `opensh-map/src/text.rs`, `opensh-map/src/palette.rs`, `opensh-map/src/places.rs` | Unit symbols, hulls and art blits; number formats and scale-bar labels; colours and the data set's inks (`MapColours`); the ports shown |
| `opensh-map/src/course.rs` | `PlottedCourse`: waypoints and the navigator |
| `opensh-map/src/tools.rs` | Tools and their geometry (range/bearing, AOB, timed speed), drawings, eraser picking |
| `opensh-map/src/view.rs` | `MapFrame` (mission frame ↔ latitude/longitude), `MapCamera` (centre, metres per pixel), scale bar, grid steps, labels |
| `opensh-map/src/terrain.rs` | `Chart`: land coverage, coast ink and relief from `opensh_world` (`Map1`, `Map2`, cells by zoom), in 256-pixel tiles cached per scale |
| `opensh-map/src/style.rs` | `MapSettings` (`Maps.cfg` `[Map0]`/`[Map1]`, `TerMaps.cfg`), `MapArt` (paper, unit symbols, city dot, wreck and selection marks, fonts, the tools' mouse pictures) |
| `opensh-map/src/font.rs` | `ChartFont`: the stock bitmap fonts (`FPCond12` labels, `FPPencil12` tools) drawn scaled on the canvas |
| `opensh-map/src/grid.rs` | Naval grid (`opensh_campaign::grid`): lines in three strengths, labels by zoom; the fine net of the close zooms; prime meridian and equator; the data set's degree labels |
| `opensh-map/src/contacts.rs` | `ContactBook`: the crew's contacts with the time of their last fix; grouping |
| `opensh-map/src/sites.rs` | The land sites' marks and their designation as the deck gun's target |
| `opensh-map/src/reveal.rs` | The debug map reveal (Ctrl+Shift+F9 with `--debug`): every unit, the convoys and the career's traffic not in play, the hovered unit's sensors and state; not the crew's knowledge (`game/debug.md`) |
| `opensh-map/src/draw.rs` | `Canvas`: anti-aliased lines, circles, discs, convex polygons, text over an RGBA image |

**Geometry.** Map positions are mission-frame plane points (east, north) in metres; the
chart is the data's flat map space, so map distances are the simulation's metres
and the latitude/longitude grid is straight. North is up.

**Navigation map (F5).** Reference size: stock, 1024 × 768; comparison shots in `tools/local/game/map2/`
(`real_map_observed_bight`), second pass in `tools/local/game/navmap3/` (the chart rectangle is the page's 1024 x 656 layout).
- **Opening**: centred on the boat in the middle of the drawn chart (not the screen's),
  the first time at `InitialZoom`; while the player has not moved the view, a change of the
  chart rectangle centres it again. Opened before the boat or the screen size is known
  (the headless still), it centres at the first render (`centre_pending`; test
  `the_map_opens_with_the_boat_at_the_chart_centre`). With the stock page the HUD's title
  box says `NAVIGATION MAP` (one title); without it the map writes the title
  (string 2153) at the top left for 3 s (*ours*: "a moment").
- **Page border and frame**: the drawn chart is `Maps.cfg`'s "effective map"
  (`MajorSqrs × MinorSqrs × PixPerUnit`, stock 1000 × 600 layout px centred in the 1024 ×
  656 `Resolution`, `MapConfig::chart_area`); sea, land, grid and everything on them stop
  at its edge, the plain paper shows outside, and two black frame lines 3 layout px apart
  run round it (x 12/15 and 1008/1011, y 28/31 and 624/627 at 1024 × 768;
  `draw_border` in `opensh-map/src/render.rs`). Scale bar, title and tool cursor are drawn over it.
- **Mission course**: a mission file's waypoints for the player's boat (`[Unit n.Waypoint
  m]` of the commander's boat; `SimState::player_course`) are the plotted course at the
  start, not followed until ordered (`MapState::seed_course`: a line from the
  boat to a flag reading `N/A` over `102KM`); a saved game's course replaces it.
- **Zoom** follows `Maps.cfg` `[Map0]` (`opensh-map/src/style.rs`): levels in metres per *layout*
  pixel (stock 1 … 40 000, OAE/GWX to 20 000), the chart `Resolution` (stock 1024 × 656,
  OAE 1920 × 1057, GWX 1920 × 950) mapped onto the page's chart rectangle, so a level
  shows the same ground at any window size; start at `InitialZoom` (500). Zoom in/out
  buttons, the wheel (one level per notch, at the cursor) and Tab/Shift+Tab (wrapping)
  step through the levels; with no tool in hand a left drag pans.
- **Second pass**: no coast ink; grid lines pixel-snapped; grid squares AA..AC, AP..AS, CL, CM not drawn, BG/BH outline only (`map::grid::NOT_DRAWN`, `OUTLINE_ONLY`), PB/PC added; two-digit numbers only in the boat's and the patrol area's large square; equator and meridian from the plane's zero lines; ports are the land layer's naval bases by name (Locations only as fallback), shown below `CityZoom`; a contact gets a fading tail astern instead of a vector; no hull for the own boat on this map; with a tool in hand a drag never pans (ruler: the far end follows the cursor after the release, a marker lands where the button comes up); ruler labels right-aligned, with a small labelled dot every scale-bar length along the line (at four zooms: 125, 25, 5 and 500 km, about 250 px apart; none on a line shorter than one step, none right at the end; `ruler_dots` in `opensh-map/src/drawings.rs`).
- **Chart**: the paper `Gui/StrTactMap.tga` stretched over the chart rectangle (it carries
  the printed header and the compass rose of the chart), times a tint per
  channel by the relief byte under the pixel (`Map2`, else `Map1`; 46 = sea level): sea
  from (0.72, 0.905, 1.03) at sea level to (0.50, 0.70, 0.83) at byte 0 (depth share to
  the power 1.5), land from (1.12, 1.08, 1.035) to (0.97, 0.91, 0.78) at 140 bytes above
  sea level (end colours and curves *ours*). Land comes from the raster `TerMaps.cfg` gives the zoom: `Map1` from
  10 000, `Map2` (2 km pixels: the blocky coast) from 500, the terrain cells
  below (bilinear 200 m mask with the cells' vector coastlines as a faint ink, *ours*).
  `Map2` (233 MB) is read on a thread when first needed (`Map1` meanwhile); cells load
  nearest first within 12 ms per redraw. Land/ink come from 256-pixel tiles cached per
  scale (at most 320 tiles; missing tiles are rendered on several threads), so a pan
  reuses them. The chart is built in two layers (*ours*): the paper times the tints (row
  bands on several threads, the tints of each relief byte worked out once) and, over it,
  the marks (naval grid, prime meridian and equator, labels, places) on a
  transparent layer drawn for one camera. The composed chart is cached until the view,
  page rectangle or goal changes. While the chart is dragged the marks layer moves with
  it by whole pixels and is redrawn at most every 250 ms (`MARKS_REFRESH`) and once the
  drag ends; meanwhile the map reports itself incomplete, so the window draws it again.
  The grid's three line layers are kept while the map is open and cleared only where
  lines lay (`map::grid::GridScratch`). The overlays (tracks, contacts, course, drawings,
  tools, frame) are drawn over a copy of the cached chart at each redraw, into the map's
  own image buffer, which is reused from redraw to redraw (`MapState::render`; the window
  borrows it and the HUD writes it into the same texture). A mouse move redraws the map
  only when something drawn moves: a drag that pans or moves a waypoint, or what follows
  the pointer (the tool's picture, a drawing in progress, the tool helper, OpenSH's info
  panel with the pointer's position); with the stock page's tools and no tool in hand a
  bare move redraws nothing. The layered
  chart differs from the earlier single-pass one by at most one level in about 0.2–6 %
  of the pixels (rounding of the marks layer). Costs: `game/memory.md` (map redraws).
- **Naval grid** (`opensh-map/src/grid.rs`, `opensh_campaign::grid`, `cells_in`/`squares_in`; AN
  irregular): one-pixel dark green lines (40/108/80) at 25 % between the
  two-digit squares, 48 % between blocks, solid on the large squares' outlines (each edge
  classed by the names on both sides). From `KriegZoom` (2000) up the letters once per
  large square (black) and the digits per square (grey); below it each square's whole name
  (`AN95`); labels that do not fit their square are left out. Below 50 m per layout pixel
  (squares at 50, the net at 20; the threshold between is *ours*) a fine net
  replaces the squares: lines 50 layout pixels apart on the plane (`PixPerUnit`), every
  fifth darker (`MinorSqrs`), no labels. No graticule; the prime meridian blue and the
  equator red, translucent (the packs: opaque, with degree labels along the chart's edges;
  "The chart's inks by data set").
- **Patrol area**: not drawn (A: the orders name
  the square only). The career's goal square (`PatrolBoard.goal`, via `BoardReader::goal`
  into `MapState::goal`) still decides which large squares carry their two-digit numbers.
- **Places**: harbours with `ShowOnMap` (`Locations.cfg`, one per name) as the city dot
  and a blue name, from `CityZoom` (10 000) down; red for an enemy port: the
  nearest naval base within 0.3° in the campaign's land layer (`Campaign_LND.mis`,
  `Class=NavalBase`) active at the mission's start has side 0 (British, American, ...;
  German bases are side 2). Southend and Dover are red.
- **Radio contacts** (`MapState::set_radio_reports`, `contacts::RadioReport`,
  `contacts::RadioContact`): a report heard shows on the navigation map as a symbol at the
  reported position (a report was entered only from within the data's `Display Range To
  Important / Opportunity Radio Contacts` of the boat, below), fading evenly over `Decay Time For Important / Opportunity Radio
  Contacts` from when it was heard; warships (a single warship, a task force) are the
  important ones, the rest of opportunity; its symbol is sized by the group's ship count (the data's contact sizes) and a
  group of several carries the count. They show also with "No map contact update".
  The plot holds one entry per reported group: a later report of it moves the entry
  to the newly reported position and starts its full decay again, the decay chosen anew at
  each update by the contact's kind (a warship or warship group important, all else
  opportunity), never by the sender (the display range filters the incoming
  reports, not the map: a report from beyond its kind's range is never entered, an entry made
  stays until it decays, `ContactReports::scan`; the radioman's "Report contacts" reads the same
  entries, `nearest_radio_contact`; the smoke report counts the groups in the plot, which
  drop past their decay; whether the two older positions are drawn as a track is a *guess*;
  `opensh_campaign::world::radio_plot`). Only in a career patrol: the living
  world's reports heard (`WorldRun::radio_plot`, headquarters' and the other boats') go to
  the career board whenever they change (`PatrolBoard::radio_plot`, set by
  `PatrolStreamer::after_tick`, heard times as simulation seconds), and the window hands a
  changed plot to the map each frame (`BoardReader::take_radio_plot` in `window/frame.rs`).
  Reports heard before a save are not saved: a loaded patrol's map starts with none, as
  the radio man's "Report contacts" does.
- **Scale bar** at the chart's lower left (27, 51 layout pixels from the corner): always
  250 layout pixels in five parts (one major square of the net), labelled in whole units,
  metres below a 10 km bar, else km (string 2698): `0 25 50 75 100 125 KM` at 500,
  `0 3 5 8 10 13 KM` at 50, `0 1000 .. 5000 M` at 20. Without the paper art
  our compass rose.
- **Own boat**: a black ring with a short fading line astern, inside a blue ring from
  `HarborZoom` (50) up (the switch zoom is *ours*); a hull outline once 67 m is over 14 px;
  its track dashed.
- **Contacts** (`opensh-map/src/contacts.rs`): only the crew's knowledge — held contacts
  (`Snapshot::contacts`, at their last known position) and the sound man's bearings
  (`PlayerView::sound_contacts`, a dashed line from the boat towards the contact as long as
  the contact's true range give or take about 10 %, a factor of 0.9 to 1.1 fixed per
  contact; a contact the snapshot lacks falls
  back to the range word's band, 1/3/8 km, *ours*) and, while the radar is on and working, its beam (a green line
  from the boat to the set's range) and its contacts not also in sight (green squares at
  the echo's bearing and range; `PlayerView::radar`, *ours*; the radio man reports new ones, "Radar contact, sir! Bearing NNN! <range>
  range!", string 814, spoken as "Single contact", the bearing and the range, and the receiver "Detecting radar signals!", 817). Type and side as the lookouts see them; course and speed only
  while in sight. A fix is current while the reported position is the unit's this tick;
  while the sensors hold a contact its symbol shows in full. Once they drop it the symbol
  fades evenly to nothing over the decay time, counted from the moment it was dropped, with
  no step and no age label; a contact never
  fixed currently has an unknown side and is grey (*ours*: the grey shade and which contacts
  count as unknown). Contacts the sensors dropped
  stay remembered for the set's `Contacts.cfg` decay time (*data*: `Decay Time For Precise Sensor Contacts` 60 s after a current fix, `... Imprecise ...` 600 s for one only ever estimated; the same in all sets; which is which is *ours*). Symbols: the data's `Gui/Units` art by
  `Maps.cfg` `MatSymb<type><size>` (warship diamond, merchant square, submarine circle,
  aircraft triangle) tinted by side (enemy red, own blue, neutral green, unknown grey: *ours*), wrecks
  the destroyed marks; below `SymbolZoom` (10) each contact as its hull; from `GroupsZoom`
  (100) contacts of one type and side within 16 layout pixels (`GROUP_RADIUS_PX`, *guess*: no data value) share one symbol sized by their number against the data's `Single` / `Small` / `Medium` / `Large Contact Min Size` (stock 1/3/7/13, OAE and GWX 1/4/8/16; single and small share the small art, medium and large take `MatSymb` slots 2 and 3: *ours*) with the count, so a convoy shows as the group the crew
  sees. A current single contact gets a 10-minute course vector when
  `MapRealism::contact_vectors` allows. The TDC's target carries the selection ring. With
  the realism option **No map contact update** (`PlayerView.realism.no_map_update`; its
  help text: it disables the map's "god's eye mode") no contacts or bearings are drawn
  (*Likely*).
- **Plotted course**: thin black legs from the boat; at each waypoint a small
  flag, the distance along the course beside it (`204KM`) and over that the time still to
  go at the present speed (`hh:mm`, `N/A` below 0.05 m/s, string 2046); passed legs
  dimmed. New waypoints go after the end of the course; a click on the boat lays none (it
  selects her start, below); the labels count down while sailing (distance along what is left, time at
  the present speed: the pairs fit one steady speed). While plotting, the newest
  waypoint's flag and text are red and a translucent compass card lies round it (about 45
  px radius, the eight points turned about: S up, SE top left, each label turned along the
  ring, never upside down: S and N upright, E and W on their sides with the top outward,
  the others at 45° (`overlays::card_label_angle`, `ChartFont::draw_turned`); a dash at each
  point, a ring of small dots, a larger dot between points). A waypoint's flag is a 12 px staff with a
  hollow outlined pennant. With the course tool a press on a waypoint drags it (*ours*); with no tool a
  drag pans, waypoints and all.
- **Editing the course** (`PlottedCourse::selected`): pressing a
  waypoint with the course tool in hand selects it (its flag and text turn red; the drag
  moves it live). Del removes the selected waypoint (`delete_key`); Shift+Del, with the course tool in hand,
  clears the whole route. The boat's own starting point is not a waypoint (the course starts
  at the boat): a click on the boat selects her mark like any waypoint (a red ring; it lays
  no point and closes nothing), with it selected a plain click starts a fresh course and
  Ctrl+click puts the new point first; neither Del nor Shift+Del can delete it. With a waypoint selected a plain click discards every
  point after it and lays the new one after it; Ctrl+click (`MapState::set_ctrl`, set by the
  window before each mouse button) inserts the new point after it and keeps the rest; the new
  point is then the selected one. With nothing selected clicks append. Taking another tool
  deselects. The data's help page lists "Del", "Shift+Del" and "Ctrl+Left Click" (insert
  waypoint) under the map tools; the command tables have no command for them.
- **Marks**: a small black X with a red `Mark <n>` (string 2254), no time.

**Navigator** (`opensh-map/src/course.rs`; our model). Ending the plotting (right click, another tool, closing the map) starts the
following (NA "Following plotted course!") and, with the engines stopped, orders
ahead standard (the CE's "Ahead standard" follows). For each new snapshot (window: the newest every frame, map open or not) the
navigator orders `Command::Course` to the next waypoint when the ordered course is off by
more than the larger of 2° and atan(125 m / distance) (keeps the CE's course echoes rare).
A waypoint is reached within 250 m, or abaft the beam within 1 km (the AI's rule). After
the last one the boat holds its course (NA "Last waypoint reached!"). A helm order by the
player (course keys, rudder) stops the following; Ctrl+R resumes it (NA "Returning to
course, sir!", or "No course plotted, sir!"). Wording: string table ids 4712, 4713, 4722,
4723. Headless runs and scripts have no navigator yet.

**Attack map (F6).** The chart paper (`StrTactMap.tga`, its faint texture and
printed header) over the whole page under the deep sea's tint (`DEEP_TINT`: plain teal),
centred on the boat (a pan offset is kept), no grid; the own boat a dark grey cigar to scale
(at least 10 px), with no track behind it; once the TDC has a valid firing solution for the
tube (the plot's `ShotPlot.valid`; not tied to a lock) the torpedo's course as a thin green line
from the boat out along the set gyro angle (gyro turn, then the run to the end of the torpedo
speed setting's range as the attack plot's path runs it; a salvo draws one line per tube,
fanned by the spread angle). A plain torpedo's line carries its run time (`mm:ss`, path length
over the tube's torpedo speed) at its end; a pattern runner's (the data's pattern guidance)
shows its pattern legs (straight run, first turn, legs back and forth) and no clock
(`overlays.rs` `course_lines`). Under the manual-targeting realism option a lock gives only a
bearing, so nothing is drawn until range, angle on the bow and speed are entered; that follows
from the solution being invalid until then (unverified in a run); each running torpedo a short olive dash along its course (the
data's `Units/Torp.tga`, 2 × 15 layout px), with no track behind it; contacts as symbols. The zoom is in metres per layout pixel of the page (`Maps.cfg`
`[Map1]`: starts at `InitialZoom` 2, Tab steps through `ZoomLevels`, the wheel zooms freely
between the first and last level, `MapState::attack_zoom`, `MapState::attack_limits`: stock
1–20, OAE 1–20000, GWX 1–50); the page's `Scale` bar is one map unit long
(`PixPerUnit` 50 layout px) with its metres centred over it (`MapState::attack_scale_bar`,
`HudModel.attack_scale`: "100 m" at the start). Zoomed out, the land shows as
on the navigation map, from the same terrain (the sea keeps the deep tint at every depth),
and from the map's `SymbolZoom` (10) up the naval grid, the patrol square and the places at
the map's own `CityZoom`/`KriegZoom` (`overlays.rs` `attack_background`; *ours*). The chart is
cached for the camera snapped to whole screen pixels, so a moving boat remakes it once per
pixel moved.

The plotting aids the stock page does not draw are an option, off by default (`[Maps]
AttackAids=1` in the settings file, `MapState::attack_aids`; no page sets it yet): range
rings at a 1-2-5 step (labelled) and a bearing fan every 30°; the heading line to the edge;
contact labels (type, bearing, range, speed if vectors are allowed); the torpedo tracks
(green, the running torpedo labelled with its run time, finished tracks faded; the player's
are those whose `UnitView.launcher` is the boat, else one first seen within 300 m of it); the
TDC: a dashed bearing line to its target (bearing and range as entered), the target as a
green ring with a dashed line to the predicted hit, and the **solution**: each firing tube's
whole torpedo path as the simulation would run it (gyro turn, run, FaT/LuT pattern legs;
`opensh_sim::tdc::plot::attack_plot`, captured on the simulation thread with the
`CombatView`), red and solid when valid, orange and dashed when not, and the hit point with
a cross and `gyro +NN  run M:SS` (GYRO LIMIT / OUT OF RANGE); the boat's running torpedoes
show the path still ahead of them dashed green. Without a plot (no tube) the solution is a
red line from the boat to the hit point. The tube list at the top left names each tube's
torpedo by its weapons card (`T I (G7a)`, the menu strings from 622 on; the class without
one). The stock HUD's attack-map page draws its `Target` rose (`maptarget.tga`) centred on
the TDC's target, turned to its course (`ui/hud/map-and-sheets.md`).

**Tools** (both maps). The stock page's buttons (`Buttons` group of the page; tooltips
2242-2256) are resolved once when the page binds (`opensh_ui::hud::MapTool::from_layout_name`)
and come as `HudCommand::MapTool` to `MapState::press_tool`: Zoom in, Zoom out, Waypoints (plot course),
Ruler, Range (compass), Marks, Angle (protractor), Eraser, Clear map (removes the drawings
and finished torpedo tracks; the plotted course stays), the navigation map's Help (tooltip 2256, the tool helper: the
tool's next step beside the cursor); the attack map page's one button (named `Help`, tooltip 2244 "Bearing tool", resolved by the tooltip, `MapTool::Bearing`) draws a line with its range and bearing as the ruler does (*ours*). Every tooltip is the layout's `ToolTipText` shown from the menu strings. Without the page: OpenSH's strip at the top right
(`+`, `-`, Boat, the tools, To TDC); also Ctrl+key. Marks, lines, circles and the course
are kept in `MapState` for the whole patrol (the game session). A chosen tool stays in
hand until another is chosen; its picture from `Menu/MouseCurs` (`Mouse.cfg` names and hot
spots: Line, Compass, Course, Pencil, Protractor, Eraser, Square for the timed speed) is
drawn at the cursor and the window's cursor hidden meanwhile. Left click uses the tool; a
drag with the ruler or the dividers draws from the press; after the release the far end keeps following the cursor and the next click ends it (two clicks do the same), other drags
(more than 4 layout pixels across or 3 down or up, `ui/pipeline.md`, "Drags") pan; the arrow keys scroll the view by a tenth of the screen's shorter
side and the view scrolls at 500 px/s while the pointer rests in the 3 px edge of the
screen (both maps; the step and speed are *ours*,
`opensh-map/src/input.rs`); a click on a contact with no tool in hand (navigation map)
picks it: a ring and a few lines beside it, what it is, its bearing and range from the boat
and, while its fix is current, its speed and course, with her sensor ranges as
faint grey shapes round her symbol (`opensh-map/src/sensor_rings.rs`): one for each sensor she has, at the data's ranges
(`UnitView::sensor_ranges`, `opensh_sim::sensors::sensor_ranges`: the eye's band end, the
default eyes' 10 km for a ship without linked eyes, the hydrophone's, sonar's and radar's
`MaxRange`, the radar with its family's range factor). The records' bearing limits are
angles off the bow on both sides: 0–180° a full circle, a lower limit of 0 one arc over the
bow (stock `AI_Hydrophone` ±135°, `AI_Sonar` ±90°), an upper limit of 180° one arc over the
stern, otherwise two side arcs; they turn with her heading, drawn in 5° steps, thin grey 0.2
lines at about 30 % opacity (the radar's limits are not read: a full circle, as every radar record of the three sets' `AI_Sensors.dat` has 0–180°; the packs' only radar arc, `FuMO71` in `AI_Sensors_SB.dat`, is linked by no `.sns`, as read, so map arcs come only from hydrophones and sonars). Only the eyes'
shape unless the map's identification of her is her true class (the attack
notepad's identified class of the TDC's locked target, `MapState::set_identification`, set by
the game each frame). Only for a contact drawn as a ship symbol whose side the crew made out
with a current fix (a sound bearing has no symbol to pick: a *guess*), and none with "no map contact
update"; a click elsewhere
puts the pick down; the wheel zooms at the cursor; Tab / Shift+Tab step through the zoom
levels; right click cancels the drawing, then puts the tool down (with no tool it does
nothing); Esc does the same and then closes the map; F5/F6 again closes it,
F2/F3/F4/F12 leave it for that view. The newest drawing is red, earlier ones black with
grey writing. Drawings are shared by both maps and stay until erased.

The packs' page tools lie over the chart as HUD pictures (`ui/hud/map-and-sheets.md`, chart sheets and map
tools): sheets and tools are dragged and come to the front, a protractor disc turns by its
degree ring, the nomograph's index line slides along its scales and reads speed, time and
distance; a press on a tool's own picture away from its handle reaches the chart, so the
tools above draw over it. GWX's attack map has only the Help button (its zoom buttons, like
the navigation map's, are empty in its layout: the wheel and Tab zoom), its speed sheet
and a protractor; OAE's navigation-map tools are pictures on its chart table.

| Tool | Key | Clicks | Shows |
|------|-----|--------|-------|
| Mark | Ctrl+M | one | a small X and `Mark <n>` |
| Line (liner) | Ctrl+L | start, end (or a drag) | `0.0` at the start, the length in km at the end, a small labelled dot every scale-bar length (the digits and the dots follow the data set, below) |
| Circle (compass) | Ctrl+K | centre, edge (or a drag) | the circle, an arrowheaded radius, the radius in km left of the centre (digits by the data set) |
| Course (navigation map) | Ctrl+W | one per waypoint | the plotted course |
| AOB (protractor) | Ctrl+P | target (the corner), a point ahead on its course, own boat | two arrowheaded arms and the angle between them at the corner (whole degrees, one decimal in OAE); to the TDC as the angle on bow, S/P as the TDC (positive = boat on the target's starboard side) |
| Speed (timed) | Ctrl+T | target now, target later | speed and course from the two fixes and the game time between them; a running timer while waiting |
| Erase | Ctrl+E | one | removes the nearest waypoint or drawing within 8 px |

**The tools' digits by data set** (`opensh_map::ToolStyle`, profile `[MAP]`, `opensh::profile::tool_style`; set when
a mission loads, `MapState::tool_style`). `ToolDecimals` gives five whole numbers, the decimals of the ruler's start
label, the marks along the ruler, the ruler's length, the dividers' radius (all km) and the protractor's angle
(degrees); `RulerMarks` says whether the ruler carries a labelled dot every scale-bar length. Stock and GWX use `1,1,1,1,0` with
the marks (the defaults; the data has no answer, so the choice is OpenSH's); OAE writes `1,2,3,3,1` and draws the ruler
bare, a line with its two labels (*ours*: its digits follow the mod's own look, not read from the data). Tests
`tool_labels_take_their_decimals`, `the_ruler_follows_its_style` (`opensh-map`), `map_tool_style_from_the_built_in_profiles`
(`opensh`).

**The chart's inks by data set** (`opensh_map::MapColours` in `ToolStyle::colours`, profile `[MAP]`,
`opensh::profile::map_colours`; each `r,g,b` or `r,g,b,a`, a missing or unreadable key keeps the chart's own colour).
`ToolColour` is the tools and the highlight: a drawing being made, the newest drawing and its writing, a mark's label,
the waypoint being laid or picked and its text, the boat's start when selected. `DrawnColour` is the finished drawings'
lines and marks (their writing stays grey) and the course's text while it is being plotted. `CourseColour` is the
plotted course's legs and flags; the legs and points already sailed take it at 110/255 opacity. Stock and GWX:
`136,18,18`, `17,17,17`, `30,31,31` (the stock chart as observed); OAE: dark red `128,20,19`, dark brown `64,58,52`,
dark blue `12,0,117` (*reference*). `EquatorColour` and `MeridianColour` colour the two zero lines (stock: the chart's
own translucent dark red and blue, `grid::EQUATOR`, `grid::MERIDIAN`); the packs draw them opaque, red `255,0,0` and
blue `0,0,255` (the look *reference*, the colours *guess*). `DegreeLabelColour` turns on degree labels, which stock has
none of: the longitudes along the drawn chart's top edge and the latitudes along its left edge (`30°W`, `45°N`, `0°`),
each centred on its meridian or parallel, `DegreeLabelInset` layout pixels in from the edge (the packs: the course
colour and 12 px, *guess*; without the key the tunable `map.degree_label_inset`, 12). The step is the finest of 1, 2,
5, 10, 15, 30 and 45° that keeps neighbours 100 layout pixels apart; a label that would leave the chart, or a longitude
over the latitudes' column, is left out (*ours*: the places and steps; `grid::degree_labels`). They are drawn for the
present camera over the cached marks layer, so they keep to the edges while the chart is dragged. Tests
`equator_and_meridian_take_the_sets_colours`, `degree_labels_stand_in_from_the_edge`, `degree_texts_and_steps`,
`default_inks_are_the_palette` (`opensh-map`), `map_colours_from_the_built_in_profiles`,
`map_colour_keys_read_and_fall_back` (`opensh`), `real_map_colours` (real data).

Ctrl+Z removes the last waypoint (Course tool) or drawing, Del / Shift+Del and Ctrl+click edit the course (above), Ctrl+X clears the drawings and
finished torpedo tracks, Ctrl+C centres on the boat. **To TDC** (button, Ctrl+S) sends the
newest measurement: a line starting at the boat as `TdcCommand::Bearing` + `Range`, an AOB
as `AngleOnBow`, a timed speed as `TargetSpeed` plus its course as the AOB at the TDC's
current bearing (the TDC stores the course). With the optic input on, the optic overrides
the bearing. While a map is open, Ctrl+key never falls through to the plain-key orders.

**Land targets** (`opensh-map/src/sites.rs`, *ours*). Both maps mark the land sites of the snapshot (`Snapshot.land`: batteries
and flak a filled square, searchlights a ring, structures a hollow square, in the side's
colour, faded once destroyed). With no tool in hand a click within 12 px of a site that is
not destroyed and not the own side's orders the deck gun to engage it
(`GunCommand::TargetSite` for `GunStation::Deck`, the log line "Deck gun: land target
designated"); the designated site is circled until it is destroyed or gone. The gun then
lays on it within its range and the visibility (`simulation/land-defences.md`, "Shooting at
sites"); structures are engaged only so. Test `a_click_picks_the_nearest_live_enemy_site`.

**Open.** The grid beyond AN draws the regular bands everywhere
(`tools/local/game/map2/sbs_z1.jpg`). The tool
drawer's tab and buttons are the HUD's (it lowers on hover); friendly ships'
blue symbols carry no fading line; the thin grey ellipse round the boat at the far zooms is
not drawn;
the eraser removes a mark on a click, not on a drag over it, and Clear map removes the marks; what else the eraser removes, and the tool helper (OpenSH's shows the next step) are open; the warship and stale contacts, sound bearings and grouping thresholds are open
(the contact colours and the "No map contact update" option are set: enemy red, own
blue, nothing drawn with the option); the attack map's land and grid when zoomed out;
search patterns; a loader thread for chart cells; a navigator for headless scripts.
