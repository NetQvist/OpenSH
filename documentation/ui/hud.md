# 2D interface: in-game HUD and stations

## In-game HUD and stations (`hud`)
`hud::Hud` binds the HUD page (`Page layout`) and the station pages to a renderer-neutral
`HudModel` and turns clicks and drags into `HudCommand`s. It does not depend on the game
or the simulation; the game converts in both directions.

Code layout (`opensh-ui/src/hud/`): `mod.rs` holds `Hud`, its construction, `update`,
`draw` and the accessors; the rest of its `impl` is split by concern: `layout.rs` (the HUD
page: binding per section and the strip's items each frame), `dials.rs` (`DialKind`, the
needles, dial drags and the wheel), `input.rs` (`handle`, hover and tooltips, clicks),
`drag.rs` (chart sheets and torpedoes), `crew_page.rs` (the crew page's men and titles),
`log.rs` (message log and captain's log) and `modal.rs` (contact dialog, burial question).
The 2D pages are in `pages/` (`mod.rs`: captain's log, radio, recognition manual;
`crew.rs` with its binding in `crew/bind.rs`: the crew and damage screen). Items are
found by name only through `hud::find` (also for the screens).

Per frame:
```rust
let mut hud = Hud::new(&ui);                    // once, after Ui::load
hud.update(&ui, model);                         // fill from the game state (HudModel, kept)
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
  `silent_running`, `noise` (0..1, own radiated noise), `detection_time` (seconds until an
  enemy gains the boat, `opensh_sim::attention::player_detection_time`: the stealth meter
  shows the first level whose name's minutes reach it, `3 min - highest` .. `1000 min -
  lowest`, the quietest with no enemy in reach; observed green at flank alone),
  `noise_meter_hidden` (realism `NoNoiseMeter`: the meter's levels stay hidden), `contacts`, `tubes` (`TubeModel{stern, lamp, torpedo}`), `selected_tube`,
  `torpedoes_running`, `tdc` (`TdcModel`: bearing, range, AOB, target speed, gyro,
  torpedo depth/speed, magnetic, salvo/spread, auto-update, lock, target name, run time),
  `periscope_raised`, `periscope_cover` (the periscope cover's share slid off the view,
  `None`: shown or hidden by `periscope_raised`), `zoom`, `night`, `chronometer`,
  `recognition_manual`, `log`
  (`LogLine{time, role, text}`, newest last; an empty `role` drops the role column),
  `orders` (mission orders text), `captains_log` (entries, `|` = line break),
  `radio_messages` (`LogLine`s, newest last); the three lists are `SharedList`s: the game
  keeps them between frames and each model copies a pointer; a change gives a list a new
  revision, and the HUD lays a list's text out again only on a new revision (readouts are
  formatted again only when their value changed), `recognition` (`RecognitionModel{entry,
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
  and the tick sends `PageCommand::ToggleAutoLoading` (`game/weapons-screen.md`, "Weapons screen").
- `UiState::set_tint(id, Some(rgba))`: draws a bitmap item in that colour instead of its
  `Color` (the red extra-reserve plates).
- `recognition::load_book(&vfs, lang)`: the manual's pages, one per sea unit with a
  silhouette (`data/Sea/<unit>/<unit>.cfg` `[Unit]` ClassName, UnitType, Length, Width,
  Displacement, MaxSpeed, Draft, Mast; `<unit>_sil.tga`; display names from
  `data/Sea/<Language>Names.cfg`), merchants first, then by type and class id, the same
  in every language (stock 49, OAE 185, GWX 170; the units without a silhouette are the
  props: icebergs, buoys, barriers). The game's own pages use this list and order.
  The game keeps the index and passes `book[i].entry` in `HudModel.recognition`.
- `map_view` (after `draw`, navigation and attack map): `chart`, the screen rectangle for
  the game's chart (the page's night-filter area above the table art), and `tools`, the
  original's tool buttons with their drawn rectangles (`None` = slid out); clicks on them
  come as `HudCommand::MapTool(MapTool)`, the tool resolved once from the button's layout
  name when the page binds (`MapTool::from_layout_name`: the stock names Zoom in/out,
  Waypoints, Ruler, Range, Marks, Angle, Eraser, Clear map, Help; a name without a tool
  comes as `HudCommand::UnknownMapButton(name)`). The game (`MapState::set_page`) drops its
  own toolbar, fits its chart paper, scale bar and zoom (`Maps.cfg` layout pixels) to
  `chart`, and maps each `MapTool` to its tools (`MapState::press_tool`) (`documentation/game/maps.md`, "Maps"). The chart itself is the game's CPU
  image (its layers cached, a drag moves the marks layer), set under the page with
  `GameHud::set_under` (borrowed, written into the same texture while the size stays) at
  each redraw.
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
  (`Hud::nomograph`). The scales are those of the picture's marks
  (`notes/content/presentation/menu-assets.md`); the line is drawn over the page, left out
  while another sheet lies on the nomograph.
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
  chronometer time, speed); crew page at sea (see below); the hydrophone's notepad
  (`hud::hydrophone`: the data's `Page interior` group with its `Bloc notes`, shown while
  `HudModel::hydrophone` is set, i.e. the player mans the sound station: `Bearing val` the
  dial's relative bearing as three digits, `Type val` the type's string 820–823; `Next type`
  and `Accept` give `PageCommand::HydrophoneNextType` / `HydrophoneAccept`,
  `game/controls.md`).
- Station title (`Title` group of `Page layout`: dark box and text): up for
  `hud::TITLE_SECONDS` (4 s) after each change of station (or of the shown title, e.g. the
  flak seat), then hidden (`Hud::tick` ages it; headless stills age it by the run's
  simulated time). Observed in screenshots of the original (`notes/observed/ui/hud.md`): there on the first shot after each switch, gone 3 to 5 s
  later. Its dark box (`Bkgr`, 200 canvas pixels wide in the layout) is drawn as wide as
  the title's text with the text's inset (3 px) on both sides, at most the text item's
  width (`layout::TitleBox`; observed: "NAVIGATION MAP" in a box from canvas x 46 to 170,
  the text about 3 px in on both sides; `real_ui_hud_title_box_fits_its_text`). Our text
  of that title is 131 canvas px wide in font 13 against about 118 in the original, so our
  box is 137 (open: the original's title face or scale). It shares the top-left corner with the launched-torpedo icons (stock `Torp1` at
  canvas 52,7) and the mods' chart tabs (OAE), which then show alone. Real-data test
  `real_ui_hud_top_strip` (all three sets at 1024×768, 1920×1080, 2576×1022): the title
  and the station page's top-left items keep the centred canvas's x offset (the title
  sticks to the top edge, in the bar above a 16:9 page on a 4:3 screen), the title is gone
  after 4 s, the strip's text cells then do not overlap, and nothing of the station page
  is drawn beside its canvas.
- The bottom strip's backing: each group's `Bkgr` (`Group officers`, `Group messages`,
  `Group feedback`: `bkgr.tga`, a 4 × 4 black swatch at alpha 0x80, `Display=0` without a
  crop) is stretched over its whole item, as are all swatches of 8 × 8 texels or less
  (`draw.rs` `SWATCH_MAX`); with the top strips (`Group msg top bar` `Bkgr`, the feedback
  `Bar`, the officers' `Tip bkgr`) over them the bar is one dark translucent panel with a
  darker top strip and the 1–2 px gaps between the groups as light dividers (x 282, 690),
  observed on every screen (`notes/observed/ui/navigation-map.md`).
- Launched-torpedo icons on the optics pages (`Launched torp`, `Torp1`..`Torp6`): one per
  torpedo running (`HudModel.torpedoes_running`), top first (`Torp1`, at stock canvas
  52,7 where the original showed the icon; the file lists `Torp6` first), each with its
  `BmpState` material (slot 1: the sprite sheet's silvery first row; slot 0 crops a dark
  row). The event camera's own icons stay off while a page with this group shows.
- Crew page (`Page barracks`, one flat page for the barracks in base and the crew screen
  at sea; `Crew::show` serves both, at sea hiding the base's items, in base used by the
  barracks screen, `screens.md` "Career pages"): with `HudModel.crew` the compartments the model names show with their
  green bars (`ProgressBar` items are drawn from `UiState::slider`; the game fills them
  with the simulation's `CompartmentView::bar`, the men's effect against `Interval3`), the
  portrait seats (a box's leader seat, the command room's CE/NO/WP posts) take only the
  officers (`CompartmentModel::officers`; a room without one shows the empty seat, the
  petty officers stand among the figures in the brown officer's figure, observed; at sea the man's portrait: a 32 × 40 cell of the data's strips
  `Menu/Data/ofaces/Off0<a><b>_0`, the face by the man's number and the peaked cap for
  officers (*our choice*: the simulation's men carry no looks), lit under the pointer, framed
  red when wounded, all red when dead; an empty seat the silhouette; in base the barracks'
  own portraits), the layout's figure places the others in reading order (`crew` = figure look
  per man: officer or sailor, wounded with a red outline, dead all red; the figure sheet's
  cells, `notes/content/rules/crew.md`), the places up to the box's `capacity` (less the
  seats) show the empty silhouette, the rest stay hidden. The top right shows the boat line
  alone at sea (`U-99 TypeVIIC`, observed: no date); the layout's row of item squares
  over the cutaway (`icons.tga`) is never shown (observed); the team's target text says
  "No repair team available" only once something is damaged (observed: only "assigned
  to" at the start). The layout lays the boxes out for
  a boat without a stern torpedo room and parks the boxes the engine sizes at zero width
  (`Crew::boxes`, `place_box`): with a stern torpedo room it opens the lower row and the
  stern torpedo, electric, diesel and stern quarters boxes share the row up to the command
  room in equal widths (its leader seat is the one the layout parks off the page); the
  flak and deck casing boxes are 20 + 20 px per place wide with their bar over the box (as
  observed in the original stock game, Type VIIC: flak 40 px, casing
  80 px, `notes/observed/crew/crew-screen.md`); boxes moved so get their figures in rows (step
  20 px) from their own places, then the parked pool, then places other boxes leave
  unused. The page's dark `bb00` swatches (2x2 texels, `No stretch`) are stretched over
  their items (`UiState::set_image`): the boxes, the team's panel and the panels below the
  row show dark as observed. Each figure shows the man's qualification badge at his feet
  (`CompartmentModel::badges`, a `QSmall` cell: the figure's partner item `0x276…` for
  figure `0x277…`, moved with a placed figure 8 px right and 29.5 px down; the game fills
  it with `Qualification::badge`; seats show none; observed on the barracks pages).
  `Hud::crew_badges` (tests). A man is dragged to another box
  (his figure follows the pointer with the sheet's light outline; a drop on the box's title,
  bar, frame or a figure in it sends `PageCommand::MoveCrewman{member, to}`, the game's
  `CrewCommand::MoveMember`, the simulation checking slots, depth and sea); a click on a
  dead man asks "Bury dead crew?" (string 400) with Yes / No (10, 11) in the layout's
  message box (`Page message`, centred over the HUD as in the front end; modal, Escape is
  No: the crew page asks it; the click is our trigger, the layout
  has no button), Yes sends `PageCommand::BuryDead` (the simulation refuses it submerged,
  405; the dead keep their places until buried or in port). `Hud::bury_question` gives the
  buttons (tests). The bar shows the effect also in the "None" state (an empty gun box
  shows the bridge officer's share). A compartment title under the
  pointer is drawn in its check box's highlighted colour (`StatesColors`, orange) and the
  panel below the row (the first scroll text, widened over the second) shows its title
  and description (strings 180-191) until another title is pointed at; a double click on
  a title (two presses within 0.5 s) sends `PageCommand::ManStation(name)`, the game's
  `CrewCommand::Station` (observed screenshots). `Hud::crew_titles` /
  `crew_description` (tests). `Hud::crew_figures` / `crew_drag`
  give the men's screen rectangles and the drag, `crew_boxes` the boxes' (tests,
  headless). Dropping a man on the flak, deck casing, bridge or damage-control team box
  (its frame, bar, title or a place) moves him there: the simulation mans the gun with the
  men in its compartment (`opensh_sim::guns`, crew efficiency above 0 with a man of its
  own: one man and the bridge officer work the casing, one man alone does not), refuses it
  dived (715) or in rough water (404), and a man dragged back below leaves the gun. The
  base-only items (buttons, radio rows, crewman details, the title, the crew counts
  `TOTAL CREW` and their header `Min Max Crt`), place
  markers, the badges of figures without one and compartment overlays are hidden. Matches the stock IIA
  screen observed in screenshots of the original (`notes/observed/ui/stations.md`) except the items listed under gaps.
- Damage page (`hud::damage`, over the crew page; `notes/content/rules/damage-page.md`): with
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
  Hover shows the `Highlight` frame and tooltips (with no HUD button's tooltip hovered, the
  box most buttons use, the strip above the officers, shows the tooltip of the 3D object
  under the mouse: `set_object_tooltip`, `documentation/game/interiors.md`); the selected officer gets the
  `Selection` frame; officer → category → order rows open as in the original. An officer
  off his post (`HudModel.officers_away`, from the crew view's posts not held) has his
  portrait disabled, the button's disabled picture (`OfficerB`, a silhouette), and it opens
  nothing (observed screenshot; his orders are refused by the simulation,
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
  triangle (observed: green and pointing up under the crosshair while locked, orange and
  pointing down over it while a torpedo runs). On every optic page
  the card's tick (`Accept`) shows its highlighted orange material while the TDC is locked
  and the cross (`Reject`) otherwise (`UiState::set_lit`; observed: the cross orange before
  the lock, the tick from the lock on and after the shot), and the gyro counter holds the
  last solved angle while the selected tube has none (after a shot: observed digits, not a
  blank). On every optic page but the stock UZO (attack, observation and night periscope,
  binoculars, the mods' UZO) the page's `Compass` strip scrolled the same way in the
  layout's own colour (`scroll_bearing_strip`; the strips of all three sets span 0–360°
  from the texture's left edge and wrap; the stock attack periscope was observed with
  "… 340 350 0 10 20 30" across its strip, `notes/observed/ui/stations.md`). Before these strips were static art
  showing the texture's first window, 0–60°, at every bearing; on the gun pages (`HudModel.gun`, `GunPanel`) the shells' states (0 dark, 1
  aboard, 2 chosen), the loading bar and the counts in the `ShellsNr` font, and the deck
  gun's red aim mark at 1×; in the deck gun's sight (zoomed) its `Range` box gets our range
  scale (0–5000 m, ticks every 500 m) with `GunPanel.range` (the distance to the gun's
  target) as an orange bar and the metres above it, shown and set only there (the
  original's open view at 1× shows only the aim mark; its scale is not observed). Fitted to the views observed in the original stock game (`notes/observed/ui/stations.md`, the later sections).
- Tube lamps: the lamp sheet's cells are grey (slot 0), red (1) and green (2): loaded
  green, reloading red, nothing to load grey; the "sel" twin is the selected tube's ring.
- Periscope lever, height scale and cover (`hud::scope`; observed in the
  original stock game, `notes/observed/handling/periscope-raise.md`):
  - The lever (`Periscope move`, the tooltip area, and `Periscope btn`, the handle) is held,
    not clicked: a press on the upper half of the item sends `PeriscopeLever(1)` (raise
    while held), on the lower half `PeriscopeLever(-1)`; letting go anywhere sends
    `PeriscopeLever(0)` (stop where it is), and so does leaving the station while it is
    held. The handle shows its frame for the state (`BmpState` slot 0 level, 1 tipped up,
    2 tipped down; the same order in all three sets). A click raises nothing (before, a click toggled the scope fully up or down).
  - The height scale (`Water level`): the yellow `Sub level` column rises to the keel depth,
    the red `Periscope level` marker stands at `periscope_depth`, both through the
    `Gradation (4,33)(10,228)(20,412)` points (piecewise linear: the scale's numbers 6–20 are
    wider apart below 10). The game gives the marker as the keel depth plus the head's height
    above the water (`eyepiece::scale_mark`), so the scope breaks the surface when the marker
    passes the column, as observed; it climbs with the mast (stock 0.65 m/s as observed,
    the data's `ext_time` sped up, `simulation/sensors.md` Periscopes).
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
    vanishes over black like the original's. Before the stock pages drew only
    the `10` labels.
- Instrument pairs: telegraph/speed, compass/rudder, fine/coarse depth switch with the
  original's toggle buttons inside the HUD (state kept by `Hud`).

`HudCommand` → simulation (`opensh-sim` `Command`), the game's job:

| `HudCommand` | `Command` |
|---|---|
| `Telegraph(t)` | `Telegraph(EngineOrder)` (same ten steps, four astern) |
| `Speed(kn)` | `Speed(kn × 1852/3600 m/s)` |
| `Course(deg)` | `Course(rad)` |
| `Rudder(deg, + stb)` | `Rudder(rad)` |
| `Depth(m)` | `Depth(m)` |
| `Surface` / `PeriscopeDepth` | `Depth(0)` / `Depth(depths.periscope)` |
| `CrashDive` | `CrashDive` |
| `EmergencySurface` | blow ballast (`Depth(0)` until the sim has it) |
| `SilentRunning(b)` | `SilentRunning(b)` |
| `Tdc(TdcSetting::…)` | `Tdc(TdcCommand::…)` (bearing, range, AOB, speed, depth, speed setting, pistol, salvo, spread, auto-update); `SalvoPreset(n)` → the boat's preset `n` as `SalvoTubes` + `Salvo(true)` |
| `Fire` / `ToggleLock` / `SelectTube(i)` | `Tdc(Fire)` / `Tdc(Lock)` / `Tdc(Tube(i))` |
| `PeriscopeLever(1 / -1 / 0)` | `Periscope{scope, extension: 1 / 0}` while held, `Periscope{scope, extension: current}` when let go (the station's scope) |
| `Station(s)`, `TimeCompression(±1)`, `TogglePause`, `TogglePeriscope`, `ToggleRecognitionManual`, `OpenPage`, `MapTool`, `UnknownMapButton`, `Shortcut` | game / camera, not the simulation |
| `OfficerOrder{officer, order}` | the remaining officer orders by their layout name (`&Report ...` etc.); the chief's report dials with tooltip 2819 / 2821 / 2822 are bound as the orders "Fuel Level", "CO2 Level", "Compressed Air Level" (`bind_supply_report`) |
| `DamageCommand::AssignTeam(id)` (from `take_damage_commands`) | `Crew(CrewCommand::Repair(id.and_then(\|k\| Compartment::from_id(k.into()))))` |
| `PageCommand::MoveCrewman{member, to}` / `BuryDead` / `ManStation(name)` (from `take_page_commands`) | `Crew(CrewCommand::MoveMember{member, to})` (`to` by `game_hud::compartment_named`) / `Crew(CrewCommand::BuryDead)` / `Crew(CrewCommand::Station(c))` |

Dials (`cfg/Dials.cfg`, bound by `Type`, so the mods' extra dials bind too):
throttle (type 4) values 0..10 over 45°..345° clockwise, one 30° segment per telegraph
step (the four astern steps on the four red segments on the right, emergency astern the
outermost; the same dial definition in all three sets, so the small HUD telegraph and the
station's big one alike), the current needle (`CrtVal`) at the answered step, the second needle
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
leg 0–1600 m, pattern angle: the data's dial ranges), pressing again swaps back. The
two-position switches, salvo (type 15) and pistol (19), flip on a press anywhere on them
(`TdcSetting::Salvo` / `Magnetic`), not by the pointer angle. Salvo mode shows the
`Tubes salvo sel` knob instead of `Tubes single sel` (the one beside it: GWX has a second
`Tubes single sel` in its FaT/LuT settings); the salvo knob (type 32, positions 1..8) picks
the boat's `[Salvo]` preset (`TdcSetting::SalvoPreset(n)` → `AttackAction::SalvoPreset`:
`SalvoTubes(mask)` + `Salvo(true)`) and shows `TdcModel.salvo_preset`; the single knob
(31) selects a tube. Each knob group has its own label (strings 2771 / 2772, "TUBE
SELECTION" / "TUBES SELECTION") and face marks `Sel 1`..`Sel 8`: the single knob shows
only the boat's tubes, the salvo knob's marks get `TdcModel.salvo_labels` (the preset's
tubes in the data's order, "I, III, II, IV"; empty positions hidden), as in the original
(`notes/observed/ui/stations.md`). The lamps' `sel` ring marks the selected tube, in salvo
mode the salvo's tubes (`TdcModel.salvo_tubes`): the tubes `Q` opens and Fire launches.

Gun pages: a click on a shell sheet (`AP_shell` ..) sends `PageCommand::GunShell`
(`GunCommand::Ammo`); a press or drag in the deck gun page's `Range` box sets the laid range
(`PageCommand::GunRange`, 0 at the bottom to 5 000 m at the top, 50 m steps;
`GunCommand::Range`: the round falls where it is laid, whatever the target's range; the
page's orange bar and number show `StationView::range`). TDC dials also take the mouse
wheel over them (1 degree, 0.5 kn/m, 3 % of the range per line). A double-click on a TDC
dial (bearing, range, angle on bow, target speed, torpedo depth, spread, the pattern
dials) opens a typed entry over it (`hud::dial_entry`, *our choice*: the original has no
such entry and its layouts no edit box on the attack pages): a box with the layout's edit
box backing (`Back_1.tga`) and font, holding the dial's value; typing replaces it,
Backspace, Enter sets the dial (clamped to its range, a bearing wrapped; `30S`/`30P` or a
sign for the angle on bow), Escape or a press elsewhere cancels. Units are the dial's:
degrees, metres, knots. While it is open the window gives the keys to the HUD
(`hud_pointer`), not the key table. The periscope views blur
the 3D scene (not the interface) while the scope travels or the boat is above the blur
speed (`Renderer::set_scene_blur`, a 17-tap blur in the tonemap pass).

Tests: unit `hud::dial_entry` (double-click timing, typed range set and clamped, Escape;
the units' parsing). `tests/it/real_ui_hud.rs` (ignored, real data): `real_ui_hud_tdc_pattern_dials`
(FaT/LuT button → pattern dials, straight-run click → `AttackCommand`, all sets);
`real_ui_hud_tdc_salvo_switch` (switch press → salvo, the salvo knob replaces the single
knob, knob → preset, press → single; all sets); three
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
`stock-crew-page-vs-observed.jpg`). `opensh-sim` `tests/it/crew.rs`
`a_man_moved_to_the_casing_crews_the_deck_gun`: one man no crew, two man the deck gun,
back below unmanned, refused dived.
Screenshots in `tools/local/ui-hud/`.

Gaps: the slide-out reading (collapsed by default, open on hover) is from
the stock stations column and map strip observed in screenshots of the original (`hud.md`, `notes/observed/ui/stations.md`); for the mods' panels it is Likely
(nothing else in the layout toggles them); the OAE navigation map's pull-out handles are
not bound. The compass tape on the optics and the attack-map target symbol
(`maptarget.tga`, a translucent 479 px plate, meaning Unknown) are not bound beyond
visibility. Crew page: the
wound/fatigue marks have no model data (hidden); the damage
overlays of the bridge, deck gun and flak (template items for crew ids 0, 9, 10) have no
cfg places for Types VII–XXI (hidden); the icons beside the clocks (`[ICON_DAMk]`,
`[ICON_FLk]`) and the compartment/subsystem description panel (strings 502/503) are not
bound; hover states of the big overlays follow the small icons only. The damage control
team panel's texts (`Min Max Crt`, `TOTAL CREW`)
show their layout defaults, the lower info panel and six-slot grid draw empty; per-type
leader seats are the layout's template. The radio page's lower list has no known use
(left empty). OAE and GWX replace the stealth meter by a visibility report (`Fog_*` levels; GWX
moves it into `Group messages`): one line by `HudModel.visibility`, the weather's
sea-level visibility now (none: no fog), as the mission fog level it is nearest to on a log
scale (`opensh_core::visibility::nearest_fog_level`, the weather's and the sensors' table
`FOG_LEVEL_VISIBILITY_M`: none, light → haze, moderate → medium, heavy → heavy), medium
fog in a wind of 9 m/s or more (`HudModel.wind_speed`, `layout::HIGH_WINDS`, mod-pack
documentation, OAE's weather meter) the `Fog_Medium_High_Winds` level
(`layout::report_level`), never by noise. The packs rename the realism switch
`NoNoiseMeter` "No visibility report" (string 2325, data): it hides the report. By depth
(the officers' report rules, profile `[REPORTS]`): GWX hides it with the keel below 13 m
(`VisibilityHiddenBelow`, `HudModel.visibility_hidden`; string 2355: surfaced or about
periscope depth), OAE's meter reads "no fog" below 20 m (`VisibilityClearBelow`; mod-pack
documentation); tube lamp
slot meanings are Likely. Instrument pairs alternate only when their groups share a place (GWX shows the rudder dial
beside the compass; its strip defaults to the fine 25 m depth gauge while the observed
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
observation in the original stock game. Drawn as the data
defines it (same in the three sets): `Msg bkgr` fills the 450×300 box with the 50 % black
swatch `bkgr.tga` (crop `0,0,4,4`: a repeat, `notes/formats/menu-ini/README.md`); the title is a
scroll text with a transparent `Color` and white state colours (centred, wrapped); the
answer lines are buttons with `Color` alpha 0x32 over the same swatch (a faint darker bar)
and text in their state colours (grey `0xAAAAAA`, white under the pointer); the tick box
`nc/ch_squarecheck`. No frame and no dimming: the full-screen `Bkgr capture` has `Color`
alpha 0 in all three sets (it only catches clicks). Position: stock centred on its 1024×768
canvas, OAE at x 455 and GWX at x 538 of 1920 (over the periscope lens). The game side is
`documentation/game/hud.md`, "Contact dialog". Its "Reset default action" lives in the in-game
options dialog (`screens::frontend::GameOptions`, the layout's `Page Ingame Options`, what
OPTIONS opens mid-mission); OpenSH adds an "Options" button there with
`UiTree::push_item` (an item the layout lacks, under an existing parent, read like the
file's; node indices stay valid) that opens the full settings with the mid-mission
exceptions greyed (`UiState::set_enabled`; `documentation/game/open-points.md`, open points of the
front end). Tests: `screens::frontend::tests`. Dialog tests: `hud::spotting::tests` (synthetic layout),
`real_ui_hud_spotting_dialog` (all three sets: panel over the box, opaque title and lines,
hover white, a click answers).
