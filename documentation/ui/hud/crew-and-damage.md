# HUD: crew and damage pages

## Crew and damage pages
- Crew page (`Page barracks`, one flat page for the barracks in base and the crew screen
  at sea; `Crew::show` serves both, at sea hiding the base's items, in base used by the
  barracks screen, `ui/screens/career.md` "Career pages"): with `HudModel.crew` the compartments the model names show with their
  green bars (`ProgressBar` items are drawn from `UiState::slider`; the game fills them
  with the simulation's `CompartmentView::bar`, the men's effect against `Interval3`), the
  portrait seats (a box's leader seat, the command room's CE/NO/WP posts) take only the
  officers (`CompartmentModel::officers`; a room without one shows the empty seat, the
  petty officers stand among the figures in the brown officer's figure; at sea the man's portrait: a 32 × 40 cell of the data's strips
  `Menu/Data/ofaces/Off0<a><b>_0`, the face by the man's number and the peaked cap for
  officers (*our choice*: the simulation's men carry no looks), lit under the pointer, framed
  red when wounded, all red when dead; an empty seat the silhouette; in base the barracks'
  own portraits), the layout's figure places the others in reading order (`crew` = figure look
  per man: officer or sailor, wounded with a red outline, dead all red; the figure sheet's
  cells), the places up to the box's `capacity` (less the
  seats) show the empty silhouette, the rest stay hidden. The top right shows the boat line
  alone at sea (`U-99 TypeVIIC`, no date); the six squares at the bottom right
  (`CrewIcon.tga`, four looks: disabled, normal, hover, down; tooltip strings 423 Damage
  Control, 424 Submerged Attack, 425 Submerged Cruise Mode, 426 Surface Attack, 427 Surface
  Cruise Mode, 428 Surface Anti-Air Cruise Mode; stock only, the mods dropped them) show at
  sea, the arrangements of the other state disabled (surfaced: 424 and 425;
  dived: 426-428, *our reading*; the boat counts as dived while the bridge cannot be
  manned, `HudModel::unavailable`), the rest normal and in the hover look under the
  pointer; in base they are hidden (on the barracks page). A click on an
  enabled square emits `PageCommand::ArrangeCrew(string id)` (`Hud::crew_preset_press`,
  `hud/crew_page.rs`), which the game turns into `CrewCommand::Arrange`
  (`simulation/crew.md`, "Arrangements"; no square mans the bridge and a gun together); a greyed square's click does nothing and gives no
  message. `Hud::crew_presets` (tests). The
  team's silhouette panel (`MatFlags=0x0`) is drawn opaque (`assets::mark_material_blends`,
  `documentation/ui/pipeline.md`). The team's title shows the layout's hammer badge
  (`0x6700_031B`, a `QBig.tga` cell) at its left; the panel's hammer
  (`0x6700_0325`, `ciocan.tga`, `Display=5`) shows at its layout place right of the
  silhouette only while the team works somewhere (`DamageModel::team`, the same condition
  as the target text) and swings about its centre (`DamagePage::swing` from `Hud::tick`;
  30° either side, 0.8 s a stroke, *ours*); idle it is hidden. The team's target text says
  "No repair team available" only once something is damaged (only "assigned
  to" at the start). The layout lays the boxes out for
  a boat without a stern torpedo room and parks the boxes the engine sizes at zero width
  (`Crew::boxes`, `place_box`): Types II, VII and IX (`CrewModel::boat_type` 0-2) put the
  lower row's boxes where the stock crew screens put them (`ROW_SPANS`, measured on the
  eight stock boats; a box keeps the layout's top, short
  when its men fit two rows, the Type II's always), the XXI and unknown types keep the
  layout's row (a stern torpedo room then opens the row with the stern boxes in equal
  widths); the seats and texts of a moved box move with it, its own places map into it
  (`map_into`), places that overlap an earlier one are dropped (the XXI electric room's
  second arrangement); the
  flak and deck casing boxes are 20 + 20 px per place wide with their bar over the box (Type VIIC: flak 40 px, casing
  80 px); boxes moved so get their figures in the
  layout's place grid (`Grid`, read from the bow torpedo room's places: first row after the
  leader seat, later rows from the left edge, wrapping at the right edge) from their own
  places, then the parked pool, then places other boxes leave unused. The flak and casing
  places follow the boat's fit (`opensh_sim::guns::fitted::fit_crew_places`); a compartment
  listed without places shows its title alone (`CrewModel::labels`, the Type II's flak).
  The fitted conning tower and guns are drawn over the cutaway (`CrewModel::tower` and
  `guns`, `Crew::show_tower`): the pictures of the tower's `conning_barracks_<i>.cfg`
  (`[CT]` and the gun positions, `career_desk::tower_picture_in` / `gun_pictures`, as the
  dockyard), on the layout's empty bitmap arrays after the cutaway (`0x67000417`.., ids
  listed twice taken once), y-up on the page's canvas; the pictures are read once per fit
  and preloaded with the page (`tower_picture_paths`). The page's dark `bb00` swatches (2x2 texels, `No stretch`) are stretched over
  their items (`UiState::set_image`): the boxes, the team's panel and the panels below the
  row show dark; the page's swatches are `TexFmt=0x5` items, so their alpha
  127 loads as 7/15 and they keep 8/15 of the background (matches the eight stock crew
  screens within a level). Each figure shows the man's qualification badge at his feet
  (`CompartmentModel::badges`, a `QSmall` cell: the figure's partner item `0x276…` for
  figure `0x277…`, moved with a placed figure 8 px right and 29.5 px down; the game fills
  it with `Qualification::badge`; seats show none; also on the barracks pages).
  `Hud::crew_badges` (tests). **Needs rest:** a man who needs rest
  (`CompartmentModel::needs_rest`, the simulation's `needs_rest`: alive, and his morale below
  his rank's `MoraleMin` × 1.1 or his fatigue at 90 % of its `FatigueMax`, *reference*;
  every rank can be marked, `simulation/crew.md`) shows the layout's red exclamation mark
  (`crew_sign`, 6 × 20, one per place of the layout and 16 parked, all three sets) at his
  figure's or seat's top right: the marks are a pool the marked men take in the page's
  order, placed at the offset the layout's own pairs give (most often 11 px right of a
  figure, 26 px of a seat, level with the top; `Marks`, `Crew::update_men`); the others
  stay hidden. A wounded man's figure and seat show the red frame (above); his fatigue and
  the rest are in his file. **A man's file:** the man last pointed at or pressed
  (`PageState::crew_man`, the game's index; a title pointed at or pressed takes the panel
  back for its description) puts his file in the panel below the row
  (`CompartmentModel::files`, the barracks' `ManView`; `crew_file_text`, *ours*: lines of
  his name, rank (160..), "Qualifications" (230) with their names, "Wounded" (361) while he
  is, Morale / Endurance / Resilience (1980..1982) in per cent of the file's bars: his
  morale value as on the barracks file, 1 − fatigue, hit points now over the top rank's
  `Hp` (wounds lower it, medal hit points raise it)); the damage page's detail, drawn after, still takes the panel when a
  location is selected. `Hud::crew_marks` / `crew_file_man` (tests). A man is dragged to another box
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
  `CrewCommand::Station`. Mouse actions: a press on a title also selects that room (its check box ticked, the selected look; the title is lit only under the pointer);
  a double click on a living man (two clicks within 0.5 s, no drag) sends
  `PageCommand::FreeSlot` to the first other room of the page with a free place (*ours*: which
  room; the simulation checks the move); a right click on a title sends
  `PageCommand::CrewToQuarters`, or with another room selected `CrewMoveRoom` (its men go to
  the selected room); a right click on a man sends `MoveCrewman` to the selected room
  (`Hud::crew_secondary`, from `Input::SecondaryDown`; the window feeds right clicks in
  `window/hud_layer.rs`). `Hud::crew_titles` /
  `crew_description` (tests). `Hud::crew_figures` / `crew_drag`
  give the men's screen rectangles and the drag, `crew_boxes` the boxes' (tests,
  headless). Dropping a man on the flak, deck casing, bridge or damage-control team box
  (its frame, bar, title or a place) moves him there: the simulation mans the gun with the
  men in its compartment (`opensh_sim::guns`, crew efficiency above 0 with a man of its
  own: one man and the bridge officer work the casing, one man alone does not), refuses it
  dived (715) or in rough water (404), and a man dragged back below leaves the gun. The
  base-only items (buttons, radio rows, crewman details, the title, the crew counts
  `TOTAL CREW` and their header `Min Max Crt`), the needs-rest marks of men who need
  none, the badges of figures without one and compartment overlays are hidden. Matches the stock IIA
  screen except the items listed under gaps.
- Damage page (`hud::damage`, over the crew page): with
  `HudModel.damage` (its locations the boat's own compartments: the Type II's and XXI's
  seven, no stern torpedo room, `simulation/damage.md` "Boat compartments") the crew page's overlay templates take the picture, crop and place of
  `data/Menu/cfg/game/damage_<boat_type>.cfg` (`UiState::set_image` with
  `set_image_crop`; the cfg positions are y-up from the bottom edge of the page's canvas, so
  on OAE's and GWX's 1920 × 1080 crew page they move down by 1080 − 768, as the page's items
  and the tower pictures do: `DamagePage::on_page`): `[IDk]` compartment overlays in the damage colour (selected where the
  team works), `[ICONk]` the small repair silhouette's locations (hover and selected
  states; a click gives `DamageCommand::AssignTeam(Some(id))`, a click on the current
  order `AssignTeam(None)` withdraws it: the team goes idle, automatic only with the extra
  `auto_repair_team`, `simulation/damage-control.md`), `[FLk]` flooding drawn from the bottom up to the
  water level, `[SUBS<slot>]` equipment marks for items not functional (of a sensor with `Nb`
  variants the one whose `NameIdx` is the fitted set, `DamageSystemModel::fitted` from the
  boat's fit, else the first), the silhouette `BitmapArray` by boat type, and the team's target text
  (location string 636 + id and its repair time, or string 504 without a team).
  The description area (the crew page's panel below the row, `Crew::description_place`):
  a click on a location's picture on the drawing (`Hot::DamageSelect`), on its repair
  icon (also sends the team; a second click on the same icon clears the detail) or on its
  tick box (the crew page's title, matched to the location by name) selects it
  (`PageState::damage_sel`). Hovering does not pick: hovering a compartment title still
  lights it, and its crew description shows only while nothing is selected (the damage
  detail wins the panel). Submerged, the icon of the bridge, deck gun or flak gives text
  109 as a message (`hud_layer::damage_command`). The panel updates live and the panel lists, in tab columns
  headed "Comp. and Subsystems" (44), "Status" (42) and "hh/mm" (43), the location (state
  by its damage level, strings 550..555, 559 when destroyed), each damaged part of that
  location (name 451 + slot, state 557..559) and, while it takes water, "Flooding
  Recovery" (720) with the crew's time to clear the water, `m:ss sec`
  (`LocationView::recovery_time`: water in the room over `RECOVERY_RATE` (*ours*,
  0.03 m³/s at work speed 1) times the room crew's repair work speed, times the
  realistic-repair factor; no depth term, inflow not allowed for; `hud::damage::recovery_text`;
  `hud::damage::description_rows`,
  `description_text`). "Critical" and "Destroyed" are tagged red (the hull ring's red);
  a time shows only when the boat has a team and the sim has a rate to work at
  (`DamageCompartmentModel::repair_time`, `DamageSystemModel::repair_time`, estimates
  as `hh:mm` in the packs). The columns sit at 0.4 and 0.8 of the panel's width *(guess)*: `set_text_tab` for the status, `set_text_tab_second` for the time (a line's second run of TABs; the help page's one fixed column is unchanged).
  The data's templates 502/503 (the hover description with `%s` slots) are not used.
  `damage_clocks` gives the screen rectangles of `[CLK_DAMk]` / `[CLK_FLk]` (only the rooms
  inside the hull, ids 1..8; the flooding clock counts down to the room being full) with `mm:ss`
  texts (the layout has no text items for them; the game draws them). Repair estimates in
  the packs (`DamageModel::estimate_hours`, from `Tuning::repair_estimate_step`) read whole
  hours rounded up as `hh:mm` ("01:00" even for a short job; `hud::damage::estimate_text`);
  flooding clocks keep `mm:ss`.
  Beside each clock an icon shows while that clock runs (`hud::damage::clock_icons`): the
  repair-clock icon while the room's repair clock counts (`clock_time`), the flooding-clock
  icon while it floods (`flood_time`), hidden otherwise. Places from the cfg's
  `[ICON_DAMk]` / `[ICON_FLk]` (*data*, 20 × 32, crew compartment `k + 1`; 8 of each for
  Types VII and IX, 7 for II and XXI in all three sets), moved like the overlays
  (`on_page`); pictures are the crew page's own `Static bmp` items, `0x6700_0369 + k`
  (the first cell of `icons.tga`, `Crop 0=0,0,0.375,1`) for the repair clock and
  `0x6700_0379 + k` (the second cell, `Crop 0=0.375,0,0.375,1`) for the flooding clock
  (*data*, the `Page barracks` items of the menu layout, the same in all three sets; which
  item belongs to which place is Likely: the items' ids follow the places' `k` and their
  layout x order matches the cfg's). The crew page hides these items at sea; the damage
  page shows them after it.

Tests: `tests/it/real_ui_damage.rs` (ignored): the four damage cfgs parse on all sets and their
pictures exist, and every clock has its icon place; a damaged Type VII draws its
overlays, a click on the stern torpedo room of the silhouette sends the team, the clocks
are placed and the clock icons show only for rooms whose clock runs.
`real_ui_damage_overlays_on_the_cutaway`: on every set, boat type and at 1920 × 1080 and
1440 × 1080, with every location damaged and flooding and all equipment damaged, the
compartment and flooding overlays, the clocks and the clock icons lie inside the drawn
cutaway, the
equipment marks on it or at most a strip's height above it (masts; the Type XXI's
`[SUBS25]` stands wholly above it in every set), the repair icons on the small silhouette;
stills to `tools/local/ui-hud/crewdamage/`.
`real_ui_damage_silhouette_panel_opacity`: the team's silhouette pictures load opaque in
stock and OAE (`MatFlags=0x0`), keep their alpha in GWX (`0x21`).
`tests/it/real_ui_crew_team.rs` (ignored, all three sets): the team title's badge left
of the title (stock: at 55, 9), the hammer hidden idle, at its layout place
and swinging at work (stills in `tools/local/team/`), the lower panel letting
`1 - round(15 a) / 15` of the background through (stock 8/15).
Unit tests: `hud::damage` (the cfg's sections, the clock icons only while their clock
runs), `hud::pages::crew` (the marks' offsets and size from a layout's pairs, the
corner without pairs, every marked man of a room, seats included, while marks last),
`hud::model::panels` (a man's file text), `opensh-hud` `game_hud::model` (the per-man
fatigue, wound, mark and file from a crew view), `opensh-sim` `crew::view` (the needs-rest
limit of each rank group, the file values).
`real_ui_crew_needs_rest_marks_and_file`: the marks at the tired men's figures and seat,
a man pointed at showing his file, a title taking the panel back.
`tests/it/real_ui_crew.rs` (ignored, all three sets): a crew model of four compartments
places its 10 men, the empty places and the wounded and dead looks; a man dragged onto
another box sends `MoveCrewman`, dropped on his own box nothing, a click on a living man
nothing and on the dead one the question: the page takes no clicks while it is open, No
closes it, Yes sends `BuryDead`; `real_ui_crew_top_row`: a Type VII's whole page in
the sets' own compartment names: 12 boxes, flak half the casing's width below the bridge,
the stern torpedo room opening the lower row with the stern boxes in equal widths, all 44
men placed (seats included), a man dragged to the flak, casing, bridge, team and an empty
casing place, and the gunner back below (stills in `tools/local/game/crewlife/`). `tests/it/real_ui_crew_classes.rs` (ignored, all three
sets): per boat type the lower row's boxes at the stock places and heights, the six
squares at their stock places and looks surfaced and dived
(`real_ui_crew_classes_item_squares`, none in the mods), and for every
tower file the tower picture at its `[CT]` place plus one picture per fitted gun, none
without a fit. `opensh-sim` `tests/it/crew.rs`
`a_man_moved_to_the_casing_crews_the_deck_gun`: one man no crew, two man the deck gun,
back below unmanned, refused dived.

Gaps: the damage
overlays of the bridge, deck gun and flak (template items for crew ids 0, 9, 10) have no
cfg places for Types VII–XXI (hidden); the clock icons' meaning (repair against
flooding) is read from the places' names; the team box shows the men only; hover states of the big
overlays follow the small icons only. The crew counts (`TOTAL CREW`, string 81, and `Min
Max Crt`) stay hidden at sea (the boat's crew limits, `[SUBMARINEn]` `NrMin*` / `NrMax*`,
are read by the barracks only); per-type leader seats
are the layout's template; the six squares show no tooltip (the page's items name no
`ToolTipBox`). Against the eight stock boats' crew screens: a campaign start places the
men differently from the single missions.
