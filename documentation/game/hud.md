# Game: HUD

## HUD

The default is the data's HUD and station pages (`opensh_hud::game_hud` on `opensh_ui::hud`,
`documentation/ui/hud/README.md`); `--overlay-hud` keeps the interim
text HUD described further below.

### Contact dialog (`spotting.rs`)
When the boat's lookouts
gain sight of a hostile unit (`ContactGained` with the player as observer; neutral units
and torpedoes excepted) the game asks whether to fight it on the surface: the HUD's
contact dialog ("WARSHIP / MERCHANT / SUBMARINE / AIRCRAFT SPOTTED!",
`opensh_ui::hud::spotting`) opens and time compression drops to ×1. It opens only when a
gun could fight that contact (`GunGate`): for a ship or a submarine a deck gun fitted and
not wrecked, for an aircraft at least one flak gun fitted and working (the damage page's
`DeckGun` / `FlakGun1..3` items: damaged works, not working or destroyed does not; the
first *n* flak items in name order count as the *n* fitted guns, ours); not when that
gun's crew is already at it; not when the sea is too rough to man the guns (the boat's
storm limit, `opensh_sim::guns::guns_too_rough`, captured as `CombatView::guns_too_rough`).
Otherwise there is no box, only the usual "Ship spotted, sir!" report. Ground units never
get it (the "GROUND UNIT SPOTTED!" string exists but is unused). One box per kind in sight
(*reference*): while the lookouts hold a hostile unit of a kind, another of that kind opens
none, and of several seen together the nearest is asked about, so a convoy asks once for its
merchants and once for its escorts. One box at a time: a kind that comes up while a box is
open waits and opens after the answer (in the order warship, merchant, submarine,
aircraft), unless its contact is lost by then or its gun cannot be used. The first unit
counts as held from its sighting on (*ours*). A
contact that slips out of sight (`ContactLost`) or sinks before the answer closes its box
quietly, nothing happens. A kind is asked about again once none of it was in sight,
answered before or not. A Naval Academy course never opens the box (*reference*,
`Spotting::silent`).
While the dialog is open no key
works and pointer input reaches only its three lines and the tick box (modal, it can stay up for minutes, the game
running on behind it; it does not pause the game).

Answers: "Engage target!" sends the gun crew up to fight that contact (`GunCommand::Man`,
`Target` = the contact, `Mode` fire at will; deck gun for ships and submarines, flak for
aircraft); "Maintain current orders!" closes it and changes nothing; "Dive to periscope
depth!" orders periscope depth at once. "Set as default action" is kept per kind
(warship, merchant, submarine, aircraft) and does not stop the box (ticking it
does not stop it): ticked, the answer is saved in the settings file (`[Spotting]`) and given
at once whenever that kind's box opens, and the box still opens, its tick shown ticked
(*our choice* of what the tick does);
the box's answer then is carried out too and saved again or, unticked, clears the kind's
saved answer. "Reset default action" in the in-game options dialog (the
main menu's OPTIONS while a mission runs, `GameOptions`; the layout's
`Page Ingame Options`) wipes the saved answers of every kind at once and reaches the
running game (`Spotting::set_defaults`). The packs' dialog rule (`Spotting::dialog_cap`,
profile `[COMPRESSION RULES] DialogLaterCap`, `DialogResetHours`): only the first ship
dialog drops compression to ×1; later ones within 6 game hours of it only cap it, OAE at
×128 (`DialogLaterCap=128`; the situation's own cap, `EnemyDetected`, already applied),
while GWX keeps compression (`DialogLaterCap=none`, *guess*); an aircraft dialog always
drops to ×1. The player's minimum (Shift+N in the packs, `simulation/attention.md`) keeps
any dialog from dropping compression below it on the navigation map. Whether
the stock dialog also opens for sound contacts or only for sightings, and whether it
opens while submerged, is not known (OpenSH asks whenever the rules above allow it).
Headless stills: `--spotting <kind>[:hover|:ticked]`. Tests: `spotting.rs` (gate, one box
at a time, one per kind in sight, the nearest, the waiting kind, no box in a course, asked again on a new sighting, lost contact, defaults given with the box
ticked, set/cleared/reset, engage orders, wrecked guns), `opensh-ui` `hud::spotting` (the
box opened ticked),
`config/tests.rs` (`[Spotting]` round trip), `opensh-ui` `screens::frontend::tests` (reset, the full-settings button, greying) and
`real_ui_hud_spotting_dialog` (the drawn dialog on all three sets);
`real_sightings_at_the_start_of_every_mission` (opensh: every single mission's first 120 s,
no box for a kind already in sight, one log line per ship).

### The station HUD (`opensh_hud::game_hud`)
The model (`model`), the HUD's commands as orders (`ops`) and the stations (`stations`) live in the library crate `opensh-hud`; the GPU side lives there too (`opensh_hud::game_hud::{GameHud, Under, EventCamHud}`, file `opensh-hud/src/game_hud/gpu.rs`: texture upload and preload, the image under the pages, the optic mask, the event camera on screen; the renderer is passed in as a parameter). The game crate keeps the per-frame wiring. The camera reaches the model through the `CameraView` trait (`opensh_hud::camera`), which the game's `View` implements.
- **Model.** Each frame `game_hud::model` fills the `HudModel` from the newest snapshot:
  clock (the HUD clock, local by longitude: `game_hud::hud_clock`, the time of day moved by
  one hour per 15° of the boat's longitude east, *reference*, in whole hours of the
  longitude's nautical time zone, rounded to the nearest hour, *ours*, counted from UTC so a
  mission file's zone clock is not moved twice, wrapped to the day; at 30° E it runs two
  hours ahead of UTC, and at a mission's origin it shows the briefed time. Only the strip's
  hour and minute readouts and the packs' clock hands follow it: the log, the chronometer
  and every rule keep the mission clock, `MissionInfo::time_at`; the sun and moon use UTC,
  `julian_at`; `ui/hud/dials-and-tdc.md`, "The HUD clock"), compression
  (red when the achieved rate is below 90 % of the requested one or paused), heading,
  ordered course, speed and ordered speed in knots, telegraph (the order handle at once,
  the answering needle at the crew's answer: `PlayerView.answered_telegraph`), rudder and
  the ordered rudder (`PlayerView.ordered_rudder`, the rudder dial's second needle), keel and ordered
  depth, periscope depth, crush depth (readout red at 90 %), battery (submarines; the fore
  and aft battery needles, `HudModel.battery_banks`, both show the one battery the
  simulation keeps), both shafts' revolutions (`HudModel.shaft_rpm` from
  `UnitView.shaft_rpm`, one plant per unit, so port and starboard alike), silent
  running, the noise meter (`PlayerView.noise`; hidden, also in the text overlay, under
  the realism switch `NoNoiseMeter`, string 2355: `HudModel::noise_meter_hidden`), contacts, tubes (lamp: reloading → loading,
  loaded → ready, else empty; the torpedo name), each tube's outer door (`HudModel.tube_doors`
  from `TubeView.door`, 0 shut ..= 1 open), the selected tube, own torpedoes running,
  the TDC (bearing relative to the bow, range, AOB, target speed, gyro and run time of the
  solution, depth, speed setting and speed, pistol, salvo, spread, auto-update, lock, the
  identified class from the recognition manual; the FaT/LuT pattern dials and buttons:
  `HudModel.attack` from `TubeView.guidance`, the TDC's pattern settings and the solution's
  run as the automatic straight run), the damage page (`HudModel.damage` from
  `PlayerView.damage`: each location's colour, flooding, repair and flood clocks, the
  equipment not working, the damage-control team; the clocks drawn as `mm:ss` in the
  layout's first font after the page, `Hud::damage_clocks`, our colours), periscope up, zoom, night (sun below
  −6°), the chronometer (running from the player's last launch), the recognition manual
  open, the last 40 log lines (`CE: ...` split into role and text; the game's own notices
  an empty role; made again only when the log has a new line, `game_hud::LogLines` keyed
  on `EventLog::revision`) and the mission orders (the single mission's briefing). The log
  lines, the captain's log and the radio messages are `SharedList`s kept between frames
  (the model copies pointers); `GameHud::frame` hands the model to the HUD by value. Fuel, compressed air
  and the CO₂ / bottled-oxygen dial show the simulation's supplies (`simulation/supplies.md`,
  "Supplies"; `PlayerView::supplies`).
- **Wide screens.** The HUD pieces follow `opensh_ui::placement` (`ui/placement.md`, "Placement"):
  pieces reaching a canvas edge stick to it, the rest move with the centred canvas, so the
  GWX strip (log, four dials, time box) stays one block at any aspect and its chart tabs
  stay at the right edge (fitted to side-by-side screenshot with GWX; stills at 1280x720 and 2576x1040 in `tools/local/game/gwx-hud/`).
- **Pause banner.** While the game is paused (`HudModel::paused`) the layout's `Pause
  game` group ("GAME PAUSED", string 90, over its dark shadow copy, both *data*) is drawn
  after the station pages and the HUD page (`Hud::pause_page`, bound by name in the HUD
  page's binding), placed whole on the layout's canvas (`ui/pipeline.md`, "Canvas per
  layout"): stock centres it on x 512 with its top 190 px from the top of 768, the packs on
  x 961 of 1920. The menus are drawn over the HUD and cover it.
- **Drawing.** The HUD's draw list goes to the renderer's interface layer (GPU, over the
  tonemapped frame) every frame. Under it: nothing on the 3D stations; on the optics black
  around the page's opening and a circular mask in it (periscopes), the 3D view showing
  through; on the maps and the crew screen OpenSH's own image (the map raster, the crew
  screen) as a texture, redrawn at the HUD interval and at once after input (handed to
  the renderer without a copy and written into the same texture while the size stays,
  only the row bands that changed, `GameHud::set_under`). The navigation and attack map pages
  (tool buttons, the TDC dials) lie over our chart; the crew page (`Page barracks`) shows
  the crew model (see "Pages"; OpenSH's crew screen only for a boat without one). The
  recognition manual (our pages, when the data's book lacks the class) and the F1 list
  are on the overlay above.
- **Optics.** The camera's field follows the opening (`optic_radius_of`: its radius as a
  share of the screen height, `periscope::fov_y`), and the camera is turned so its view
  direction lands on the opening's centre (`aim_camera`; the projection stays centred, so
  the picture is rotated rather than shifted: a slight tilt towards the rim of an opening
  far off-centre; an off-axis projection in `opensh-render` would make it exact).
- **Input.** Mouse events go to the HUD first (`Hud::handle`); only those it does not use
  reach the camera, map or crew screen (a camera drag that started off the HUD continues
  over it). A press on a torpedo, a man or the chart becomes a drag by the interface's
  rule in layout pixels (`ui/pipeline.md`, "Drags"). Commands map through `game_hud::ops` to the same actions as the keys
  (`controls::to_commands`, `AttackUi::apply`) or game operations. The pattern dials send
  `TdcCommand::StraightRun`/`PatternLeg` (metres), `SecondGyro` and `PatternAngle` (the
  dial's size; degrees to radians); a damage-page click sends the damage-control team
  (`CrewCommand::Repair`), refused with string 504 without a team and 109 for a place
  outside the hull while submerged. Telegraph, speed (knots
  → m/s), course, rudder, depth, surface, periscope depth, crash dive, emergency surface
  (`Command::BlowBallast`), silent running, TDC dials (relative bearing
  → true, optic input off; range, AOB, target speed, pistol, auto-update directly; depth,
  tube, salvo, spread through the attack station), fire, lock, notepad accept/reject,
  recognition manual, stations, time compression, pause, periscope up/down, map tools by
  name (zoom, ruler, compass, protractor, eraser, mark, course, speed). Officer orders:
  raise/lower snorkel (`Command::Snorkel`), knuckles (hard rudder), return to course,
  fire torpedo, the target-nearest orders (lock), the sound man's sweeps (a ping), his
  hydrophone orders "Report on nearest (warship) contact", "Follow nearest sound (warship)
  contact", "Normal sweep" and "Repeat last report" (`GameOp::Sonar`,
  `opensh::sonar_watch`, `game/controls.md`), the
  radio man's "Send weather report" (`GameOp::WeatherReport`: the weather here in the data's
  summary and, on a career patrol, `PatrolRequest::WeatherReport` with headquarters' reply,
  else the radio log's line; `simulation/sensors-light-weather.md` Weather); the chief's report
  dials (stock and OAE `CE Report dials`, a click on the dial carrying string 2819, 2821
  or 2822: `GameOp::EngineerReport`, `EventLog::engineer_report`: fuel with the range, the
  breathing air, the HP air; GWX has no report row: a click on its station pages' gauges,
  `Fuel gauge` 2819, `CA dial` 2822, `O2 dial` 4989, or their needles asks the same,
  `layout::bind_supply_gauges`; also OpenSH's keys Ctrl+Shift+F / O / A, `game/controls.md`); the radio man's requests (`GameOp::Request`, "Requests
  from the radio room" below); the weapons officer's target and solution orders
  (`GameOp::OfficerSolution`: lock and send his estimate; refused with a log line under
  the realism switch `NoWeaponOfficerAssist`, string 2356); the others log "Not available
  in OpenSH yet". Stations-column buttons that are not stations (OAE's "DF Antenna Up /
  Down", "Flag Up / Down": `Command::Fitting`, `simulation/fittings.md`; "Radar Up / Down":
  a continuous sweep / radar off), the UZO buttons ("UZO Up" the UZO view as the key `U`, "UZO
  Down" back to the bridge as F4), "Lower Attack Periscope" / "Lower Obs Periscope" (the whole
  mast down, as the keyed `lower_whole_periscope` / `lower_whole_obs_periscope` orders) do their
  order, and GWX's periscope station buttons "AtkScope" / "NightScope" are the attack and the
  observation periscope stations like the others' "Periscope" / "ObsScope" (`Station::from_button`);
  any other still logs "Not available in OpenSH yet" (`opensh_hud::game_hud::ops::shortcut`; tests
  `sonar_orders_and_fitting_buttons`, `real_officer_orders_not_carried_out`, which clicks every
  officer order and the column's other buttons in all three sets and lists those the game does
  not carry out).
- **Requests from the radio room** (`Game::patrol_request`): the radio man's "Report"
  menu is what the layouts offer (the "Request" and "Radio" buttons have no menu in any
  set; the strings 2910–2913, air reconnaissance, air strike, supply, escort to base,
  are in no layout). "Send contact report" (2906) writes the radio page's line and, on a
  career patrol, posts `PatrolRequest::ContactReport`; "Send patrol report" (2908) and
  the radio page's "Send Status Report" (4030) post `StatusReport` (outside a career
  patrol the page's line only); "Send weather report" (2907) is the radio man's weather
  report. The 2905 button: stock's "Report contacts" posts `NearestContact`, the radio
  man naming the nearest radio contact heard ("Nearest radio contact at bearing …, range
  … Km!", 4809, or "No radio messages received!", 4810; `campaign/careers/requests-at-sea.md`); the
  packs label it "Abandon U-boat!" / "Abandon the boat!" (OAE `&Report contacts`, GWX
  `&Abandon`) and it posts `AbandonShip`. GWX's `&Request_New_grid` (2919) and the fixed
  key Shift+M in both packs (the profile's `[KEYS] Fixed` on `Request_New_grid`,
  `game/controls.md`; OAE's help file names the key, neither pack's keyboard file binds it)
  post `NewGrid`. Each is posted only where the set's
  `CareerSwitches` offers it (`campaign/careers/requests-at-sea.md`, "Requests and outcomes at sea");
  elsewhere the button logs "Not available". Surrender has no button or key: it is how
  leaving a mission ends while the enemy has the boat detected (`game/patrols.md`,
  "Leaving a mission").
- **Dock prompt**: docked at a port where a career patrol may end (`BoardReader::
  take_dock_prompt`, once per docking), the game pauses under `Page final` with "Dock at:
  <port>" (string 151): Continue mission (575) back to the game, Return to base (576)
  posts `PatrolRequest::EndAtPort` (`Action::EndPatrolAtPort`) and resumes until the
  patrol ends there.
- **Stations and keys** (default keys): F2 command room, F3 attack periscope, F4
  bridge, F5 navigation map, F6 attack map, F7 crew, F8 mission orders, F9 radio room, F10
  deck gun, F11 flak gun, F12 free camera, U UZO, O observation periscope, B binoculars, M
  radio messages, K captain's log; X raises/lowers the snorkel, Page Up/Down raise/lower
  the station's periscope a step (Ctrl: all the way; Shift: volume), the HUD lever, held,
  raises (upper half) or lowers (lower half) it and stops it where it is when let go, a
  click does nothing (`ui/hud/optics.md`, Periscope lever); the periscope stations' cover slides over
  the view below 0.3–0.8 m of raised travel and while out of action (black before
  the scope rose, opening from the top); once it leaves the well the
  view shows, from the head's real height: water while the head is under (rising, a wave
  over it, or the boat deeper than periscope depth; *open value*), the world above once it
  clears the surface (`game_hud::optic_open`, `mast_shows`), Esc closes a 2D page before opening the menu. The command
  room and radio room show the boat's interior (see "Interiors"; a boat without the room
  keeps the external camera and the log says so once); the deck and flak gun look from
  the gun (see "Cameras"). The UZO page gets the engine-drawn reticle, the scrolling
  bearing strip and the lock triangle (`UzoPage`); the
  periscope and binocular pages' bearing strips scroll with the look too (relative
  bearing, `documentation/ui/hud/optics.md`). The station shown is the last one picked while the camera is
  still the one it set.
- **Free camera** (F12, label EXTERNAL VIEW; `view.rs` `ViewMode::Free`): starts 3 m over the fore deck (5 m ahead of the
  reference point) looking along the heading, and keeps its place in the water when the boat
  drives on; F12 again flies it back to that start above the player's boat. Up/Down (numpad 8/2) move along the view direction (*our choice*) with a ramp
  that accelerates with the hold time (`FREE_ACCEL` 156 m/s2, distance 78 t^2: 3 / 28 /
  38 m after 0.2 / 0.6 / 0.7 s; top 150 m/s), Left/Right (numpad 4/6) turn at 55 deg/s,
  Home/End (numpad 7/1) move the height smoothly at the stock average rate, 1.5 m per
  0.1 s held (15 m/s; the stock keys step, smooth movement is wanted),
  numpad 9/3 tilt, a held left drag turns left/right and tilts up/down with the mouse, not
  inverted, the wheel moves 10 m (*ours*); the keys are the data set's movement commands
  (`game/controls.md`, "The data's own keys"); kept
  between 300 m below the sea and its `FreeMove` `MaxHeight` above it, its pitch within
  `MaxAngle` (`game/controls.md`, "Free camera"). While it is active those keys move the camera
  (Home/End then do not set the torpedo depth); letter keys stay boat orders. `--view free`
  starts in it (headless: from the external orbit given by `--yaw/--pitch/--distance`).
- **Ship camera** (F12 then `,`, label SHIP CAMERA; `ViewMode::Ship`): orbits the own boat
  and rides with it (azimuth counted from the heading); a left drag swings it round and
  over, never inverted (a drag down lifts it to look down, about 150 px for 45 deg; up
  lowers it to look up; `game/controls.md`, "Mouse look"), Home moves it away (30 m/s; End back is *our choice*);
  the wheel, PgUp/PgDn, Ins/Del do nothing in it. Its title is menu string 3714.
- **Pages** (`ui/hud/pages.md` follow-ups): log lines without a role pass an empty role; the crew
  page (`Page barracks`) shows the crew model (`HudModel::crew`: compartments by the menu
  strings 245–256 with efficiency and one figure per man by grade, the boat line, date,
  hull integrity and the cutaway by class: Type II/VII/IX/XXI; where the layout has the
  hull-integrity ring, GWX's paper mask item `0x…0406` with a ring cut out over the hull
  text, the text takes the ring's colour: grey from 90 %, yellow from 60 %, red below,
  the shades *our choice*, `hud::pages::hull_ring_colour`; no
  realism switch governs it: OpenSH always colours the ring), drawn with
  `Hud::draw_except` only for a boat without a crew model (then OpenSH's crew screen shows
  under it); `GameHud::tick` runs the slide-out panels every frame; the recognition page
  shows the data's book (`recognition::load_book`) for the open class of our manual
  (ticked when identified; our overlay manual only for a class the data's book lacks);
  the notepad's range sheet gets the mast and range (`StadimeterModel`); the 2D pages'
  commands (`take_page_commands`) turn pages, identify, start the stadimeter, add a captain's
  log entry, and send a status or contact report (a radio message line plus a log line);
  on a map page with the data's tool buttons (`Hud::map_view`, `MapState::set_page`) our
  chart leaves out its own tool strip and info panel and fits its paper, scale bar and zoom
  to the page's chart rectangle.
- **Gaps.** The mods' extra optic and TDC panels all show (their toggles are unknown); no
  stadimeter line of ours on the data layout's optic pages (the overlay HUD draws it,
  `game/periscope-and-tdc.md`, "Engine-drawn reticle"). The GWX observation periscope's
  opening comes from its frame picture's alpha (`ui/hud/optics.md`). Not gaps: the gun
  pages' shell sheets and the deck gun's `Range` box
  (`PageCommand::GunShell` / `GunRange`, `ui/hud/dials-and-tdc.md` "Gun pages"), the
  headquarters' messages of a career patrol in the radio list (`radio::RadioSchedule`,
  `campaign/careers/flotilla-and-grids.md`) and the right mouse button's return to the
  previous view (`window/go_back.rs`, `game/controls.md`).

### The interim text HUD (`--overlay-hud`)

Plain overlay text (the styled UI comes later): mission clock time and elapsed time,
compression (or PAUSED, or the achieved rate when lower), speed in knots, heading, ordered
course, rudder, depth and ordered depth, telegraph, tubes (`>` marks the selected one;
ready / reload seconds / empty) with the torpedo settings, up to four contacts (bearing and
range), sound contacts (`Sound: Warship 113 Long closing`, up to three), the noise meter
from `PlayerView.noise` (`Noise [##........] 20%`, SILENT RUNNING when rigged), battery and
crush depth, the view and its bearing, and the event log. In the optic views the tube and TDC
lines move to the TDC panel and the text uses the panel's scale ("Periscope and TDC").

### Crew and damage screen (F7)

`opensh-hud/src/crew_ui.rs`, drawn on the overlay between the top of the screen and the event log at the
largest text scale that fits: title (id 2168) and hull integrity (589); one row per crew
compartment in hull order (stern torpedo room to bow torpedo room, then watch tower, deck
gun, flak, damage control) with men/slots, efficiency level and bar, fatigue bar, and for
the hull zones the damage and the flooding state (the watch tower, deck gun and flak rows
their zone's structure damage) (none, leaking, light, serious,
critical; thirds of the zone's flooding, leaking below 2 %); then the systems list with
health (DESTROYED in red) and the men aboard/ashore. Keys: Up/Down select, Enter man the
selected compartment (`CrewCommand::Man`), Delete or `R` send its men to quarters
(`CrewCommand::ToQuarters`), Esc or F7 close; F2–F6/F12 close it and switch view. Mouse: the
Man/Rest buttons, a row selects it, right click sends to quarters. Refusals come back as CE
log lines. Moving single men and burying the dead are on the layout's crew page (dragging a
man to another box, a click on a dead man: `documentation/ui/hud/crew-and-damage.md`, "Crew and damage pages"), not on this
fallback screen.
