# 2D interface screens: career, debriefing and the new-career chart

`screens::career`: CAREER → `Profiles` (`Page
SetPlayerName`: the profiles list from `Settings.profile.names`, a row puts its name in the
box, Delete profile asks then removes it, Accept or Enter makes the typed name the current
profile, emits `SettingsChanged` and opens) `CareerMenu` (`Page career new`: NEW CAREER;
CONTINUE CAREER, shown only when a save has next orders → `CareerOffice` of the newest such
save; SAVED CAREER → `LoadCareerPage` (`LoadCareer`: the saves newest first in
`ListCareer`, their summary in `InfoCareers`, Load Save → office, Delete Save asks, then
removes the file; Import (OpenSH's own, in the hidden View Captain's Log's place, item
`0x170000F0`) asks about each career found in a stock install's career folder in turn (Import / Next / Cancel)
and imports the chosen one through the desk, selects it and shows what was not carried
over: `campaign/career-import.md`)). NEW CAREER → `NewCareer` (`Page career main`: year and flotilla
selectors from `data/Cfg/Flotilla.cfg`, their history texts (strings 260+ and 270+); the
name box hidden; the difficulty selector carries OpenSH's "Saves" row, "Free saving" or
"Ironman: one save, no going back" (lines 91667–91669, `CareerStart::ironman`,
`game/saving.md`, "Ironman careers"); the chart's markers below); Start draws the first grid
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
  their y-up place on the taller canvas), the emblem the same; the silhouette items `<name>s` stay hidden)
  and the emblem (`EMblema`: the chosen emblem row's picture while it is chosen, else the
  boat's, at the tower file's `[CT] PozEmblem` read as its top-left, the item's 20×20 size;
  hidden without one or without the tower file; `career_desk::emblem_place`).
  On the U-boat tab `List` shows the boats the player has or can buy (only the
  flotilla's boat), the own boat chosen; the header `RdType` `Type<version>` with the small
  picture `RdPict` (`Typ<n>_2`), the data sheet in `RdScroll` (the menu string from 850
  whose second alternative is `Type <version>`). Other tabs: the categories in `List`, the
  items in `ListWeapons` (a torpedo type with the number on sale after its name,
  `DockRow::count`), the sheet (name, available from, days in the yard). `Renown`
  (string 1911) shows the chosen item's price (0 for what is fitted, *ours*); Confirm
  (`Validate`) shows only with something to buy and buys, a refusal opens a message box
  with its text (48 Not enough renown!, 1780, 1967, ...); `Close` is hidden.
- `BarracksPage` (`Page barracks` in base): the backdrop `0x…0415` value 1 (`Baracs`; 2,
  `Baracs01`, in the awards mode, Likely); the page's items of its use at sea hidden (the
  damage-control team's box, Validate, the hammer, the repair silhouette, hull integrity,
  "assigned to", the damage overlays, Confirm); the header at the top left: the boat line
  (string 80 `%s %s%s`: name, `Type`, version), OFFICERS / PETTYOFFICERS / SAILORS (the
  `TOTAL CREW` text) over the three bars `0x…0900..0902` with `aboard/maximum` (the `Min
  Max Crt` text moved beside them); the date in `Info`; renown under CURRENT RENOWN with
  string 86 (`%.02f`, e.g. `500.00`). The compartment pictures are the crew page's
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
  `ManView::wounded_last_patrol`); empty with nobody chosen)
  with his decorations and bars (`show_file_decorations`, the file's "Decorations" label with
  its nine pictures: cell 0 shows the medal he holds, cell 1 the empty place, and of the three grades
  of the Knight's Cross only the grade he holds, else the first; the Morale, Endurance and Resilience
  labels over their bars and the experience bar toward his next rank, each bar `ManView::bars`
  0..1: morale full with the German Cross or the Knight's Cross else his rank's maximum, endurance
  full, resilience his hit points over the top rank's, experience toward the next rank; all hidden
  with nobody chosen; tests `a_cross_shows_only_the_grade_held`, `the_file_shows_the_mans_medals_and_bars`;
  the values `campaign/careers/barracks.md`, "Barracks") and his picture from the page's own items: an officer's photograph
  (`0x2707_0001`, the top 64 × 80 of his `Off0<a><b>` face), a petty officer's or a
  sailor's large figure (`0x2750_0001`, `petsea00`: cell 0 the brown jacket, 1 the grey
  leathers; no set has faces for them) with his rank board (`0x2708_0001` for the first three
  grades, `0x2755_0001` from the fourth, as the list rows split them; the boards lie under
  the photograph's place, so an officer's file shows none; *ours*); Enlist works on a chosen recruit, Dismiss on a chosen man, both greyed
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
set) tells how the patrol ended ("The end page's
layout"): for a lost boat the loss (`DebriefModel::lost`, `LostCause`: "U-Boat
destroyed." 560 or "... by collision." 561; 562, 563 and 414 are not built, the simulation
names no such cause), for a mission left at sea (`DebriefModel::left`, `Leaving`;
`Debrief::left`, labels and values blank without a mission summary; `game/patrols.md`,
"Leaving a mission") "U-Boat lost." (569) outside a career and in a career 546 or 568
(`FrontEndData::career_patrol`; which career mark picks which is a *guess*), for the career's dock
prompt "U-Boat returning to base." (547); an accomplished mission sets none ("Mission
completed", 33, labels a campaign page's button). The line under it (item 0x20000008)
carries the mission title (*ours*); the summary labels (string 582, item 0x20000001), the six numbers
(string 583, item 0x20000002, from the row of "Allied tonnage sunk"), the two crew lines
(item 0x20000020: string 513, "%2d healthy, %2d wounded, %2d dead" for the starting and the
ending crew beside the labels "Starting crew:" and "Ending crew:"), the
primary and secondary objectives as `name - state` lines (strings 577..581, scroll texts
0x27D50001/2, the lines `OBJECTIVE_INSET` inside their frames, `UiState::set_text_inset`,
*ours*); Continue mission (575; hidden once the mission
ended) → `ContinueMission`, `ResumeGame` and `Pop`; the button written "Return to base" (576) relabelled "Exit
To Menu" (175) → `Action::EndMission`, `game_running = false`, `Nav::Root(MainMenu)`;
Escape resumes the game (`ResumeGame` alone) while the mission runs, else Exit. The main menu over a running
mission with a script (`FrontEndData::mission_summary`, the game's current
`DebriefModel`) opens the page from EXIT GAME instead of the quit question (*ours*: the
page shown on leaving a mission); without a summary EXIT GAME asks to quit as before.
`Debrief::dock_prompt(model, line)` is the same page as a career patrol's dock prompt: the
second button (the layout's `Name=Dock at`) reads "Dock at: <port>" (string 151) and emits
`Action::EndPatrolAtPort` and `Pop`, Continue shown. A career's page (the dock prompt, or
`Debrief::left` with `career`) is the question form: the objective headings and lists
hidden, the crew lines and "Mission Summary" (0x20000010) 200 units higher
(`debrief::CAREER_FORM_LIFT`).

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
Stock: least squares on the five circles of the 1939 and 1940 charts against the
flotillas' departure points (x = 709.1 + 20.98·lon, y = 2504.0 − 39.80·lat; residuals up to
14 px across and down at Brest, about 9 px RMS; Mercator rows fit worse; an affine fit is
closer at the five bases but puts Norway off the drawn coast). OAE's satellite chart: eight
coast points (11 px RMS). GWX's grid chart: its drawn 0° meridian and the BF square (its A
and C rows up to 30 px off that scale).
