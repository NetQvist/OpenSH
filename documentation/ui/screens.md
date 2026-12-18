# 2D interface: runtime state, screens and the front end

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
GPU per pixel (`opensh_render::UiCommand::Rotated`, `rendering/ui-backend.md`, "2D interface"), the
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
`ScreenStack` keeps the screens and one message box (`Page message`, Escape = last answer;
placed before it is drawn by `place_dialog` by the original's fixed rule,
twoteam/behaviour_spec_two_team.md 4.4 "The question box" (A): its group at (320, 300) of
the 1024 × 768 layout counted from the bottom (`DIALOG_POINT`; on a larger canvas the
1024 × 768 area at its middle, *ours*), whatever the layout's `Pos` (GWX's is the canvas
origin), every part keeping its layout offset from it (stock's paper x 300-596, lines
326-468 from the top); the shown answers placed afresh by their number, 64 × 32, their top
33 above the group's point (`DIALOG_BUTTON_TOP`), x from it 96 / 63, 129 / 31, 96, 161 /
−1, 64, 128, 193 (`DIALOG_BUTTON_X`), on the first buttons the layout places (the packs
place two); the title and the text never shrink: `UiState::set_text_boxed` wraps also after
a comma, draws only whole lines above the box's bottom, starts an overfull text at the top
(a two-line title shows its first line) and drops a letter ending past the box's right
edge), routes `Input` (`PointerMoved/Down/Up`, `Wheel`, `Text`,
`Key`, `Tick`), handles back buttons (`BackB`) and Escape, and draws. A screen that drags
things gets each pointer event first (`Screen::pointer` with a `PointerEvent`: phase, the
point and every item drawn under it with its scale; `Some(nav)` takes it from the items):
`stack.handle(&mut ui, input) -> Vec<Action>`, `stack.draw(&mut ui, viewport) -> DrawList`.
Scripted input: `item_by_text`, `item_named`, `item_rect`, `click_item`, `click_at`,
`dialog_button`.

`screens::frontend` builds the flow on the original pages, finding items by string id
(the mods renumber items but keep strings): `MainMenu` (GO TO GAME only while a mission
runs, EXIT asks "Quit game?"), `SingleMissionMenu` (with OpenSH's REPLAY entry to `replays::ReplayList`, `Page Replay`,
and the pause menu's added Save Replay: `game/replays.md`, "In the menus") → `SingleMissions` (mission list from
`data/SingleMissions/<language>/*/*.mis` with title and briefing, boat list
`SubmarineList` = `missions::list_boats`: every `Basic.cfg` `[SUBMARINE_AMMOn]` in file
order, one row per `Year<y>`, labelled "`Name<k>` (`year`)" from its `[SUBMARINE<Type>]`
(stock 60 rows, OAE and GWX 59; the layout's `NumItems=60`); the mission's boat in the
mission year chosen (`missions::default_boat`: the version the player class ends with, its
year at or before the mission's, else its first) and scrolled to the window's last row; no
rows for a mission without a player boat; Start sends the row as `MissionLaunch::boat`
(`simulation/missions.md`, "The player's boat"), "Realism N%", Start) →
`Realism` (17 switches, presets applied at once, percentage, descriptions on hover,
Accept after "Are you sure?" (Yes keeps the switches and leaves); observed; ticked labels
keep the normal colour, only the tick shows the check), `Options` (three language selectors listing the languages the set has, `game/languages.md`) → `Video` (check boxes, particle
slider) / `Sound` (music, four knobs -135..+135° = 0..1, shown in dB) / `Controls` / `Graphics` / `Mod options`, `Credits`
(below), the multiplayer pages (below).

`screens::controls` (OpenSH's own page, *ours*: the original's options have no key
remapping, only the keyboard language): the options page gets a "Controls" button (a narrowed
copy of its "Video settings" button, under it); the page is the options page
(`Page settings`) with its selectors and buttons hidden, a copy of the saved careers list
(`ListCareer`, left-aligned, 12 rows) with one row per command OpenSH implements ("text:
keys", the data's `Str` text, else the command name), a status line (a copy of the page's
top-left text) and four copies of its buttons: Change key (then the next key pressed, with
Shift/Ctrl, becomes the command's only key and leaves any other command; Escape cancels),
Clear, Defaults (the data set's keys) and Apply changes (`Action::KeysChanged` with the
changed commands; the game rewrites `keys.ini` and reads the table again). The labels are
English (the data has no strings for them). The rows come from `FrontEndData::keys`
(`KeyRow`); the window sends every named key press as `Input::Chord` (`Screen::chord`).

`screens::graphics` (OpenSH's own page, *ours*: graphics settings of our own renderer):
"Graphics" beside "Controls" on the options page; the page is built the same way
(`controls::{add_list_page, enter_list_page}`: the list, status line and button copies)
with one row per setting ("label:  value", `graphics::Row`): window mode, resolution,
vertical sync, frame rate limit, render scale, upscaling, brightness (gamma), anti-aliasing,
texture filtering, shadows, sea reflections, bloom, motion blur, field of view, sharpening,
interface scaling, crisp text, surface detail, HDR output and paper white, then OpenSH's own
game option "Record replays" (`Row::RecordReplays`, `[Replays] Record`, off by default; kept
in the page's own `ReplayOptions`, Next on, Previous off; its label and note are in the own
lines' option block 90460–90479, past the graphics rows' full block; the clouds and
"Lingering foam" rows, `[Video] LingeringFoam`, on by default, the "Bow waves" row,
`[Video] HullMaps`, 1–8 and 4 by default, and the "Flood water" row have theirs there too). "Previous" and "Next" step the selected row
within what the display and GPU offer (`DisplayCaps` in `FrontEndData::display`, filled by
the window: the monitor's resolutions, the MSAA counts, adaptive vsync, HDR output; the HDR
row is shown only where the surface offers it), stopping at the ends; Defaults (OpenSH's);
Apply changes emits `SettingsChanged` (keys: `game/settings.md`, "Graphics"); the status
line notes a row's meaning. English labels (the data has no strings).
`screens::mod_options` (OpenSH's own page, *ours*: the packs bring a launcher of their
own): "Mod options" right of "Graphics", shown only when the data set has optional mods
(`FrontEndData::mod_options`, `ModOptionsData`); built the same way, one row per option
(`[x]` on, `[  ]` off, `[-]` not installed), On / Off for the selected row (turning one on
turns the others of its exclusive group off, `mod_options::toggle`), None, Apply changes
(`SettingsChanged` with `Settings::mod_options`); the status line shows the row's
description. Behaviour: `game/front-end.md`, "Mod options".
Items under a page with no rectangle of its own are placed on its canvas
(`UiTree::push_item`).

`screens::academy`: `AcademyMenu` (`Page NavalAcademy`: the player's name, the five
course buttons, strings 1350–1354, and the certificate's five result lines, items
`0x0B000016`..`0x0B00001A` in course order, each the profile's best grade, strings
1411–1414, or "No exam yet", 1410) → `AcademyCourse` (`Page Academy`: course title,
Training/Exam radio pair, the course manual `NavalAcademyManual_<en|ge|fr>.log` in pages
with Prev/Next (below), "Results: %s" with the course's
grade, Start → `StartMission` with the course's `.mis` from
`data/NavalAcademy/<course>/<language>/<title>/` and `exam: Some(course)` when Exam is
checked; View Tutorial → `OpenVideo` with the real file of the course's `.wmv` (beside its mission; the shell opens it in the system's own player, nothing in quiet mode; no in-engine playback)). The rules (`AcademyRules`: levels, bonus, side
multipliers from `Basic.cfg`), grades, results and the per-profile certificates
(`AcademyRecords` in `Settings::academy`) live there too; the game scores the exam
(`game/front-end.md`, "Naval academy"); `academy::career_bonus` adds `AcademyBonus` to a new
career's renown when every course is passed.

The manual (`academy::manual_pages`, shown in the page's `ManualText` item, canvas 769 x 244,
font 1): each `[Log Entry n]`'s `EntryText` is one paragraph, `|` a line break inside it
(`notes/formats/log.md`); a short entry without a full stop is a heading and starts a page, the
page holds the heading and up to two paragraphs (the observed panel), a blank line between
them. The pages are cut to the box: the text is wrapped in the item's font and a page takes
paragraphs only while the lines fit the item's height (13 lines; the longest navigation page
would need 16); a paragraph too long for a page alone is cut at its own `|` breaks, then at
a word gap, and the rest goes on the next page under the same heading. The panel's height
and font come from the layout (`academy::manual_box`), so a mod's layout repaginates. A
course whose manual has no entries (OAE's Naval Artillery file is 17 bytes) shows an empty
panel, both page buttons hidden. Real-data test `real_ui_modes_academy_manuals_fit` (every
set, English, German, French: no page overflows).

`screens::museum` (`Page Museum`, `notes/observed/ui/museum.md`): `MuseumCatalog::load` joins
the roster's class files of `Sea`, `Submarine` and `Air` per country with the unit folders
that have a model and the `<root>/<Language>Names.cfg` display names; five columns:
Nationality (`ListNat`, the roster's folder names in their listing order, case-insensitive:
"RedCross", "Romania", "RSI"), Category (`ListCategory`: Warships,
Merchants, U-Boats, Aircraft, strings 1437/1436/1435/1438, in that order), Class
(`ListClass`: warships from battleships down, the auxiliary cruiser after the light
cruisers, as observed; then by name; `museum::type_rank`), Versions (Year) (`ListVersions`, 1939–1945 inside
the class's dates) and Info (`InfoScroll`, the unit's museum log in the text language,
else English). Choosing a row resets the columns to its right. The screen publishes the
chosen model, equipment date and category (`FrontEndData::museum_view`); the game draws it under the
page in the `Capture mouse` area (`museum::view_item()`; `museum::cut_hole` opens the
page's opaque backdrop there and drops that item's translucent quad). Opens on the first
row of each column (observed: American, Warships, Bogue Escort Carrier; the mods: Albania).
Classes are grouped by roster folder and listed when their unit folder has a museum log
(the props without one are not: stock's icebergs; the mods' logged `Environmental` dock,
tug, barrier and buoys are); `Sea` types below 100 are warships, 100 and up merchants.
`screens::career` (flow observed in the original stock game, `notes/observed/career/career.md`): CAREER → `Profiles` (`Page
SetPlayerName`: the profiles list from `Settings.profile.names`, a row puts its name in the
box, Delete profile asks then removes it, Accept or Enter makes the typed name the current
profile, emits `SettingsChanged` and opens) `CareerMenu` (`Page career new`: NEW CAREER;
CONTINUE CAREER, shown only when a save has next orders → `CareerOffice` of the newest such
save; SAVED CAREER → `LoadCareerPage` (`LoadCareer`: the saves newest first in
`ListCareer`, their summary in `InfoCareers`, Load Save → office, Delete Save asks, then
removes the file; Import (OpenSH's own, in the hidden View Captain's Log's place, item
`0x170000F0`) asks about each career of the original found in turn (Import / Next / Cancel)
and imports the chosen one through the desk, selects it and shows what was not carried
over: `campaign/career-import.md`)). NEW CAREER → `NewCareer` (`Page career main`: year and flotilla
selectors from `data/Cfg/Flotilla.cfg`, their history texts (strings 260+ and 270+); the
name box and difficulty hidden; the chart's markers below); Start draws the first grid
(`CareerStart::draw_grid`, from the first row of the month's pool) and replaces the page
with the office of the unsaved new career (`SavedCareer::new_career`, captain = the
profile's name). `CareerOffice` (`career menu`: calendar date and weekday, the captain's
panel with the data's labels (strings 200, 14, 49, 51, 15), rank (strings 170+), renown,
boat, flotilla; Mission → the next orders' `PatrolStartPage`, Logs → `LogsDesk` (`Page
logs`: Patrol → `PatrolHistory` (`Page_patrolHist`: View Captain's Log opens the career history page; patrols list and the report from
strings 140/141/143; every set's page has only these, its backdrop and the back
button: no chart, markers or routes); Career, Transfer, PersonalFiles, UboatAcces, Awards → the career
pages below), Options → `SettingsMenu` (`Page settings menu`: Video, Sound), Return →
the main menu (`Nav::Root`), UBoat → `Dockyard`, Crew → `BarracksPage`; the office's and the desk's hotspots show their `ToolTipText` beside
the pointer, below; without a save
path or a desk the pages are shown as laid out).
`PatrolStartPage` (`Page Campaign`: the orders text from template string 46 — boat type,
departure point in degrees and minutes, heading, grid, base — realism and Change Realism;
Start → `StartCareer(CareerLaunch{start, realism, career, captain})`; a new career has no
save path yet). The interface reads no campaign file itself: the starts (`CareerStart`:
year, month, boat class `SSType<version>` from `Basic.cfg`, base, departure point in
mission metres, heading, the pool's first row and its first grid, renown) and the saved
careers (`SavedCareer`, `saved_careers(data)` from the folder `FrontEndData::careers_dir`
names, `read_saved(data, path)`) come from the game's `CareerDesk` (`starts`, `saved_careers`,
`saved_career`; `opensh::campaign::listing` builds them from `opensh-campaign`'s
`FlotillaTable`, `CareerRules` and the save framework's checked load). Without a desk
there are no starts and no saved careers.

**Career pages** (`screens::career_desk`). The interface does not depend on
`opensh-campaign` (the same layer): the game hands the front end a `CareerDesk`
(`FrontEndData::career_desk`) that reads the save, answers with plain view models
(`DockyardView`, `BarracksView`, `LogsView`; answers as `Said`: the data's menu string or
text) and carries out BUY, the barracks orders and TRANSFER, writing the save. Stills:
`tools/local/game/career/` (`--menu-script`, the save of the `real_refit` test).
- `Dockyard` (`Page Uboat`): the info box `Desc` (captain, rank, renown `%.2f`), the date
  in `Info`, the boat line in `Nume` (`U-2 TypeIIA`), the six tab radios (`Uboats`,
  `ConningT`, `Weapons`, `Torpedoes`, `Equip`, `Specials`), the boat picture `Uboat` by
  type with the fitted conning tower over it (`ConningT`: `[CT]` of
  `Menu/cfg/game/conning_barracks_<tower>.cfg`) and the fitted guns (`gun_pictures`: per
  position `M01`, `A01`, `A02`, `S01..S03` the items `M1`, `A01`, `A01_1`, `37`, `37_1`,
  `37_2` take the entry of the tower file's section whose `GunIdx` is the fitted gun, its
  first material, crop and place; none for an empty position or a gun the tower picture
  carries, the XXI's; the files' positions are y-up and flip with the height of the dockyard
  page's canvas, `Tree::canvas` (stock 768; OAE and GWX 1080: the same files, the pictures keep
  their y-up place on the taller canvas), the emblem the same; the silhouette items `<name>s` stay hidden; `notes/content/presentation/menu-assets.md`)
  and the emblem (`EMblema`: the chosen emblem row's picture while it is chosen, else the
  boat's, at the tower file's `[CT] PozEmblem` read as its top-left, the item's 20×20 size;
  hidden without one or without the tower file; `career_desk::emblem_place`).
  On the U-boat tab `List` shows the boats the player has or can buy (observed: only the
  flotilla's boat), the own boat chosen; the header `RdType` `Type<version>` with the small
  picture `RdPict` (`Typ<n>_2`), the data sheet in `RdScroll` (the menu string from 850
  whose second alternative is `Type <version>`). Other tabs: the categories in `List`, the
  items in `ListWeapons`, the sheet (name, available from, days in the yard). `Renown`
  (string 1911) shows the chosen item's price (0 for what is fitted, *ours*); Confirm
  (`Validate`) shows only with something to buy and buys, a refusal opens a message box
  with its text (48 Not enough renown!, 1780, 1967, ...); `Close` is hidden (observed).
- `BarracksPage` (`Page barracks` in base): the backdrop `0x…0415` value 1 (`Baracs`; 2,
  `Baracs01`, in the awards mode, Likely); the page's items of its use at sea hidden (the
  damage-control team's box, Validate, the hammer, the repair silhouette, hull integrity,
  "assigned to", the damage overlays, Confirm); the header at the top left: the boat line
  (string 80 `%s %s%s`: name, `Type`, version), OFFICERS / PETTYOFFICERS / SAILORS (the
  `TOTAL CREW` text) over the three bars `0x…0900..0902` with `aboard/maximum` (the `Min
  Max Crt` text moved beside them); the date in `Info`; renown under CURRENT RENOWN with
  string 86 (`%.02f`, observed `500.00`). The compartment pictures are the crew page's
  binding (`hud::pages::Crew::show` in base) over a crew model of the career's men
  (`BarracksView::berths` without the damage-control team): petty officers and officers in
  the brown figure, only officers in the portrait seats (the data's `Off0<a><b>_0` strips,
  `portrait_strip`: cell 0, +1 lit, 2 wounded), each figure with his badge
  (`ManView::badge`, the crew page's badges, `ui/hud/crew-and-damage.md`). A man is dragged to another compartment
  (`Screen::pointer`; dropped on a box: `CrewOrder::Assign`, his compartment at the next
  patrol; refused with the data's string when full); a click on him chooses him. The group
  radios (strings 82..84) choose the CREWMAN IN BASE list: the men ashore and the recruits
  of the group, three rows at a time (`0x…B001..B006` name and rank, the rank board, a
  sailor's figure or an officer's face, up to three qualification badges, the value moved
  under RENOWN VALUE from the awards mode's count texts, *ours*), the scroll buttons move
  it; a click on a row chooses the man. The chosen man's file at the right (name, rank,
  experience, patrols, value, qualifications, the line "Was wounded on last patrol" (1766,
  `ManView::wounded_last_patrol`); empty with nobody chosen,
  observed) with his picture from the page's own items: an officer's photograph
  (`0x2707_0001`, the top 64 × 80 of his `Off0<a><b>` face), a petty officer's or a
  sailor's large figure (`0x2750_0001`, `petsea00`: cell 0 the brown jacket, 1 the grey
  leathers; no set has faces for them) with his rank board (`0x2708_0001` for the first three
  grades, `0x2755_0001` from the fourth, as the list rows split them; the boards lie under
  the photograph's place, so an officer's file shows none; *ours*, not observed); Enlist works on a chosen recruit, Dismiss on a chosen man, both greyed
  otherwise. Awards opens the awards mode (Escape or Awards again closes it): the tabs
  Promotions / Medals / Qualifications (radios 1750..1752) with their pictures; the medal
  choices (strings 330..338, the desk's `MedalView::choice`, the wound badge 338 for a man
  wounded on the last patrol) with the number to give beside each, the qualification choices (365..373), the
  promotions to give beside the tabs; a click on a man's figure (or the chosen man's
  name in his file) gives the chosen one (`CrewOrder::Promote`, `Award`, `Qualify`;
  refusals with the data's strings, 1761 when no medal is chosen).
- `LogPageScreen`: career history (`Page_CareerHist` `History`: the captain's log as
  `LogLine`s: the date in the data's style and `Word`s, menu strings with their
  arguments), awards (`Page_Awards`: by the pictures the layout crops from `insigne.tga`,
  `M4` the Iron Cross second class, `M5` first class, `M6` the Knight's Cross with the
  highest of its five grades held as its picture; `M1..M3`, the U-boat war badge, the front
  clasp and the German Cross, are no decorations of the captain's and stay hidden), aces
  (`Page_UboatAces` `FirstScroll` names, `Values(Tones)` tonnage, the captain among them),
  personnel files (`Page_PersFiles` `Files`, one man of the boat per page, Prev/Next:
  CREWMAN DESCRIPTION 1977, NAME & RANK 1978, experience, patrols, Qualifications 230,
  Medals 1751, Resilience / Morale / Endurance 1982 / 1980 / 1981 with his medals'
  bonuses; an officer's photograph, `Off0<a><b>`'s face, a petty officer's or a sailor's
  large figure (the barracks file's `0x2750_0001` materials), at the file's top right on the
  page's `Sel` item, the page having no picture item; *ours*) and transfer
  (`Page_Transfer`: the current and the active flotillas on `FT1..FT8`, the refusal in
  `Status<n>`, Transfer asks, the answer in `Scroll`).

`screens::debrief::Debrief` (`Page final`, the end-of-mission page; `game/patrols.md`,
"Debriefing"): filled from a `DebriefModel` (title, accomplished, ended, the shown
objectives with primary flag and state, the six summary numbers, crew at start and end; the
game builds it from `opensh_sim::mission::debrief::Debriefing`, this crate does not depend on
the simulation): the headline (item 0x20000005, `Pos=50,673`, "MISSION RESULTS" 544 until
set) tells how the patrol ended (twoteam/behaviour_spec_two_team.md 4.4 "The end page's
layout" (A)): for a lost boat the loss (`DebriefModel::lost`, `LostCause`: "U-Boat
destroyed." 560 or "... by collision." 561; 562, 563 and 414 are not built, the simulation
names no such cause), for a mission left at sea (`DebriefModel::left`, `Leaving`;
`Debrief::left`, labels and values blank without a mission summary; `game/patrols.md`,
"Leaving a mission") "U-Boat lost." (569) outside a career and in a career 546 or 568
(`FrontEndData::career_patrol`; which career mark picks which A?), for the career's dock
prompt "U-Boat returning to base." (547); an accomplished mission sets none ("Mission
completed", 33, labels a campaign page's button). The line under it (item 0x20000008)
carries the mission title (*ours*); the summary labels (string 582, item 0x20000001), the six numbers
(string 583, item 0x20000002, from the row of "Allied tonnage sunk"), the two crew lines
(item 0x20000020: string 513, "%2d healthy, %2d wounded, %2d dead" for the starting and the
ending crew beside the labels "Starting crew:" and "Ending crew:"; 4.4 (A)), the
primary and secondary objectives as `name - state` lines (strings 577..581, scroll texts
0x27D50001/2, the lines `OBJECTIVE_INSET` inside their frames, `UiState::set_text_inset`,
*ours*); Continue mission (575; hidden once the mission
ended) → `ResumeGame` and `Pop`; the button written "Return to base" (576) relabelled "Exit
To Menu" (175) → `Action::EndMission`, `game_running = false`, `Nav::Root(MainMenu)`;
Escape does Continue while the mission runs, else Exit. The main menu over a running
mission with a script (`FrontEndData::mission_summary`, the game's current
`DebriefModel`) opens the page from EXIT GAME instead of the quit question (*ours*: the
page observed on leaving a mission); without a summary EXIT GAME asks to quit as before.
`Debrief::dock_prompt(model, line)` is the same page as a career patrol's dock prompt: the
second button (the layout's `Name=Dock at`) reads "Dock at: <port>" (string 151) and emits
`Action::EndPatrolAtPort` and `Pop`, Continue shown. A career's page (the dock prompt, or
`Debrief::left` with `career`) is the question form: the objective headings and lists
hidden, the crew lines and "Mission Summary" (0x20000010) 200 units higher
(`debrief::CAREER_FORM_LIFT`; 4.4 (A)).

`Action`s: `StartMission(MissionLaunch{mission, boat: Option<BoatChoice>, realism})`,
`StartCareer(CareerLaunch)`, `ResumeGame`, `SettingsChanged(Settings)`, `Quit`,
`Entered(name)`, `EndPatrolAtPort`, `NotAvailable(name)`.

The game creates `FrontEndData { settings, realism, missions, boats, game_running }`
(`settings::RealismModel` from `opensh_sim::realism::RealismSettings` presets and
weights, `missions::list_single_missions(vfs, lang)`), then
`ScreenStack::new(&mut ui, data, Box::new(MainMenu))`, feeds window input and draws with
`GpuUi::set` each frame. Station and HUD pages use the same pieces without the stack:
`ui.draw(&pages, viewport, &state, &overrides)` with a `UiState` updated from game state
(`set_text`, `set_angle` from `dials`, `set_value`, `set_visible`) and the returned
`UiEvent`s mapped to orders.

**New-career chart.** `NewCareer::show_markers` marks the chosen year's bases on the page's
chart: per base (in the flotillas' order) a circle (the eight bitmaps named `Fl1`) centred on
the base's departure point, the base's name (`Base1..8`, its string, a space before it) to the
circle's right; per flotilla based there a row ending 6 canvas units left of the circle: the
boat silhouette (`Sub1..8`) and the short name (`Fl1..8`, string 1100 + the flotilla:
"1st", the packs' "7th/13th"). The chosen flotilla's circle and labels take the circle's
third state colour (orange), the others the labels' own (white). Rows sharing width move up
off the row below (`spread_rows`, *ours*). Bases off the page are left out. The projection
(`ChartProjection`, `CareerDesk::chart`) is the profile's `[CAREER CHART]` `Lon=x0,dx`,
`Lat=y0,dy` (canvas units of the page): x = x0 + dx·lon, y = y0 + dy·lat; the data has none.
Stock: least squares on the five circles of the observed 1939 and 1940 charts against the
flotillas' departure points (x = 709.1 + 20.98·lon, y = 2504.0 − 39.80·lat; residuals up to
14 px across and down at Brest, about 9 px RMS; Mercator rows fit worse; an affine fit is
closer at the five bases but puts Norway off the drawn coast). OAE's satellite chart: eight
coast points (11 px RMS). GWX's grid chart: its drawn 0° meridian and the BF square (its A
and C rows up to 30 px off that scale). The packs' charts are not observed.

**Pointer tooltips.** A screen whose `cursor_tooltips` is true (the office, the logs desk)
draws the hovered item's `ToolTipText` (`Ui::cursor_tooltip`): a near-black box with a 1 px
grey frame and light grey text in the HUD's tooltip font (`Tip text`'s), its top-left corner
23 × 8 canvas units right of and below the pointer, kept on the screen (observed look and
offset: `notes/observed/career/career-menus.md`).

Window demo: `cargo run --release -p opensh-ui --example frontend -- --data ../assets/stock`
(prints the actions). Real-data flow test, 15 screenshots per data set in
`tools/local/ui-flow/<set>-NN-<step>.png`:
`cargo test -p opensh-ui --release --test real_ui_flow -- --ignored --nocapture`
(stock 10, OAE 7, GWX 57 missions; Normal realism 29/32/36 %).

## Multiplayer pages

`screens::frontend::net` drives the data's `Net …` pages (name, join by address, the
host's settings, the session room, results and ranking, the battle chat, the final and status
pages) with plain models: `multiplayer-pages.md`.

## Credits page

`screens::frontend::Credits`: the porthole scene (`background`, `Page Credits`), the data's
CREDITS title, and the page's animated scroll (`Scroll`, kind 1043, `0x1E000002` in every
set: font 5, centred, cream) filled with OpenSH's own credits (own line 90480, English and
German; `|` breaks lines). The scroll wraps its text to the box and rolls it up from below the
box through its top, then again, one font line height per 0.5 s
(`draw::ANIM_SCROLL_LINE_SECONDS`, *observed*); lines fade in over one line height at
the box's bottom edge and out at its top (`draw::scroll_fade`); no user scrolling. The data's credits file is not
readable (`notes/formats/crd.md`), so its text is not shown. Real-data test
`real_ui_help::real_ui_help_credits`, stills `tools/local/credits/<set>-<lang>-credits.png`.

## Help page

`hud::help` (in the HUD, over the game): the key table's `Help` (F1) opens the layout's
`Page help` over the HUD and closes it again; Escape and the page's `Close` close it. The page's
`Help list` shows one section of the data's help file (`data/Menu/<lang>_help.txt`,
`opensh_formats::help`, `Ui::help`): the section buttons' item ids end in the section number
(stock 4 buttons, the packs 8; each label is string 3950 + the number), the chosen button lit.
It opens on section 1. While open only its buttons take the pointer; keys still reach the game.
A layout without the page (or the text HUD) shows OpenSH's own controls list instead.

The key table's `Help` has contexts Game, Pause, Spectator, Console, Museum, Effects, Final, Edit,
Replay and ModalMsg (`Cfg/Commands_<lang>.cfg`, command 1, `game/controls.md`). In the game
(Game, Pause, Replay) the page is the HUD's, above; with the console open the key opens it over
the console (`window/command_keys.rs`); the contact dialog keeps its observed rule that no key
works. In the front end `ScreenStack::open_help` shows the same page over the top screen and its
message box (`HelpOverlay`: the page's own state, Close, Escape or the key again close it; every
other input goes to it): the museum, the final page (the mission summary) and the message
boxes of the menus are the data's contexts there, and it works on every other front-end screen
too (a screen that captures keys, the controls page, takes the key first). The keys come from
the table (`FrontEndData::help_keys`, `KeyMap::key_names("help")`, set when the front end opens
and after `keys.ini` changes), so a rebound Help key works. Spectator (multiplayer's
observer, whose page has no items) is not wired to the key; Effects and Edit belong to the
effects viewer and the mission editor, out of scope.

**Sections beyond the layout's buttons.** The packs' layouts have eight section buttons
(`0x22000001`..`0x22000008`, string 3950 + n), stock four; GWX's English help file has a ninth
section ("FLOTILLA NEWS III"; its German and French files have eight) for which the layout has
no button and the string table no label (3959). `hud::help::ensure_buttons` (run when the
interface loads and when the text language changes) adds a button for every section of the file
beyond the last: a copy of the last button, id continuing the numbering (`0x22000009`),
placed one step further along the column, the step being the one between the last two buttons
(the layout's own pattern: 35 canvas units in GWX), labelled with the section's own title
because no string exists (`HelpView::show`). A button whose section the file lacks (the
German file after switching language) is hidden. Real-data tests `real_ui_help_pages` (a
button per section), `real_ui_help_over_the_museum` (the key, every section, Close, Escape).

Help text markup (`draw::layout_text`, any text item): `` `C0xRRGGBBAA` `` colours the text
after it (as the layout's colours), `` `C0x0` `` back to the item's colour; a backtick that
starts no tag is dropped (GWX's German file lacks one). With a tab length set on the item
(`UiState::set_text_tab`: the help file's header number, 120 stock, 210 OAE, 250 GWX canvas
px) a run of TABs puts the pen at that column from the line's start (*observed*: a fixed
column, not an advance; TABs in a row land on one column, as OAE's doubled and tripled ones;
text already past it is overdrawn by the next word drawn back at the column). Real-data test `real_ui_help::real_ui_help_pages`
(every set, English and German: sections, labels, clicks, Close), stills
`tools/local/credits/<set>-<lang>-help-<n>.png`.
