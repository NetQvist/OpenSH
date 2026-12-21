# Game: controls

## Controls

The default keys are
kept where the function exists. F1 shows the data's help page (`ui/screens/help-credits.md`, "Help page"):
`Help` is one command listed in ten contexts, and each context OpenSH has opens the page
(none is left in `keymap::UNHANDLED`); the contact dialog alone swallows it (no key
works until a line is clicked).

**The data's own keys** (`opensh_present::keymap`, re-exported as `opensh::keymap`; the files read as bindings by `opensh_app::keys`): the game reads the data set's keyboard command file
(`Cfg/Commands_<language>.cfg`) into one table, command to
keys with Shift/Ctrl, so each set and pack binds its own keys (for example the packs' Ctrl+Enter
for "fire torpedo", their radar sweep keys R / Shift+R / Ctrl+R and snorkel keys Shift+G /
Ctrl+G). **Language:** the settings' keyboard language (`[Languages] Keyboard`, the options'
"Keyboard language"; its default is the data's `Main.cfg [SETTINGS] KeybLanguage`, else
`TextsLanguage`, an index in the data's language order 0 English, 1 German, 2 French:
`keymap::data_language`); a set without that language's file (stock French, OAE German and
French) uses the English one. A change on the options page applies at once. **Mouse flags:**
keys flagged `m` apply only while the mouse is captured, `n` only while it is not; OpenSH's
mouse counts as captured while the left button drags the view (*ours*). **Free camera:** its
movement comes from the table's `Move_*`, `Strafe_*` and `Rot_*` commands with their exact
modifiers (stock: Up/Down and numpad 8/2 forward/back, Left/Right turn, Ctrl+Left/Right or a
captured Left/Right strafe, Home/End and numpad 7/1 up/down, numpad 9/3 tilt; the `_fast`
commands, Shift, move five times as fast; the data's Ctrl variants are the same commands at
normal speed); the wheel moves it 10 m a line along the view direction, so looking down and
scrolling back climbs as it backs away. Its caps are its library camera's
(`_Dummy_Cam_FreeCamera` `FreeMove`, *data*, `station_eye::FreeCaps`): the pitch within
±`MaxAngle` (89° in every set) and the height up to `MaxHeight` model units of 10 m (stock 70:
700 m; OAE and GWX 10000: 100 km), the lowest 300 m under the sea (`view::FREE_DEPTH`,
*ours*). Its ramp, top speed and turn rate stay OpenSH's fitted ones (`game/hud.md`, "Free
camera"). **Open point:** the camera's own speeds and inertias (`MoveSpeed`, `MoveInertia`
0.15 s, `RotationSpeed`, `RotationInertia` 0.2–0.21 s, the run factors) would make its ramp
nearly instant against the observed ramp of about a second, so how its keys reach it is
not settled; its bank while turning (`InclAngle` 7°, `InclInertia` 0.5 s, the free camera's
alone) waits on the same question, and the rooms' free cameras keep their read movement
without their inertias. **Ship camera keys:** the free camera's turn and tilt keys swing the
ship camera round and over as a drag does (`View::ship_keys`), at its orbit's
`SphericalMove` `FreeMove.RotationSpeed` per second of full input (120°/s in every set,
*data*; the reading as the keyed rate *ours*); the rate follows the keys as
`rate + (keys − rate) × min(1, 10 dt)` (*reference*: about a tenth of a second to start and
stop), on the wall clock, so the same at any frame rate and time compression; the keys stop at
the camera's azimuth and elevation limits (none in any set's ship camera). In the ship camera
the turn, tilt and up/down keys give no other order meanwhile (stock's plain Left/Right no
course step; `KeyMap::ship_camera_key`), while its forward and strafe keys keep theirs. **Mouse look (never inverted):** in every look and orbit view (external, ship and
free cameras, bridge, binoculars, UZO, both periscopes, the deck and flak guns and a gun
laid by hand, the rooms' eye points and free camera, the viewer's orbit and fly cameras) a
held-button drag turns the view the way the mouse moves: left turns the view left, right
turns it right, up looks up, down looks down. An orbit camera swings its eye so the view pans
that way (a drag down lifts the eye over the target to look down at it). The arrow keys at an
optic turn it the same way. There is no invert option. One place does the sign: `view::drag_turn` (first-person views and the laid
gun), `Orbit::drag` and `FlyCamera::drag` (`opensh-render::camera`). **The cursor during a
drag:** once the mouse moves with the button down the cursor disappears and
stays where the drag started (locked where the platform has a lock, else confined and put
back at the start after each move, as on Windows); the view turns by the mouse's raw motion,
so a drag is not stopped by the screen edge. Letting the button go, losing the focus,
Escape (which then does nothing else), the cursor leaving the window, a menu or the end of
the mission show the cursor again exactly where the drag started. A press and release
within 4 px of travel stays a click (HUD buttons, the bridge's and rooms' clickable
objects); a click without movement never hides the cursor. Raw motion counts match pixels
at the system's normal pointer speed, so the turn per inch is the cursor's at that speed,
without the system's pointer acceleration. A mouse that gives no raw motion (a pen tablet, a
remote desktop) turns the view by the cursor's moves, uncaptured; the sound station's dial
keeps the visible cursor; quiet mode (`OPENSH_QUIET`) never hides or holds the cursor. One
place does it: `opensh_app::drag_look::DragLook` (the game's `window/input.rs`, the viewer's
`window.rs`). The turn per pixel is the data set's: the motion times the profile's
`[CONTROLS] MouseLookFactor` (`DragLook::set_turn_factor`; stock and OAE 1, GWX 0.5:
mouse-look at half speed, *reference*), by raw motion and by the cursor alike, for the view,
a room's eye and a gun laid by hand; the factor is a speed only (zero, negative or missing:
1), so the view still turns the way the mouse moves, and the 4 px click slop counts the
mouse's own pixels. **Pack keys bound to what OpenSH does:** the radar page on `Radar_view` /
`Toggle_radar_view` (the packs' R, which also starts a sweep), `Radar_one_sweep`,
`Radar_continuous_sweep`, `Radar_turn_off`, `Rise_snorkel`, `Lower_snorkel`, `Deploy_decoys`,
GWX's `Rise_UZO` / `Lower_whole_UZO` (Shift+U the UZO view, Ctrl+U back to the bridge; *ours*),
OAE's UZO keys on its watch-officer commands (the profile's `[KEYS] Aliases`), the
gun orders `DGuns_*` / `AAGuns_*` `Fire_at_will`, `Hold_fire`, `Update_target` (OAE Ctrl+L,
Ctrl+K, Shift+K), `Report_depth_under_keel` / GWX's `Get_depth_under_sub_keel` (Ctrl+C),
`Send_weather_report`, GWX's `WP_Solution_to_target` (Ctrl+L), and the packs'
`Time_compr_normal` (Enter: time compression ×1), the packs' `Rise_whole_obs_periscope` /
`Lower_whole_obs_periscope` (Shift+O / Ctrl+O: the observation periscope all the way up or
down), `Toggle_TDC_autoupdate` (OAE Ctrl+T; stock and GWX have no key: the TDC page's input
switch, `Action::TdcAutoUpdate` → `TdcCommand::ManualInput`, `simulation/tdc.md`), GWX's `Request_New_grid` (no key in its
file, Shift+M commented out; the packs' Shift+M, below). **The packs' fixed keys** (keys the
packs' patched game handles outside their keyboard files; the profile's `[KEYS] Fixed`, put
on the command where the file gives it no key, so the controls page lists them and
`keys.ini` moves them): Shift+M `Request_New_grid` in both packs (OAE's help file: "New
GRID request"; GWX's patched game handles it while its keyboard file leaves the command
without a key) and Shift+N `Toggle_minimum_compression` in both (the compression minimum,
`simulation/attention.md`; OpenSH's own command name); OAE Ctrl+Shift+K `Raise_pennants`
(OpenSH's own command: its help file's Shift+K "Raise pennants (only works in base)", whose
key its keyboard file gives the flak's target, so Ctrl+Shift+K is *ours*; docked in a home
base on a career patrol it raises or lowers the victory pennants,
`rendering/moving-parts.md`, "Pennants"). **The hydrophone operator** (OAE Shift+S
`Hydrophone_normal_sweep`, Shift+C `Follow_nearest_sound_contact`, Shift+W
`Follow_nearest_warship_sound_contact`; `Report_nearest_sound_contact`,
`Report_nearest_warship_sound_contact` and `Repeat_last_report` have no key in any set, the
sonar operator's menu gives all six): `opensh::sonar_watch`, the sound man answers with the
data's lines (4900 "Sweeping!", 4912 / 4922 the nearest (warship) contact, 4913 / 4923 none,
4919 "Following contact …": kind, bearing, the change word 4230 / 4231 / 4232 (speed against the sound man's previous look at any contact, more than 1 kn: slowing or increasing, else constant), aspect). Following, he looks every 10 s of game time: with no contact
followed he takes the nearest one within 25 km heard in the last 30 s (4919) or says 4913 /
4923 and stops following; then 4920 "… now on Bearing …" only when the bearing in whole
degrees changed or the speed changed by more than 1 kn since the look before, and 4921 "…
lost on Bearing …" once it was not heard for 30 s, after which the next look takes a new
one (`open-values.md`). The nearest for
a report order is the nearest held contact. A hydrophone block (OAE's rule,
`simulation/sensors-periscopes-acoustic.md`, Hydrophone block) ends the following at once
without a line, and a follow order given while blocked gets 4913 / 4923 (*ours*). The order is
not saved.
**The packs' officer keys** (`[KEYS] Aliases` of the profiles, onto OpenSH's own command names
`Raise_radio_aerial` / `Lower_radio_aerial`, `Open_hatches` / `Close_hatches`, `Raise_flag` /
`Lower_flag`, `Crew_on_deck` / `Crew_off_deck`): OAE's file comments its officer commands'
keys (Shift/Ctrl+H "open/close hatches", Shift/Ctrl+D "crew on/off deck", Shift/Ctrl+F
"raise/lower flags", Shift/Ctrl+U the UZO) and its help file names Shift/Ctrl+V the
antenna and Shift/Ctrl+H the command room hatch; GWX puts the same six letters with
Shift/Ctrl on the same six officer commands in another order without comments, and its
help file (`data/Menu/en_help.txt`) names them: Shift / Ctrl with V the rotating D/F
antenna up / down, H the interior hatches open / closed, F flag up / down, D crew on deck
shown / hidden (its Shift/Ctrl+R "FuMo antenna" raise / lower are the file's continuous
sweep and radar off, which OpenSH does). They
give `Command::Fitting` (`simulation/fittings.md`): the aerial and the interior hatches work
at any depth; the flag and crew on deck need a surfaced boat ("Cannot … while submerged!")
and are taken in when she leaves the surface; a depth order takes in the aerial, flag and
crew; the boat's model shows them (`rendering/moving-parts.md`, "Fittings"). The officers answer in the log
(fallback texts: no set has a line). OAE's stations-column buttons "DF Antenna Up / Down",
"Flag Up / Down" do the same, "Radar Up / Down" a continuous sweep / radar off. In the packs
these keys replace OpenSH's own Shift+H (sonar ping) and Shift+D (10 m shallower). Enter and
Space also serve the open screens (contact dialog, stadimeter, recognition manual, crew
screen): where a set moved or replaced their command they reach such a screen first and only
then do the set's command, so Enter no longer fires in the packs.
**Camera zoom** (`View::zoom_step`, `View::cycle_zoom`): each camera steps through its
library camera's `Optical.ZoomLevels` (`data/Library/Cameras.dat`): `Cam_zoom_cycle` (Tab) the next level, back to
the first after the last; `Cam_zoom_in` / `Cam_zoom_out` (OAE Ctrl+= / Ctrl+-; no key in
stock and GWX, whose file comments them out) one level in or out, held at the ends;
`Cam_wheel_zoom` (the wheel) the same. The periscopes, the UZO and the binoculars have their
optic's low and high power (stock attack periscope 1.5× / 6×, observation 1× / 4×; on the bridge the high power is the
binoculars, as Tab and the wheel did before); the guns their levels (the deck gun above the
first: its sight); the ship camera (`_Dummy_Cam_ObjectView`, camera 14: our reading of the
camera that rides and orbits a unit) the packs' 1, 2, 3, 4× (narrowing the Graphics page's
field), none in stock (the wheel there does nothing); the rooms OpenSH's own
steps 1, 1.75, 3×. The external and free cameras have no levels in any set (the wheel
moves them). **The main block's `+` / `-`** (stock and both packs: `Heading_to_view`,
`View_to_heading`): `=` orders the course to the view's compass bearing
(`Action::CourseToView`, the navigator stops following a plotted course as for any helm
order), `-` turns the view along the boat's heading (a first-person view over the bow, the
ship camera from astern, the external and free cameras along the heading); they replace
OpenSH's former `=` / `-` time compression. **`;`** (`Snorkel_depth`, a crew order, string
1033 "Snorkel depth"): the snorkel raised and the boat to its depth (`Command::Snorkel`).
**The cameras' next and previous units** (`,` / `.` in the external camera, `,` in the ship
camera; `view::held_units`, then `view::cycle`): they step, in id order and wrapping, through
the player's own boat and the units the player's own sensors hold now
(`view::own_sensor_contacts`: the watch's and periscopes' contacts, `Snapshot::contacts`, the
hydrophone's, `PlayerView::sound_contacts`, and the radar's, `PlayerView::radar`).
An undetected unit is never reached, nor a unit known only by radio (the map's radio
reports); torpedoes are never picked (the event camera follows them), and the ship camera
picks only ships and boats. A sinking ship stays pickable while she is held. With no contact
the camera stays on the boat; a focus on a unit no longer held steps back into the list
(*ours*: the list is read at the key press). A scenario without a player boat has no own
sensors: there the keys step through every unit they pick (*ours*). The remote camera's
`,` / `.` (the weapons in flight) and "No external view" (the keys do nothing) are separate
rules.
**Commands with no key in any set** that do what OpenSH already does (the controls page
lists them for binding): `Maintain_current_depth`, `Navigation_map`, `Attack_map`,
`Captain_log`, `Radio_messages`, `Free_camera`, `Open_torpedo_tube`, `Close_torpedo_tube`,
`WP_Fire_torpedo` as their stock-keyed twins; `Rig_for_silent_running` /
`Secure_from_silent_running`, `Stop_periscope` / `Stop_obs_periscope`, `Activate_radar` /
`Deactivate_radar`, `Man_the_deck_gun`, `Man_the_flak_gun`, `Man_the_deck_and_flak_guns`,
`Knuckle_*` and `Double_knuckle_*` (hard over, as the chief's menu), `Lock_target` /
`Unlock_target`, `Select_tube_1`..`6`, `WP_Target_nearest_*` / `WP_Target_recommended`
(the weapons officer's target for the TDC), `WA_Target_nearest_*` / `WA_Target_recommended`
(the watch officer's for the deck gun; `ui/officer-orders.md`, "The target orders"), `Send_contact_report`, `Send_patrol_report`
(the radio man's menu entries), `Return_to_course` (the navigator back on the plotted
course). The officers' menu orders and their data commands (the navigator's reports,
`Plot_course` and `Search_pattern_1..3`, the gramophone's `Gramophone_*`, the gun crews'
range, aim and air-target `DGuns_*` / `AAGuns_*`, `WP_Solution_on_map`, the TDC and torpedo
setters `Set_TDC_*`, `Set_torpedo_*`, `Set_salvo_mode`, `Set_spread_angle`,
`Select_*_tube_index`) and the officers' commands without a menu entry (the weapons
officer's tube and damage reports, `WP_Compute_solution`, the gun commands `Activate_*gun`,
`Deactivate_gun`, `Gun_manual_mode`, `WA_Report_damage`, `WA_Engage_target`, `Watch_crew`,
the sound man's range orders, the hydrophone switches, `Toggle_open_close_torpedo_tube`):
`ui/officer-orders.md`. The commands still without a function: `documentation/missing.md`,
"Keys".
The table below lists the stock keys; the handler is written against them, and a pressed key is
first turned into the stock chord of the command the set bound it to (a key the set moved away
from an implemented command does nothing; Enter and Space always pass, the screens use them).
Commands OpenSH does not implement are ignored, and keys the table does not claim keep our own
meaning (Shift+R radar, mute, ...). **Overrides:** `keys.ini` in the folder
of the settings file, lines `Command=Key, Key` (command names as in the data, any case; keys
`F5`, `Shift+F9`, `Ctrl+PageUp`, `A`, `Numpad4`, `Comma`..., `Mouse+Left` only while the mouse
is captured, `NoMouse+Left` only while it is not; an empty list unbinds; a listed command's keys
replace the set's; `;` comments). The options' **Controls** page writes it
(`ui/screens/front-end.md`): every command OpenSH implements with its keys; a command's other lines and
comments in the file stay. **Print Screen** writes a PNG of the frame under
`$OPENSH_BUILD/screenshots/` (else `tools/local/screenshots/`); the data has no screenshot
command and binds no Print Screen. **Keys the help page lists outside the command file** (`en_help.txt`; the data has no command for them): the right mouse button returns to the previous view, the view its command's `GoBack=` line names in the set's file, else the station shown before (`window/go_back.rs`); NumPad Del hides / shows the interface; Ctrl+F11 takes a screenshot (as Print Screen); Ctrl+F8 shows the performance overlay with the frame rate; Escape opens the options. Insert / Delete are the observation periscope's up / down (`Rise_obs_periscope` / `Lower_obs_periscope`, held); OpenSH's torpedo speed and periscope stop use them only where a set leaves them unbound. `Watch_view` shows the bridge. **OpenSH's own commands** (no set's file has them):
the chief engineer's supply reports, the questions of his report dials (`SupplyReport`,
`GameOp::EngineerReport`): `Report_fuel_level` Ctrl+Shift+F, `Report_co2_level`
Ctrl+Shift+O, `Report_compressed_air_level` Ctrl+Shift+A (chords no set binds;
`keys.ini` moves them like any command; a set's own command on the same chord wins).
`Quick_save` and `Quick_load` (no key until bound: the controls page lists them, `keys.ini`
binds them, e.g. `Quick_save=F5`): the running game to the quick save and back
(`game/saving.md`, "Quick save and quick load"; `keymap::commands::UNBOUND_COMMANDS`).
**Unkeyed camera commands** (no key in any set; the controls page binds them,
`game/event-camera.md`): `Activate_event_cam` (the event camera on the newest running
torpedo, again the next older one), `Deactivate_event_cam` / `Try_deactivate_event_cam`
(closed, as `/`), `Remote_camera` (the remote camera riding the player's newest weapon in
flight; `,` / `.` there step between the weapons; refused with "No external view"),
`Replay_camera` (in a replay played back only, the data's `Replay` context: the ship
camera on the next ship or boat afloat, the player's first; `game/replays.md`).
**The last keyed commands**: `Focus_on_event_cam`
(V, all sets): the event camera's picture over the whole screen and back
(`game/event-camera.md`, "Focus"). `Go_back_to_prev_cam` (the packs' numpad 0; stock has
no key): back to the station shown before, again forward (the two swap; the game keeps the
station shown each frame, `StationTrail`; a deck station the dived boat cannot man is
refused as its own key is). OAE's `Propulsion_recharge` / `Propulsion_standard` (Shift+E /
Ctrl+E; every set's chief menu "Recharge" / "Standard"): the diesels' propulsion mode, the
chief answers "Recharging batteries!" / "Standard propulsion!" (strings 4407 / 4406, his
voice lines; `simulation/orders-and-power.md`, "Battery"). OAE's `Report_weather` (Ctrl+W;
the menus' "Weather"): the navigator's weather summary (string 4128, text only), and the
graphs' `Report_weather` order to the simulation (OAE's aerial goes up,
`simulation/fittings.md`). OAE's `Report_nearest_visual_contact` (Ctrl+Q; the watch
officer's "Nearest visual contact"): "Nearest visual contact at bearing NNN, range N
meters!" (string 4616: the nearest ship or boat held in sight, bearing off the bow, the range
rounded as the set's officers round it) or "No visual contact!" (4617; also while dived:
the report is for the surface); no voice line in the data. OAE's
`Radar_rotate` (the wheel, key code `0x05`, "M.wheel"; `KeyMap::wheel_bound`): on the radar
page the wheel turns the beam 10° a notch (focus mode, as the radio room's turn buttons;
*ours*), elsewhere the wheel zooms as before; sets without the binding keep the wheel's
zoom on the page. GWX's `WP_Identify_target` (Shift+L; every set's weapons officer
"Identify target", string 1073): the officer says "Identifying target!" (4500, his voice
line), opens the recognition manual on the class of the card's ship (the lock, else the
one under the crosshair) and identifies it there as Space does (mast height to the
notepad); refused at the realism setting without the weapons officer's help.
**The rest of the key table** (`window/command_keys.rs`; a real-data test checks that
every command of every set's keyboard files, every language, has a handler, an alias or a
place in `keymap::UNHANDLED`): the officers' root menus `Maneuver_officer`,
`Navigation_officer`, `Weapons_officer`, `Watch_officer`, `Radio_operator`,
`Sonar_operator` open the officer's category row as a click on his portrait does (not for
an officer off his post), their `_end` commands close it; stock binds no key to them (the
controls page does), the packs' keys on them go to the fittings (above), and where a pack
leaves one on a chord another command has (OAE Shift+O / Ctrl+O, GWX Shift+U / Ctrl+U) the
other command keeps it. The dials' value commands (no key in any set; the dial file's `Cmd`
of the dials that send them, `Menu/cfg/Dials.cfg`): `Set_course`, `Set_depth` (and
`Depth_changing`), `Set_rudder`, `Set_speed`, `Set_telegraph_by_off` (and `Set_telegraph`,
`Set_throttle`), `Set_tgt_sel_value` open the typed value box (`game/periscope-and-tdc.md`, the TDC
dials' box) on the shown dial that sends the command: course in degrees, depth in metres
(up to the deepest depth dial), speed in knots, rudder in degrees (`15P` / `15S` or a sign,
starboard positive), the telegraph on its dial's 0–10 scale, the notepad's angle on bow;
Enter gives the order as a drag of that dial does (*ours*: the stock layout sets them by the
dial only). `Report_nearest_radio_contact`: the radio man's "Report contacts" (stock's
nearest radio contact heard, `campaign/careers/requests-at-sea.md`). `Camera_on_unit`: the ship camera on
the TDC's locked target, else on the external camera's unit, else on the boat (with "No
external view" only the boat). `Cam_tight_toggle`: the ship camera's horizon between level
(the true vertical as the view's up) and rolling and pitching with the ridden ship (her tilted
up); its azimuth is always counted from her bow, so it swings round with her in both. It
starts as its library camera's `Tight` gives: a chain's `RestrictedRotation` `Tight`, else what
its `FollowParent` follows (the ship camera's `Rotation` 0, 1, 0: the heading only, level;
*our reading* of the flags), so level in every set (`station_eye::TurnLimits`). The chain's
azimuth limits (wrapped to ±180°) and `Targetable` apply as read: with `Targetable` and a
look target the azimuth locks onto the target's bearing (`View::look_target`; no set's ship
camera is `Targetable`). `Radio_room_free_camera` /
`Conning_tower_free_camera`: the free camera of the radio room / conning tower (the camera
library's `_Dummy_Cam_FreeRadioRoom` / `FreeConningTower` movement), starting at the room's
eye (cameras 8 / 15). `Final_page`: the mission's debriefing page (`Page final`) over the
paused game, Continue back. `Choose_destination_point`: the navigator's "Plot course". `Museum_camera` (the `Museum` key
context 5 only; no key in any set, the controls page binds it; the data gives the name and
the context, nothing of what it does): on the museum page the 3D view's camera back to its
framed three-quarter view of the model, the turntable turning again (*ours*, the plainest
reading of "camera"; the drag turns and the wheel zooms the view as before). Nothing
elsewhere.

**Keys in the menus** (`window/input.rs` `ui_key`, the one map for every interface input path:
the menus, the console, a TDC dial's typed value): Escape, Enter, Backspace, the arrows,
Page Up / Page Down, Home / End and Tab, the system's key repeat repeating them. In the
menus the arrow keys move the keyboard focus between a page's controls by their places on
screen and Enter clicks the focused one (`ui/pipeline.md`, "Keyboard focus"); a focused list
takes Up / Down, Page Up / Page Down, Home / End, Left / Right and Enter (its row's default
action: a single mission starts, a save or career loads; a double click on the row does the
same), a focused selector Left / Right and Enter; the message box's answers take the arrows
and Enter; Escape goes back. In game (*ours*) a key goes to the HUD only while
one of its edit boxes holds the keyboard (the console, a dial's typed value, the captain's
log entry until it is closed or the station changes; `input.rs` `key_to_interface`), and the menus over the paused game take every key; a click on a HUD
button, dial or station control never takes the keyboard (the HUD's controls take no
keyboard focus), so the arrow keys stay with the rudder, the optics' turning and the
periscope. Each page keeps its own focus, so a page closed takes its focus along. **Key
edges:** every key press is handled as its event comes, and an order goes to the
simulation's queue at once, so a key pressed and let go inside one frame, or inside one
simulation step at a high time compression, still gives its order exactly once; the keys read once a frame while held (the free cameras, an
optic's turning, a gun's trigger) keep a key let go in the frame it went down until that
frame has read it (`Input::frame_read`).

The console, the gun stations and the deck stations: `controls-stations.md`.

## Mouse cursors

The window shows the data set's own mouse pictures, never the system arrow while the data has
the one asked for (`window/shell/cursors.rs`). They are read once from
`Menu/MouseCurs/Mouse.cfg` (*data*: `[Mouse] Cursors`, at most 16 rows `[Cursor N]` with
`Name`, the picture `<Name>.tga` beside it, and its hot spot `XO`, `YO` in picture pixels
from the top left; all three sets list `Default` 8, 3, `Pencil`, `Line`, `Square`,
`Compass`, `Course`, `Eraser`, `Highlight` 8, 3, `Drag` (stock and GWX 0, 0; OAE 8, 3),
`Protractor` and the tools' `...Ext` pictures, some 256 × 256 or larger with their hot spot
in the middle). Each picture becomes a window cursor scaled with the interface: the fit of
the data set's layout canvas to the window (stock's 1024 × 768: 1 at 1024 × 768, 1.41 at
1920 × 1080; the packs' 1920 × 1080: 1 there; never under 0.5, *ours*), the hot spot
scaled with it; a resize makes them again. Which one shows (*ours*: the
order):

| What the pointer does | Cursor |
|-----------------------|--------|
| A picture being dragged: a chart sheet or map tool on a HUD page (moved, its disc turned or its index slid), a torpedo on the weapons page, a man on the crew page or in the barracks, once the press is a drag (`ui/pipeline.md`, "Drags") | `Drag` |
| A map open with a tool in hand | the tool's picture (`Pencil` marks, `Line` the ruler, `Compass`, `Course`, `Protractor`, `Square` the timed speed, `Eraser`), its `<name>Ext` picture while a drawing with it is in progress (its first point placed, *our reading*; `MapState::tool_cursor`) |
| Over a clickable object of the bridge or a room (`controls-stations.md`) | `Highlight` |
| Anything else: menus, loading screen, the game | `Default` |

A set lacking the picture asked for (an `Ext` picture: the tool's own first) shows the
system arrow. The map draws no cursor into its chart. Tests (`opensh`):
`the_cursor_follows_what_the_pointer_does`,
`each_state_shows_its_picture_and_a_missing_one_the_system_arrow`,
`the_table_gives_names_and_hot_spots_up_to_its_count`,
`pictures_scale_with_the_interface_and_keep_their_hot_spot`; (`opensh-map`)
`the_tool_in_hand_names_the_windows_cursor`.
